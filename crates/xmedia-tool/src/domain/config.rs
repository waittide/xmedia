use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use xmedia_core::domain::error::{DomainError, DomainResult};
pub use xmedia_scraper::config::{
    DEFAULT_SCRAPE_CACHE_TTL_MS, FieldGroupPriorities, ProviderConfigOverride, ProviderCredentials,
    ScraperPriorities, ScraperSettings, default_scrape_cache_ttl_ms, default_scrape_locale,
};

use crate::domain::workspace::{ManagedRoot, RootId};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameTemplates {
    pub book: String,
    pub comic: String,
    pub music: String,
    pub video_movie: String,
    pub video_episode: String,
}

impl Default for RenameTemplates {
    fn default() -> Self {
        Self {
            book:
                "{author}/{series}/{subseries}/<Vol.{volume:2} >{title} ({year})/{title} - {author}"
                    .to_string(),
            comic: "{series}/{series} <Vol.{volume:2}> <Ch.{number:2}> {title}".to_string(),
            music: "{album_artist}/{album} ({year})/{track:2} - {title}".to_string(),
            video_movie: "{title} ({year})/{title} ({year})".to_string(),
            video_episode:
                "{show} ({year})/Season {season:2}/{show} - S{season:2}E{episode:2} - {title}"
                    .to_string(),
        }
    }
}

impl RenameTemplates {
    /// Upgrades untouched v1 flat default templates to v2 `{var:N}` + Jellyfin folder hierarchy defaults.
    pub(in crate::domain) fn upgrade_legacy_defaults(&mut self) -> bool {
        let mut changed = false;
        if self.book == "{author} - {title}" {
            self.book =
                "{author}/{series}/{subseries}/<Vol.{volume:2} >{title} ({year})/{title} - {author}"
                    .to_string();
            changed = true;
        }
        if self.comic == "{series} - #{number} {title}"
            || self.comic == "{series} - #{number:2} {title}"
        {
            self.comic = "{series}/{series} <Vol.{volume:2}> <Ch.{number:2}> {title}".to_string();
            changed = true;
        }
        if self.music == "{track} - {artist} - {title}"
            || self.music == "{track:2} - {artist} - {title}"
        {
            self.music = "{album_artist}/{album} ({year})/{track:2} - {title}".to_string();
            changed = true;
        }
        if self.video_movie == "{title} ({year})" {
            self.video_movie = "{title} ({year})/{title} ({year})".to_string();
            changed = true;
        }
        if self.video_episode == "{show} - S{season:2}E{episode:2} - {title}" {
            self.video_episode =
                "{show} ({year})/Season {season:2}/{show} - S{season:2}E{episode:2} - {title}"
                    .to_string();
            changed = true;
        }
        changed
    }
}

fn default_true() -> bool {
    true
}

/// Watch Folder / Inbox import configuration (Paperless-ngx / Calibre / TRaSH style).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub inbox_path: Option<String>,
    #[serde(default)]
    pub target_root_id: Option<RootId>,
    /// Prefer same-filesystem hardlink (preserves PT seeding with zero extra disk usage).
    #[serde(default = "default_true")]
    pub use_hardlink: bool,
    /// Delete source file in inbox after import (falls back to atomic rename when same-fs).
    #[serde(default)]
    pub delete_source: bool,
    /// Automatically run scrape & metadata write after importing into target root.
    #[serde(default)]
    pub auto_scrape: bool,
    /// Organize imported & scraped files according to rename templates.
    #[serde(default = "default_true")]
    pub organize_by_template: bool,
}

impl Default for InboxConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            inbox_path: None,
            target_root_id: None,
            use_hardlink: true,
            delete_source: false,
            auto_scrape: false,
            organize_by_template: true,
        }
    }
}

/// Optional webhook linking `xmedia-tool` to the main `xmedia` server for instant library rescan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XmediaWebhookConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default = "default_true")]
    pub notify_on_rename: bool,
    #[serde(default = "default_true")]
    pub notify_on_scrape: bool,
    #[serde(default = "default_true")]
    pub notify_on_inbox: bool,
}

