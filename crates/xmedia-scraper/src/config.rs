use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use xmedia_core::domain::library::MediaKind;

/// Default scrape metadata cache TTL: 7 days in milliseconds (604,800,000 ms).
pub const DEFAULT_SCRAPE_CACHE_TTL_MS: u64 = 7 * 24 * 3_600_000;

pub fn default_scrape_cache_ttl_ms() -> u64 {
    DEFAULT_SCRAPE_CACHE_TTL_MS
}

pub fn default_scrape_locale() -> String {
    "zh-CN".to_string()
}

pub fn is_adult_provider_id(provider_id: &str) -> bool {
    matches!(provider_id, "nhentai" | "hanime1")
}

pub fn is_webnovel_serial_only_provider(id: &str) -> bool {
    matches!(
        id,
        "qidian" | "fanqie" | "qimao" | "17k" | "ciweimao" | "sfacg" | "faloo" | "jjwxc"
    )
}

/// Masks a secret string for safe display in API DTOs (keeps prefix/suffix hints only).
pub fn mask_secret(raw: Option<&str>) -> Option<String> {
    let val = raw.map(str::trim).filter(|s| !s.is_empty())?;
    let chars: Vec<char> = val.chars().collect();
    if chars.len() <= 6 {
        return Some("••••••".to_string());
    }
    let head: String = chars.iter().take(3).collect();
    let tail: String = chars.iter().rev().take(3).rev().collect();
    Some(format!("{head}••••{tail}"))
}

/// Credentials and network options passed to pluggable scraper providers.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderCredentials {
    #[serde(default)]
    pub tmdb_api_key: Option<String>,
    #[serde(default)]
    pub bangumi_access_token: Option<String>,
    #[serde(default)]
    pub http_proxy: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    /// Optional per-request timeout in seconds (clamped to 5..=120; default 20).
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    /// Opt-in gate for adult/R18 metadata scrapers (e.g. nhentai, Hanime1). Default: false.
    #[serde(default)]
    pub enable_adult_scrapers: bool,
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
}

impl ProviderCredentials {
    pub fn has_tmdb_key(&self) -> bool {
        self.tmdb_api_key
            .as_deref()
            .is_some_and(|k| !k.trim().is_empty())
    }

    pub fn adult_scrapers_enabled(&self) -> bool {
        self.enable_adult_scrapers
    }

    pub fn get_extra(&self, key: &str) -> Option<&str> {
        self.extra
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.trim().is_empty())
    }
}

/// Per-scraper independent configuration overrides (enable/disable + network/locale overrides).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ProviderConfigOverride {
    /// Explicit enable/disable switch (`None` uses default: adult scrapers false, others true).
    #[serde(default)]
    pub enabled: Option<bool>,
    /// Independent HTTP/SOCKS5 proxy override (empty inherits global proxy).
    #[serde(default)]
    pub http_proxy: Option<String>,
    /// Independent scrape locale override (empty inherits global default locale).
    #[serde(default)]
    pub locale: Option<String>,
    /// Independent request timeout in seconds (empty inherits default 20s).
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    /// Independent User-Agent header override.
    #[serde(default)]
    pub user_agent: Option<String>,
}

impl ProviderConfigOverride {
    pub fn normalized(mut self) -> Self {
        let trim_opt = |opt: Option<String>| {
            opt.and_then(|s| {
                let t = s.trim();
                (!t.is_empty()).then(|| t.to_string())
            })
        };
        self.http_proxy = trim_opt(self.http_proxy);
        self.locale = trim_opt(self.locale);
        self.user_agent = trim_opt(self.user_agent);
        self.timeout_secs = self
            .timeout_secs
            .filter(|&v| v > 0)
            .map(|v| v.clamp(5, 120));
        self
    }

    pub fn is_empty(&self) -> bool {
        self.enabled.is_none()
            && self.http_proxy.is_none()
            && self.locale.is_none()
            && self.timeout_secs.is_none()
            && self.user_agent.is_none()
    }
}

/// Ordered provider IDs per media domain for priority waterfall merging.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScraperPriorities {
    #[serde(default = "default_book_priority")]
    pub book: Vec<String>,
    #[serde(default = "default_comic_priority")]
    pub comic: Vec<String>,
    #[serde(default = "default_music_priority")]
    pub music: Vec<String>,
    #[serde(default = "default_video_priority")]
    pub video: Vec<String>,
}

pub fn default_book_priority() -> Vec<String> {
    vec![
        "douban".to_string(),
        "neodb".to_string(),
        "xinhua".to_string(),
        "qidian".to_string(),
        "fanqie".to_string(),
        "qimao".to_string(),
        "17k".to_string(),
        "ciweimao".to_string(),
        "sfacg".to_string(),
        "faloo".to_string(),
        "jjwxc".to_string(),
        "bangumi".to_string(),
        "anilist".to_string(),
        "openlibrary".to_string(),
    ]
}

