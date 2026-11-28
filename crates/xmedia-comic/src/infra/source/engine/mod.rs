mod v2;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use xmedia_source::http::HttpClientConfig;
pub use xmedia_source::model::{SourceCallError, SourceCallOutput};

use crate::application::ports::ComicSourceEnginePort;
use crate::domain::online::{
    ComicChapterJsContext, ComicJsContext, ComicSourceSpec, ExecutionDiagnostics,
    ExploreCategoryItem, OnlineComicChapter, OnlineComicDetail, OnlineComicItem,
    SourceRuntimeState,
};

#[derive(Debug, Clone)]
pub struct ComicSourceEngine {
    http_config: HttpClientConfig,
    js_timeout: Duration,
}

impl Default for ComicSourceEngine {
    fn default() -> Self {
        Self {
            http_config: HttpClientConfig::default(),
            js_timeout: Duration::from_secs(45),
        }
    }
}

impl ComicSourceEngine {
    pub fn new(http_config: HttpClientConfig, js_timeout: Duration) -> Self {
        Self {
            http_config,
            js_timeout,
        }
    }

    pub fn parse_explore_categories(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
    ) -> Result<SourceCallOutput<Vec<ExploreCategoryItem>>, SourceCallError> {
        self.parse_explore_categories_with_control(
            source,
            state,
            self.js_timeout,
            Arc::new(AtomicBool::new(false)),
        )
    }

    pub fn parse_explore_categories_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        _op_timeout: Duration,
        _cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<ExploreCategoryItem>>, SourceCallError> {
        let cats = source
            .manifest
            .explore_categories
            .iter()
            .map(|c| ExploreCategoryItem {
                title: c.title.clone(),
                url: c.id.clone(),
            })
            .collect();
        Ok(SourceCallOutput {
            data: cats,
            state,
            diagnostics: ExecutionDiagnostics::default(),
        })
    }

    pub fn search_sync(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
    ) -> Result<SourceCallOutput<Vec<OnlineComicItem>>, String> {
        self.search_sync_with_control(
            source,
            state,
            keyword,
            page,
            self.js_timeout,
            Arc::new(AtomicBool::new(false)),
        )
        .map_err(Into::into)
    }

    pub fn search_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineComicItem>>, SourceCallError> {
        self.search_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            keyword,
            page,
            None,
            op_timeout,
            cancel_flag,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn search_with_filters_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        filters: Option<&serde_json::Value>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineComicItem>>, SourceCallError> {
        self.search_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            keyword,
            page,
            filters,
            op_timeout,
            cancel_flag,
        )
    }

    pub fn fetch_home_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<
        SourceCallOutput<Vec<xmedia_source::plugin_v2::PluginHomeSectionDto<OnlineComicItem>>>,
        SourceCallError,
    > {
        self.fetch_home_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            op_timeout,
            cancel_flag,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn explore_sync_with_categories_and_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        explore_url: &str,
        page: u32,
        precomputed_categories: Option<&[ExploreCategoryItem]>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineComicItem>>, SourceCallError> {
        if let Some(cats) = precomputed_categories
            && !cats.is_empty()
            && !cats.iter().any(|c| c.url == explore_url.trim())
        {
            return Err(SourceCallError {
                message: "不允许请求未配置的发现分类".into(),
                diagnostics: ExecutionDiagnostics::default(),
            });
        }
        self.explore_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            explore_url,
            page,
            op_timeout,
            cancel_flag,
        )
    }

    pub fn fetch_detail_sync(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        comic_url: &str,
        fallback_hint: Option<&ComicJsContext>,
    ) -> Result<SourceCallOutput<OnlineComicDetail>, String> {
        self.fetch_detail_sync_with_control(
            source,
            state,
            comic_url,
            fallback_hint,
            self.js_timeout,
            Arc::new(AtomicBool::new(false)),
        )
        .map_err(Into::into)
    }

    pub fn fetch_detail_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        comic_url: &str,
        fallback_hint: Option<&ComicJsContext>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineComicDetail>, SourceCallError> {
        self.fetch_detail_v2_sync(
            source,
            &source.manifest,
            &source.js_code,
            state,
            comic_url,
            fallback_hint,
            op_timeout,
            cancel_flag,
        )
    }

