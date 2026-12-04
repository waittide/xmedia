use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::User;
use xmedia_source::model::parse_concurrent_rate;
use xmedia_source::plugin_v2::{
    OnlineCommentsResponseDto, OnlineDanmakuResponseDto, execute_plugin_comments,
    execute_plugin_danmaku,
};

use crate::domain::online::MusicSourceSpec;

use super::MusicOnlineService;
use super::browse::build_proxy_cover_url;

pub type OnlineMusicCommentsResponseDto = OnlineCommentsResponseDto;
pub type OnlineMusicDanmakuResponseDto = OnlineDanmakuResponseDto;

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
        let supported = parsed.manifest.has_comments;
        let source_name = parsed.source_name.clone();
        if supported {
            self.acquire_rate_slot(
                source_id,
                parse_concurrent_rate(parsed.concurrent_rate.as_deref()),
                self.op_timeout,
            )
            .await
            .map_err(DomainError::Validation)?;
        }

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
        let cache_key = Some(format!("music:comments:{source_id}:{params}"));
        let engine = self.engine.clone();
        let op_timeout = self.op_timeout;

        execute_plugin_comments(
            "音乐",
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
            |raw| build_proxy_cover_url(source_id, raw),
        )
        .await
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
        let supported = parsed.manifest.has_danmaku;
        let source_name = parsed.source_name.clone();
        if supported {
            self.acquire_rate_slot(
                source_id,
                parse_concurrent_rate(parsed.concurrent_rate.as_deref()),
                self.op_timeout,
            )
            .await
            .map_err(DomainError::Validation)?;
        }

        let clean_detail_url = detail_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| xmedia_source::http::resolve_plugin_item_ref(u, Some(&parsed.source_url)))
            .transpose()?;
        let params = serde_json::json!({
            "targetId": target_id.map(str::trim).filter(|s| !s.is_empty()),
            "detailUrl": clean_detail_url,
        });
        let cache_key = Some(format!("music:danmaku:{source_id}:{params}"));
        let engine = self.engine.clone();
        let op_timeout = self.op_timeout;

        execute_plugin_danmaku(
            "音乐",
            actor,
            source_id,
            source_name,
            supported,
            None,
            cache_key,
            rec.runtime_state,
            op_timeout,
            move |state, cancel| {
                engine.fetch_danmaku_sync_with_control(&parsed, state, params, op_timeout, cancel)
            },
            |prev, next| async move {
                self.sources
                    .persist_runtime_state_with_base(source_id, &prev, next)
                    .await
                    .map_err(|e| e.to_string())
            },
        )
        .await
    }
}