pub fn default_comic_priority() -> Vec<String> {
    vec![
        "bangumi".to_string(),
        "douban".to_string(),
        "neodb".to_string(),
        "anilist".to_string(),
        "mangadex".to_string(),
        "nhentai".to_string(),
    ]
}

pub fn default_music_priority() -> Vec<String> {
    vec![
        "qq".to_string(),
        "netease".to_string(),
        "kugou".to_string(),
        "kuwo".to_string(),
        "migu".to_string(),
        "taihe".to_string(),
        "qishui".to_string(),
        "itunes".to_string(),
        "bangumi".to_string(),
        "musicbrainz".to_string(),
        "lrclib".to_string(),
    ]
}

pub fn default_video_priority() -> Vec<String> {
    vec![
        "tmdb".to_string(),
        "bangumi".to_string(),
        "hanime1".to_string(),
    ]
}

impl Default for ScraperPriorities {
    fn default() -> Self {
        Self {
            book: default_book_priority(),
            comic: default_comic_priority(),
            music: default_music_priority(),
            video: default_video_priority(),
        }
    }
}

impl ScraperPriorities {
    /// Upgrades untouched legacy priority lists so newly added providers appear automatically.
    pub fn upgrade_legacy_defaults(&mut self) -> bool {
        let mut changed = false;
        if self.book == ["bangumi", "openlibrary"]
            || self.book
                == [
                    "qidian",
                    "fanqie",
                    "qimao",
                    "17k",
                    "ciweimao",
                    "sfacg",
                    "faloo",
                    "jjwxc",
                    "bangumi",
                    "openlibrary",
                ]
        {
            self.book = default_book_priority();
            changed = true;
        }
        if self.comic == ["bangumi"] {
            self.comic = default_comic_priority();
            changed = true;
        }
        if self.music == ["itunes", "musicbrainz", "lrclib"]
            || self.music == ["musicbrainz", "lrclib"]
            || self.music
                == [
                    "qq",
                    "netease",
                    "kugou",
                    "kuwo",
                    "itunes",
                    "musicbrainz",
                    "lrclib",
                ]
        {
            self.music = default_music_priority();
            changed = true;
        }
        changed
    }

    pub fn order_for(&self, kind: MediaKind) -> &[String] {
        match kind {
            MediaKind::Book => &self.book,
            MediaKind::Comic => &self.comic,
            MediaKind::Music => &self.music,
            MediaKind::Video => &self.video,
        }
    }
}

/// Optional Universal-Scraper style per-domain field-group provider priority overrides.
///
/// Keys: domain (`"book" | "comic" | "music" | "video"`) -> field group
/// (`"basic" | "summary" | "tags" | "lyrics" | "artwork"`) -> ordered provider IDs.
/// Any omitted domain/group falls back to `ScraperPriorities`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FieldGroupPriorities {
    #[serde(default)]
    pub book: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub comic: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub music: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub video: BTreeMap<String, Vec<String>>,
}

impl FieldGroupPriorities {
    pub fn groups_for(&self, kind: MediaKind) -> &BTreeMap<String, Vec<String>> {
        match kind {
            MediaKind::Book => &self.book,
            MediaKind::Comic => &self.comic,
            MediaKind::Music => &self.music,
            MediaKind::Video => &self.video,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.book.is_empty()
            && self.comic.is_empty()
            && self.music.is_empty()
            && self.video.is_empty()
    }
}

/// Self-contained scraper settings aggregate reusable by both `xmedia-server` and `xmedia-tool`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScraperSettings {
    #[serde(default)]
    pub credentials: ProviderCredentials,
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
}

impl Default for ScraperSettings {
    fn default() -> Self {
        Self {
            credentials: ProviderCredentials::default(),
            scraper_priorities: ScraperPriorities::default(),
            field_group_priorities: FieldGroupPriorities::default(),
            provider_configs: BTreeMap::new(),
            default_scrape_locale: default_scrape_locale(),
            scrape_cache_ttl_ms: default_scrape_cache_ttl_ms(),
        }
    }
}

