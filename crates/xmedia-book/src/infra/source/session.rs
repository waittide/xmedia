use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::application::ports::{BookBatchContextPort, BookBatchWorkerPort};
use crate::domain::online::{
    BookJsContext, BookPluginSpec, ChapterJsContext, OnlineChapterContent, OnlineChapterItem,
    SourceRuntimeState,
};

/// Shared per-plugin context for batch operations (e.g. multi-chapter downloads).
#[derive(Clone)]
pub struct ReusableSourceContext {
    pub(super) source: Arc<BookPluginSpec>,
    pub(super) http_config: xmedia_source::http::HttpClientConfig,
    pub(super) state_arc: Arc<Mutex<SourceRuntimeState>>,
    pub(super) cookies_arc: Arc<Mutex<HashMap<String, String>>>,
    pub(super) js_timeout: Duration,
    pub(super) cancel_flag: Arc<AtomicBool>,
}

impl ReusableSourceContext {
    pub fn source(&self) -> &BookPluginSpec {
        &self.source
    }

    pub fn snapshot_state(&self) -> SourceRuntimeState {
        let mut st = self
            .state_arc
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        st.cookies = self
            .cookies_arc
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        st
    }

    pub fn create_worker_session(&self) -> ReusableWorkerSession {
        ReusableWorkerSession {
            source: Arc::clone(&self.source),
            http_config: self.http_config.clone(),
            state_arc: self.state_arc.clone(),
            cookies_arc: self.cookies_arc.clone(),
            js_timeout: self.js_timeout,
            op_timeout: self.js_timeout,
            cancel_flag: self.cancel_flag.clone(),
        }
    }

    pub fn fetch_toc_sync(
        &self,
        toc_url: &str,
        book_ctx: &BookJsContext,
    ) -> Result<Vec<OnlineChapterItem>, String> {
        let mut worker = self.create_worker_session();
        worker.fetch_toc(toc_url, book_ctx)
    }
}

impl BookBatchContextPort for ReusableSourceContext {
    fn snapshot_state(&self) -> SourceRuntimeState {
        Self::snapshot_state(self)
    }

    fn create_worker_session(&self) -> Box<dyn BookBatchWorkerPort> {
        Box::new(Self::create_worker_session(self))
    }

    fn fetch_toc_sync(
        &self,
        toc_url: &str,
        book_ctx: &BookJsContext,
    ) -> Result<Vec<OnlineChapterItem>, String> {
        Self::fetch_toc_sync(self, toc_url, book_ctx)
    }
}

pub struct ReusableWorkerSession {
    pub(super) source: Arc<BookPluginSpec>,
    pub(super) http_config: xmedia_source::http::HttpClientConfig,
    pub(super) state_arc: Arc<Mutex<SourceRuntimeState>>,
    pub(super) cookies_arc: Arc<Mutex<HashMap<String, String>>>,
    pub(super) js_timeout: Duration,
    pub(super) op_timeout: Duration,
    pub(super) cancel_flag: Arc<AtomicBool>,
}

impl ReusableWorkerSession {
    pub fn reset_chapter_budget(&mut self) {}

    fn snapshot_state(&self) -> SourceRuntimeState {
        let mut cur = self
            .state_arc
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        cur.cookies = self
            .cookies_arc
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        cur
    }

    fn commit_state(&self, base_state: &SourceRuntimeState, next_state: SourceRuntimeState) {
        if &next_state == base_state {
            return;
        }
        let mut st_guard = self.state_arc.lock().unwrap_or_else(|e| e.into_inner());
        let mut ck_guard = self.cookies_arc.lock().unwrap_or_else(|e| e.into_inner());
        let mut current = st_guard.clone();
        current.cookies = ck_guard.clone();
        let merged = xmedia_source::crud::merge_runtime_state_with_base(
            base_state,
            Some(current),
            next_state,
        );
        *ck_guard = merged.cookies.clone();
        *st_guard = merged;
    }

    pub fn fetch_toc(
        &mut self,
        toc_url: &str,
        book_ctx: &BookJsContext,
    ) -> Result<Vec<OnlineChapterItem>, String> {
        let base_state = self.snapshot_state();
        let out = super::engine::v2::fetch_toc_v2_sync(
            &self.source.manifest,
            &self.source.js_code,
            base_state.clone(),
            &self.http_config,
            self.js_timeout,
            toc_url,
            book_ctx,
            self.op_timeout,
            self.cancel_flag.clone(),
        )
        .map_err(|e| e.message)?;
        self.commit_state(&base_state, out.state);
        Ok(out.data)
    }

    pub fn fetch_chapter_content(
        &mut self,
        chapter_url: &str,
        book_ctx: &BookJsContext,
        chapter_ctx: &ChapterJsContext,
    ) -> Result<OnlineChapterContent, String> {
        let base_state = self.snapshot_state();
        let out = super::engine::v2::fetch_chapter_content_v2_sync(
            &self.source.manifest,
            &self.source.js_code,
            base_state.clone(),
            &self.http_config,
            self.js_timeout,
            chapter_url,
            book_ctx,
            chapter_ctx,
            self.op_timeout,
            self.cancel_flag.clone(),
        )
        .map_err(|e| e.message)?;
        self.commit_state(&base_state, out.state);
        Ok(out.data)
    }
}

impl BookBatchWorkerPort for ReusableWorkerSession {
    fn reset_chapter_budget(&mut self) {
        Self::reset_chapter_budget(self);
    }

    fn fetch_chapter_content(
        &mut self,
        chapter_url: &str,
        book_ctx: &BookJsContext,
        chapter_ctx: &ChapterJsContext,
    ) -> Result<OnlineChapterContent, String> {
        Self::fetch_chapter_content(self, chapter_url, book_ctx, chapter_ctx)
    }
}
