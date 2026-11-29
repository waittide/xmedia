use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bytes::Bytes;
use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::application::ports::{BinaryPayload, SystemEvent};
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::user::UserId;

use super::super::{CancelOnDrop, MusicOnlineService, MusicTrackingDeps, weak_lock};
use super::MAX_TRACKED_AUDIO_BYTES;
use crate::domain::catalog::{
    AudioFormat, OnlineAudioCacheUpdate, OnlineTrackedTrackSource, ProbedCacheFields, TrackId,
    TrackSource,
};
use crate::domain::online::{
    MusicRuleKind, MusicSourceSpec, MusicTrackContext, infer_audio_format, is_http_url,
    parse_concurrent_rate,
};
use crate::domain::repository::{AlbumScope, ArtistScope, CatalogMutation, TrackScope};

fn infer_audio_ext_from_content_type(ct: &str) -> Option<&'static str> {
    let base = ct
        .split(';')
        .next()
        .unwrap_or(ct)
        .trim()
        .to_ascii_lowercase();
    match base.as_str() {
        "audio/flac" | "audio/x-flac" => Some("flac"),
        "audio/mpeg" | "audio/mp3" => Some("mp3"),
        "audio/aac" | "audio/x-aac" | "audio/aacp" => Some("aac"),
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" | "video/mp4" | "application/mp4" => Some("m4a"),
        "audio/ogg" | "application/ogg" => Some("ogg"),
        "audio/opus" => Some("opus"),
        "audio/wav" | "audio/x-wav" | "audio/wave" => Some("wav"),
        "audio/aiff" | "audio/x-aiff" => Some("aiff"),
        "audio/x-ape" | "audio/ape" => Some("ape"),
        "audio/x-wavpack" | "audio/wavpack" => Some("wv"),
        _ => None,
    }
}

impl MusicOnlineService {
    async fn resolve_internal_source_media_request(
        &self,
        source_id: Uuid,
        target_url: &str,
        kind: &str,
        extra_headers: Option<&HashMap<String, String>>,
    ) -> (String, HashMap<String, String>) {
        let mut effective_url = target_url.to_string();
        let mut merged = HashMap::new();
        if let Ok(rec) = self.sources.load_source(source_id).await {
            let cfg = self.engine.http_config();
            if let Ok((mod_url, mod_headers, _)) = self
                .sources
                .resolve_source_media_request(&rec, target_url, kind, &cfg)
                .await
            {
                effective_url = mod_url;
                merged = mod_headers;
            }
        }
        if let Some(extra) = extra_headers {
            for (k, v) in extra {
                let kt = k.trim();
                if kt.is_empty()
                    || kt.eq_ignore_ascii_case("range")
                    || xmedia_source::http::is_forbidden_custom_header(kt)
                {
                    continue;
                }
                merged.retain(|ek, _| !ek.eq_ignore_ascii_case(kt));
                merged.insert(kt.to_string(), v.clone());
            }
        }
        merged.retain(|k, _| !k.eq_ignore_ascii_case("range"));
        (effective_url, merged)
    }

    pub(super) async fn fetch_and_save_cover_best_effort(
        &self,
        deps: &MusicTrackingDeps,
        source_id: Uuid,
        cover_id_key: &str,
        cover_url: Option<&str>,
    ) -> Option<String> {
        let url = cover_url.map(str::trim).filter(|u| is_http_url(u))?;
        let (effective_url, headers) = self
            .resolve_internal_source_media_request(source_id, url, "cover", None)
            .await;
        let header_opt = (!headers.is_empty()).then_some(&headers);
        let (bytes, mime) = self
            .media_proxy
            .fetch_cover_image(&effective_url, header_opt)
            .await
            .ok()?;
        let payload = BinaryPayload {
            bytes,
            mime_type: mime.to_string(),
        };
        deps.storage.save_cover(cover_id_key, &payload).await.ok()
    }

