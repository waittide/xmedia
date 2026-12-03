use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use xmedia_source::crud::SourceSpecAdapter;
use xmedia_source::http::is_forbidden_custom_header;
pub use xmedia_source::http::proxy::{has_origin_affinity, strip_cross_origin_headers};
pub use xmedia_source::http::url_encode_component;
pub use xmedia_source::model::{
    ConcurrentRateSpec, ExecutionDiagnostics, SourceCallError, SourceCallOutput,
    SourceRuntimeState, parse_concurrent_rate,
};
use xmedia_source::plugin_v2::PluginV2Manifest;

use crate::domain::catalog::{AudioFormat, StructuredLyrics};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicRuleKind {
    Search,
    Explore,
    TrackDetail,
    Stream,
    Cover,
    Lyric,
    LyricSearch,
}

#[derive(Debug, Clone)]
pub struct MusicSourceSpec {
    pub source_name: String,
    pub source_url: String,
    pub supported_qualities: Vec<String>,
    pub concurrent_rate: Option<String>,
    pub manifest: PluginV2Manifest,
    pub js_code: String,
}

impl SourceSpecAdapter for MusicSourceSpec {
    const MEDIA_KIND: xmedia_core::domain::library::MediaKind =
        xmedia_core::domain::library::MediaKind::Music;
    const ENTITY_LABEL: &'static str = "音乐插件";

