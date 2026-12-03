use std::collections::HashMap;

use serde::{Deserialize, Serialize};
pub use xmedia_formats::book::epub_write::{PackBookMetadata, PackChapterInput};
use xmedia_source::crud::SourceSpecAdapter;
pub use xmedia_source::model::{
    ConcurrentRateSpec, ExecutionDiagnostics, SourceCallError, SourceCallOutput, SourceMetadata,
    SourceRuntimeState, parse_concurrent_rate,
};
use xmedia_source::plugin_v2::PluginV2Manifest;

fn is_windows_reserved_stem(stem: &str) -> bool {
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn replace_illegal_stem_chars(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect()
}

pub fn sanitize_novel_stem(name: &str) -> String {
    let cleaned = replace_illegal_stem_chars(name);
    let trimmed = cleaned.trim_matches('.').trim();
    if trimmed.is_empty() {
        return "novel".to_string();
    }
    let truncated: String = trimmed.chars().take(80).collect();
    if is_windows_reserved_stem(&truncated) {
        format!("_{truncated}")
    } else {
        truncated
    }
}

#[derive(Debug, Clone)]
pub struct BookPluginSpec {
    pub manifest: PluginV2Manifest,
    pub js_code: String,
}

impl BookPluginSpec {
    pub fn default_test_keyword(&self) -> String {
        self.manifest.default_test_keyword("我的").to_string()
    }

    pub fn parse_concurrent_rate(&self) -> Option<ConcurrentRateSpec> {
        self.manifest.parse_rate_limit()
    }

    pub fn build_image_headers_with_cookies(
        &self,
        cookies: &HashMap<String, String>,
        target_url: &str,
    ) -> HashMap<String, String> {
        self.manifest
            .build_media_headers_with_cookies(cookies, target_url)
    }
}

impl SourceSpecAdapter for BookPluginSpec {
    const MEDIA_KIND: xmedia_core::domain::library::MediaKind =
        xmedia_core::domain::library::MediaKind::Book;
    const ENTITY_LABEL: &'static str = "书籍插件";

    fn from_v2_manifest(manifest: PluginV2Manifest, js_code: String) -> Result<Self, String> {
        Ok(Self { manifest, js_code })
    }

    fn manifest(&self) -> &PluginV2Manifest {
        &self.manifest
    }

    fn js_code(&self) -> &str {
        &self.js_code
    }
}

/// Context about the current book passed to plugin methods (`book` parameter).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BookJsContext {
    pub name: String,
    pub author: String,
    pub book_url: String,
    pub toc_url: String,
    pub cover_url: Option<String>,
    pub intro: Option<String>,
    pub dur_chapter_index: usize,
    pub dur_chapter_title: String,
    pub custom_variable: String,
}

/// Context about the current chapter passed to plugin methods (`chapter` parameter).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChapterJsContext {
    pub index: usize,
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnlineBookItem {
    pub name: String,
    pub author: String,
    pub book_url: String,
    pub cover_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_aspect: Option<String>,
    pub intro: Option<String>,
    pub kind: Option<String>,
    pub last_chapter: Option<String>,
    pub word_count: Option<String>,
}

pub type SearchBookResult = OnlineBookItem;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnlineBookDetail {
    pub name: String,
    pub author: String,
    pub book_url: String,
    pub toc_url: String,
    pub cover_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_aspect: Option<String>,
    pub intro: Option<String>,
    pub kind: Option<String>,
    pub last_chapter: Option<String>,
    pub word_count: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnlineChapterItem {
    pub index: usize,
    pub title: String,
    pub url: String,
    pub update_time: Option<String>,
    pub is_volume: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnlineChapterContent {
    pub title: String,
    pub content: String,
    pub raw_html: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceTestMode {
    #[default]
    Full,
    Search,
    BookInfo,
    Toc,
    Content,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedChapterMeta {
    pub index: usize,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub cached: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackedManifest {
    pub chapters: Vec<TrackedChapterMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedChapterFile {
    pub index: usize,
    pub title: String,
    pub url: String,
    pub content: String,
}
