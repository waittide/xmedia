use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::User;
use xmedia_source::http::resolve_plugin_item_ref;
use xmedia_source::plugin_v2::{
    OnlineCommentsResponseDto, OnlineDanmakuResponseDto, execute_plugin_comments,
    execute_plugin_danmaku,
};

use crate::domain::online::ComicSourceSpec;

use super::helpers::build_image_proxy_url;
use super::{ComicOnlineService, READER_OP_TIMEOUT, SEARCH_PER_SOURCE_TIMEOUT};

pub type OnlineComicCommentsResponseDto = OnlineCommentsResponseDto;
pub type OnlineComicDanmakuResponseDto = OnlineDanmakuResponseDto;

impl ComicOnlineService {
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
    ) -> DomainResult<OnlineComicCommentsResponseDto> {
        let rec = self
            .source_crud
            .load_source_for_actor(actor, source_id)
            .await?;
        let parsed = <ComicSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;
        let effective_page = page.max(1);
        let supported = parsed.manifest.has_comments;
        let source_name = parsed.source_name.clone();
        let clean_detail_url = detail_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| resolve_plugin_item_ref(u, Some(&parsed.source_url)))
            .transpose()?;
        let clean_chapter_url = chapter_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| resolve_plugin_item_ref(u, Some(&parsed.source_url)))
            .transpose()?;
        if supported {
            self.acquire_rate_slot(
                source_id,
                parsed.parse_concurrent_rate(),
                SEARCH_PER_SOURCE_TIMEOUT,
            )
            .await
            .map_err(DomainError::Validation)?;
        }

        let clean_sort = match sort.map(str::trim) {
            Some("latest") => "latest",
            _ => "hot",
        };
        let params = serde_json::json!({
            "targetId": target_id.map(str::trim).filter(|s| !s.is_empty()),
            "detailUrl": clean_detail_url,
            "comicUrl": clean_detail_url,
            "chapterUrl": clean_chapter_url,
            "page": effective_page,
            "sort": clean_sort,
        });
        let cache_key = Some(format!("comic:comments:{source_id}:{params}"));
        let engine = self.engine.clone();

        execute_plugin_comments(
            "漫画",
            actor,
            source_id,
            source_name,
            supported,
            effective_page,
            cache_key,
            rec.runtime_state,
            READER_OP_TIMEOUT,
            move |state, cancel| {
                engine.fetch_comments_sync_with_control(
                    &parsed,
                    state,
                    params,
                    effective_page,
                    READER_OP_TIMEOUT,
                    cancel,
                )
            },
            |prev, next| async move {
                self.source_crud
                    .persist_runtime_state_with_base(source_id, &prev, next)
                    .await
                    .map_err(|e| e.to_string())
            },
            |raw| Some(build_image_proxy_url(source_id, raw)),
        )
        .await
    }

    pub async fn fetch_danmaku(
        &self,
        actor: &User,
        source_id: Uuid,
        target_id: Option<&str>,
        detail_url: Option<&str>,
        chapter_url: Option<&str>,
    ) -> DomainResult<OnlineComicDanmakuResponseDto> {
        let rec = self
            .source_crud
            .load_source_for_actor(actor, source_id)
            .await?;
        let parsed = <ComicSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;
        let supported = parsed.manifest.has_danmaku;
        let source_name = parsed.source_name.clone();
        let clean_detail_url = detail_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| resolve_plugin_item_ref(u, Some(&parsed.source_url)))
            .transpose()?;
        let clean_chapter_url = chapter_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| resolve_plugin_item_ref(u, Some(&parsed.source_url)))
            .transpose()?;
        if supported {
            self.acquire_rate_slot(
                source_id,
                parsed.parse_concurrent_rate(),
                SEARCH_PER_SOURCE_TIMEOUT,
            )
            .await
            .map_err(DomainError::Validation)?;
        }

        let params = serde_json::json!({
            "targetId": target_id.map(str::trim).filter(|s| !s.is_empty()),
            "detailUrl": clean_detail_url,
            "comicUrl": clean_detail_url,
            "chapterUrl": clean_chapter_url,
        });
        let cache_key = Some(format!("comic:danmaku:{source_id}:{params}"));
        let engine = self.engine.clone();

        execute_plugin_danmaku(
            "漫画",
            actor,
            source_id,
            source_name,
            supported,
            None,
            cache_key,
            rec.runtime_state,
            READER_OP_TIMEOUT,
            move |state, cancel| {
                engine.fetch_danmaku_sync_with_control(
                    &parsed,
                    state,
                    params,
                    READER_OP_TIMEOUT,
                    cancel,
                )
            },
            |prev, next| async move {
                self.source_crud
                    .persist_runtime_state_with_base(source_id, &prev, next)
                    .await
                    .map_err(|e| e.to_string())
            },
        )
        .await
    }
}