    pub(super) async fn resolve_cover_url_internal(
        &self,
        source_id: Uuid,
        ctx: MusicTrackContext,
    ) -> Option<String> {
        let rec = self.sources.load_source(source_id).await.ok()?;
        let parsed = <MusicSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .ok()?;
        if !parsed.has_rule(MusicRuleKind::Cover) {
            return None;
        }
        let op_timeout = self.op_timeout.min(Duration::from_secs(15));
        let engine = self.engine.clone();
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let res = tokio::time::timeout(
            op_timeout,
            tokio::task::spawn_blocking(move || {
                engine.resolve_cover_sync_with_control(
                    &parsed,
                    prev_state,
                    &ctx,
                    op_timeout,
                    cancel_worker,
                )
            }),
        )
        .await;

        match res {
            Ok(Ok(Ok(out))) => {
                cancel_guard.disarm();
                if out.state != prev_state_cmp {
                    let _ = self
                        .sources
                        .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                        .await;
                }
                out.data
            }
            _ => {
                cancel_flag.store(true, Ordering::Relaxed);
                None
            }
        }
    }

    async fn resolve_lyrics_internal(
        &self,
        source_id: Uuid,
        ctx: MusicTrackContext,
    ) -> Option<String> {
        let rec = self.sources.load_source(source_id).await.ok()?;
        let parsed = <MusicSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .ok()?;
        if !parsed.has_rule(MusicRuleKind::Lyric) {
            return None;
        }
        let op_timeout = self.op_timeout.min(Duration::from_secs(20));
        let engine = self.engine.clone();
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let res = tokio::time::timeout(
            op_timeout,
            tokio::task::spawn_blocking(move || {
                engine.resolve_lyrics_sync_with_control(
                    &parsed,
                    prev_state,
                    &ctx,
                    op_timeout,
                    cancel_worker,
                )
            }),
        )
        .await;

        match res {
            Ok(Ok(Ok(out))) => {
                cancel_guard.disarm();
                if out.state != prev_state_cmp {
                    let _ = self
                        .sources
                        .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                        .await;
                }
                out.data.and_then(|r| r.lyrics.to_lrc(&r.raw_lyric))
            }
            _ => {
                cancel_flag.store(true, Ordering::Relaxed);
                None
            }
        }
    }

    pub async fn ensure_tracked_lyrics_cached(
        &self,
        user_id: UserId,
        track_id: TrackId,
    ) -> DomainResult<()> {
        let Some(deps) = self.tracking.as_ref() else {
            return Ok(());
        };
        deps.bindings
            .require_bound(user_id, MediaKind::Music, track_id.0, "track not found")
            .await?;

        let Some(mut track) = deps
            .catalog_repo
            .query_tracks(TrackScope::Id(track_id))
            .await?
            .into_iter()
            .next()
        else {
            return Ok(());
        };
        if track.has_lyrics() {
            return Ok(());
        }
        let TrackSource::OnlineTracked(ref info) = track.source else {
            return Ok(());
        };
        if info.sidecar_lrc_key.is_some() {
            return Ok(());
        }

        let source_id = info.source_id;
        let ctx = MusicTrackContext {
            track_id: info.item_id.clone(),
            title: track.title.clone(),
            artist: track.artist_name.clone(),
            album: Some(track.album_title.clone()),
            duration_secs: (track.duration_secs > 0).then_some(track.duration_secs),
            cover_url: info.cover_url.clone(),
            cover_id: info.cover_id.clone(),
            url_id: info.url_id.clone(),
            lyric_id: info.lyric_id.clone(),
            play_url: info.play_url.clone(),
            detail_url: info.detail_url.clone(),
            quality: info.quality.clone(),
        };

        let Some(lrc_text) = self.resolve_lyrics_internal(source_id, ctx).await else {
            return Ok(());
        };

        let lock = weak_lock(&self.track_cache_locks, track_id);
        let _guard = lock.lock().await;
        let Some(latest) = deps
            .catalog_repo
            .query_tracks(TrackScope::Id(track_id))
            .await?
            .into_iter()
            .next()
        else {
            return Ok(());
        };
        track = latest;
        if track.has_sidecar_lyrics {
            return Ok(());
        }
        let saved_lrc_key = deps
            .storage
            .save_managed_sidecar_lrc(track_id, Bytes::from(lrc_text.into_bytes()))
            .await?;
        if track.attach_sidecar_lrc(saved_lrc_key, Timestamp::now()) {
            deps.catalog_repo
                .save(CatalogMutation::Track(&track))
                .await?;
        }
        Ok(())
    }