impl ScraperSettings {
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
        if let Some(enabled) = self
            .provider_configs
            .get(provider_id)
            .and_then(|cfg| cfg.enabled)
        {
            return enabled;
        }
        if is_adult_provider_id(provider_id) {
            return self.credentials.enable_adult_scrapers;
        }
        true
    }

    pub fn credentials_for_provider(&self, provider_id: &str) -> ProviderCredentials {
        let mut creds = self.credentials.clone();
        if is_adult_provider_id(provider_id) && self.is_provider_enabled(provider_id) {
            creds.enable_adult_scrapers = true;
        }
        if let Some(cfg) = self.provider_configs.get(provider_id) {
            if let Some(ref proxy) = cfg.http_proxy
                && !proxy.trim().is_empty()
            {
                creds.http_proxy = Some(proxy.trim().to_string());
            }
            if let Some(ref ua) = cfg.user_agent
                && !ua.trim().is_empty()
            {
                creds.user_agent = Some(ua.trim().to_string());
            }
            if let Some(secs) = cfg.timeout_secs {
                creds.timeout_secs = Some(secs.clamp(5, 120));
            }
        }
        creds
    }

    pub fn locale_for_provider(&self, provider_id: &str, fallback_locale: &str) -> String {
        if let Some(loc) = self
            .provider_configs
            .get(provider_id)
            .and_then(|cfg| cfg.locale.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return loc.to_string();
        }
        fallback_locale.to_string()
    }

    pub fn to_public_dto(&self) -> PublicScraperSettingsDto {
        PublicScraperSettingsDto {
            has_tmdb_api_key: self.credentials.has_tmdb_key(),
            tmdb_api_key_masked: mask_secret(self.credentials.tmdb_api_key.as_deref()),
            has_bangumi_token: self
                .credentials
                .bangumi_access_token
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            bangumi_token_masked: mask_secret(self.credentials.bangumi_access_token.as_deref()),
            has_qishui_cookie: self.credentials.get_extra("qishui_cookie").is_some(),
            qishui_cookie_masked: mask_secret(self.credentials.get_extra("qishui_cookie")),
            http_proxy: self.credentials.http_proxy.clone(),
            enable_adult_scrapers: self.credentials.enable_adult_scrapers,
            scraper_priorities: self.scraper_priorities.clone(),
            field_group_priorities: self.field_group_priorities.clone(),
            provider_configs: self.provider_configs.clone(),
            default_scrape_locale: self.default_scrape_locale.clone(),
            scrape_cache_ttl_ms: self.scrape_cache_ttl_ms,
        }
    }

    pub fn apply_update(&mut self, input: UpdateScraperSettingsInput) {
        if let Some(raw) = input.tmdb_api_key {
            let t = raw.trim().to_string();
            self.credentials.tmdb_api_key = (!t.is_empty()).then_some(t);
        }
        if let Some(raw) = input.bangumi_access_token {
            let t = raw.trim().to_string();
            self.credentials.bangumi_access_token = (!t.is_empty()).then_some(t);
        }
        if let Some(raw) = input.qishui_cookie {
            let t = raw.trim().to_string();
            if t.is_empty() {
                self.credentials.extra.remove("qishui_cookie");
            } else {
                self.credentials
                    .extra
                    .insert("qishui_cookie".to_string(), t);
            }
        }
        if let Some(raw) = input.http_proxy {
            let t = raw.trim().to_string();
            self.credentials.http_proxy = (!t.is_empty()).then_some(t);
        }
        if let Some(adult) = input.enable_adult_scrapers {
            self.credentials.enable_adult_scrapers = adult;
        }
        if let Some(prios) = input.scraper_priorities {
            self.scraper_priorities = prios;
        }
        if let Some(fg_prios) = input.field_group_priorities {
            self.field_group_priorities = fg_prios;
        }
        if let Some(cfgs) = input.provider_configs {
            self.set_provider_overrides(cfgs);
        }
        if let Some(loc) = input.default_scrape_locale {
            let t = loc.trim();
            if !t.is_empty() {
                self.default_scrape_locale = t.to_string();
            }
        }
        if let Some(ttl) = input.scrape_cache_ttl_ms {
            self.scrape_cache_ttl_ms = ttl;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicScraperSettingsDto {
    pub has_tmdb_api_key: bool,
    pub tmdb_api_key_masked: Option<String>,
    pub has_bangumi_token: bool,
    pub bangumi_token_masked: Option<String>,
    pub has_qishui_cookie: bool,
    pub qishui_cookie_masked: Option<String>,
    pub http_proxy: Option<String>,
    pub enable_adult_scrapers: bool,
    pub scraper_priorities: ScraperPriorities,
    #[serde(default)]
    pub field_group_priorities: FieldGroupPriorities,
    pub provider_configs: BTreeMap<String, ProviderConfigOverride>,
    pub default_scrape_locale: String,
    pub scrape_cache_ttl_ms: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UpdateScraperSettingsInput {
    pub tmdb_api_key: Option<String>,
    pub bangumi_access_token: Option<String>,
    pub qishui_cookie: Option<String>,
    pub http_proxy: Option<String>,
    pub enable_adult_scrapers: Option<bool>,
    pub scraper_priorities: Option<ScraperPriorities>,
    pub field_group_priorities: Option<FieldGroupPriorities>,
    pub provider_configs: Option<BTreeMap<String, ProviderConfigOverride>>,
    pub default_scrape_locale: Option<String>,
    pub scrape_cache_ttl_ms: Option<u64>,
}
