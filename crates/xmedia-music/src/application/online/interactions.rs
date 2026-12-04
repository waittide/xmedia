use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::User;
use xmedia_source::model::{ExecutionDiagnostics, parse_concurrent_rate};
use xmedia_source::plugin_v2::{PluginCommentItem, PluginCommentsPage, PluginDanmakuItem};

use crate::domain::online::MusicSourceSpec;

use super::browse::build_proxy_cover_url;
use super::{CancelOnDrop, MusicOnlineService};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineMusicCommentsResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub supported: bool,
    #[serde(flatten)]
    pub page: PluginCommentsPage,
    #[serde(default)]
    pub diagnostics: ExecutionDiagnostics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineMusicDanmakuResponseDto {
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

fn rewrite_music_comment_avatars(items: &mut [PluginCommentItem], source_id: Uuid) {
    for item in items {
        if let Some(ref raw) = item.avatar_url {
            item.proxy_avatar_url = build_proxy_cover_url(source_id, raw);
        }
        if !item.replies.is_empty() {
            rewrite_music_comment_avatars(&mut item.replies, source_id);
        }
    }
}

impl MusicOnlineService {
    #[allow(clippy::too_many_arguments)]
    pub async fn fetch_comments(
        &self,
        actor: &User,
        source_id: Uuid,
        target_id: Option<&str>,
        track_id: Option<&str>,
        detail_url: Option<&str>,
        page: u32,
        sort: Option<&str>,
    ) -> DomainResult<OnlineMusicCommentsResponseDto> {
        let rec = self.sources.load_source_for_actor(actor, source_id).await?;
        let parsed = <MusicSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;
        let effective_page = page.max(1);
        if !parsed.manifest.has_comments {
            return Ok(OnlineMusicCommentsResponseDto {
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
        self.acquire_rate_slot(
            source_id,
            parse_concurrent_rate(parsed.concurrent_rate.as_deref()),
            op_timeout,
        )
        .await
        .map_err(DomainError::Validation)?;

        let clean_detail_url = detail_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| xmedia_source::http::resolve_plugin_item_ref(u, Some(&parsed.source_url)))
            .transpose()?;
        let clean_sort = match sort.map(str::trim) {
            Some("latest") => "latest",
            _ => "hot",
        };
        let params = serde_json::json!({
            "targetId": target_id.map(str::trim).filter(|s| !s.is_empty()),
            "trackId": track_id.map(str::trim).filter(|s| !s.is_empty()),
            "detailUrl": clean_detail_url,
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
                    "拉取在线音乐评论任务失败: {e}"
                )));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "拉取在线音乐评论超时（超过 {} 秒）",
                    op_timeout.as_secs()
                )));
            }
        };

        if out.state != prev_state_cmp
            && let Err(err) = self
                .sources
                .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                .await
        {
            tracing::warn!(source_id = %source_id, error = %err, "failed to persist runtime state after music comments");
        }
        if !actor.role.is_admin() {
            out.diagnostics.logs.clear();
        }
        rewrite_music_comment_avatars(&mut out.data.items, source_id);

        Ok(OnlineMusicCommentsResponseDto {
            source_id,
            source_name,
            supported: true,
            page: out.data,
            diagnostics: out.diagnostics,
        })
    }

    pub async fn fetch_danmaku(
        &self,
        actor: &User,
        source_id: Uuid,
        target_id: Option<&str>,
        detail_url: Option<&str>,
    ) -> DomainResult<OnlineMusicDanmakuResponseDto> {
        let rec = self.sources.load_source_for_actor(actor, source_id).await?;
        let parsed = <MusicSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;
        if !parsed.manifest.has_danmaku {
            return Ok(OnlineMusicDanmakuResponseDto {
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
        self.acquire_rate_slot(
            source_id,
            parse_concurrent_rate(parsed.concurrent_rate.as_deref()),
            op_timeout,
        )
        .await
        .map_err(DomainError::Validation)?;

        let clean_detail_url = detail_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| xmedia_source::http::resolve_plugin_item_ref(u, Some(&parsed.source_url)))
            .transpose()?;
        let params = serde_json::json!({
            "targetId": target_id.map(str::trim).filter(|s| !s.is_empty()),
            "detailUrl": clean_detail_url,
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
                    "拉取在线音乐弹幕任务失败: {e}"
                )));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "拉取在线音乐弹幕超时（超过 {} 秒）",
                    op_timeout.as_secs()
                )));
            }
        };

        if out.state != prev_state_cmp
            && let Err(err) = self
                .sources
                .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                .await
        {
            tracing::warn!(source_id = %source_id, error = %err, "failed to persist runtime state after music danmaku");
        }
        if !actor.role.is_admin() {
            out.diagnostics.logs.clear();
        }
        let total = out.data.items.len();

        Ok(OnlineMusicDanmakuResponseDto {
            source_id,
            source_name,
            supported: true,
            source_label: out.data.source_label,
            items: out.data.items,
            total,
            diagnostics: out.diagnostics,
        })
    }
}