    pub async fn ensure_tracked_track_cached(
        &self,
        user_id: UserId,
        track_id: TrackId,
    ) -> DomainResult<()> {
        let Some(deps) = self.tracking.as_ref() else {
            return Ok(());
        };
        deps.bindings
            .require_bound(user_id, MediaKind::Music, track_id.0, "track not found")
            .await?;

        let Some(track) = deps
            .catalog_repo
            .query_tracks(TrackScope::Id(track_id))
            .await?
            .into_iter()
            .next()
        else {
            return Ok(());
        };
        if !matches!(track.source, TrackSource::OnlineTracked(_)) {
            return Ok(());
        }
        if track.is_cached()
            && let Some(library) = deps.libraries.find_by_id(track.library_id).await?
            && deps
                .storage
                .resolve_audio_fs_path(&library, &track)
                .await
                .is_ok()
        {
            return Ok(());
        }

        let lock = weak_lock(&self.track_cache_locks, track_id);
        let _guard = lock.lock().await;

        let mut track = deps
            .catalog_repo
            .query_tracks(TrackScope::Id(track_id))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::NotFound("track not found".into()))?;
        if !matches!(track.source, TrackSource::OnlineTracked(_)) {
            return Ok(());
        }
        let library = deps
            .libraries
            .find_by_id(track.library_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("library not found".into()))?;
        if track.is_cached()
            && deps
                .storage
                .resolve_audio_fs_path(&library, &track)
                .await
                .is_ok()
        {
            return Ok(());
        }

        let info = match &track.source {
            TrackSource::OnlineTracked(info) => (**info).clone(),
            _ => return Ok(()),
        };
        let source_id = info.source_id;
        let item_id = info.item_id;
        let detail_url = info.detail_url;
        let play_url = info.play_url;
        let url_id = info.url_id;
        let cover_url = info.cover_url;
        let cover_id = info.cover_id;
        let lyric_id = info.lyric_id;
        let quality = info.quality;
        let existing_lrc_key = info.sidecar_lrc_key;

        let rec = self.sources.load_source(source_id).await?;
        let parsed = <MusicSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;

        let op_timeout = self.op_timeout;
        self.acquire_rate_slot(
            source_id,
            parse_concurrent_rate(parsed.concurrent_rate.as_deref()),
            op_timeout,
        )
        .await
        .map_err(DomainError::Validation)?;

        let ctx = MusicTrackContext {
            track_id: item_id.clone(),
            title: track.title.clone(),
            artist: track.artist_name.clone(),
            album: Some(track.album_title.clone()),
            duration_secs: (track.duration_secs > 0).then_some(track.duration_secs),
            cover_url: cover_url.clone(),
            cover_id: cover_id.clone(),
            url_id: url_id.clone(),
            lyric_id: lyric_id.clone(),
            play_url: play_url.clone(),
            detail_url: detail_url.clone(),
            quality: quality.clone(),
        };

