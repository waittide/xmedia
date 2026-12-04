use std::sync::Arc;

use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::User;
use xmedia_source::http::resolve_plugin_item_ref;
use xmedia_source::plugin_v2::{OnlineCommentsResponseDto, execute_plugin_comments};

use crate::domain::online::BookPluginSpec;

use super::BookOnlineService;

pub type OnlineBookCommentsResponseDto = OnlineCommentsResponseDto;

fn build_book_cover_proxy_url(source_id: Uuid, raw_url: &str) -> String {
    let encoded: String = form_urlencoded::byte_serialize(raw_url.as_bytes()).collect();
    format!("/api/v1/book/online/cover-proxy?source_id={source_id}&url={encoded}")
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
        let supported = parsed.manifest.has_comments;
        let source_name = parsed.manifest.name.clone();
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
        let cache_key = Some(format!("book:comments:{source_id}:{params}"));
        let op_timeout = self.detail_timeout;
        let engine = Arc::clone(&self.engine);

        execute_plugin_comments(
            "书籍",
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
                self.sources
                    .persist_runtime_state_with_base(source_id, &prev, next)
                    .await
                    .map_err(|e| e.to_string())
            },
            |raw| Some(build_book_cover_proxy_url(source_id, raw)),
        )
        .await
    }
}
