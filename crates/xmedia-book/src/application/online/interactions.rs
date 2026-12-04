use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::User;
use xmedia_source::http::resolve_plugin_item_ref;
use xmedia_source::model::ExecutionDiagnostics;
use xmedia_source::plugin_v2::{PluginCommentItem, PluginCommentsPage};

use crate::domain::online::BookPluginSpec;

use super::BookOnlineService;
use super::helpers::CancelOnDrop;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineBookCommentsResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub supported: bool,
    #[serde(flatten)]
    pub page: PluginCommentsPage,
    #[serde(default)]
    pub diagnostics: ExecutionDiagnostics,
}

fn build_book_cover_proxy_url(source_id: Uuid, raw_url: &str) -> String {
    let encoded: String = form_urlencoded::byte_serialize(raw_url.as_bytes()).collect();
    format!("/api/v1/book/online/cover-proxy?source_id={source_id}&url={encoded}")
}

fn rewrite_book_comment_avatars(items: &mut [PluginCommentItem], source_id: Uuid) {
    for item in items {
        if let Some(ref raw) = item.avatar_url {
            let trimmed = raw.trim();
            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                item.proxy_avatar_url = Some(build_book_cover_proxy_url(source_id, trimmed));
            }
        }
        if !item.replies.is_empty() {
            rewrite_book_comment_avatars(&mut item.replies, source_id);
        }
    }
}

impl BookOnlineService {
    #[allow(clippy::too_many_arguments)]
    pub async fn fetch_comments(
        &self,
        actor: &User,
        source_id: Uuid,
        target_id: Option<&str>,
        detail_url: Option<&str>,
        chapter_url: Option<&str>,
        page: u32,
        sort: Option<&str>,
    ) -> DomainResult<OnlineBookCommentsResponseDto> {
        let rec = self.sources.load_source_for_actor(actor, source_id).await?;
        let parsed = <BookPluginSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;
        let effective_page = page.max(1);
        if !parsed.manifest.has_comments {
            return Ok(OnlineBookCommentsResponseDto {
                source_id,
                source_name: parsed.manifest.name,
                supported: false,
                page: PluginCommentsPage {
                    page: effective_page,
                    ..Default::default()
                },
                diagnostics: ExecutionDiagnostics::default(),
            });
        }

        let base_url = parsed.manifest.base_url.as_str();
        let clean_detail_url = detail_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| resolve_plugin_item_ref(u, Some(base_url)))
            .transpose()?;
        let clean_chapter_url = chapter_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| resolve_plugin_item_ref(u, Some(base_url)))
            .transpose()?;

        let clean_sort = match sort.map(str::trim) {
            Some("latest") => "latest",
            _ => "hot",
        };
        let params = serde_json::json!({
            "targetId": target_id.map(str::trim).filter(|s| !s.is_empty()),
            "detailUrl": clean_detail_url,
            "bookUrl": clean_detail_url,
            "chapterUrl": clean_chapter_url,
            "page": effective_page,
            "sort": clean_sort,
        });

        let op_timeout = self.detail_timeout;
        let engine = Arc::clone(&self.engine);
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let source_name = parsed.manifest.name.clone();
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
                    "拉取在线书籍评论任务失败: {e}"
                )));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "拉取在线书籍评论超时（超过 {} 秒）",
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
            tracing::warn!(source_id = %source_id, error = %err, "failed to persist runtime state after book comments");
        }
        if !actor.role.is_admin() {
            out.diagnostics.logs.clear();
        }
        rewrite_book_comment_avatars(&mut out.data.items, source_id);

        Ok(OnlineBookCommentsResponseDto {
            source_id,
            source_name,
            supported: true,
            page: out.data,
            diagnostics: out.diagnostics,
        })
    }
}