        let engine = self.engine.clone();
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let ctx_for_stream = ctx.clone();
        let quality_for_stream = quality.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let timed = tokio::time::timeout(
            op_timeout,
            tokio::task::spawn_blocking(move || {
                let started = std::time::Instant::now();
                let remaining_budget = || op_timeout.saturating_sub(started.elapsed());
                let mut state = prev_state;
                let mut effective_ctx = ctx_for_stream;

                if parsed.has_rule(MusicRuleKind::TrackDetail)
                    && (effective_ctx
                        .detail_url
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty())
                        || !effective_ctx.track_id.trim().is_empty())
                    && let Ok(detail_out) = engine.fetch_track_detail_sync_with_control(
                        &parsed,
                        state.clone(),
                        &effective_ctx,
                        remaining_budget(),
                        cancel_worker.clone(),
                    )
                {
                    state = detail_out.state;
                    let detail = detail_out.data;
                    let next = detail.to_context(effective_ctx.quality.clone());
                    effective_ctx = MusicTrackContext {
                        track_id: if next.track_id.trim().is_empty() {
                            effective_ctx.track_id
                        } else {
                            next.track_id
                        },
                        title: if next.title.trim().is_empty() {
                            effective_ctx.title
                        } else {
                            next.title
                        },
                        artist: if next.artist.trim().is_empty() {
                            effective_ctx.artist
                        } else {
                            next.artist
                        },
                        album: next.album.or(effective_ctx.album),
                        duration_secs: next.duration_secs.or(effective_ctx.duration_secs),
                        cover_url: next.cover_url.or(effective_ctx.cover_url),
                        cover_id: next.cover_id.or(effective_ctx.cover_id),
                        url_id: next.url_id.or(effective_ctx.url_id),
                        lyric_id: next.lyric_id.or(effective_ctx.lyric_id),
                        play_url: next.play_url.or(effective_ctx.play_url),
                        detail_url: next.detail_url.or(effective_ctx.detail_url),
                        quality: next.quality.or(effective_ctx.quality),
                    };
                }

                if cancel_worker.load(Ordering::Relaxed) {
                    return Err("操作已取消".to_string());
                }

                engine
                    .resolve_stream_sync_with_control(
                        &parsed,
                        state,
                        &effective_ctx,
                        quality_for_stream.as_deref(),
                        remaining_budget(),
                        cancel_worker,
                    )
                    .map_err(|e| e.message)
            }),
        )
        .await;

        let stream_out = match timed {
            Ok(Ok(Ok(res))) => {
                cancel_guard.disarm();
                res
            }
            Ok(Ok(Err(err))) => {
                cancel_guard.disarm();
                return Err(DomainError::Validation(err));
            }
            Ok(Err(e)) => {
                cancel_guard.disarm();
                return Err(DomainError::Storage(format!("解析音频流线程失败: {e}")));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "解析音频流超时（超过 {} 秒）",
                    op_timeout.as_secs()
                )));
            }
        };

        if stream_out.state != prev_state_cmp {
            let _ = self
                .sources
                .persist_runtime_state_with_base(source_id, &prev_state_cmp, stream_out.state)
                .await;
        }

        let resolved_url = stream_out.data.stream_url.trim().to_string();
        if !is_http_url(&resolved_url) {
            return Err(DomainError::Validation(format!(
                "解析到的音频流地址不是有效的 HTTP(S) URL: {resolved_url}"
            )));
        }

        let initial_ext = (!stream_out.data.format.trim().is_empty())
            .then_some(stream_out.data.format.trim().to_string())
            .or_else(|| infer_audio_format(&resolved_url))
            .unwrap_or_else(|| track.format.extension().to_string());

        let (effective_audio_url, merged_headers) = self
            .resolve_internal_source_media_request(
                source_id,
                &resolved_url,
                "audio",
                Some(&stream_out.data.headers),
            )
            .await;
        let downloaded = self
            .media_proxy
            .download_audio_to_temp_file(
                &effective_audio_url,
                &merged_headers,
                &initial_ext,
                MAX_TRACKED_AUDIO_BYTES,
            )
            .await?;

        let probe_ext = downloaded
            .content_type
            .as_deref()
            .and_then(infer_audio_ext_from_content_type)
            .map(ToString::to_string)
            .unwrap_or(initial_ext);

        let probe = deps.probe.clone();
        let probe_path = downloaded.temp_file.path().to_string_lossy().into_owned();
        let probe_ext_clone = probe_ext.clone();
        let fallback_title = track.title.clone();
        let probed_opt = tokio::task::spawn_blocking(move || {
            probe.probe_audio_file(&probe_path, &probe_ext_clone, &fallback_title)
        })
        .await
        .map_err(|e| DomainError::Storage(format!("音频元数据探测任务失败: {e}")))?
        .ok();

        let final_format = probed_opt
            .as_ref()
            .map(|p| p.format)
            .or_else(|| probe_ext.parse::<AudioFormat>().ok())
            .unwrap_or(track.format);

        let stored = deps
            .storage
            .save_managed_audio_from_path(track.id, final_format, downloaded.temp_file.path())
            .await?;

        let mut resolved_cover_key: Option<String> = None;
        let probed_fields = if let Some(ref probed) = probed_opt {
            if track.cover_key.is_none()
                && let Some(ref embedded_cover) = probed.cover
                && let Ok(key) = deps
                    .storage
                    .save_cover(&track.id.0.to_string(), embedded_cover)
                    .await
            {
                resolved_cover_key = Some(key);
            }
            Some(ProbedCacheFields {
                duration_secs: probed.duration_secs,
                bit_rate_kbps: probed.bit_rate_kbps,
                sample_rate_hz: probed.sample_rate_hz,
                bit_depth: probed.bit_depth,
                channels: probed.channels,
                year: probed.year,
                genre: probed.genre.clone(),
                replay_gain: probed.replay_gain.clone(),
                has_embedded_lyrics: probed.has_embedded_lyrics,
            })
        } else {
            None
        };

        if track.cover_key.is_none() && resolved_cover_key.is_none() {
            let resolved_cover = match cover_url.clone() {
                Some(u) => Some(u),
                None => {
                    self.resolve_cover_url_internal(source_id, ctx.clone())
                        .await
                }
            };
            resolved_cover_key = self
                .fetch_and_save_cover_best_effort(
                    deps,
                    source_id,
                    &track.id.0.to_string(),
                    resolved_cover.as_deref(),
                )
                .await;
        }

        let has_embedded_lyrics = track.has_embedded_lyrics
            || probed_fields
                .as_ref()
                .is_some_and(|p| p.has_embedded_lyrics);
        let mut final_lrc_key = existing_lrc_key;
        let mut added_sidecar_lrc = false;
        if final_lrc_key.is_none()
            && !has_embedded_lyrics
            && let Some(lrc_text) = self.resolve_lyrics_internal(source_id, ctx).await
            && let Ok(key) = deps
                .storage
                .save_managed_sidecar_lrc(track.id, Bytes::from(lrc_text.into_bytes()))
                .await
        {
            final_lrc_key = Some(key);
            added_sidecar_lrc = true;
        }

        let now = Timestamp::now();
        track.cache_online_audio(
            OnlineAudioCacheUpdate {
                probed: probed_fields,
                fallback_bitrate_kbps: stream_out.data.bitrate,
                cover_key: resolved_cover_key,
                format: final_format,
                file_size: stored.file_size,
                file_hash: stored.file_hash,
                cached_source: OnlineTrackedTrackSource {
                    storage_key: Some(stored.storage_key),
                    source_id,
                    item_id,
                    detail_url,
                    play_url,
                    url_id,
                    cover_url,
                    cover_id,
                    lyric_id,
                    quality,
                    cached: true,
                    sidecar_lrc_key: final_lrc_key,
                },
                added_sidecar_lyrics: added_sidecar_lrc,
            },
            now,
        );

        deps.catalog_repo
            .save(CatalogMutation::Track(&track))
            .await?;

        if let Some(ref cov) = track.cover_key {
            if let Ok(paged) = deps
                .catalog_repo
                .query_albums(AlbumScope::Id(track.album_id))
                .await
                && let Some(mut album) = paged.items.into_iter().next()
                && album.set_cover_if_absent(cov, now)
            {
                let _ = deps.catalog_repo.save(CatalogMutation::Album(&album)).await;
            }
            if let Ok(paged) = deps
                .catalog_repo
                .query_artists(ArtistScope::Id(track.artist_id))
                .await
                && let Some(mut artist) = paged.items.into_iter().next()
                && artist.set_cover_if_absent(cov, now)
            {
                let _ = deps
                    .catalog_repo
                    .save(CatalogMutation::Artist(&artist))
                    .await;
            }
        }

        deps.catalog_repo
            .save(CatalogMutation::RecomputeAggregates)
            .await?;
        deps.events.publish(SystemEvent::MediaChanged {
            media_kind: MediaKind::Music,
        });
        Ok(())
    }
}
