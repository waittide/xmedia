use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::Semaphore;
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::User;
use xmedia_source::crud::SourceRecord;
use xmedia_source::http::HttpClientConfig;

use crate::domain::online::{
    BookJsContext, BookPluginSpec, ChapterJsContext, ExecutionDiagnostics,
};

use super::dto::{
    AggregatedSearchItemDto, AggregatedSearchResponseDto, OnlineBookDetailResponseDto,
    OnlineContentResponseDto, OnlineTocResponseDto, SourceSearchErrorDto,
};
use super::helpers::{CancelOnDrop, CancelTasksOnDrop, ChapterFetchOptions};
use super::{BookOnlineService, SEARCH_MAX_CONCURRENCY};

impl BookOnlineService {
    pub async fn search(
        &self,
        actor: &User,
        keyword: &str,
        source_ids: Option<Vec<Uuid>>,
        page: u32,
    ) -> DomainResult<AggregatedSearchResponseDto> {
        self.search_with_filters(actor, keyword, source_ids, page, None)
            .await
    }

    pub async fn search_with_filters(
        &self,
        actor: &User,
        keyword: &str,
        source_ids: Option<Vec<Uuid>>,
        page: u32,
        filters: Option<serde_json::Value>,
    ) -> DomainResult<AggregatedSearchResponseDto> {
        let kw = keyword.trim();
        let has_active_filters = filters
            .as_ref()
            .and_then(|v| v.as_object())
            .is_some_and(|m| !m.is_empty());
        if kw.is_empty() && !has_active_filters {
            return Err(DomainError::Validation("请输入搜索关键词".into()));
        }
        let filters_arc = Arc::new(filters);

        let sources = self
            .sources
            .select_sources(actor, source_ids.as_deref())
            .await?;
        let page_num = page.max(1);
        let sem = Arc::new(Semaphore::new(SEARCH_MAX_CONCURRENCY));
        let op_timeout = self.op_timeout;

        let mut handles = Vec::with_capacity(sources.len());
        let mut cancel_all_guard = CancelTasksOnDrop::new();
        for rec in sources {
            let engine = Arc::clone(&self.engine);
            let kw_owned = kw.to_string();
            let filters_for_task = Arc::clone(&filters_arc);
            let parsed_res =
                <BookPluginSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
                    &rec.raw_source,
                );
            let sid = rec.id;
            let sname = rec.name.clone();
            let state = rec.runtime_state.clone();
            let prev_state_cmp = state.clone();
            let sem_clone = Arc::clone(&sem);
            let cancel_flag = Arc::new(AtomicBool::new(false));
            let cancel_for_task = cancel_flag.clone();

            let handle = tokio::spawn(async move {
                let parsed = match parsed_res {
                    Ok(p) => p,
                    Err(e) => {
                        return (
                            sid,
                            sname,
                            prev_state_cmp,
                            Err(format!("书源解析失败: {e}")),
                        );
                    }
                };
                let Ok(_permit) = sem_clone.acquire_owned().await else {
                    return (sid, sname, prev_state_cmp, Err("搜索并发调度已关闭".into()));
                };
                let cancel_worker = cancel_for_task.clone();
                let mut cancel_guard = CancelOnDrop::new(cancel_for_task.clone());
                let timed = tokio::time::timeout(
                    op_timeout,
                    tokio::task::spawn_blocking(move || {
                        engine
                            .search_with_filters_sync_with_control(
                                &parsed,
                                state,
                                &kw_owned,
                                page_num,
                                filters_for_task.as_ref().as_ref(),
                                op_timeout,
                                cancel_worker,
                            )
                            .map_err(Into::into)
                    }),
                )
                .await;
                match timed {
                    Ok(Ok(res)) => {
                        cancel_guard.disarm();
                        (sid, sname, prev_state_cmp, res)
                    }
                    Ok(Err(e)) => {
                        cancel_guard.disarm();
                        (
                            sid,
                            sname,
                            prev_state_cmp,
                            Err(format!("搜索任务异常: {e}")),
                        )
                    }
                    Err(_) => {
                        cancel_for_task.store(true, Ordering::Relaxed);
                        (
                            sid,
                            sname,
                            prev_state_cmp,
                            Err(format!("搜索超时（超过 {} 秒）", op_timeout.as_secs())),
                        )
                    }
                }
            });
            cancel_all_guard.push(cancel_flag, handle.abort_handle());
            handles.push(handle);
        }