    fn from_v2_manifest(manifest: PluginV2Manifest, js_code: String) -> Result<Self, String> {
        Ok(Self {
            source_name: manifest.name.clone(),
            source_url: manifest.base_url.clone(),
            supported_qualities: manifest.qualities.clone(),
            concurrent_rate: manifest.rate_limit.clone(),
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

impl MusicSourceSpec {
    pub fn has_rule(&self, kind: MusicRuleKind) -> bool {
        match kind {
            MusicRuleKind::Search => self.manifest.has_search,
            MusicRuleKind::Explore => self.manifest.has_explore,
            MusicRuleKind::TrackDetail => self.manifest.has_detail,
            MusicRuleKind::Stream => self.manifest.has_stream,
            MusicRuleKind::Cover => self.manifest.has_cover_resolver,
            MusicRuleKind::Lyric => self.manifest.has_lyrics,
            MusicRuleKind::LyricSearch => self.manifest.has_lyrics_search,
        }
    }

    pub fn default_test_keyword(&self) -> String {
        self.manifest.default_test_keyword("Mojito").to_string()
    }

    pub fn resolve_quality<'a>(&'a self, requested: Option<&'a str>) -> (&'a str, bool) {
        let effective = requested
            .or_else(|| self.supported_qualities.first().map(String::as_str))
            .unwrap_or("320");
        let matches_single_or_absent = requested.is_none_or(|q| {
            self.supported_qualities.len() == 1
                && self.supported_qualities[0].eq_ignore_ascii_case(q)
        });
        (effective, matches_single_or_absent)
    }

    /// Merges `headers` and `media_headers` (`media_headers` takes precedence on conflicts).
    pub fn parse_media_headers(&self) -> HashMap<String, String> {
        let mut merged = HashMap::new();
        for map in [&self.manifest.headers, &self.manifest.media_headers] {
            for (k, v) in map {
                let kt = k.trim();
                if kt.is_empty()
                    || kt.eq_ignore_ascii_case("range")
                    || is_forbidden_custom_header(kt)
                {
                    continue;
                }
                merged.retain(|existing_k: &String, _| !existing_k.eq_ignore_ascii_case(kt));
                merged.insert(kt.to_string(), v.clone());
            }
        }
        merged
    }

    pub fn build_media_headers_with_cookies(
        &self,
        cookies: &HashMap<String, String>,
        target_url: &str,
    ) -> HashMap<String, String> {
        self.manifest
            .build_media_headers_with_cookies(cookies, target_url)
    }
}

/// Normalizes multi-value artist outputs (`"A\nB"`) into `"A / B"`.
pub fn normalize_artist(raw: &str) -> String {
    raw.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" / ")
}

/// Parses duration values formatted as `hh:mm:ss`, `mm:ss`, seconds, or milliseconds.
pub fn parse_duration_secs(raw: &str, unit: Option<&str>) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains(':') {
        return parse_colon_duration(trimmed);
    }
    let val = trimmed.parse::<f64>().ok()?;
    if !val.is_finite() || val < 0.0 {
        return None;
    }
    Some(scale_numeric_duration(val, unit).round() as u32)
}

fn parse_colon_duration(trimmed: &str) -> Option<u32> {
    let parts: Vec<&str> = trimmed.split(':').collect();
    match parts.len() {
        2 => parse_mm_ss(parts[0], parts[1]),
        3 => parse_hh_mm_ss(parts[0], parts[1], parts[2]),
        _ => None,
    }
}

fn parse_mm_ss(mins_raw: &str, secs_raw: &str) -> Option<u32> {
    let mins = mins_raw.trim().parse::<f64>().ok()?;
    let secs = secs_raw.trim().parse::<f64>().ok()?;
    if mins < 0.0 || secs < 0.0 {
        return None;
    }
    Some((mins * 60.0 + secs).round() as u32)
}

fn parse_hh_mm_ss(hrs_raw: &str, mins_raw: &str, secs_raw: &str) -> Option<u32> {
    let hrs = hrs_raw.trim().parse::<f64>().ok()?;
    let mins = mins_raw.trim().parse::<f64>().ok()?;
    let secs = secs_raw.trim().parse::<f64>().ok()?;
    if hrs < 0.0 || mins < 0.0 || secs < 0.0 {
        return None;
    }
    Some((hrs * 3600.0 + mins * 60.0 + secs).round() as u32)
}

fn scale_numeric_duration(val: f64, unit: Option<&str>) -> f64 {
    let unit_norm = unit
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    match unit_norm.as_deref() {
        Some("ms") => val / 1000.0,
        Some("s") | Some("sec") | Some("secs") => val,
        _ if val >= 36_000.0 => val / 1000.0,
        _ => val,
    }
}

/// Infers audio format from URL path extension (`flac`, `mp3`, `m4a`, `alac`, `aac`, `ogg`, `opus`, `wav`, `aiff`, `ape`, `wv`).
pub fn infer_audio_format(url: &str) -> Option<String> {
    let ext = extract_url_path_extension(url)?;
    ext.parse::<AudioFormat>().ok().map(|fmt| fmt.to_string())
}

fn extract_url_path_extension(url: &str) -> Option<&str> {
    let without_frag = url.split('#').next().unwrap_or(url);
    let without_query = without_frag.split('?').next().unwrap_or(without_frag);
    let last_seg = without_query.rsplit('/').next().unwrap_or(without_query);
    Some(last_seg.rsplit_once('.')?.1)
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

/// Context passed into track detail / stream / cover / lyric resolution.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicTrackContext {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_secs: Option<u32>,
    pub cover_url: Option<String>,
    pub cover_id: Option<String>,
    pub url_id: Option<String>,
    pub lyric_id: Option<String>,
    pub play_url: Option<String>,
    pub detail_url: Option<String>,
    pub quality: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnlineMusicTrackItem {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_secs: Option<u32>,
    pub cover_url: Option<String>,
    pub cover_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_aspect: Option<String>,
    pub url_id: Option<String>,
    pub lyric_id: Option<String>,
    pub play_url: Option<String>,
    pub detail_url: Option<String>,
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl OnlineMusicTrackItem {
    pub fn to_context(&self, quality: Option<String>) -> MusicTrackContext {
        MusicTrackContext {
            track_id: self.track_id.clone(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            duration_secs: self.duration_secs,
            cover_url: self.cover_url.clone(),
            cover_id: self.cover_id.clone(),
            url_id: self.url_id.clone(),
            lyric_id: self.lyric_id.clone(),
            play_url: self.play_url.clone(),
            detail_url: self.detail_url.clone(),
            quality,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineMusicExploreCategory {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnlineMusicExploreResult {
    pub tracks: Vec<OnlineMusicTrackItem>,
    pub categories: Vec<OnlineMusicExploreCategory>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OnlineMusicStreamResult {
    pub stream_url: String,
    pub format: String,
    pub bitrate: Option<u32>,
    pub headers: HashMap<String, String>,
    pub expires_in_secs: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LyricsLookupQuery {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_secs: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineMusicLyricsResult {
    pub lyrics: StructuredLyrics,
    pub translated_lyrics: Option<StructuredLyrics>,
    pub raw_lyric: String,
    pub raw_translated_lyric: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineMusicResolvedTrack {
    pub track: OnlineMusicTrackItem,
    pub stream: Option<OnlineMusicStreamResult>,
    pub cover_url: Option<String>,
    pub lyrics: Option<OnlineMusicLyricsResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MusicSourceTestMode {
    #[default]
    Full,
    Search,
    Explore,
    Detail,
    Stream,
    Lyric,
}

#[cfg(test)]
mod origin_affinity_tests {
    use super::*;
    use xmedia_source::plugin_v2::inspect_js_plugin_manifest;

    #[test]
    fn parse_media_headers_for_target_strips_sensitive_headers_on_cross_origin() {
        let code = r#"
export default definePlugin({
  id: "test.hifi",
  name: "HiFiMusic",
  version: "1.0.0",
  domain: "music",
  baseUrl: "https://api.music.example.com",
  headers: {
    "Authorization": "Bearer mus-secret",
    "Cookie": "u=42",
    "X-Api-Key": "ak-1",
    "Referer": "https://music.example.com/"
  },
  mediaHeaders: {
    "Proxy-Authorization": "Basic c2VjcmV0"
  },
  async search() { return []; },
  async getStream() { return "https://audio-cdn.music.example.com/track.flac"; }
});
"#;
        let manifest = inspect_js_plugin_manifest(code).unwrap();
        let spec = MusicSourceSpec::from_v2_manifest(manifest, code.to_string()).unwrap();
        let empty_cookies = HashMap::new();

        let same_domain = spec.build_media_headers_with_cookies(
            &empty_cookies,
            "https://audio-cdn.music.example.com/track.flac",
        );
        assert_eq!(
            same_domain.get("Authorization").map(String::as_str),
            Some("Bearer mus-secret")
        );
        assert_eq!(same_domain.get("Cookie").map(String::as_str), Some("u=42"));

        let cross_origin = spec.build_media_headers_with_cookies(
            &empty_cookies,
            "https://thirdparty-storage.net/track.flac",
        );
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
        assert!(
            !cross_origin
                .keys()
                .any(|k| k.eq_ignore_ascii_case("proxy-authorization"))
        );
        assert_eq!(
            cross_origin.get("Referer").map(String::as_str),
            Some("https://music.example.com/")
        );
    }
}
