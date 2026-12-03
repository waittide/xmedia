use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use xmedia_source::crud::SourceSpecAdapter;
use xmedia_source::http::is_forbidden_custom_header;
pub use xmedia_source::http::proxy::{has_origin_affinity, strip_cross_origin_headers};
pub use xmedia_source::model::{
    ConcurrentRateSpec, ExecutionDiagnostics, SourceCallError, SourceCallOutput, SourceMetadata,
    SourceRuntimeState, parse_concurrent_rate,
};
use xmedia_source::plugin_v2::PluginV2Manifest;

use crate::domain::series::ReadingDirection;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComicSourceTestMode {
    #[default]
    Full,
    Search,
    Explore,
    Detail,
    Chapters,
    Pages,
}

#[derive(Debug, Clone)]
pub struct ComicSourceSpec {
    pub source_name: String,
    pub source_url: String,
    pub reading_direction: Option<String>,
    pub enabled_cookie_jar: bool,
    pub manifest: PluginV2Manifest,
    pub js_code: String,
}

const DEFAULT_IMAGE_ACCEPT: &str = "image/avif,image/webp,image/apng,image/*,*/*;q=0.8";

fn has_header_case_insensitive(map: &HashMap<String, String>, target: &str) -> bool {
    map.keys().any(|k| k.eq_ignore_ascii_case(target))
}

fn remove_header_case_insensitive(map: &mut HashMap<String, String>, target: &str) {
    let matching: Vec<String> = map
        .keys()
        .filter(|k| k.eq_ignore_ascii_case(target))
        .cloned()
        .collect();
    for k in matching {
        map.remove(&k);
    }
}

impl ComicSourceSpec {
    pub fn default_test_keyword(&self) -> String {
        self.manifest.default_test_keyword("漫画").to_string()
    }

    pub fn parse_concurrent_rate(&self) -> Option<ConcurrentRateSpec> {
        self.manifest.parse_rate_limit()
    }

    pub fn effective_reading_direction(&self) -> ReadingDirection {
        self.reading_direction
            .as_deref()
            .and_then(|s| s.parse().ok())
            .unwrap_or_default()
    }

    pub fn supports_stage(&self, stage: ComicSourceTestMode) -> bool {
        match stage {
            ComicSourceTestMode::Full => self.manifest.has_search,
            ComicSourceTestMode::Search => self.manifest.has_search,
            ComicSourceTestMode::Explore => self.manifest.has_explore,
            ComicSourceTestMode::Detail => self.manifest.has_detail,
            ComicSourceTestMode::Chapters => self.manifest.has_toc,
            ComicSourceTestMode::Pages => self.manifest.has_content,
        }
    }

    pub fn image_headers(&self, target_url: Option<&str>) -> HashMap<String, String> {
        let mut out = self.base_image_headers();
        if let Some(url) = target_url {
            strip_cross_origin_headers(&mut out, &self.source_url, url);
        }
        out
    }

    fn base_image_headers(&self) -> HashMap<String, String> {
        let mut out = HashMap::new();
        for (k, v) in &self.manifest.headers {
            let kt = k.trim();
            if !kt.is_empty() && !is_forbidden_custom_header(kt) {
                remove_header_case_insensitive(&mut out, kt);
                out.insert(kt.to_string(), v.clone());
            }
        }
        let had_base_accept = has_header_case_insensitive(&out, "accept");

        let mut img_override = HashMap::new();
        for (k, v) in &self.manifest.media_headers {
            let kt = k.trim();
            if !kt.is_empty() && !is_forbidden_custom_header(kt) {
                remove_header_case_insensitive(&mut img_override, kt);
                img_override.insert(kt.to_string(), v.clone());
            }
        }
        let has_image_accept = has_header_case_insensitive(&img_override, "accept");

        for (k, v) in img_override {
            remove_header_case_insensitive(&mut out, &k);
            out.insert(k, v);
        }

        if had_base_accept && !has_image_accept {
            remove_header_case_insensitive(&mut out, "accept");
            out.insert("Accept".to_string(), DEFAULT_IMAGE_ACCEPT.to_string());
        }
        out
    }
}

impl SourceSpecAdapter for ComicSourceSpec {
    const MEDIA_KIND: xmedia_core::domain::library::MediaKind =
        xmedia_core::domain::library::MediaKind::Comic;
    const ENTITY_LABEL: &'static str = "漫画插件";

    fn from_v2_manifest(manifest: PluginV2Manifest, js_code: String) -> Result<Self, String> {
        Ok(Self {
            source_name: manifest.name.clone(),
            source_url: manifest.base_url.clone(),
            reading_direction: manifest.reading_direction.clone(),
            enabled_cookie_jar: true,
            manifest,
            js_code,
        })
    }

    fn manifest(&self) -> &PluginV2Manifest {
        &self.manifest
    }

    fn js_code(&self) -> &str {
        &self.js_code
    }
}

/// Context about the current comic passed to plugin methods.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ComicJsContext {
    pub name: String,
    pub author: String,
    pub book_url: String,
    pub toc_url: String,
    pub cover_url: Option<String>,
    pub intro: Option<String>,
    pub reading_direction: Option<String>,
    pub dur_chapter_index: usize,
    pub dur_chapter_title: String,
    pub custom_variable: String,
}

/// Context about the current chapter passed to plugin methods.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ComicChapterJsContext {
    pub index: usize,
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExploreCategoryItem {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnlineComicItem {
    pub title: String,
    pub author: String,
    pub comic_url: String,
    pub cover_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_aspect: Option<String>,
    pub intro: Option<String>,
    pub kind: Option<String>,
    pub last_chapter: Option<String>,
    pub word_count: Option<String>,
}

pub type ComicSearchResult = OnlineComicItem;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnlineComicDetail {
    pub title: String,
    pub author: String,
    pub comic_url: String,
    pub toc_url: String,
    pub cover_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_aspect: Option<String>,
    pub intro: Option<String>,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub last_chapter: Option<String>,
    pub word_count: Option<String>,
    pub reading_direction: Option<ReadingDirection>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnlineComicChapter {
    pub index: usize,
    pub title: String,
    pub url: String,
    pub update_time: Option<String>,
    pub is_volume: bool,
}
