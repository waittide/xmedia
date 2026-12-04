pub mod interactions;
pub mod runtime;
pub mod schema;
#[cfg(test)]
mod tests;

pub use interactions::{
    MAX_DANMAKU_ITEMS, MAX_DANMAKU_XML_DECOMPRESSED_BYTES, OnlineCommentsResponseDto,
    OnlineDanmakuResponseDto, PluginCommentItem, PluginCommentsPage, PluginDanmakuCandidate,
    PluginDanmakuItem, PluginDanmakuResult, decompress_bounded, execute_plugin_comments,
    execute_plugin_danmaku, normalize_danmaku_color_str, normalize_danmaku_color_value,
    normalize_danmaku_mode_value, parse_bilibili_xml_danmaku, parse_plugin_comments_page,
    parse_plugin_danmaku_candidates, parse_plugin_danmaku_result, rewrite_comment_avatars,
};
pub use runtime::{
    MAX_JS_PLUGIN_SOURCE_BYTES, PluginV2AuthExecResult, PluginV2Runner, build_effective_settings,
    inspect_js_plugin_manifest, inspect_js_plugin_manifest_async, is_js_plugin_source,
};
pub use schema::{
    PluginAuthActionRequest, PluginAuthActionResponseDto, PluginAuthCapsDto,
    PluginExploreCategoryDto, PluginFilterFieldDto, PluginHomeSectionDto, PluginProfileDto,
    PluginResolvedUrlDto, PluginResolvedUrlPayload, PluginSettingFieldDto, PluginSettingOptionDto,
    PluginV2Manifest, UpdatePluginSettingsRequest, collect_login_hidden_setting_keys,
    flatten_setting_leaf_fields, normalize_cover_aspect, parse_home_sections,
};
