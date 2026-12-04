use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::User;
use xmedia_source::model::ExecutionDiagnostics;
use xmedia_source::plugin_v2::{
    PluginCommentItem, PluginCommentsPage, PluginDanmakuCandidate, PluginDanmakuItem,
};

use crate::application::ports::VideoProxyUrlBuilder;
use crate::domain::online::VideoSourceSpec;

use super::{CancelOnDrop, CancelTasksOnDrop, SEARCH_MAX_CONCURRENCY, VideoOnlineService};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoCommentsResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub supported: bool,
    #[serde(flatten)]
    pub page: PluginCommentsPage,
    #[serde(default)]
    pub diagnostics: ExecutionDiagnostics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoDanmakuResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub supported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_label: Option<String>,
    pub items: Vec<PluginDanmakuItem>,
    pub total: usize,
    #[serde(default)]
    pub diagnostics: ExecutionDiagnostics,
}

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

fn rewrite_comment_avatars(
    items: &mut [PluginCommentItem],
    source_id: Uuid,
    url_builder: &dyn VideoProxyUrlBuilder,
) {
    for item in items {
        if let Some(ref raw) = item.avatar_url {
            item.proxy_avatar_url = Some(url_builder.poster_proxy_url(raw, Some(source_id)));
        }
        if !item.replies.is_empty() {
            rewrite_comment_avatars(&mut item.replies, source_id, url_builder);
        }
    }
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
        if !parsed.manifest.has_comments {
            return Ok(OnlineVideoCommentsResponseDto {
                source_id,
                source_name: parsed.source_name,
                supported: false,
                page: PluginCommentsPage {
                    page: effective_page,
                    ..Default::default()
                },
                diagnostics: ExecutionDiagnostics::default(),
            });
        }

        let op_timeout = self.op_timeout;
        self.acquire_rate_slot(source_id, parsed.parse_concurrent_rate(), op_timeout)
            .await
            .map_err(DomainError::Validation)?;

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

        let engine = self.engine.clone();
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let source_name = parsed.source_name.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let timed = tokio::time::timeout(
            op_timeout,
            tokio::task::spawn_blocking(move || {
                engine
                    .fetch_comments_sync_with_control(
                        &parsed,
                        prev_state,
                        params,
                        effective_page,
                        op_timeout,
                        cancel_worker,
                    )
                    .map_err(|e| e.message)
            }),
        )
        .await;

        let mut out = match timed {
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
                return Err(DomainError::Storage(format!(
                    "拉取在线视频评论任务失败: {e}"
                )));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "拉取在线视频评论超时（超过 {} 秒）",
                    op_timeout.as_secs()
                )));
            }
        };

        if out.state != prev_state_cmp
            && let Err(err) = self
                .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                .await
        {
            tracing::warn!(source_id = %source_id, error = %err, "failed to persist runtime state after video comments");
        }
        if !actor.role.is_admin() {
            out.diagnostics.logs.clear();
        }
        rewrite_comment_avatars(&mut out.data.items, source_id, url_builder);

        Ok(OnlineVideoCommentsResponseDto {
            source_id,
            source_name,
            supported: true,
            page: out.data,
            diagnostics: out.diagnostics,
        })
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
        if !parsed.manifest.has_danmaku {
            return Ok(OnlineVideoDanmakuResponseDto {
                source_id,
                source_name: parsed.source_name,
                supported: false,
                source_label: None,
                items: Vec::new(),
                total: 0,
                diagnostics: ExecutionDiagnostics::default(),
            });
        }

        let op_timeout = self.op_timeout;
        self.acquire_rate_slot(source_id, parsed.parse_concurrent_rate(), op_timeout)
            .await
            .map_err(DomainError::Validation)?;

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

        let engine = self.engine.clone();
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let source_name = parsed.source_name.clone();
        let is_third_party = !parsed.searchable && parsed.manifest.has_danmaku_search;
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let timed = tokio::time::timeout(
            op_timeout,
            tokio::task::spawn_blocking(move || {
                engine
                    .fetch_danmaku_sync_with_control(
                        &parsed,
                        prev_state,
                        params,
                        op_timeout,
                        cancel_worker,
                    )
                    .map_err(|e| e.message)
            }),
        )
        .await;

        let mut out = match timed {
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
                return Err(DomainError::Storage(format!(
                    "拉取在线视频弹幕任务失败: {e}"
                )));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "拉取在线视频弹幕超时（超过 {} 秒）",
                    op_timeout.as_secs()
                )));
            }
        };

        if out.state != prev_state_cmp
            && let Err(err) = self
                .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                .await
        {
            tracing::warn!(source_id = %source_id, error = %err, "failed to persist runtime state after video danmaku");
        }
        if !actor.role.is_admin() {
            out.diagnostics.logs.clear();
        }
        if is_third_party {
            for item in &mut out.data.items {
                item.source = "external".to_string();
            }
        }
        let total = out.data.items.len();

        Ok(OnlineVideoDanmakuResponseDto {
            source_id,
            source_name,
            supported: true,
            source_label: out.data.source_label,
            items: out.data.items,
            total,
            diagnostics: out.diagnostics,
        })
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

        let all_records = self.source_crud.select_sources(actor, source_ids).await?;
        let mut eligible = Vec::new();
        for rec in all_records {
            if !rec.enabled {
                continue;
            }
            let Ok(parsed) =
                <VideoSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
                    &rec.raw_source,
                )
            else {
                continue;
            };
            if parsed.manifest.has_danmaku_search && parsed.manifest.has_danmaku {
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

        let params = serde_json::json!({
            "keyword": effective_kw,
            "title": if effective_title.is_empty() { effective_kw } else { effective_title },
            "episode": episode.map(str::trim).filter(|s| !s.is_empty()),
            "episodeNumber": episode_number,
            "fileName": file_name.map(str::trim).filter(|s| !s.is_empty()),
            "durationSecs": duration_secs,
        });
        let op_timeout = self.op_timeout;
        let sem = Arc::new(Semaphore::new(SEARCH_MAX_CONCURRENCY));
        let mut handles = Vec::with_capacity(sources_queried);
        let mut cancel_all = CancelTasksOnDrop::new();

        for (rec, parsed) in eligible {
            let sem = sem.clone();
            let engine = self.engine.clone();
            let rate_limiters = self.rate_limiters.clone();
            let params = params.clone();
            let source_id = rec.id;
            let source_name = parsed.source_name.clone();
            let prev_state = rec.runtime_state.clone();
            let rate = parsed.parse_concurrent_rate();
            let flag = Arc::new(AtomicBool::new(false));
            let flag_for_task = flag.clone();
            let handle = tokio::spawn(async move {
                let Ok(_permit) = sem.acquire_owned().await else {
                    return (source_id, source_name, Err("任务已取消".into()));
                };
                if let Some(spec) = rate
                    && let Err(err) = xmedia_source::rate_limit::acquire_source_rate_slot(
                        &rate_limiters,
                        source_id,
                        Some(spec),
                        op_timeout,
                    )
                    .await
                {
                    return (source_id, source_name, Err(err));
                }
                let flag_worker = flag_for_task.clone();
                let mut cancel_guard = CancelOnDrop::new(flag_for_task.clone());
                let timed = tokio::time::timeout(
                    op_timeout,
                    tokio::task::spawn_blocking(move || {
                        engine
                            .search_danmaku_sync_with_control(
                                &parsed,
                                prev_state,
                                params,
                                op_timeout,
                                flag_worker,
                            )
                            .map(|out| out.data)
                            .map_err(|e| e.message)
                    }),
                )
                .await;
                match timed {
                    Ok(Ok(Ok(items))) => {
                        cancel_guard.disarm();
                        (source_id, source_name, Ok(items))
                    }
                    Ok(Ok(Err(err))) => {
                        cancel_guard.disarm();
                        (source_id, source_name, Err(err))
                    }
                    Ok(Err(e)) => {
                        cancel_guard.disarm();
                        (source_id, source_name, Err(format!("任务失败: {e}")))
                    }
                    Err(_) => {
                        flag_for_task.store(true, Ordering::Relaxed);
                        (source_id, source_name, Err("搜索弹幕超时".into()))
                    }
                }
            });
            cancel_all.push(flag, handle.abort_handle());
            handles.push(handle);
        }

        let mut outcomes = Vec::with_capacity(sources_queried);
        for handle in handles {
            if let Ok(item) = handle.await {
                outcomes.push(item);
            }
        }
        cancel_all.disarm();

        let mut candidates = Vec::new();
        let mut errors = Vec::new();
        for (source_id, source_name, res) in outcomes {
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
                Err(error) => {
                    errors.push(VideoDanmakuSearchErrorDto {
                        source_id,
                        source_name,
                        error,
                    });
                }
            }
        }

        Ok(OnlineVideoDanmakuSearchResponseDto {
            sources_queried,
            candidates,
            errors,
        })
    }
}
