use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::User;
use xmedia_source::plugin_v2::{
    OnlineCommentsResponseDto, OnlineDanmakuResponseDto, PluginDanmakuCandidate,
    execute_plugin_comments, execute_plugin_danmaku,
};

use crate::application::ports::VideoProxyUrlBuilder;
use crate::domain::online::VideoSourceSpec;

use super::{CancelTasksOnDrop, SEARCH_MAX_CONCURRENCY, VideoOnlineService};

pub type OnlineVideoCommentsResponseDto = OnlineCommentsResponseDto;
pub type OnlineVideoDanmakuResponseDto = OnlineDanmakuResponseDto;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoDanmakuSearchCandidateDto {
    pub source_id: Uuid,
    pub source_name: String,
    #[serde(flatten)]
    pub candidate: PluginDanmakuCandidate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoDanmakuSearchErrorDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoDanmakuSearchResponseDto {
    pub sources_queried: usize,
    pub candidates: Vec<VideoDanmakuSearchCandidateDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<VideoDanmakuSearchErrorDto>,
}

impl VideoOnlineService {
    #[allow(clippy::too_many_arguments)]
    pub async fn fetch_comments(
        &self,
        actor: &User,
        source_id: Uuid,
        target_id: Option<&str>,
        detail_url: Option<&str>,
        play_url: Option<&str>,
        page: u32,
        sort: Option<&str>,
        url_builder: &dyn VideoProxyUrlBuilder,
    ) -> DomainResult<OnlineVideoCommentsResponseDto> {
        let rec = self.load_source_for_actor(actor, source_id).await?;
        let parsed = <VideoSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;
        let effective_page = page.max(1);
        let supported = parsed.manifest.has_comments;
        let source_name = parsed.source_name.clone();
        let op_timeout = self.op_timeout;
        if supported {
            self.acquire_rate_slot(source_id, parsed.parse_concurrent_rate(), op_timeout)
                .await
                .map_err(DomainError::Validation)?;
        }

        let clean_detail_url = detail_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| {
                xmedia_source::http::resolve_plugin_item_ref(u, Some(parsed.effective_source_url()))
            })
            .transpose()?;
        let clean_play_url = play_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| {
                xmedia_source::http::resolve_plugin_item_ref(u, Some(parsed.effective_source_url()))
            })
            .transpose()?;
        let clean_sort = match sort.map(str::trim) {
            Some("latest") => "latest",
            _ => "hot",
        };
        let params = serde_json::json!({
            "targetId": target_id.map(str::trim).filter(|s| !s.is_empty()),
            "detailUrl": clean_detail_url,
            "playUrl": clean_play_url,
            "page": effective_page,
            "sort": clean_sort,
        });
        let cache_key = Some(format!("video:comments:{source_id}:{params}"));
        let engine = self.engine.clone();

        execute_plugin_comments(
            "视频",
            actor,
            source_id,
            source_name,
            supported,
            effective_page,
            cache_key,
            rec.runtime_state,
            op_timeout,
            move |state, cancel| {
                engine.fetch_comments_sync_with_control(
                    &parsed,
                    state,
                    params,
                    effective_page,
                    op_timeout,
                    cancel,
                )
            },
            |prev, next| async move {
                self.persist_runtime_state_with_base(source_id, &prev, next)
                    .await
                    .map_err(|e| e.to_string())
            },
            |raw| Some(url_builder.poster_proxy_url(raw, Some(source_id))),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn fetch_danmaku(
        &self,
        actor: &User,
        source_id: Uuid,
        danmaku_id: Option<&str>,
        play_url: Option<&str>,
        detail_url: Option<&str>,
        target_id: Option<&str>,
        group_name: Option<&str>,
    ) -> DomainResult<OnlineVideoDanmakuResponseDto> {
        let rec = self.load_source_for_actor(actor, source_id).await?;
        let parsed = <VideoSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;
        let supported = parsed.manifest.has_danmaku;
        let source_name = parsed.source_name.clone();
        let is_third_party = !parsed.searchable && parsed.manifest.has_danmaku_search;
        let op_timeout = self.op_timeout;
        if supported {
            self.acquire_rate_slot(source_id, parsed.parse_concurrent_rate(), op_timeout)
                .await
                .map_err(DomainError::Validation)?;
        }

        let clean_play_url = play_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| {
                xmedia_source::http::resolve_plugin_item_ref(u, Some(parsed.effective_source_url()))
            })
            .transpose()?;
        let clean_detail_url = detail_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| {
                xmedia_source::http::resolve_plugin_item_ref(u, Some(parsed.effective_source_url()))
            })
            .transpose()?;
        let params = serde_json::json!({
            "danmakuId": danmaku_id.map(str::trim).filter(|s| !s.is_empty()),
            "playUrl": clean_play_url,
            "detailUrl": clean_detail_url,
            "targetId": target_id.map(str::trim).filter(|s| !s.is_empty()),
            "groupName": group_name.map(str::trim).filter(|s| !s.is_empty()),
        });
        let cache_key = Some(format!("video:danmaku:{source_id}:{params}"));
        let engine = self.engine.clone();

        execute_plugin_danmaku(
            "视频",
            actor,
            source_id,
            source_name,
            supported,
            is_third_party.then_some("external"),
            cache_key,
            rec.runtime_state,
            op_timeout,
            move |state, cancel| {
                engine.fetch_danmaku_sync_with_control(&parsed, state, params, op_timeout, cancel)
            },
            |prev, next| async move {
                self.persist_runtime_state_with_base(source_id, &prev, next)
                    .await
                    .map_err(|e| e.to_string())
            },
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn search_danmaku(
        &self,
        actor: &User,
        title: &str,
        keyword: Option<&str>,
        episode: Option<&str>,
        episode_number: Option<u32>,
        file_name: Option<&str>,
        duration_secs: Option<u32>,
        source_ids: Option<&[Uuid]>,
    ) -> DomainResult<OnlineVideoDanmakuSearchResponseDto> {
        let effective_title = title.trim();
        let effective_kw = keyword
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(effective_title);
        if effective_kw.is_empty() {
            return Err(DomainError::Validation(
                "请输入弹幕搜索关键词或视频标题".into(),
            ));
        }

        let records = self.source_crud.select_sources(actor, source_ids).await?;
        let mut eligible = Vec::new();
        for rec in records {
            if !rec.enabled {
                continue;
            }
            if let Ok(parsed) =
                <VideoSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
                    &rec.raw_source,
                )
                && parsed.manifest.has_danmaku_search
                && parsed.manifest.has_danmaku
            {
                eligible.push((rec, parsed));
            }
        }
        let sources_queried = eligible.len();
        if sources_queried == 0 {
            return Ok(OnlineVideoDanmakuSearchResponseDto {
                sources_queried: 0,
                candidates: Vec::new(),
                errors: Vec::new(),
            });
        }

        let base_params = serde_json::json!({
            "keyword": effective_kw,
            "title": if effective_title.is_empty() { effective_kw } else { effective_title },
            "episode": episode.map(str::trim).filter(|s| !s.is_empty()),
            "episodeNumber": episode_number,
            "fileName": file_name.map(str::trim).filter(|s| !s.is_empty()),
            "durationSecs": duration_secs,
        });
        let sem = Arc::new(Semaphore::new(SEARCH_MAX_CONCURRENCY.min(6)));
        let op_timeout = self.op_timeout;

        let mut cancel_all = CancelTasksOnDrop::new();
        let mut handles = Vec::with_capacity(sources_queried);
        for (rec, parsed) in eligible {
            let permit_sem = sem.clone();
            let engine = self.engine.clone();
            let source_id = rec.id;
            let source_name = parsed.source_name.clone();
            let state = rec.runtime_state.clone();
            let params = base_params.clone();
            let flag = Arc::new(AtomicBool::new(false));
            let flag_for_task = flag.clone();
            let handle = tokio::spawn(async move {
                let Ok(_permit) = permit_sem.acquire_owned().await else {
                    return (source_id, source_name, Err("并发调度已取消".into()));
                };
                let flag_worker = flag_for_task.clone();
                let res = tokio::time::timeout(
                    op_timeout,
                    tokio::task::spawn_blocking(move || {
                        engine.search_danmaku_sync_with_control(
                            &parsed,
                            state,
                            params,
                            op_timeout,
                            flag_worker,
                        )
                    }),
                )
                .await;
                match res {
                    Ok(Ok(Ok(out))) => (source_id, source_name, Ok(out.data)),
                    Ok(Ok(Err(e))) => (source_id, source_name, Err(e.message)),
                    Ok(Err(e)) => (source_id, source_name, Err(format!("任务失败: {e}"))),
                    Err(_) => {
                        flag_for_task.store(true, Ordering::Relaxed);
                        (source_id, source_name, Err("搜索弹幕超时".into()))
                    }
                }
            });
            cancel_all.push(flag, handle.abort_handle());
            handles.push(handle);
        }

        let mut candidates = Vec::new();
        let mut errors = Vec::new();
        for handle in handles {
            if let Ok((source_id, source_name, res)) = handle.await {
                match res {
                    Ok(list) => {
                        for candidate in list {
                            candidates.push(VideoDanmakuSearchCandidateDto {
                                source_id,
                                source_name: source_name.clone(),
                                candidate,
                            });
                        }
                    }
                    Err(error) => errors.push(VideoDanmakuSearchErrorDto {
                        source_id,
                        source_name,
                        error,
                    }),
                }
            }
        }
        cancel_all.disarm();

        Ok(OnlineVideoDanmakuSearchResponseDto {
            sources_queried,
            candidates,
            errors,
        })
    }
}