        let mut items = Vec::new();
        let mut errors = Vec::new();
        let mut toasts = Vec::new();

        for h in handles {
            if let Ok((sid, sname, prev_state, res)) = h.await {
                match res {
                    Ok(out) => {
                        if out.state != prev_state
                            && let Err(err) = self
                                .sources
                                .persist_runtime_state_with_base(sid, &prev_state, out.state)
                                .await
                        {
                            tracing::warn!(source_id = %sid, error = %err, "failed to persist source runtime state after search");
                        }
                        toasts.extend(out.diagnostics.toasts);
                        for book in out.data {
                            items.push(AggregatedSearchItemDto {
                                source_id: sid,
                                source_name: sname.clone(),
                                book,
                            });
                        }
                    }
                    Err(err) => {
                        errors.push(SourceSearchErrorDto {
                            source_id: sid,
                            source_name: sname,
                            error: err,
                        });
                    }
                }
            }
        }
        cancel_all_guard.disarm();

        Ok(AggregatedSearchResponseDto {
            keyword: kw.to_string(),
            page: page_num,
            items,
            errors,
            toasts,
        })
    }

    pub(super) async fn fetch_book_info_internal(
        &self,
        rec: SourceRecord,
        book_url: &str,
        fallback_hint: Option<BookJsContext>,
        include_logs: bool,
    ) -> DomainResult<OnlineBookDetailResponseDto> {
        let source_id = rec.id;
        let parsed = <BookPluginSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;

        let detail_timeout = self.detail_timeout;
        let engine = Arc::clone(&self.engine);
        let url_owned = book_url.to_string();
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let timed = tokio::time::timeout(
            detail_timeout,
            tokio::task::spawn_blocking(move || {
                engine
                    .fetch_book_info_sync_with_control(
                        &parsed,
                        prev_state,
                        &url_owned,
                        fallback_hint.as_ref(),
                        detail_timeout,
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
                return Err(DomainError::Storage(format!("获取书籍详情失败: {e}")));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "获取书籍详情超时（超过 {} 秒）",
                    detail_timeout.as_secs()
                )));
            }
        };

        if out.state != prev_state_cmp
            && let Err(err) = self
                .sources
                .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                .await
        {
            tracing::warn!(source_id = %source_id, error = %err, "failed to persist runtime state after fetch_book_info");
        }
        if !include_logs {
            out.diagnostics.logs.clear();
        }

        Ok(OnlineBookDetailResponseDto {
            source_id,
            source_name: rec.name,
            detail: out.data,
            diagnostics: out.diagnostics,
        })
    }

    pub(super) fn validate_caller_http_url(raw: &str, raw_source: &str) -> DomainResult<String> {
        let base =
            <BookPluginSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(raw_source)
                .ok()
                .map(|s| s.manifest.base_url);
        xmedia_source::http::resolve_literal_http_url(raw, base.as_deref())
    }

    pub(super) fn validate_caller_item_ref(raw: &str, raw_source: &str) -> DomainResult<String> {
        let base =
            <BookPluginSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(raw_source)
                .ok()
                .map(|s| s.manifest.base_url);
        xmedia_source::http::resolve_plugin_item_ref(raw, base.as_deref())
    }

    pub async fn fetch_book_info(
        &self,
        actor: &User,
        source_id: Uuid,
        book_url: &str,
        fallback_hint: Option<BookJsContext>,
    ) -> DomainResult<OnlineBookDetailResponseDto> {
        let rec = self.sources.load_source_for_actor(actor, source_id).await?;
        let clean_book_url = Self::validate_caller_item_ref(book_url, &rec.raw_source)?;
        if let Some(ref hint) = fallback_hint {
            if !hint.book_url.trim().is_empty() {
                Self::validate_caller_item_ref(&hint.book_url, &rec.raw_source)?;
            }
            if !hint.toc_url.trim().is_empty() {
                Self::validate_caller_item_ref(&hint.toc_url, &rec.raw_source)?;
            }
        }
        self.fetch_book_info_internal(rec, &clean_book_url, fallback_hint, actor.role.is_admin())
            .await
    }

    pub(super) async fn fetch_toc_internal(
        &self,
        rec: SourceRecord,
        toc_url: &str,
        book_ctx: BookJsContext,
        include_logs: bool,
    ) -> DomainResult<OnlineTocResponseDto> {
        let source_id = rec.id;
        let parsed = <BookPluginSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;

        let detail_timeout = self.detail_timeout;
        let engine = Arc::clone(&self.engine);
        let url_owned = toc_url.to_string();
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let timed = tokio::time::timeout(
            detail_timeout,
            tokio::task::spawn_blocking(move || {
                engine
                    .fetch_toc_sync_with_control(
                        &parsed,
                        prev_state,
                        &url_owned,
                        &book_ctx,
                        detail_timeout,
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
                return Err(DomainError::Storage(format!("获取目录失败: {e}")));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "获取目录超时（超过 {} 秒）",
                    detail_timeout.as_secs()
                )));
            }
        };

        if out.state != prev_state_cmp
            && let Err(err) = self
                .sources
                .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                .await
        {
            tracing::warn!(source_id = %source_id, error = %err, "failed to persist runtime state after fetch_toc");
        }
        if !include_logs {
            out.diagnostics.logs.clear();
        }

        Ok(OnlineTocResponseDto {
            source_id,
            chapters: out.data,
            diagnostics: out.diagnostics,
        })
    }

    pub async fn fetch_toc(
        &self,
        actor: &User,
        source_id: Uuid,
        toc_url: &str,
        book_ctx: BookJsContext,
    ) -> DomainResult<OnlineTocResponseDto> {
        let rec = self.sources.load_source_for_actor(actor, source_id).await?;
        let clean_toc_url = Self::validate_caller_item_ref(toc_url, &rec.raw_source)?;
        if !book_ctx.book_url.trim().is_empty() {
            Self::validate_caller_item_ref(&book_ctx.book_url, &rec.raw_source)?;
        }
        if !book_ctx.toc_url.trim().is_empty() {
            Self::validate_caller_item_ref(&book_ctx.toc_url, &rec.raw_source)?;
        }
        self.fetch_toc_internal(rec, &clean_toc_url, book_ctx, actor.role.is_admin())
            .await
    }

    pub(super) async fn fetch_chapter_content_internal(
        &self,
        rec: SourceRecord,
        chapter_url: &str,
        book_ctx: BookJsContext,
        chapter_ctx: ChapterJsContext,
        opts: ChapterFetchOptions,
    ) -> DomainResult<OnlineContentResponseDto> {
        let source_id = rec.id;
        if !opts.force_refresh {
            let store = Arc::clone(&self.tracked_store);
            let ch_url = chapter_url.to_string();
            let cached = tokio::task::spawn_blocking(move || {
                store.read_cached_online_chapter(source_id, &ch_url)
            })
            .await
            .ok()
            .flatten();
            if let Some(cached) = cached {
                return Ok(OnlineContentResponseDto {
                    source_id,
                    chapter_index: chapter_ctx.index,
                    content: cached,
                    cached: true,
                    diagnostics: ExecutionDiagnostics::default(),
                });
            }
        }

        let parsed = <BookPluginSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;

        let detail_timeout = self.detail_timeout;
        let engine = Arc::clone(&self.engine);
        let url_owned = chapter_url.to_string();
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let ch_idx = chapter_ctx.index;
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let timed = tokio::time::timeout(
            detail_timeout,
            tokio::task::spawn_blocking(move || {
                engine
                    .fetch_chapter_content_sync_with_control(
                        &parsed,
                        prev_state,
                        &url_owned,
                        &book_ctx,
                        &chapter_ctx,
                        detail_timeout,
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
                return Err(DomainError::Storage(format!("获取章节正文失败: {e}")));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "获取章节正文超时（超过 {} 秒）",
                    detail_timeout.as_secs()
                )));
            }
        };

        if out.state != prev_state_cmp
            && let Err(err) = self
                .sources
                .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                .await
        {
            tracing::warn!(source_id = %source_id, error = %err, "failed to persist runtime state after fetch_chapter_content");
        }
        if opts.allow_shared_cache_write {
            let store = Arc::clone(&self.tracked_store);
            let ch_url = chapter_url.to_string();
            let content_clone = out.data.clone();
            let _ = tokio::task::spawn_blocking(move || {
                store.write_cached_online_chapter(source_id, &ch_url, &content_clone);
            })
            .await;
        }
        if !opts.include_logs {
            out.diagnostics.logs.clear();
        }

        Ok(OnlineContentResponseDto {
            source_id,
            chapter_index: ch_idx,
            content: out.data,
            cached: false,
            diagnostics: out.diagnostics,
        })
    }

    pub async fn fetch_chapter_content(
        &self,
        actor: &User,
        source_id: Uuid,
        chapter_url: &str,
        book_ctx: BookJsContext,
        chapter_ctx: ChapterJsContext,
        force_refresh: bool,
    ) -> DomainResult<OnlineContentResponseDto> {
        let rec = self.sources.load_source_for_actor(actor, source_id).await?;
        let clean_chapter_url = Self::validate_caller_item_ref(chapter_url, &rec.raw_source)?;
        if !book_ctx.book_url.trim().is_empty() {
            Self::validate_caller_item_ref(&book_ctx.book_url, &rec.raw_source)?;
        }
        if !book_ctx.toc_url.trim().is_empty() {
            Self::validate_caller_item_ref(&book_ctx.toc_url, &rec.raw_source)?;
        }
        if !chapter_ctx.url.trim().is_empty() {
            Self::validate_caller_item_ref(&chapter_ctx.url, &rec.raw_source)?;
        }
        self.fetch_chapter_content_internal(
            rec,
            &clean_chapter_url,
            book_ctx,
            chapter_ctx,
            ChapterFetchOptions {
                force_refresh,
                include_logs: actor.role.is_admin(),
                allow_shared_cache_write: true,
            },
        )
        .await
    }

    pub async fn fetch_cover_proxy(&self, raw_url: &str) -> DomainResult<(Vec<u8>, String)> {
        self.fetch_cover_proxy_with_source(None, raw_url, None)
            .await
    }

    pub async fn explore(
        &self,
        actor: &User,
        source_id: Uuid,
        category_id: Option<&str>,
        page: u32,
    ) -> DomainResult<super::dto::OnlineBookExploreResponseDto> {
        let rec = self.sources.load_source_for_actor(actor, source_id).await?;
        let parsed = <BookPluginSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;

        let categories: Vec<super::dto::BookExploreCategoryDto> = parsed
            .manifest
            .explore_categories
            .iter()
            .map(|c| super::dto::BookExploreCategoryDto {
                id: c.id.clone(),
                title: c.title.clone(),
            })
            .collect();
        let has_explore = parsed.manifest.has_explore;
        let sname = rec.name.clone();
        let page_num = page.max(1);

        let Some(cat) = category_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| categories.first().map(|c| c.id.clone()))
        else {
            return Ok(super::dto::OnlineBookExploreResponseDto {
                source_id,
                source_name: sname,
                page: page_num,
                has_explore,
                categories,
                items: Vec::new(),
                diagnostics: Default::default(),
            });
        };

        if !has_explore {
            return Ok(super::dto::OnlineBookExploreResponseDto {
                source_id,
                source_name: sname,
                page: page_num,
                has_explore: false,
                categories,
                items: Vec::new(),
                diagnostics: Default::default(),
            });
        }

        let op_timeout = self.op_timeout;
        let engine = Arc::clone(&self.engine);
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let timed = tokio::time::timeout(
            op_timeout,
            tokio::task::spawn_blocking(move || {
                engine
                    .explore_sync_with_control(
                        &parsed,
                        prev_state,
                        &cat,
                        page_num,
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
                return Err(DomainError::Storage(format!("获取分类书籍失败: {e}")));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "获取分类书籍超时（超过 {} 秒）",
                    op_timeout.as_secs()
                )));
            }
        };

        if out.state != prev_state_cmp {
            let _ = self
                .sources
                .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                .await;
        }
        if !actor.role.is_admin() {
            out.diagnostics.logs.clear();
        }

        let items = out
            .data
            .into_iter()
            .map(|book| AggregatedSearchItemDto {
                source_id,
                source_name: sname.clone(),
                book,
            })
            .collect();

        Ok(super::dto::OnlineBookExploreResponseDto {
            source_id,
            source_name: sname,
            page: page_num,
            has_explore: true,
            categories,
            items,
            diagnostics: out.diagnostics,
        })
    }

    pub async fn fetch_home(
        &self,
        actor: &User,
        source_id: Uuid,
    ) -> DomainResult<super::dto::OnlineBookHomeResponseDto> {
        let rec = self.sources.load_source_for_actor(actor, source_id).await?;
        let parsed = <BookPluginSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;
        let sname = rec.name.clone();

        if !parsed.manifest.has_home {
            return Ok(super::dto::OnlineBookHomeResponseDto {
                source_id,
                source_name: sname,
                has_home: false,
                sections: Vec::new(),
                diagnostics: Default::default(),
            });
        }

        let op_timeout = self.op_timeout;
        let engine = Arc::clone(&self.engine);
        let prev_state = rec.runtime_state.clone();
        let prev_state_cmp = prev_state.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel_flag.clone();
        let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

        let timed = tokio::time::timeout(
            op_timeout,
            tokio::task::spawn_blocking(move || {
                engine
                    .fetch_home_sync_with_control(&parsed, prev_state, op_timeout, cancel_worker)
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
                return Err(DomainError::Storage(format!("获取发现首页失败: {e}")));
            }
            Err(_) => {
                cancel_flag.store(true, Ordering::Relaxed);
                return Err(DomainError::Validation(format!(
                    "获取发现首页超时（超过 {} 秒）",
                    op_timeout.as_secs()
                )));
            }
        };

        if out.state != prev_state_cmp {
            let _ = self
                .sources
                .persist_runtime_state_with_base(source_id, &prev_state_cmp, out.state)
                .await;
        }
        if !actor.role.is_admin() {
            out.diagnostics.logs.clear();
        }

        let sections = out
            .data
            .into_iter()
            .map(|sec| xmedia_source::plugin_v2::PluginHomeSectionDto {
                id: sec.id,
                title: sec.title,
                subtitle: sec.subtitle,
                style: sec.style,
                cover_aspect: sec.cover_aspect,
                more_category_id: sec.more_category_id,
                items: sec
                    .items
                    .into_iter()
                    .map(|book| AggregatedSearchItemDto {
                        source_id,
                        source_name: sname.clone(),
                        book,
                    })
                    .collect(),
            })
            .collect();

        Ok(super::dto::OnlineBookHomeResponseDto {
            source_id,
            source_name: sname,
            has_home: true,
            sections,
            diagnostics: out.diagnostics,
        })
    }

    pub async fn fetch_cover_proxy_with_source(
        &self,
        actor: Option<&User>,
        raw_url: &str,
        source_id: Option<Uuid>,
    ) -> DomainResult<(Vec<u8>, String)> {
        let cfg = HttpClientConfig {
            timeout_secs: xmedia_source::proxy::DEFAULT_IMAGE_PROXY_TIMEOUT_SECS,
            allow_private_ips: self.allow_private_ips,
            proxy_url: None,
        };
        let mut effective_url = raw_url.trim().to_string();
        let mut source_url: Option<String> = None;
        let mut headers: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();

        if let Some(sid) = source_id {
            let rec = match actor {
                Some(u) => self.sources.load_source_for_actor(u, sid).await?,
                None => self.sources.load_source(sid).await?,
            };
            if let Ok((resolved_url, resolved_headers, _)) = self
                .sources
                .resolve_source_media_request(&rec, &effective_url, "cover", &cfg)
                .await
            {
                effective_url = resolved_url;
                headers = resolved_headers;
                source_url = Some(rec.source_url.clone());
            }
        }

        let header_opt = (!headers.is_empty()).then_some(&headers);
        let (bytes, mime) = xmedia_source::proxy::fetch_source_image(
            source_url.as_deref(),
            &effective_url,
            header_opt,
            xmedia_source::proxy::DEFAULT_IMAGE_PROXY_MAX_BYTES,
            &cfg,
        )
        .await?;
        Ok((bytes, mime.to_string()))
    }
}
