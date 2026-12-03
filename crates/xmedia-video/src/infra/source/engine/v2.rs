use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use xmedia_source::http::{
    build_sanitized_headers, resolve_literal_http_url, resolve_relative_url,
};
use xmedia_source::model::{SourceCallError, SourceCallOutput, SourceRuntimeState};
use xmedia_source::plugin_v2::{
    PluginHomeSectionDto, PluginV2Manifest, PluginV2Runner, normalize_cover_aspect,
    parse_home_sections,
};

use super::VideoSourceEngine;
use std::collections::HashSet;

use crate::domain::online::{
    OnlineVideoCategory, OnlineVideoDetail, OnlineVideoEpisode, OnlineVideoPlayGroup,
    OnlineVideoPlayResult, OnlineVideoQualityOption, OnlineVideoSubtitle, OnlineVideoSummary,
    VideoBrowseOutput, VideoSourceSpec, infer_stream_type, is_http_url,
};

fn val_str(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            match v {
                serde_json::Value::String(s) if !s.trim().is_empty() => {
                    return Some(s.trim().to_string());
                }
                serde_json::Value::Number(n) => return Some(n.to_string()),
                _ => {}
            }
        }
    }
    None
}

fn parse_v2_video_items(val: &serde_json::Value, base_url: &str) -> Vec<OnlineVideoSummary> {
    let arr = match val {
        serde_json::Value::Array(a) => Some(a),
        serde_json::Value::Object(m) => m
            .get("items")
            .or_else(|| m.get("videos"))
            .or_else(|| m.get("results"))
            .and_then(|v| v.as_array()),
        _ => None,
    };
    let mut out = Vec::new();
    if let Some(items) = arr {
        for item in items {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let Some(title) = val_str(obj, &["title", "name"]) else {
                continue;
            };
            let vod_id = val_str(obj, &["vodId", "vod_id", "id"]).unwrap_or_default();
            let detail_url = val_str(obj, &["detailUrl", "detail_url", "url"])
                .map(|u| resolve_relative_url(&u, base_url))
                .unwrap_or_default();
            if vod_id.is_empty() && detail_url.is_empty() {
                continue;
            }
            let cover_url = val_str(obj, &["coverUrl", "cover_url", "picUrl"])
                .map(|u| resolve_relative_url(&u, base_url));
            out.push(OnlineVideoSummary {
                vod_id,
                title,
                cover_url,
                proxy_cover_url: None,
                cover_aspect: val_str(obj, &["coverAspect", "cover_aspect"])
                    .as_deref()
                    .and_then(normalize_cover_aspect),
                remarks: val_str(obj, &["remarks", "note"]),
                year: val_str(obj, &["year"]),
                area: val_str(obj, &["area"]),
                type_name: val_str(obj, &["typeName", "type_name", "category"]),
                detail_url,
            });
        }
    }
    out
}

