use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock};

use jiff::Timestamp;
use reqwest::header::{ACCEPT, USER_AGENT};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::warn;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::preferences::DEFAULT_PLUGIN_REPO_URL;
use xmedia_core::domain::scrape_state::ScraperPluginRecord;
use xmedia_scraper::{
    BUILTIN_SCRAPERS, BuiltinScraperSpec, JsScraperManifest, JsScraperProvider,
    MAX_SCRAPER_SCRIPT_BYTES, ScrapeTargetKind, ScraperProviderPort, find_builtin_scraper,
    inspect_js_scraper_manifest, is_adult_provider_id, is_webnovel_serial_only_provider,
};
use xmedia_source::crud::repo_market::is_newer_version;
use xmedia_source::http::{
    DEFAULT_WEBVIEW_UA, get_or_build_async_client, resolve_relative_url, validate_target_url_async,
};

use super::ServerScraperService;

const MAX_MARKET_INDEX_BYTES: usize = 4 * 1024 * 1024;

static BUILTIN_MANIFESTS: LazyLock<Vec<(&'static BuiltinScraperSpec, JsScraperManifest)>> =
    LazyLock::new(|| {
        BUILTIN_SCRAPERS
            .iter()
            .map(|spec| {
                let manifest = inspect_js_scraper_manifest(spec.script).unwrap_or_else(|e| {
                    panic!(
                        "builtin scraper '{}' failed manifest inspection: {e}",
                        spec.id
                    )
                });
                (spec, manifest)
            })
            .collect()
    });

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScraperPluginSummaryDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub website: String,
    pub version: String,
    pub supported_targets: Vec<ScrapeTargetKind>,
    pub requires_api_key: bool,
    pub adult: bool,
    pub webnovel_serial_only: bool,
    pub builtin: bool,
    pub overridden: bool,
    pub sha256: String,
    pub source_repo: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScraperPluginDetailDto {
    #[serde(flatten)]
    pub summary: ScraperPluginSummaryDto,
    pub script: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScraperPluginDeleteOutcomeDto {
    pub removed: bool,
    pub restored_builtin: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveScraperPluginInput {
    pub script: String,
    #[serde(default)]
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub source_repo: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InstallMarketScraperPluginInput {
    pub download_url: String,
    #[serde(default)]
    pub plugin_id: Option<String>,
    #[serde(default)]
    pub installed_sha256: Option<String>,
    #[serde(default, alias = "expected_sha256")]
    pub sha256: Option<String>,
    #[serde(default)]
    pub source_repo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScraperMarketEntryDto {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub website: String,
    pub category: Option<String>,
    pub supported_targets: Vec<ScrapeTargetKind>,
    pub requires_api_key: bool,
    pub adult: bool,
    pub webnovel_serial_only: bool,
    pub path: String,
    pub download_url: String,
    pub sha256: Option<String>,
    pub builtin: bool,
    pub installed: bool,
    pub overridden: bool,
    pub installed_version: Option<String>,
    pub installed_sha256: Option<String>,
    pub has_update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScraperMarketCatalogDto {
    pub repo_url: String,
    pub repo_name: Option<String>,
    pub scrapers: Vec<ScraperMarketEntryDto>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawScraperMarketEnvelope {
    #[serde(default)]
    name: Option<String>,
    #[serde(default, alias = "repoUrl")]
    repo_url: Option<String>,
    #[serde(default)]
    scrapers: Vec<RawScraperMarketEntry>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawScraperMarketEntry {
    id: String,
    name: String,
    #[serde(default = "default_plugin_version")]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    website: String,
    #[serde(default)]
    category: Option<String>,
    #[serde(default, alias = "supportedTargets")]
    supported_targets: Vec<String>,
    #[serde(default, alias = "requiresApiKey")]
    requires_api_key: bool,
    #[serde(default)]
    adult: bool,
    #[serde(default, alias = "webnovelSerialOnly")]
    webnovel_serial_only: bool,
    #[serde(default)]
    path: String,
    #[serde(default, alias = "downloadUrl", alias = "url")]
    download_url: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
}

fn default_plugin_version() -> String {
    "1.0.0".to_string()
}

fn summary_from_manifest(
    manifest: &JsScraperManifest,
    builtin: bool,
    overridden: bool,
    source_repo: Option<String>,
    updated_at: Option<String>,
) -> ScraperPluginSummaryDto {
    ScraperPluginSummaryDto {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        description: manifest.description.clone(),
        website: manifest.website.clone(),
        version: manifest.version.clone(),
        supported_targets: manifest.supported_targets.clone(),
        requires_api_key: manifest.requires_api_key,
        adult: manifest.adult || is_adult_provider_id(&manifest.id),
        webnovel_serial_only: manifest.webnovel_serial_only
            || is_webnovel_serial_only_provider(&manifest.id),
        builtin,
        overridden,
        sha256: manifest.sha256.clone(),
        source_repo,
        updated_at,
    }
}

fn resolve_market_download_url(
    index_url: &str,
    repo_base_url: Option<&str>,
    entry: &RawScraperMarketEntry,
) -> String {
    if let Some(ref explicit) = entry.download_url {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return resolve_relative_url(trimmed, index_url);
        }
    }
    let rel = entry.path.trim().trim_start_matches('/');
    if rel.is_empty() {
        return String::new();
    }
    if let Some(base) = repo_base_url.map(str::trim).filter(|s| !s.is_empty()) {
        let normalized_base = format!("{}/", base.trim_end_matches('/'));
        return resolve_relative_url(rel, &normalized_base);
    }
    resolve_relative_url(rel, index_url)
}

async fn read_bounded_bytes(
    mut resp: reqwest::Response,
    max_bytes: usize,
    label: &str,
) -> DomainResult<Vec<u8>> {
    if let Some(len) = resp.content_length()
        && len > max_bytes as u64
    {
        return Err(DomainError::Validation(format!(
            "{label}体积超出上限 ({len} > {max_bytes} bytes)"
        )));
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| DomainError::Validation(format!("读取{label}失败: {e}")))?
    {
        if buf.len() + chunk.len() > max_bytes {
            return Err(DomainError::Validation(format!(
                "{label}体积超出上限 ({max_bytes} bytes)"
            )));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

fn build_merged_providers_blocking(
    db_records: Vec<ScraperPluginRecord>,
    allow_private_ips: bool,
) -> Vec<Arc<dyn ScraperProviderPort>> {
    let mut db_map: BTreeMap<String, ScraperPluginRecord> = db_records
        .into_iter()
        .map(|rec| (rec.id.clone(), rec))
        .collect();

    let mut providers: Vec<Arc<dyn ScraperProviderPort>> =
        Vec::with_capacity(BUILTIN_SCRAPERS.len() + db_map.len());

    for spec in BUILTIN_SCRAPERS {
        if let Some(rec) = db_map.remove(spec.id) {
            match JsScraperProvider::new_with_private_ips(rec.script, allow_private_ips) {
                Ok(provider) if provider.manifest().id == spec.id => {
                    providers.push(Arc::new(provider));
                    continue;
                }
                Ok(provider) => {
                    warn!(
                        expected_id = spec.id,
                        actual_id = %provider.manifest().id,
                        "persisted scraper plugin id mismatch; falling back to built-in scraper"
                    );
                }
                Err(err) => {
                    warn!(
                        plugin_id = spec.id,
                        error = %err,
                        "persisted scraper plugin override is corrupted; falling back to built-in scraper"
                    );
                }
            }
        }
        match JsScraperProvider::new_with_private_ips(spec.script, allow_private_ips) {
            Ok(provider) => providers.push(Arc::new(provider)),
            Err(err) => {
                warn!(
                    plugin_id = spec.id,
                    error = %err,
                    "failed to instantiate built-in scraper plugin"
                );
            }
        }
    }

    for (rec_id, rec) in db_map {
        match JsScraperProvider::new_with_private_ips(rec.script, allow_private_ips) {
            Ok(provider) if provider.manifest().id == rec_id => {
                providers.push(Arc::new(provider));
            }
            Ok(provider) => {
                warn!(
                    expected_id = %rec_id,
                    actual_id = %provider.manifest().id,
                    "persisted custom scraper plugin id mismatch; skipping"
                );
            }
            Err(err) => {
                warn!(
                    plugin_id = %rec_id,
                    error = %err,
                    "persisted custom scraper plugin is corrupted; skipping"
                );
            }
        }
    }

    providers
}

fn build_plugin_summaries_blocking(
    db_records: Vec<ScraperPluginRecord>,
) -> Vec<ScraperPluginSummaryDto> {
    let mut db_map: BTreeMap<String, ScraperPluginRecord> = db_records
        .into_iter()
        .map(|rec| (rec.id.clone(), rec))
        .collect();

    let mut out = Vec::with_capacity(BUILTIN_MANIFESTS.len() + db_map.len());
    for (spec, builtin_manifest) in BUILTIN_MANIFESTS.iter() {
        if let Some(rec) = db_map.remove(spec.id) {
            match inspect_js_scraper_manifest(&rec.script) {
                Ok(manifest) if manifest.id == spec.id => {
                    out.push(summary_from_manifest(
                        &manifest,
                        true,
                        true,
                        rec.source_repo,
                        Some(rec.updated_at.to_string()),
                    ));
                    continue;
                }
                Ok(manifest) => {
                    warn!(
                        expected_id = spec.id,
                        actual_id = %manifest.id,
                        "persisted scraper plugin id mismatch while listing; using built-in metadata"
                    );
                }
                Err(err) => {
                    warn!(
                        plugin_id = spec.id,
                        error = %err,
                        "persisted scraper plugin override is corrupted while listing; using built-in metadata"
                    );
                }
            }
        }
        out.push(summary_from_manifest(
            builtin_manifest,
            true,
            false,
            None,
            None,
        ));
    }

    for (rec_id, rec) in db_map {
        match inspect_js_scraper_manifest(&rec.script) {
            Ok(manifest) if manifest.id == rec_id => {
                out.push(summary_from_manifest(
                    &manifest,
                    false,
                    false,
                    rec.source_repo,
                    Some(rec.updated_at.to_string()),
                ));
            }
            Ok(manifest) => {
                warn!(
                    expected_id = %rec_id,
                    actual_id = %manifest.id,
                    "persisted custom scraper plugin id mismatch while listing; skipping"
                );
            }
            Err(err) => {
                warn!(
                    plugin_id = %rec_id,
                    error = %err,
                    "persisted custom scraper plugin is corrupted while listing; skipping"
                );
            }
        }
    }

    out
}

impl ServerScraperService {
    async fn reload_plugins_locked(&self) -> DomainResult<()> {
        let db_records = self.scrape_store.list_scraper_plugins().await?;
        let allow_private_ips = self.allow_private_ips;
        let providers = tokio::task::spawn_blocking(move || {
            build_merged_providers_blocking(db_records, allow_private_ips)
        })
        .await
        .map_err(|e| DomainError::Storage(format!("scraper plugin reload task panicked: {e}")))?;
        self.engine.replace_providers(providers);
        Ok(())
    }

    /// Loads persisted scraper plugins from DB, merges with `BUILTIN_SCRAPERS`, and hot-swaps
    /// the live provider list on `self.engine`.
    pub async fn reload_plugins(&self) -> DomainResult<()> {
        let _guard = self.plugin_reload_lock.lock().await;
        self.reload_plugins_locked().await
    }

    /// Lists all active scraper plugins (built-in + overrides + custom user plugins).
    pub async fn list_plugins(&self) -> DomainResult<Vec<ScraperPluginSummaryDto>> {
        let db_records = self.scrape_store.list_scraper_plugins().await?;
        tokio::task::spawn_blocking(move || build_plugin_summaries_blocking(db_records))
            .await
            .map_err(|e| DomainError::Storage(format!("list scraper plugins task panicked: {e}")))
    }

    /// Returns metadata and currently active JS source code for a single scraper plugin.
    pub async fn get_plugin_detail(&self, id: &str) -> DomainResult<ScraperPluginDetailDto> {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return Err(DomainError::NotFound("scraper plugin id is empty".into()));
        }
        let db_record = self.scrape_store.get_scraper_plugin(trimmed).await?;
        let builtin_spec = find_builtin_scraper(trimmed);
        let id_owned = trimmed.to_string();

        tokio::task::spawn_blocking(move || {
            if let Some(rec) = db_record {
                match inspect_js_scraper_manifest(&rec.script) {
                    Ok(manifest) if manifest.id == id_owned => {
                        let is_builtin = builtin_spec.is_some();
                        return Ok(ScraperPluginDetailDto {
                            summary: summary_from_manifest(
                                &manifest,
                                is_builtin,
                                is_builtin,
                                rec.source_repo,
                                Some(rec.updated_at.to_string()),
                            ),
                            script: rec.script,
                        });
                    }
                    Ok(manifest) => {
                        warn!(
                            expected_id = %id_owned,
                            actual_id = %manifest.id,
                            "persisted scraper plugin id mismatch on detail lookup"
                        );
                    }
                    Err(err) => {
                        warn!(
                            plugin_id = %id_owned,
                            error = %err,
                            "persisted scraper plugin corrupted on detail lookup"
                        );
                    }
                }
            }

            if let Some(spec) = builtin_spec {
                let manifest = BUILTIN_MANIFESTS
                    .iter()
                    .find(|(s, _)| s.id == spec.id)
                    .map(|(_, m)| m.clone())
                    .ok_or_else(|| {
                        DomainError::Storage(format!(
                            "built-in scraper '{}' manifest missing",
                            spec.id
                        ))
                    })?;
                return Ok(ScraperPluginDetailDto {
                    summary: summary_from_manifest(&manifest, true, false, None, None),
                    script: spec.script.to_string(),
                });
            }

            Err(DomainError::NotFound(format!(
                "scraper plugin '{id_owned}' not found"
            )))
        })
        .await
        .map_err(|e| {
            DomainError::Storage(format!("get scraper plugin detail task panicked: {e}"))
        })?
    }

    pub async fn inspect_plugin(script: String) -> DomainResult<JsScraperManifest> {
        tokio::task::spawn_blocking(move || inspect_js_scraper_manifest(&script))
            .await
            .map_err(|e| {
                DomainError::Storage(format!("validate scraper plugin task panicked: {e}"))
            })?
    }

    /// A missing expected digest means create only. An update must name the original
    /// plugin and the exact revision the user reviewed, including for built-ins.
    pub async fn save_plugin(
        &self,
        target_id: Option<&str>,
        input: SaveScraperPluginInput,
    ) -> DomainResult<ScraperPluginSummaryDto> {
        let SaveScraperPluginInput {
            script,
            source_repo,
            expected_sha256,
        } = input;
        let manifest = Self::inspect_plugin(script.clone()).await?;
        if target_id.is_some_and(|id| id != manifest.id) {
            return Err(DomainError::Validation(format!(
                "script id '{}' does not match target plugin",
                manifest.id
            )));
        }
        if expected_sha256.is_some() && target_id.is_none() {
            return Err(DomainError::Validation(
                "plugin replacement requires a target id".into(),
            ));
        }
        let _guard = self.plugin_reload_lock.lock().await;
        let stored = self.scrape_store.get_scraper_plugin(&manifest.id).await?;
        let builtin = BUILTIN_MANIFESTS
            .iter()
            .find(|(spec, _)| spec.id == manifest.id);
        let current = stored
            .as_ref()
            .map(|rec| rec.sha256.as_str())
            .or_else(|| builtin.map(|(_, m)| m.sha256.as_str()));
        match (expected_sha256.as_deref(), current) {
            (None, Some(_)) => {
                return Err(DomainError::Conflict(format!(
                    "scraper plugin '{}' already exists",
                    manifest.id
                )));
            }
            (Some(_), None) => {
                return Err(DomainError::NotFound(format!(
                    "scraper plugin '{}' no longer exists",
                    manifest.id
                )));
            }
            (Some(expected), Some(actual)) if !actual.eq_ignore_ascii_case(expected) => {
                return Err(DomainError::Conflict(format!(
                    "scraper plugin '{}' changed, reload before saving",
                    manifest.id
                )));
            }
            _ => {}
        }

        let normalized_repo = source_repo
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let now = Timestamp::now();
        let record = ScraperPluginRecord {
            id: manifest.id.clone(),
            script,
            version: manifest.version.clone(),
            source_repo: normalized_repo.clone(),
            sha256: manifest.sha256.clone(),
            updated_at: now,
        };

        self.scrape_store
            .save_scraper_plugin(&record, stored.as_ref().map(|r| r.sha256.as_str()))
            .await?;
        self.reload_plugins_locked().await?;
        let _ = self.engine.clear_provider_cache(&manifest.id);

        let is_builtin = find_builtin_scraper(&manifest.id).is_some();
        Ok(summary_from_manifest(
            &manifest,
            is_builtin,
            is_builtin,
            normalized_repo,
            Some(now.to_string()),
        ))
    }

    /// Deletes a persisted scraper plugin record and reloads providers (restoring built-in if overridden).
    pub async fn delete_or_reset_plugin(
        &self,
        id: &str,
    ) -> DomainResult<ScraperPluginDeleteOutcomeDto> {
        let _guard = self.plugin_reload_lock.lock().await;
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return Ok(ScraperPluginDeleteOutcomeDto {
                removed: false,
                restored_builtin: false,
            });
        }

        let removed = self.scrape_store.delete_scraper_plugin(trimmed).await?;
        let restored_builtin = removed && find_builtin_scraper(trimmed).is_some();
        self.reload_plugins_locked().await?;
        if removed {
            let _ = self.engine.clear_provider_cache(trimmed);
        }
        Ok(ScraperPluginDeleteOutcomeDto {
            removed,
            restored_builtin,
        })
    }

    /// Fetches a remote `index.min.json` market catalog (SSRF-guarded) and compares its `scrapers`
    /// entries against locally installed and built-in scraper plugins.
    pub async fn fetch_market_catalog(
        &self,
        repo_url: Option<String>,
    ) -> DomainResult<ScraperMarketCatalogDto> {
        let target_repo = repo_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_PLUGIN_REPO_URL)
            .to_string();

        let (timeout_secs, proxy_url) = {
            let cfg = self.settings.read().await;
            (
                cfg.credentials.timeout_secs.unwrap_or(20).clamp(10, 120),
                cfg.credentials.http_proxy.clone(),
            )
        };

        let validated = validate_target_url_async(&target_repo, self.allow_private_ips)
            .await
            .map_err(DomainError::Validation)?;
        let client =
            get_or_build_async_client(timeout_secs, self.allow_private_ips, proxy_url.as_deref())
                .map_err(DomainError::Storage)?;

        let resp = client
            .get(validated.clone())
            .header(USER_AGENT, DEFAULT_WEBVIEW_UA)
            .header(ACCEPT, "application/json, text/plain, */*")
            .send()
            .await
            .map_err(|e| DomainError::Validation(format!("拉取刮削插件市场索引失败: {e}")))?;

        if !resp.status().is_success() {
            return Err(DomainError::Validation(format!(
                "刮削插件市场索引返回 HTTP {}",
                resp.status().as_u16()
            )));
        }

        let bytes = read_bounded_bytes(resp, MAX_MARKET_INDEX_BYTES, "刮削插件市场索引").await?;
        let envelope: RawScraperMarketEnvelope =
            serde_json::from_slice::<RawScraperMarketEnvelope>(&bytes)
                .or_else(|_| {
                    serde_json::from_slice::<Vec<RawScraperMarketEntry>>(&bytes).map(|list| {
                        RawScraperMarketEnvelope {
                            name: None,
                            repo_url: None,
                            scrapers: list,
                        }
                    })
                })
                .map_err(|e| DomainError::Validation(format!("解析刮削插件市场索引失败: {e}")))?;

        let local_list = self.list_plugins().await?;
        let local_map: HashMap<String, ScraperPluginSummaryDto> = local_list
            .into_iter()
            .map(|item| (item.id.clone(), item))
            .collect();

        let mut scrapers = Vec::with_capacity(envelope.scrapers.len());
        for entry in envelope.scrapers {
            let id = entry.id.trim().to_string();
            if id.is_empty() {
                continue;
            }
            let download_url = resolve_market_download_url(
                validated.as_str(),
                envelope.repo_url.as_deref(),
                &entry,
            );
            if download_url.trim().is_empty() {
                continue;
            }
            let version = entry.version.trim().to_string();
            let sha256 = entry
                .sha256
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());

            let mut supported_targets = Vec::new();
            for raw_t in &entry.supported_targets {
                if let Some(parsed) = ScrapeTargetKind::parse(raw_t)
                    && !supported_targets.contains(&parsed)
                {
                    supported_targets.push(parsed);
                }
            }

            let local = local_map.get(&id);
            let builtin = local.is_some_and(|l| l.builtin) || find_builtin_scraper(&id).is_some();
            let installed = local.is_some();
            let overridden = local.is_some_and(|l| l.overridden);
            let installed_version = local.map(|l| l.version.clone());
            let installed_sha256 = local.map(|l| l.sha256.clone());
            let has_update = match local {
                Some(loc) => {
                    if is_newer_version(&version, &loc.version) {
                        true
                    } else if is_newer_version(&loc.version, &version) {
                        false
                    } else {
                        sha256
                            .as_deref()
                            .is_some_and(|remote_sha| !remote_sha.eq_ignore_ascii_case(&loc.sha256))
                    }
                }
                None => false,
            };

            scrapers.push(ScraperMarketEntryDto {
                id: id.clone(),
                name: entry.name.trim().to_string(),
                version,
                description: entry.description.trim().to_string(),
                website: entry.website.trim().to_string(),
                category: entry
                    .category
                    .map(|c| c.trim().to_string())
                    .filter(|c| !c.is_empty()),
                supported_targets,
                requires_api_key: entry.requires_api_key,
                adult: entry.adult || is_adult_provider_id(&id),
                webnovel_serial_only: entry.webnovel_serial_only
                    || is_webnovel_serial_only_provider(&id),
                path: entry.path.trim().to_string(),
                download_url,
                sha256,
                builtin,
                installed,
                overridden,
                installed_version,
                installed_sha256,
                has_update,
            });
        }

        Ok(ScraperMarketCatalogDto {
            repo_url: target_repo,
            repo_name: envelope
                .name
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty()),
            scrapers,
        })
    }

    /// Downloads a remote scraper plugin `.js` script (SSRF-guarded, <= 512 KiB), verifies
    /// optional SHA-256 digest, persists it, and hot-reloads the scraper engine.
    pub async fn install_market_plugin(
        &self,
        input: InstallMarketScraperPluginInput,
    ) -> DomainResult<ScraperPluginSummaryDto> {
        let InstallMarketScraperPluginInput {
            download_url,
            sha256: expected_sha256,
            source_repo,
            plugin_id,
            installed_sha256,
        } = input;
        let raw_url = download_url.trim();
        if raw_url.is_empty() {
            return Err(DomainError::Validation("插件下载地址不能为空".into()));
        }

        let (timeout_secs, proxy_url) = {
            let cfg = self.settings.read().await;
            (
                cfg.credentials.timeout_secs.unwrap_or(20).clamp(15, 120),
                cfg.credentials.http_proxy.clone(),
            )
        };

        let validated = validate_target_url_async(raw_url, self.allow_private_ips)
            .await
            .map_err(DomainError::Validation)?;
        let client =
            get_or_build_async_client(timeout_secs, self.allow_private_ips, proxy_url.as_deref())
                .map_err(DomainError::Storage)?;

        let resp = client
            .get(validated)
            .header(USER_AGENT, DEFAULT_WEBVIEW_UA)
            .header(ACCEPT, "application/javascript, text/plain, */*")
            .send()
            .await
            .map_err(|e| DomainError::Validation(format!("下载刮削插件 '{raw_url}' 失败: {e}")))?;

        if !resp.status().is_success() {
            return Err(DomainError::Validation(format!(
                "下载刮削插件 '{raw_url}' 返回 HTTP {}",
                resp.status().as_u16()
            )));
        }

        let bytes = read_bounded_bytes(resp, MAX_SCRAPER_SCRIPT_BYTES, "远程刮削插件脚本").await?;
        if let Some(expected) = expected_sha256
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let actual = hex::encode(Sha256::digest(&bytes));
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(DomainError::Validation(format!(
                    "刮削插件 '{raw_url}' SHA-256 校验失败（期望 {expected}，实际 {actual}）"
                )));
            }
        }

        let script = String::from_utf8(bytes).map_err(|e| {
            DomainError::Validation(format!("刮削插件 '{raw_url}' 不是有效的 UTF-8 文本: {e}"))
        })?;

        self.save_plugin(
            plugin_id.as_deref(),
            SaveScraperPluginInput {
                script,
                source_repo,
                expected_sha256: installed_sha256,
            },
        )
        .await
    }
}
