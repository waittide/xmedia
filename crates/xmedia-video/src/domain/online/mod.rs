pub mod types;

use std::collections::HashMap;

use xmedia_source::crud::SourceSpecAdapter;
pub use xmedia_source::http::proxy::{has_origin_affinity, strip_cross_origin_headers};
pub use xmedia_source::model::{
    ConcurrentRateSpec, ExecutionDiagnostics, SourceCallError, SourceCallOutput,
    SourceRuntimeState, parse_concurrent_rate,
};
use xmedia_source::plugin_v2::PluginV2Manifest;

pub use types::*;

#[derive(Debug, Clone)]
pub struct VideoSourceSpec {
    pub source_name: String,
    pub source_url: String,
    pub searchable: bool,
    pub manifest: PluginV2Manifest,
    pub js_code: String,
}

impl SourceSpecAdapter for VideoSourceSpec {
    const MEDIA_KIND: xmedia_core::domain::library::MediaKind =
        xmedia_core::domain::library::MediaKind::Video;
    const ENTITY_LABEL: &'static str = "视频插件";

    fn from_v2_manifest(manifest: PluginV2Manifest, js_code: String) -> Result<Self, String> {
        Ok(Self {
            source_name: manifest.name.clone(),
            source_url: manifest.base_url.clone(),
            searchable: manifest.has_search,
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

impl VideoSourceSpec {
    pub fn effective_source_url(&self) -> &str {
        self.source_url.trim()
    }

    pub fn parse_concurrent_rate(&self) -> Option<ConcurrentRateSpec> {
        self.manifest.parse_rate_limit()
    }

    pub fn default_test_keyword(&self) -> &str {
        self.manifest.default_test_keyword("电影")
    }

    /// Merges `headers` and `media_headers` (`media_headers` overrides case-insensitively), strips
    /// cross-origin sensitive static headers and static `Range`, and optionally injects stored
    /// domain cookies when no static `Cookie` header is present.
    pub fn build_media_headers(
        &self,
        target_url: &str,
        cookies: Option<&HashMap<String, String>>,
    ) -> HashMap<String, String> {
        let empty = HashMap::new();
        self.manifest
            .build_media_headers_with_cookies(cookies.unwrap_or(&empty), target_url)
    }
}

pub fn is_http_url(u: &str) -> bool {
    let trimmed = u.trim();
    trimmed
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
        || trimmed
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
}

pub fn infer_stream_type(url: &str) -> &'static str {
    let trimmed = url.trim();
    if let Ok(parsed) = url::Url::parse(trimmed) {
        let path_lower = parsed.path().to_ascii_lowercase();
        if path_lower.ends_with(".m3u8") || path_lower.ends_with(".m3u") {
            return "hls";
        }
        if path_lower.ends_with(".mp4")
            || path_lower.ends_with(".mkv")
            || path_lower.ends_with(".webm")
            || path_lower.ends_with(".mov")
            || path_lower.ends_with(".m4v")
        {
            return "mp4";
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains(".m3u8") || lower.contains("mpegurl") {
        "hls"
    } else if lower.contains(".mp4") || lower.contains(".mkv") || lower.contains(".webm") {
        "mp4"
    } else {
        "auto"
    }
}

#[cfg(test)]
mod origin_affinity_tests {
    use super::*;
    use xmedia_source::plugin_v2::inspect_js_plugin_manifest;

    #[test]
    fn build_media_headers_strips_sensitive_headers_on_cross_origin() {
        let code = r#"
export default definePlugin({
  id: "test.vod",
  name: "PrivateVod",
  version: "1.0.0",
  domain: "video",
  baseUrl: "https://vod.cinema.com.cn",
  headers: {
    "Authorization": "Bearer vod-token",
    "Cookie": "vip=1",
    "X-Api-Key": "vk-9",
    "Referer": "https://vod.cinema.com.cn/"
  },
  async search() { return []; },
  async getDetail() { return { id: "1", title: "T", playGroups: [] }; }
});
"#;
        let manifest = inspect_js_plugin_manifest(code).unwrap();
        let spec = VideoSourceSpec::from_v2_manifest(manifest, code.to_string()).unwrap();

        let same_domain = spec.build_media_headers("https://cdn.cinema.com.cn/v/index.m3u8", None);
        assert_eq!(
            same_domain.get("Authorization").map(String::as_str),
            Some("Bearer vod-token")
        );
        assert_eq!(same_domain.get("Cookie").map(String::as_str), Some("vip=1"));

        let cross_origin = spec.build_media_headers("https://external-cdn.org/v/index.m3u8", None);
        assert!(
            !cross_origin
                .keys()
                .any(|k| k.eq_ignore_ascii_case("authorization"))
        );
        assert!(
            !cross_origin
                .keys()
                .any(|k| k.eq_ignore_ascii_case("cookie"))
        );
        assert!(
            !cross_origin
                .keys()
                .any(|k| k.eq_ignore_ascii_case("x-api-key"))
        );
        assert_eq!(
            cross_origin.get("Referer").map(String::as_str),
            Some("https://vod.cinema.com.cn/")
        );
    }
}
