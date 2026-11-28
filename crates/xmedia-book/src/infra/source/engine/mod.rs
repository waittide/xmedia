pub(super) mod v2;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::session::ReusableSourceContext;
use crate::application::ports::{BookBatchContextPort, BookSourceEnginePort};
use crate::domain::online::{
    BookJsContext, BookPluginSpec, ChapterJsContext, OnlineBookDetail, OnlineChapterContent,
    OnlineChapterItem, SearchBookResult, SourceRuntimeState,
};
pub use crate::domain::online::{SourceCallError, SourceCallOutput};
use crate::infra::source::http::HttpClientConfig;

#[derive(Debug, Clone)]
pub struct BookSourceEngine {
    pub(super) http_config: HttpClientConfig,
    pub(super) js_timeout: Duration,
}

impl Default for BookSourceEngine {
    fn default() -> Self {
        Self {
            http_config: HttpClientConfig::default(),
            js_timeout: Duration::from_secs(45),
        }
    }
}

impl BookSourceEngine {
    pub fn new(http_config: HttpClientConfig, js_timeout: Duration) -> Self {
        Self {
            http_config,
            js_timeout,
        }
    }

    pub fn prepare_reusable_context(
        &self,
        source: Arc<BookPluginSpec>,
        initial_state: SourceRuntimeState,
    ) -> Result<ReusableSourceContext, String> {
        self.prepare_reusable_context_with_cancel(
            source,
            initial_state,
            Arc::new(AtomicBool::new(false)),
        )
    }

    pub fn prepare_reusable_context_with_cancel(
        &self,
        source: Arc<BookPluginSpec>,
        initial_state: SourceRuntimeState,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<ReusableSourceContext, String> {
        let cookies_arc = Arc::new(Mutex::new(initial_state.cookies.clone()));
        let state_arc = Arc::new(Mutex::new(initial_state));
        Ok(ReusableSourceContext {
            source,
            http_config: self.http_config.clone(),
            state_arc,
            cookies_arc,
            js_timeout: self.js_timeout,
            cancel_flag,
        })
    }

    pub fn search_sync(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
    ) -> Result<SourceCallOutput<Vec<SearchBookResult>>, SourceCallError> {
        self.search_sync_with_control(
            source,
            state,
            keyword,
            page,
            self.js_timeout,
            Arc::new(AtomicBool::new(false)),
        )
    }

    pub fn search_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<SearchBookResult>>, SourceCallError> {
        v2::search_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            &self.http_config,
            self.js_timeout,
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
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        filters: Option<&serde_json::Value>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<SearchBookResult>>, SourceCallError> {
        v2::search_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            &self.http_config,
            self.js_timeout,
            keyword,
            page,
            filters,
            op_timeout,
            cancel_flag,
        )
    }

    pub fn explore_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        category_id: &str,
        page: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<SearchBookResult>>, SourceCallError> {
        v2::explore_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            &self.http_config,
            self.js_timeout,
            category_id,
            page,
            op_timeout,
            cancel_flag,
        )
    }

