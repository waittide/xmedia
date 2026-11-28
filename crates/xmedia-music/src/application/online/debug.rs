use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::User;
use xmedia_source::crud::{
    format_test_failure_summary, format_timeout_step, merge_diagnostics, summarize_steps_outcome,
};

use crate::application::ports::MusicSourceEnginePort;
use crate::domain::catalog::StructuredLyrics;
use crate::domain::online::{
    ExecutionDiagnostics, LyricsLookupQuery, MusicRuleKind, MusicSourceSpec, MusicSourceTestMode,
    MusicTrackContext, OnlineMusicTrackItem, SourceRuntimeState, is_http_url,
};

use super::browse::{build_proxy_cover_url, build_proxy_stream_url, track_item_to_dto};
use super::dto::{
    MusicExploreCategoryDto, MusicSourceTestInput, MusicSourceTestPayload,
    MusicSourceTestReportDto, OnlineMusicResolvedTrackDto, OnlineMusicStreamResponseDto,
    OnlineMusicTrackDto, SourceDebugStepDto,
};
use super::{CancelOnDrop, MusicOnlineService, SOURCE_TEST_TOTAL_TIMEOUT};

struct DebugStageRunner<'a> {
    source_id: Uuid,
    source_name: &'a str,
    spec: &'a MusicSourceSpec,
    headers_applied: bool,
    engine: &'a dyn MusicSourceEnginePort,
    cancel_flag: &'a Arc<AtomicBool>,
    total_start: Instant,
    state: SourceRuntimeState,
    steps: Vec<SourceDebugStepDto>,
    all_diag: ExecutionDiagnostics,
    search_items: Vec<OnlineMusicTrackDto>,
    search_total_count: usize,
    explore_categories: Vec<MusicExploreCategoryDto>,
    active_item: Option<OnlineMusicTrackItem>,
    stream_probe: Option<OnlineMusicStreamResponseDto>,
    cover_resolved: Option<String>,
    lyrics_resolved: Option<StructuredLyrics>,
    translated_lyrics_resolved: Option<StructuredLyrics>,
}

impl<'a> DebugStageRunner<'a> {
    fn remaining_budget(&self) -> Duration {
        SOURCE_TEST_TOTAL_TIMEOUT
            .saturating_sub(self.total_start.elapsed())
            .max(Duration::from_millis(1))
    }