impl VideoSourceEngine {
    pub(super) fn fetch_categories_v2_sync(
        &self,
        manifest: &PluginV2Manifest,
        js_code: &str,
        initial_state: SourceRuntimeState,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineVideoCategory>>, SourceCallError> {
        let fallback_cats = || -> Vec<OnlineVideoCategory> {
            manifest
                .explore_categories
                .iter()
                .map(|c| OnlineVideoCategory {
                    id: c.id.clone(),
                    name: c.title.clone(),
                    parent_id: None,
                })
                .collect()
        };

        if !PluginV2Runner::has_method_sync(js_code, &["getCategories"]) {
            return Ok(SourceCallOutput {
                data: fallback_cats(),
                state: initial_state,
                diagnostics: Default::default(),
            });
        }

        let out = PluginV2Runner::call_method_sync(
            js_code,
            manifest,
            initial_state,
            &self.http_config,
            self.js_timeout,
            op_timeout,
            cancel_flag,
            &["getCategories"],
            &[],
        )?;

        let cats = out
            .data
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let obj = item.as_object()?;
                        let id = val_str(obj, &["id"])?;
                        let name = val_str(obj, &["name", "title"])?;
                        Some(OnlineVideoCategory {
                            id,
                            name,
                            parent_id: val_str(obj, &["parentId", "parent_id"]),
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(fallback_cats);

        Ok(SourceCallOutput {
            data: cats,
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn search_v2_sync(
        &self,
        manifest: &PluginV2Manifest,
        js_code: &str,
        initial_state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        filters: Option<&serde_json::Value>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineVideoSummary>>, SourceCallError> {
        let filters_val = filters.cloned().unwrap_or_else(|| serde_json::json!({}));
        let out = PluginV2Runner::call_method_sync(
            js_code,
            manifest,
            initial_state,
            &self.http_config,
            self.js_timeout,
            op_timeout,
            cancel_flag,
            &["search"],
            &[serde_json::json!({
                "keyword": keyword,
                "page": page.max(1),
                "filters": filters_val,
            })],
        )?;
        Ok(SourceCallOutput {
            data: parse_v2_video_items(&out.data, &manifest.base_url),
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }

    pub(super) fn fetch_home_v2_sync(
        &self,
        manifest: &PluginV2Manifest,
        js_code: &str,
        initial_state: SourceRuntimeState,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<PluginHomeSectionDto<OnlineVideoSummary>>>, SourceCallError>
    {
        let out = PluginV2Runner::call_method_sync(
            js_code,
            manifest,
            initial_state,
            &self.http_config,
            self.js_timeout,
            op_timeout,
            cancel_flag,
            &["getHome"],
            &[],
        )?;
        let sections = parse_home_sections(&out.data, |items| {
            parse_v2_video_items(items, &manifest.base_url)
        });
        Ok(SourceCallOutput {
            data: sections,
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn browse_v2_sync(
        &self,
        manifest: &PluginV2Manifest,
        js_code: &str,
        initial_state: SourceRuntimeState,
        category_id: Option<&str>,
        page: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<VideoBrowseOutput>, SourceCallError> {
        let page_num = page.max(1);
        let cat = category_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| manifest.explore_categories.first().map(|c| c.id.as_str()));

        let out = PluginV2Runner::call_any_method_sync(
            js_code,
            manifest,
            initial_state,
            &self.http_config,
            self.js_timeout,
            op_timeout,
            cancel_flag,
            &[&["browse"], &["explore"]],
            &[serde_json::json!({
                "categoryId": cat,
                "page": page_num,
            })],
        )?;

        let items = parse_v2_video_items(&out.data, &manifest.base_url);
        let obj = out.data.as_object();
        let total = obj.and_then(|o| o.get("total")).and_then(|v| v.as_u64());
        let page_count = obj
            .and_then(|o| o.get("pageCount").or_else(|| o.get("page_count")))
            .and_then(|v| v.as_u64())
            .map(|n| n as u32);

        Ok(SourceCallOutput {
            data: VideoBrowseOutput {
                items,
                total,
                page: page_num,
                page_count,
            },
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn fetch_detail_v2_sync(
        &self,
        manifest: &PluginV2Manifest,
        js_code: &str,
        initial_state: SourceRuntimeState,
        video_id: Option<&str>,
        detail_url: Option<&str>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineVideoDetail>, SourceCallError> {
        let out = PluginV2Runner::call_method_sync(
            js_code,
            manifest,
            initial_state,
            &self.http_config,
            self.js_timeout,
            op_timeout,
            cancel_flag,
            &["getDetail"],
            &[serde_json::json!({
                "vodId": video_id,
                "id": video_id,
                "detailUrl": detail_url,
            })],
        )?;

        let obj = out.data.as_object().ok_or_else(|| {
            SourceCallError::new(
                "getDetail 未返回有效的影视详情对象",
                out.diagnostics.clone(),
            )
        })?;
        let base = detail_url
            .filter(|u| is_http_url(u))
            .unwrap_or(&manifest.base_url);
        let id = val_str(obj, &["id", "vodId", "vod_id"])
            .or_else(|| video_id.map(ToString::to_string))
            .unwrap_or_default();
        let title = val_str(obj, &["title", "name"])
            .ok_or_else(|| SourceCallError::new("影视详情缺少 title", out.diagnostics.clone()))?;
        let cover_url =
            val_str(obj, &["coverUrl", "cover_url"]).map(|u| resolve_relative_url(&u, base));

        let mut play_groups = Vec::new();
        if let Some(groups_arr) = obj
            .get("playGroups")
            .or_else(|| obj.get("play_groups"))
            .and_then(|v| v.as_array())
        {
            for g in groups_arr {
                let Some(g_obj) = g.as_object() else {
                    continue;
                };
                let g_name =
                    val_str(g_obj, &["name", "title"]).unwrap_or_else(|| "默认线路".into());
                let mut episodes = Vec::new();
                if let Some(eps_arr) = g_obj.get("episodes").and_then(|v| v.as_array()) {
                    for ep in eps_arr {
                        let Some(ep_obj) = ep.as_object() else {
                            continue;
                        };
                        let ep_name = val_str(ep_obj, &["name", "title"])
                            .unwrap_or_else(|| format!("第{}集", episodes.len() + 1));
                        let Some(raw_play) = val_str(ep_obj, &["playUrl", "play_url", "url"])
                        else {
                            continue;
                        };
                        episodes.push(OnlineVideoEpisode {
                            index: episodes.len(),
                            name: ep_name,
                            play_url: resolve_relative_url(&raw_play, base),
                        });
                    }
                }
                if !episodes.is_empty() {
                    play_groups.push(OnlineVideoPlayGroup {
                        name: g_name,
                        episodes,
                    });
                }
            }
        }

        Ok(SourceCallOutput {
            data: OnlineVideoDetail {
                id,
                title,
                cover_url,
                proxy_cover_url: None,
                cover_aspect: val_str(obj, &["coverAspect", "cover_aspect"])
                    .as_deref()
                    .and_then(normalize_cover_aspect)
                    .or_else(|| manifest.cover_aspect.clone()),
                intro: val_str(obj, &["intro", "description"]),
                year: val_str(obj, &["year"]),
                area: val_str(obj, &["area"]),
                actors: val_str(obj, &["actors"]),
                director: val_str(obj, &["director"]),
                remarks: val_str(obj, &["remarks"]),
                play_groups,
            },
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_play_v2_sync(
        &self,
        source: &VideoSourceSpec,
        manifest: &PluginV2Manifest,
        js_code: &str,
        initial_state: SourceRuntimeState,
        play_url: &str,
        group_name: Option<&str>,
        quality: Option<&str>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineVideoPlayResult>, SourceCallError> {
        let base_url = source.effective_source_url();
        let effective_media_headers = source.build_media_headers(base_url, None);
        let headers_applied = !build_sanitized_headers(&effective_media_headers).is_empty();
        let resolved_input = resolve_relative_url(play_url.trim(), base_url);

        if !manifest.has_stream {
            let clean_stream =
                resolve_literal_http_url(&resolved_input, Some(base_url)).map_err(|_| {
                    SourceCallError::new("未能解析出有效的 HTTP(S) 视频流地址", Default::default())
                })?;
            let stype = infer_stream_type(&clean_stream).to_string();
            return Ok(SourceCallOutput {
                data: OnlineVideoPlayResult {
                    stream_url: clean_stream,
                    proxy_stream_url: String::new(),
                    stream_type: stype,
                    headers_applied,
                    quality: None,
                    qualities: Vec::new(),
                    subtitles: Vec::new(),
                },
                state: initial_state,
                diagnostics: Default::default(),
            });
        }

        let clean_quality = quality.map(str::trim).filter(|s| !s.is_empty());

        let out = PluginV2Runner::call_any_method_sync(
            js_code,
            manifest,
            initial_state,
            &self.http_config,
            self.js_timeout,
            op_timeout,
            cancel_flag,
            &[&["getPlayInfo"], &["getStream"]],
            &[serde_json::json!({
                "playUrl": resolved_input,
                "url": resolved_input,
                "groupName": group_name,
                "quality": clean_quality,
            })],
        )?;

        let (raw_stream, stype_opt, active_quality, qualities, subtitles) = match &out.data {
            serde_json::Value::String(s) => {
                (s.trim().to_string(), None, None, Vec::new(), Vec::new())
            }
            serde_json::Value::Object(obj) => {
                let u = val_str(obj, &["streamUrl", "stream_url", "url"]).unwrap_or_default();
                let st = val_str(obj, &["streamType", "stream_type", "format"]);
                let q = val_str(obj, &["quality", "currentQuality", "current_quality", "qn"]);
                let quals = parse_v2_video_qualities(obj.get("qualities"));
                let subs = obj
                    .get("subtitles")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| {
                                let so = item.as_object()?;
                                let sub_url = val_str(so, &["url"])?;
                                Some(OnlineVideoSubtitle {
                                    label: val_str(so, &["label", "name"])
                                        .unwrap_or_else(|| "字幕".into()),
                                    lang: val_str(so, &["lang"]),
                                    url: resolve_relative_url(&sub_url, base_url),
                                    proxy_url: None,
                                })
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                (u, st, q, quals, subs)
            }
            _ => (String::new(), None, None, Vec::new(), Vec::new()),
        };

        let final_stream = resolve_literal_http_url(&raw_stream, Some(base_url)).map_err(|_| {
            SourceCallError::new(
                "未能解析出有效的 HTTP(S) 视频流地址",
                out.diagnostics.clone(),
            )
        })?;
        let stream_type = stype_opt.unwrap_or_else(|| infer_stream_type(&final_stream).to_string());

        Ok(SourceCallOutput {
            data: OnlineVideoPlayResult {
                stream_url: final_stream,
                proxy_stream_url: String::new(),
                stream_type,
                headers_applied,
                quality: active_quality,
                qualities,
                subtitles,
            },
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }
}

fn parse_v2_video_qualities(raw: Option<&serde_json::Value>) -> Vec<OnlineVideoQualityOption> {
    let Some(arr) = raw.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in arr.iter().take(16) {
        let parsed = match item {
            serde_json::Value::String(s) => {
                let id = s.trim().to_string();
                (!id.is_empty()).then(|| OnlineVideoQualityOption {
                    label: id.clone(),
                    id,
                })
            }
            serde_json::Value::Number(n) => {
                let id = n.to_string();
                Some(OnlineVideoQualityOption {
                    label: id.clone(),
                    id,
                })
            }
            serde_json::Value::Object(obj) => {
                val_str(obj, &["id", "value", "qn", "quality"]).map(|id| {
                    let label = val_str(obj, &["label", "name", "title", "description"])
                        .unwrap_or_else(|| id.clone());
                    OnlineVideoQualityOption { id, label }
                })
            }
            _ => None,
        };
        if let Some(opt) = parsed
            && seen.insert(opt.id.clone())
        {
            out.push(opt);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use xmedia_source::crud::SourceSpecAdapter;
    use xmedia_source::plugin_v2::inspect_js_plugin_manifest;

    #[test]
    fn v2_video_engine_propagates_manifest_section_item_and_detail_cover_aspect() {
        let js = r#"
export default definePlugin({
  id: "aspect-demo",
  name: "Aspect Demo",
  domain: "video",
  baseUrl: "https://example.com",
  coverAspect: "16:9",
  search() {
    return [
      { vodId: "v1", title: "UGC Video", detailUrl: "https://example.com/v1" },
      { vodId: "ss1", title: "Bangumi", detailUrl: "https://example.com/ss1", coverAspect: "3:4" },
      { vodId: "v2", title: "Bad Aspect", detailUrl: "https://example.com/v2", coverAspect: "99:1" }
    ];
  },
  getHome() {
    return [
      { id: "rcmd", title: "Recommended", style: "banner", items: [{ vodId: "v1", title: "UGC" }] },
      { id: "bgm", title: "Bangumi", style: "scroller", coverAspect: "3:4", items: [{ vodId: "ss1", title: "Bgm", coverAspect: "3:4" }] }
    ];
  },
  getDetail(ctx, { vodId }) {
    if (vodId === "ss1") {
      return { id: "ss1", title: "Bangumi", coverAspect: "3:4", playGroups: [] };
    }
    return { id: "v1", title: "UGC Video", playGroups: [] };
  }
});
"#;
        let manifest = inspect_js_plugin_manifest(js).expect("manifest");
        assert_eq!(manifest.cover_aspect.as_deref(), Some("16:9"));

        let spec = VideoSourceSpec::parse_single(js).expect("spec");
        assert_eq!(spec.summary_meta().cover_aspect.as_deref(), Some("16:9"));

        let engine = VideoSourceEngine::new(Default::default(), Duration::from_secs(5));
        let cancel = Arc::new(AtomicBool::new(false));
        let timeout = Duration::from_secs(5);

        let search = engine
            .search_v2_sync(
                &manifest,
                js,
                SourceRuntimeState::default(),
                "test",
                1,
                None,
                timeout,
                cancel.clone(),
            )
            .expect("search");
        assert_eq!(search.data.len(), 3);
        assert_eq!(search.data[0].cover_aspect, None);
        assert_eq!(search.data[1].cover_aspect.as_deref(), Some("3:4"));
        assert_eq!(search.data[2].cover_aspect, None);

        let home = engine
            .fetch_home_v2_sync(
                &manifest,
                js,
                SourceRuntimeState::default(),
                timeout,
                cancel.clone(),
            )
            .expect("home");
        assert_eq!(home.data.len(), 2);
        assert_eq!(home.data[0].cover_aspect, None);
        assert_eq!(home.data[1].cover_aspect.as_deref(), Some("3:4"));
        assert_eq!(home.data[1].items[0].cover_aspect.as_deref(), Some("3:4"));

        let ugc_detail = engine
            .fetch_detail_v2_sync(
                &manifest,
                js,
                SourceRuntimeState::default(),
                Some("v1"),
                None,
                timeout,
                cancel.clone(),
            )
            .expect("ugc detail");
        assert_eq!(ugc_detail.data.cover_aspect.as_deref(), Some("16:9"));

        let pgc_detail = engine
            .fetch_detail_v2_sync(
                &manifest,
                js,
                SourceRuntimeState::default(),
                Some("ss1"),
                None,
                timeout,
                cancel,
            )
            .expect("pgc detail");
        assert_eq!(pgc_detail.data.cover_aspect.as_deref(), Some("3:4"));
    }

    #[test]
    fn v2_video_engine_passes_and_parses_stream_qualities() {
        let js = r#"
export default definePlugin({
  id: "quality-demo",
  name: "Quality Demo",
  domain: "video",
  baseUrl: "https://example.com",
  getDetail() {
    return { id: "v1", title: "Demo", playGroups: [] };
  },
  getPlayInfo(ctx, { playUrl, quality }) {
    const q = quality || "720p";
    return {
      streamUrl: `${playUrl}?q=${encodeURIComponent(q)}`,
      streamType: "mp4",
      quality: q,
      qualities: [
        { id: "1080p", label: "1080P 高清" },
        { id: "720p", label: "720P 高清" },
        { id: "720p", label: "Duplicate" },
        { id: "480p", label: "480P 清晰" }
      ]
    };
  }
});
"#;
        let manifest = inspect_js_plugin_manifest(js).expect("manifest");
        let spec = VideoSourceSpec::parse_single(js).expect("spec");
        let engine = VideoSourceEngine::new(Default::default(), Duration::from_secs(5));
        let cancel = Arc::new(AtomicBool::new(false));
        let timeout = Duration::from_secs(5);

        let default_play = engine
            .resolve_play_v2_sync(
                &spec,
                &manifest,
                js,
                SourceRuntimeState::default(),
                "https://example.com/watch/1",
                None,
                None,
                timeout,
                cancel.clone(),
            )
            .expect("default play");
        assert_eq!(default_play.data.quality.as_deref(), Some("720p"));
        assert!(default_play.data.stream_url.ends_with("?q=720p"));
        assert_eq!(default_play.data.qualities.len(), 3);
        assert_eq!(default_play.data.qualities[0].id, "1080p");
        assert_eq!(default_play.data.qualities[0].label, "1080P 高清");

        let hd_play = engine
            .resolve_play_v2_sync(
                &spec,
                &manifest,
                js,
                SourceRuntimeState::default(),
                "https://example.com/watch/1",
                None,
                Some("1080p"),
                timeout,
                cancel,
            )
            .expect("1080p play");
        assert_eq!(hd_play.data.quality.as_deref(), Some("1080p"));
        assert!(hd_play.data.stream_url.ends_with("?q=1080p"));
    }
}