    pub fn fetch_home_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<
        SourceCallOutput<Vec<xmedia_source::plugin_v2::PluginHomeSectionDto<SearchBookResult>>>,
        SourceCallError,
    > {
        v2::fetch_home_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            &self.http_config,
            self.js_timeout,
            op_timeout,
            cancel_flag,
        )
    }

    pub fn fetch_book_info_sync(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        book_url: &str,
        fallback_hint: Option<&BookJsContext>,
    ) -> Result<SourceCallOutput<OnlineBookDetail>, SourceCallError> {
        self.fetch_book_info_sync_with_control(
            source,
            state,
            book_url,
            fallback_hint,
            self.js_timeout,
            Arc::new(AtomicBool::new(false)),
        )
    }

    pub fn fetch_book_info_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        book_url: &str,
        fallback_hint: Option<&BookJsContext>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineBookDetail>, SourceCallError> {
        v2::fetch_book_info_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            &self.http_config,
            self.js_timeout,
            book_url,
            fallback_hint,
            op_timeout,
            cancel_flag,
        )
    }

    pub fn fetch_toc_sync(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        toc_url: &str,
        book_ctx: &BookJsContext,
    ) -> Result<SourceCallOutput<Vec<OnlineChapterItem>>, SourceCallError> {
        self.fetch_toc_sync_with_control(
            source,
            state,
            toc_url,
            book_ctx,
            self.js_timeout,
            Arc::new(AtomicBool::new(false)),
        )
    }

    pub fn fetch_toc_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        toc_url: &str,
        book_ctx: &BookJsContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineChapterItem>>, SourceCallError> {
        v2::fetch_toc_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            &self.http_config,
            self.js_timeout,
            toc_url,
            book_ctx,
            op_timeout,
            cancel_flag,
        )
    }

    pub fn fetch_chapter_content_sync(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        chapter_url: &str,
        book_ctx: &BookJsContext,
        chapter_ctx: &ChapterJsContext,
    ) -> Result<SourceCallOutput<OnlineChapterContent>, SourceCallError> {
        self.fetch_chapter_content_sync_with_control(
            source,
            state,
            chapter_url,
            book_ctx,
            chapter_ctx,
            self.js_timeout,
            Arc::new(AtomicBool::new(false)),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fetch_chapter_content_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        chapter_url: &str,
        book_ctx: &BookJsContext,
        chapter_ctx: &ChapterJsContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineChapterContent>, SourceCallError> {
        v2::fetch_chapter_content_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            &self.http_config,
            self.js_timeout,
            chapter_url,
            book_ctx,
            chapter_ctx,
            op_timeout,
            cancel_flag,
        )
    }
}

impl BookSourceEnginePort for BookSourceEngine {
    fn prepare_batch_context(
        &self,
        source: Arc<BookPluginSpec>,
        initial_state: SourceRuntimeState,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<Arc<dyn BookBatchContextPort>, String> {
        self.prepare_reusable_context_with_cancel(source, initial_state, cancel_flag)
            .map(|ctx| Arc::new(ctx) as Arc<dyn BookBatchContextPort>)
    }

    fn search_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<SearchBookResult>>, SourceCallError> {
        Self::search_sync_with_control(self, source, state, keyword, page, op_timeout, cancel_flag)
    }

    fn search_with_filters_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        filters: Option<&serde_json::Value>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<SearchBookResult>>, SourceCallError> {
        Self::search_with_filters_sync_with_control(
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

    fn explore_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        category_id: &str,
        page: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<SearchBookResult>>, SourceCallError> {
        Self::explore_sync_with_control(
            self,
            source,
            state,
            category_id,
            page,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_home_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<
        SourceCallOutput<Vec<xmedia_source::plugin_v2::PluginHomeSectionDto<SearchBookResult>>>,
        SourceCallError,
    > {
        Self::fetch_home_sync_with_control(self, source, state, op_timeout, cancel_flag)
    }

    fn fetch_book_info_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        book_url: &str,
        fallback_hint: Option<&BookJsContext>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineBookDetail>, SourceCallError> {
        Self::fetch_book_info_sync_with_control(
            self,
            source,
            state,
            book_url,
            fallback_hint,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_toc_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        toc_url: &str,
        book_ctx: &BookJsContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineChapterItem>>, SourceCallError> {
        Self::fetch_toc_sync_with_control(
            self,
            source,
            state,
            toc_url,
            book_ctx,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_chapter_content_sync_with_control(
        &self,
        source: &BookPluginSpec,
        state: SourceRuntimeState,
        chapter_url: &str,
        book_ctx: &BookJsContext,
        chapter_ctx: &ChapterJsContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineChapterContent>, SourceCallError> {
        Self::fetch_chapter_content_sync_with_control(
            self,
            source,
            state,
            chapter_url,
            book_ctx,
            chapter_ctx,
            op_timeout,
            cancel_flag,
        )
    }

    fn http_config(&self) -> HttpClientConfig {
        self.http_config.clone()
    }
}