    pub fn fetch_chapters_sync(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        toc_url: &str,
        comic_ctx: &ComicJsContext,
    ) -> Result<SourceCallOutput<Vec<OnlineComicChapter>>, String> {
        self.fetch_chapters_sync_with_control(
            source,
            state,
            toc_url,
            comic_ctx,
            self.js_timeout,
            Arc::new(AtomicBool::new(false)),
        )
        .map_err(Into::into)
    }

    pub fn fetch_chapters_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        toc_url: &str,
        comic_ctx: &ComicJsContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineComicChapter>>, SourceCallError> {
        self.fetch_chapters_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            toc_url,
            comic_ctx,
            op_timeout,
            cancel_flag,
        )
    }

    pub fn fetch_pages_sync(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        chapter_url: &str,
        comic_ctx: &ComicJsContext,
        chapter_ctx: &ComicChapterJsContext,
    ) -> Result<SourceCallOutput<Vec<String>>, String> {
        self.fetch_pages_sync_with_control(
            source,
            state,
            chapter_url,
            comic_ctx,
            chapter_ctx,
            self.js_timeout,
            Arc::new(AtomicBool::new(false)),
        )
        .map_err(Into::into)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fetch_pages_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        chapter_url: &str,
        comic_ctx: &ComicJsContext,
        chapter_ctx: &ComicChapterJsContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<String>>, SourceCallError> {
        self.fetch_pages_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            chapter_url,
            comic_ctx,
            chapter_ctx,
            op_timeout,
            cancel_flag,
        )
    }
}

impl ComicSourceEnginePort for ComicSourceEngine {
    fn parse_explore_categories_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<ExploreCategoryItem>>, SourceCallError> {
        ComicSourceEngine::parse_explore_categories_with_control(
            self,
            source,
            state,
            op_timeout,
            cancel_flag,
        )
    }

    fn search_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineComicItem>>, SourceCallError> {
        ComicSourceEngine::search_sync_with_control(
            self,
            source,
            state,
            keyword,
            page,
            op_timeout,
            cancel_flag,
        )
    }

    fn search_with_filters_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        filters: Option<&serde_json::Value>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineComicItem>>, SourceCallError> {
        ComicSourceEngine::search_with_filters_sync_with_control(
            self,
            source,
            state,
            keyword,
            page,
            filters,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_home_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<
        SourceCallOutput<Vec<xmedia_source::plugin_v2::PluginHomeSectionDto<OnlineComicItem>>>,
        SourceCallError,
    > {
        ComicSourceEngine::fetch_home_sync_with_control(
            self,
            source,
            state,
            op_timeout,
            cancel_flag,
        )
    }

    fn explore_sync_with_categories_and_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        explore_url: &str,
        page: u32,
        precomputed_categories: Option<&[ExploreCategoryItem]>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineComicItem>>, SourceCallError> {
        ComicSourceEngine::explore_sync_with_categories_and_control(
            self,
            source,
            state,
            explore_url,
            page,
            precomputed_categories,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_detail_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        comic_url: &str,
        fallback_hint: Option<&ComicJsContext>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineComicDetail>, SourceCallError> {
        ComicSourceEngine::fetch_detail_sync_with_control(
            self,
            source,
            state,
            comic_url,
            fallback_hint,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_chapters_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        toc_url: &str,
        comic_ctx: &ComicJsContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineComicChapter>>, SourceCallError> {
        ComicSourceEngine::fetch_chapters_sync_with_control(
            self,
            source,
            state,
            toc_url,
            comic_ctx,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_pages_sync_with_control(
        &self,
        source: &ComicSourceSpec,
        state: SourceRuntimeState,
        chapter_url: &str,
        comic_ctx: &ComicJsContext,
        chapter_ctx: &ComicChapterJsContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<String>>, SourceCallError> {
        ComicSourceEngine::fetch_pages_sync_with_control(
            self,
            source,
            state,
            chapter_url,
            comic_ctx,
            chapter_ctx,
            op_timeout,
            cancel_flag,
        )
    }

    fn http_config(&self) -> HttpClientConfig {
        self.http_config.clone()
    }
}