    fn run_search_stage(&mut self, keyword: &str) {
        let t0 = Instant::now();
        match self.engine.search_sync_with_control(
            self.spec,
            self.state.clone(),
            keyword,
            1,
            10,
            self.remaining_budget(),
            self.cancel_flag.clone(),
        ) {
            Ok(out) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                self.state = out.state;
                merge_diagnostics(&mut self.all_diag, &out.diagnostics);
                self.search_total_count = out.data.len();
                let ok = self.search_total_count > 0;
                let summary = if ok {
                    format!("命中 {} 首（关键词：{keyword}）", self.search_total_count)
                } else {
                    format!("关键词「{keyword}」未匹配到曲目")
                };
                let err =
                    (!ok).then(|| "搜索未返回曲目，请检查关键词或 ruleSearch 规则".to_string());
                if let Some(first) = out.data.first() {
                    self.active_item = Some(first.clone());
                }
                let has_cover_rule = self.spec.has_rule(MusicRuleKind::Cover);
                self.search_items = out
                    .data
                    .into_iter()
                    .take(20)
                    .map(|item| {
                        track_item_to_dto(
                            self.source_id,
                            self.source_name,
                            &self.spec.supported_qualities,
                            has_cover_rule,
                            item,
                        )
                    })
                    .collect();
                self.steps.push(SourceDebugStepDto {
                    stage: "search".into(),
                    label: "搜索规则 (ruleSearch)".into(),
                    ok,
                    elapsed_ms,
                    summary,
                    error: err,
                    diagnostics: out.diagnostics,
                });
            }
            Err(err) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                merge_diagnostics(&mut self.all_diag, &err.diagnostics);
                self.steps.push(SourceDebugStepDto {
                    stage: "search".into(),
                    label: "搜索规则 (ruleSearch)".into(),
                    ok: false,
                    elapsed_ms,
                    summary: "搜索请求或解析失败".into(),
                    error: Some(err.message),
                    diagnostics: err.diagnostics,
                });
            }
        }
    }

    fn run_explore_stage(&mut self, explicit_explore_url: Option<&str>) {
        let t0 = Instant::now();
        match self.engine.explore_sync_with_control(
            self.spec,
            self.state.clone(),
            explicit_explore_url,
            1,
            10,
            self.remaining_budget(),
            self.cancel_flag.clone(),
        ) {
            Ok(out) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                self.state = out.state;
                merge_diagnostics(&mut self.all_diag, &out.diagnostics);
                self.search_total_count = out.data.tracks.len();
                let ok = self.search_total_count > 0;
                let summary = if ok {
                    format!("浏览榜单返回 {} 首曲目", self.search_total_count)
                } else {
                    "榜单未返回曲目".into()
                };
                let err = (!ok).then(|| "explore 未匹配到曲目".to_string());
                if self.active_item.is_none()
                    && let Some(first) = out.data.tracks.first()
                {
                    self.active_item = Some(first.clone());
                }
                self.explore_categories = out
                    .data
                    .categories
                    .into_iter()
                    .map(|c| MusicExploreCategoryDto {
                        title: c.title,
                        url: c.url,
                    })
                    .collect();
                let has_cover_rule = self.spec.has_rule(MusicRuleKind::Cover);
                self.search_items = out
                    .data
                    .tracks
                    .into_iter()
                    .take(20)
                    .map(|item| {
                        track_item_to_dto(
                            self.source_id,
                            self.source_name,
                            &self.spec.supported_qualities,
                            has_cover_rule,
                            item,
                        )
                    })
                    .collect();
                self.steps.push(SourceDebugStepDto {
                    stage: "explore".into(),
                    label: "榜单/浏览规则 (exploreUrl)".into(),
                    ok,
                    elapsed_ms,
                    summary,
                    error: err,
                    diagnostics: out.diagnostics,
                });
            }
            Err(err) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                merge_diagnostics(&mut self.all_diag, &err.diagnostics);
                self.steps.push(SourceDebugStepDto {
                    stage: "explore".into(),
                    label: "榜单/浏览规则 (exploreUrl)".into(),
                    ok: false,
                    elapsed_ms,
                    summary: "榜单请求或解析失败".into(),
                    error: Some(err.message),
                    diagnostics: err.diagnostics,
                });
            }
        }
    }

    fn run_detail_stage(&mut self, ctx: &mut MusicTrackContext, requested_quality: Option<&str>) {
        let t0 = Instant::now();
        match self.engine.fetch_track_detail_sync_with_control(
            self.spec,
            self.state.clone(),
            ctx,
            self.remaining_budget(),
            self.cancel_flag.clone(),
        ) {
            Ok(out) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                self.state = out.state;
                merge_diagnostics(&mut self.all_diag, &out.diagnostics);
                let ok = !out.data.title.trim().is_empty() || !out.data.track_id.trim().is_empty();
                let summary = if ok {
                    format!("{} - {}", out.data.title, out.data.artist)
                } else {
                    "曲目详情未解析出标题或 ID".into()
                };
                let err = (!ok).then(|| "ruleTrackDetail 未返回有效曲目信息".into());
                *ctx = out.data.to_context(requested_quality.map(str::to_string));
                self.active_item = Some(out.data);
                self.steps.push(SourceDebugStepDto {
                    stage: "detail".into(),
                    label: "详情规则 (ruleTrackDetail)".into(),
                    ok,
                    elapsed_ms,
                    summary,
                    error: err,
                    diagnostics: out.diagnostics,
                });
            }
            Err(err) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                merge_diagnostics(&mut self.all_diag, &err.diagnostics);
                self.steps.push(SourceDebugStepDto {
                    stage: "detail".into(),
                    label: "详情规则 (ruleTrackDetail)".into(),
                    ok: false,
                    elapsed_ms,
                    summary: "曲目详情请求或解析失败".into(),
                    error: Some(err.message),
                    diagnostics: err.diagnostics,
                });
            }
        }
    }

    fn run_stream_stage(&mut self, ctx: &MusicTrackContext, requested_quality: Option<&str>) {
        let t0 = Instant::now();
        match self.engine.resolve_stream_sync_with_control(
            self.spec,
            self.state.clone(),
            ctx,
            requested_quality,
            self.remaining_budget(),
            self.cancel_flag.clone(),
        ) {
            Ok(out) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                self.state = out.state;
                merge_diagnostics(&mut self.all_diag, &out.diagnostics);
                let valid_url = is_http_url(&out.data.stream_url);
                let summary = if valid_url {
                    format!(
                        "流解析成功 ({}{})",
                        out.data.format,
                        out.data
                            .bitrate
                            .map(|b| format!(" / {b}kbps"))
                            .unwrap_or_default()
                    )
                } else {
                    "未解析出有效的 HTTP(S) 音频流地址".into()
                };
                let err = (!valid_url).then(|| "音频流地址无效".to_string());
                if valid_url {
                    let proxy_stream_url =
                        build_proxy_stream_url(self.source_id, &out.data.stream_url);
                    self.stream_probe = Some(OnlineMusicStreamResponseDto {
                        source_id: self.source_id,
                        stream_url: out.data.stream_url,
                        proxy_stream_url,
                        format: Some(out.data.format),
                        bitrate: out.data.bitrate,
                        expires_in_secs: out.data.expires_in_secs,
                        headers_applied: self.headers_applied,
                    });
                }
                self.steps.push(SourceDebugStepDto {
                    stage: "stream".into(),
                    label: "流解析规则 (ruleStream)".into(),
                    ok: valid_url,
                    elapsed_ms,
                    summary,
                    error: err,
                    diagnostics: out.diagnostics,
                });
            }
            Err(err) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                merge_diagnostics(&mut self.all_diag, &err.diagnostics);
                self.steps.push(SourceDebugStepDto {
                    stage: "stream".into(),
                    label: "流解析规则 (ruleStream)".into(),
                    ok: false,
                    elapsed_ms,
                    summary: "音频流解析失败".into(),
                    error: Some(err.message),
                    diagnostics: err.diagnostics,
                });
            }
        }
    }

    fn run_cover_stage(&mut self, ctx: &MusicTrackContext) {
        let t0 = Instant::now();
        match self.engine.resolve_cover_sync_with_control(
            self.spec,
            self.state.clone(),
            ctx,
            self.remaining_budget(),
            self.cancel_flag.clone(),
        ) {
            Ok(out) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                self.state = out.state;
                merge_diagnostics(&mut self.all_diag, &out.diagnostics);
                self.cover_resolved = out.data.clone();
                let ok = self.cover_resolved.as_deref().is_some_and(is_http_url);
                let summary = if ok {
                    "封面 URL 解析成功".into()
                } else {
                    "未解析出封面 URL".into()
                };
                self.steps.push(SourceDebugStepDto {
                    stage: "cover".into(),
                    label: "封面规则 (ruleCover)".into(),
                    ok,
                    elapsed_ms,
                    summary,
                    error: (!ok).then(|| "ruleCover 未返回有效封面 URL".into()),
                    diagnostics: out.diagnostics,
                });
            }
            Err(err) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                merge_diagnostics(&mut self.all_diag, &err.diagnostics);
                self.steps.push(SourceDebugStepDto {
                    stage: "cover".into(),
                    label: "封面规则 (ruleCover)".into(),
                    ok: false,
                    elapsed_ms,
                    summary: "封面解析失败".into(),
                    error: Some(err.message),
                    diagnostics: err.diagnostics,
                });
            }
        }
    }

    fn run_lyric_stage(&mut self, ctx: &MusicTrackContext) {
        let t0 = Instant::now();
        match self.engine.resolve_lyrics_sync_with_control(
            self.spec,
            self.state.clone(),
            ctx,
            self.remaining_budget(),
            self.cancel_flag.clone(),
        ) {
            Ok(out) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                self.state = out.state;
                merge_diagnostics(&mut self.all_diag, &out.diagnostics);
                let ok = out.data.as_ref().is_some_and(|l| !l.lyrics.is_empty());
                let summary = if let Some(ref res) = out.data {
                    if res.lyrics.synced {
                        format!("解析到 {} 行同步歌词", res.lyrics.lines.len())
                    } else {
                        format!(
                            "解析到纯文本歌词 ({} 字符)",
                            res.lyrics.plain_text.chars().count()
                        )
                    }
                } else {
                    "未获取到歌词".into()
                };
                if let Some(res) = out.data {
                    self.lyrics_resolved = Some(res.lyrics);
                    self.translated_lyrics_resolved = res.translated_lyrics;
                }
                self.steps.push(SourceDebugStepDto {
                    stage: "lyric".into(),
                    label: "歌词规则 (ruleLyric)".into(),
                    ok,
                    elapsed_ms,
                    summary,
                    error: (!ok).then(|| "未解析到有效歌词内容".into()),
                    diagnostics: out.diagnostics,
                });
            }
            Err(err) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                merge_diagnostics(&mut self.all_diag, &err.diagnostics);
                self.steps.push(SourceDebugStepDto {
                    stage: "lyric".into(),
                    label: "歌词规则 (ruleLyric)".into(),
                    ok: false,
                    elapsed_ms,
                    summary: "歌词请求或解析失败".into(),
                    error: Some(err.message),
                    diagnostics: err.diagnostics,
                });
            }
        }
    }

    fn run_lyric_match_stage(&mut self, query: &LyricsLookupQuery) {
        let t0 = Instant::now();
        match self.engine.match_lyrics_sync_with_control(
            self.spec,
            self.state.clone(),
            query,
            self.remaining_budget(),
            self.cancel_flag.clone(),
        ) {
            Ok(out) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                self.state = out.state;
                merge_diagnostics(&mut self.all_diag, &out.diagnostics);
                let ok = out.data.as_ref().is_some_and(|l| !l.lyrics.is_empty());
                let summary = if let Some(ref res) = out.data {
                    self.search_total_count = 1;
                    if res.lyrics.synced {
                        format!(
                            "纯歌词匹配成功，解析到 {} 行同步歌词",
                            res.lyrics.lines.len()
                        )
                    } else {
                        format!(
                            "纯歌词匹配成功，解析到纯文本歌词 ({} 字符)",
                            res.lyrics.plain_text.chars().count()
                        )
                    }
                } else {
                    "纯歌词搜索未匹配到有效歌词".into()
                };
                if let Some(res) = out.data {
                    self.lyrics_resolved = Some(res.lyrics);
                    self.translated_lyrics_resolved = res.translated_lyrics;
                }
                self.steps.push(SourceDebugStepDto {
                    stage: "lyric".into(),
                    label: "纯歌词搜索与解析 (searchLyrics / getLyrics)".into(),
                    ok,
                    elapsed_ms,
                    summary,
                    error: (!ok).then(|| "searchLyrics 未返回有效歌词".into()),
                    diagnostics: out.diagnostics,
                });
            }
            Err(err) => {
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                merge_diagnostics(&mut self.all_diag, &err.diagnostics);
                self.steps.push(SourceDebugStepDto {
                    stage: "lyric".into(),
                    label: "纯歌词搜索与解析 (searchLyrics / getLyrics)".into(),
                    ok: false,
                    elapsed_ms,
                    summary: "纯歌词请求或解析失败".into(),
                    error: Some(err.message),
                    diagnostics: err.diagnostics,
                });
            }
        }
    }

    fn finish(
        self,
        mode: MusicSourceTestMode,
        keyword: String,
    ) -> (SourceRuntimeState, MusicSourceTestReportDto) {
        let has_cover_rule = self.spec.has_rule(MusicRuleKind::Cover);
        let source_id = self.source_id;
        let source_name = self.source_name;
        let qualities = &self.spec.supported_qualities;
        let cover_resolved = self.cover_resolved;
        let stream_probe = self.stream_probe;
        let lyrics_resolved = self.lyrics_resolved;
        let translated_lyrics_resolved = self.translated_lyrics_resolved;

        let resolved_track = self.active_item.map(|item| {
            let mut dto =
                track_item_to_dto(source_id, source_name, qualities, has_cover_rule, item);
            let final_cover = cover_resolved.clone().or_else(|| dto.cover_url.clone());
            if let Some(ref c) = final_cover {
                dto.cover_url = Some(c.clone());
                dto.proxy_cover_url = build_proxy_cover_url(source_id, c);
            }
            let proxy_cover_url = final_cover
                .as_deref()
                .and_then(|c| build_proxy_cover_url(source_id, c));
            OnlineMusicResolvedTrackDto {
                source_id,
                source_name: source_name.to_string(),
                track: dto,
                stream_url: stream_probe.as_ref().map(|s| s.stream_url.clone()),
                proxy_stream_url: stream_probe.as_ref().map(|s| s.proxy_stream_url.clone()),
                cover_url: final_cover,
                proxy_cover_url,
                lyrics: lyrics_resolved.clone(),
                translated_lyrics: translated_lyrics_resolved.clone(),
                format: stream_probe.as_ref().and_then(|s| s.format.clone()),
                bitrate: stream_probe.as_ref().and_then(|s| s.bitrate),
                expires_in_secs: stream_probe.as_ref().and_then(|s| s.expires_in_secs),
                diagnostics: ExecutionDiagnostics::default(),
            }
        });

        let total_elapsed_ms = self.total_start.elapsed().as_millis() as u64;
        let (overall_ok, first_error) = summarize_steps_outcome(&self.steps);
        let sample_titles: Vec<String> = self
            .search_items
            .iter()
            .take(5)
            .map(|t| t.title.clone())
            .collect();

        let report = MusicSourceTestReportDto {
            ok: overall_ok,
            mode,
            keyword,
            total_elapsed_ms,
            result_count: self.search_total_count,
            sample_titles,
            error: first_error,
            diagnostics: self.all_diag,
            steps: self.steps,
            payload: MusicSourceTestPayload {
                search_items: self.search_items,
                resolved_track,
                stream_probe,
                lyrics: lyrics_resolved,
                explore_categories: self.explore_categories,
            },
        };
        (self.state, report)
    }
}