impl Default for XmediaWebhookConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: String::new(),
            api_key: None,
            notify_on_rename: true,
            notify_on_scrape: true,
            notify_on_inbox: true,
        }
    }
}

/// Persistent configuration aggregate for `xmedia-tool`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSettings {
    #[serde(default)]
    pub roots: Vec<ManagedRoot>,
    #[serde(default)]
    pub credentials: ProviderCredentials,
    #[serde(default)]
    pub rename_templates: RenameTemplates,
    #[serde(default)]
    pub scraper_priorities: ScraperPriorities,
    #[serde(default)]
    pub field_group_priorities: FieldGroupPriorities,
    #[serde(default)]
    pub provider_configs: BTreeMap<String, ProviderConfigOverride>,
    #[serde(default = "default_scrape_locale")]
    pub default_scrape_locale: String,
    /// Metadata cache TTL in milliseconds (`0` disables caching).
    #[serde(default = "default_scrape_cache_ttl_ms")]
    pub scrape_cache_ttl_ms: u64,
    #[serde(default)]
    pub inbox: InboxConfig,
    #[serde(default)]
    pub xmedia_webhook: XmediaWebhookConfig,
}

impl Default for ToolSettings {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            credentials: ProviderCredentials::default(),
            rename_templates: RenameTemplates::default(),
            scraper_priorities: ScraperPriorities::default(),
            field_group_priorities: FieldGroupPriorities::default(),
            provider_configs: BTreeMap::new(),
            default_scrape_locale: default_scrape_locale(),
            scrape_cache_ttl_ms: default_scrape_cache_ttl_ms(),
            inbox: InboxConfig::default(),
            xmedia_webhook: XmediaWebhookConfig::default(),
        }
    }
}

impl ToolSettings {
    /// Projects scraper-specific fields into a shared `ScraperSettings` for `ScraperEngine`.
    pub fn to_scraper_settings(&self) -> ScraperSettings {
        ScraperSettings {
            credentials: self.credentials.clone(),
            scraper_priorities: self.scraper_priorities.clone(),
            field_group_priorities: self.field_group_priorities.clone(),
            provider_configs: self.provider_configs.clone(),
            default_scrape_locale: self.default_scrape_locale.clone(),
            scrape_cache_ttl_ms: self.scrape_cache_ttl_ms,
        }
    }

    pub fn upgrade_legacy_defaults(&mut self) -> bool {
        let tpl = self.rename_templates.upgrade_legacy_defaults();
        let prio = self.scraper_priorities.upgrade_legacy_defaults();
        tpl || prio
    }

    pub fn find_root(&self, root_id: RootId) -> DomainResult<&ManagedRoot> {
        self.roots
            .iter()
            .find(|r| r.id == root_id)
            .ok_or_else(|| DomainError::NotFound(format!("root '{root_id}' not found")))
    }

    pub fn set_provider_overrides(&mut self, cfgs: BTreeMap<String, ProviderConfigOverride>) {
        for (provider_id, raw_cfg) in cfgs {
            let id = provider_id.trim().to_string();
            if id.is_empty() {
                continue;
            }
            let normalized = raw_cfg.normalized();
            if normalized.is_empty() {
                self.provider_configs.remove(&id);
            } else {
                self.provider_configs.insert(id, normalized);
            }
        }
    }

    pub fn is_provider_enabled(&self, provider_id: &str) -> bool {
        self.to_scraper_settings().is_provider_enabled(provider_id)
    }

    pub fn credentials_for_provider(&self, provider_id: &str) -> ProviderCredentials {
        self.to_scraper_settings()
            .credentials_for_provider(provider_id)
    }

    pub fn locale_for_provider(&self, provider_id: &str, fallback_locale: &str) -> String {
        self.to_scraper_settings()
            .locale_for_provider(provider_id, fallback_locale)
    }
}