impl MusicOnlineService {
    pub async fn test_source(
        &self,
        actor: &User,
        id: Uuid,
        input: MusicSourceTestInput,
    ) -> DomainResult<MusicSourceTestReportDto> {
        let rec = self.sources.load_owned_source(actor, id).await?;
        let parsed = <MusicSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;

        let raw_input = input
            .keyword
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let default_kw = parsed.default_test_keyword();

        let effective_keyword = raw_input.unwrap_or(default_kw);
        let mode = input.mode;
        let engine = self.engine.clone();
        let headers_applied = self.media_proxy.has_effective_proxy_headers(&parsed);
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let kw_clone = effective_keyword.clone();
        let source_name = rec.name.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let explicit_ctx = MusicTrackContext {
            track_id: input.track_id.unwrap_or_default(),
            title: input.title.unwrap_or_default(),
            artist: input.artist.unwrap_or_default(),
            album: None,
            duration_secs: None,
            cover_url: None,
            cover_id: input.cover_id,
            url_id: input.url_id,
            lyric_id: input.lyric_id,
            play_url: input.play_url,
            detail_url: input.detail_url.or(input.target_url),
            quality: input.quality.clone(),
        };
        let explicit_explore_url = input.explore_url;
        let requested_quality = input.quality;

        let timed_res = tokio::time::timeout(
            SOURCE_TEST_TOTAL_TIMEOUT,
            tokio::task::spawn_blocking(move || {
                let mut runner = DebugStageRunner {
                    source_id: id,
                    source_name: &source_name,
                    spec: &parsed,
                    headers_applied,
                    engine: engine.as_ref(),
                    cancel_flag: &cancel_worker,
                    total_start: Instant::now(),
                    state: prev_state,
                    steps: Vec::new(),
                    all_diag: ExecutionDiagnostics::default(),
                    search_items: Vec::new(),
                    search_total_count: 0,
                    explore_categories: Vec::new(),
                    active_item: None,
                    stream_probe: None,
                    cover_resolved: None,
                    lyrics_resolved: None,
                    translated_lyrics_resolved: None,
                };

                let is_lyrics_only_plugin = !parsed.has_rule(MusicRuleKind::Search)
                    && !parsed.has_rule(MusicRuleKind::Explore)
                    && !parsed.has_rule(MusicRuleKind::Stream)
                    && (parsed.has_rule(MusicRuleKind::LyricSearch)
                        || parsed.has_rule(MusicRuleKind::Lyric));

                if is_lyrics_only_plugin
                    && matches!(mode, MusicSourceTestMode::Full | MusicSourceTestMode::Lyric)
                {
                    let title = if explicit_ctx.title.trim().is_empty() {
                        kw_clone.clone()
                    } else {
                        explicit_ctx.title.clone()
                    };
                    runner.run_lyric_match_stage(&LyricsLookupQuery {
                        title,
                        artist: explicit_ctx.artist.clone(),
                        album: explicit_ctx.album.clone(),
                        duration_secs: explicit_ctx.duration_secs,
                    });
                    return runner.finish(mode, kw_clone);
                }

                let run_explore = mode == MusicSourceTestMode::Explore
                    || (mode == MusicSourceTestMode::Full
                        && !parsed.has_rule(MusicRuleKind::Search)
                        && parsed.has_rule(MusicRuleKind::Explore));
                let run_search = mode == MusicSourceTestMode::Search
                    || (mode == MusicSourceTestMode::Full && !run_explore);

                if run_search {
                    runner.run_search_stage(&kw_clone);
                }
                if run_explore {
                    runner.run_explore_stage(explicit_explore_url.as_deref());
                }

                let mut ctx = if let Some(ref item) = runner.active_item {
                    item.to_context(requested_quality.clone())
                } else {
                    explicit_ctx
                };

                let run_detail = match mode {
                    MusicSourceTestMode::Detail => true,
                    MusicSourceTestMode::Full => {
                        parsed.has_rule(MusicRuleKind::TrackDetail)
                            && (!ctx.track_id.trim().is_empty()
                                || ctx
                                    .detail_url
                                    .as_deref()
                                    .is_some_and(|s| !s.trim().is_empty()))
                            && runner.steps.last().is_none_or(|s| s.ok)
                    }
                    _ => false,
                };
                if run_detail {
                    runner.run_detail_stage(&mut ctx, requested_quality.as_deref());
                }

                let run_stream = match mode {
                    MusicSourceTestMode::Stream => true,
                    MusicSourceTestMode::Full => {
                        parsed.has_rule(MusicRuleKind::Stream)
                            && (!ctx.track_id.trim().is_empty()
                                || ctx.url_id.as_deref().is_some_and(|s| !s.trim().is_empty())
                                || ctx
                                    .play_url
                                    .as_deref()
                                    .is_some_and(|s| !s.trim().is_empty()))
                            && runner.steps.iter().all(|s| s.ok)
                    }
                    _ => false,
                };
                if run_stream {
                    runner.run_stream_stage(&ctx, requested_quality.as_deref());
                }

                if mode == MusicSourceTestMode::Full
                    && parsed.has_rule(MusicRuleKind::Cover)
                    && runner.steps.iter().all(|s| s.ok)
                {
                    runner.run_cover_stage(&ctx);
                }

                let run_lyric = match mode {
                    MusicSourceTestMode::Lyric => true,
                    MusicSourceTestMode::Full => {
                        parsed.has_rule(MusicRuleKind::Lyric) && runner.steps.iter().all(|s| s.ok)
                    }
                    _ => false,
                };
                if run_lyric {
                    runner.run_lyric_stage(&ctx);
                }

                runner.finish(mode, kw_clone)
            }),
        )
        .await;

        let (maybe_final_state, report) = match timed_res {
            Ok(Ok((final_state, report))) => {
                cancel_guard.disarm();
                (Some(final_state), report)
            }
            Ok(Err(e)) => {
                cancel_guard.disarm();
                return Err(DomainError::Storage(format!("测试音源线程失败: {e}")));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                let timeout_msg = format!(
                    "音源调试总耗时超过 {} 秒，已强制中止",
                    SOURCE_TEST_TOTAL_TIMEOUT.as_secs()
                );
                let report = MusicSourceTestReportDto {
                    ok: false,
                    mode,
                    keyword: effective_keyword,
                    total_elapsed_ms: SOURCE_TEST_TOTAL_TIMEOUT.as_millis() as u64,
                    result_count: 0,
                    sample_titles: Vec::new(),
                    error: Some(timeout_msg.clone()),
                    diagnostics: ExecutionDiagnostics::default(),
                    steps: vec![format_timeout_step(
                        SOURCE_TEST_TOTAL_TIMEOUT.as_millis() as u64,
                        timeout_msg,
                    )],
                    payload: MusicSourceTestPayload::default(),
                };
                (None, report)
            }
        };

        let last_msg = if report.ok {
            report
                .steps
                .last()
                .map(|s| s.summary.clone())
                .unwrap_or_else(|| "测试通过".into())
        } else {
            format_test_failure_summary(&report.steps)
        };

        if let Some(final_state) = maybe_final_state {
            self.sources
                .persist_runtime_state_with_base(id, &prev_state_cmp, final_state)
                .await?;
        }
        self.sources
            .record_test_outcome(id, report.ok, last_msg)
            .await?;

        Ok(report)
    }
}
