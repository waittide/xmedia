use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use bytes::Bytes;
use futures_util::stream;
use reqwest::Client;
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::sync::{Mutex, Notify, watch};
use url::Url;
use uuid::Uuid;
use xmedia::local_media_export::{LocalMediaTarget, ResolvedLocalMediaFile};
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::sync::{
    MAX_SYNC_MEDIA_CHECK_BATCH, SYNC_PROTOCOL_VERSION, SyncExchangeRequest, SyncExchangeResponse,
    SyncInfoDto, SyncMediaCheckItem, SyncMediaCheckRequest, SyncMediaCheckResponse,
};

use crate::atomic_fs::write_private_file_atomic;
use crate::local_engine::LocalEngine;
use crate::repositories::RepositorySecretCipher;

const SYNC_CIPHER_AAD: &str = "xmedia-sync-api-key";
const DEFAULT_SYNC_INTERVAL_SECS: u64 = 300;
const MIN_SYNC_INTERVAL_SECS: u64 = 30;
const MAX_SYNC_INTERVAL_SECS: u64 = 86_400;
const DEBOUNCE_WINDOW: Duration = Duration::from_secs(15);
const STARTUP_DELAY: Duration = Duration::from_secs(3);
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
const MEDIA_UPLOAD_TIMEOUT: Duration = Duration::from_secs(3600);
const MAX_PUSH_TARGETS_PER_REQUEST: usize = 200;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;
fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn normalize_server_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Server URL is required".into());
    }
    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid server URL: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(format!(
                "Unsupported server URL scheme '{other}' (expected http or https)"
            ));
        }
    }
    if parsed.host_str().is_none() {
        return Err("Server URL must include a hostname".into());
    }
    Ok(trimmed.to_string())
}

fn clamp_interval(secs: u64) -> u64 {
    secs.clamp(MIN_SYNC_INTERVAL_SECS, MAX_SYNC_INTERVAL_SECS)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedSyncConfig {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    server_url: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    api_key_enc: String,
    #[serde(default)]
    allow_insecure_tls: bool,
    #[serde(default = "default_interval")]
    interval_secs: u64,
    #[serde(default = "generate_device_id")]
    device_id: String,
    #[serde(default)]
    remote_host_id: Option<String>,
    #[serde(default)]
    can_upload_media: bool,
    #[serde(default)]
    local_cursor: i64,
    #[serde(default)]
    remote_cursor: i64,
    #[serde(default)]
    last_sync_at: Option<u64>,
    #[serde(default)]
    last_pushed: usize,
    #[serde(default)]
    last_pulled: usize,
    #[serde(default)]
    last_deferred: usize,
    #[serde(default)]
    last_error: Option<String>,
}

fn default_interval() -> u64 {
    DEFAULT_SYNC_INTERVAL_SECS
}

fn generate_device_id() -> String {
    format!("app-{}", Uuid::new_v4())
}

impl Default for PersistedSyncConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            server_url: String::new(),
            username: String::new(),
            api_key_enc: String::new(),
            allow_insecure_tls: false,
            interval_secs: DEFAULT_SYNC_INTERVAL_SECS,
            device_id: generate_device_id(),
            remote_host_id: None,
            can_upload_media: false,
            local_cursor: 0,
            remote_cursor: 0,
            last_sync_at: None,
            last_pushed: 0,
            last_pulled: 0,
            last_deferred: 0,
            last_error: None,
        }
    }
}

impl PersistedSyncConfig {
    fn is_configured(&self) -> bool {
        !self.server_url.trim().is_empty() && !self.api_key_enc.trim().is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStatusDto {
    pub configured: bool,
    pub enabled: bool,
    pub server_url: String,
    pub username: String,
    pub allow_insecure_tls: bool,
    pub interval_secs: u64,
    pub device_id: String,
    pub remote_host_id: Option<String>,
    pub can_upload_media: bool,
    pub syncing: bool,
    pub last_sync_at: Option<u64>,
    pub last_pushed: usize,
    pub last_pulled: usize,
    pub last_deferred: usize,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateSyncConfigRequest {
    pub server_url: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub api_key: Option<String>,
    pub allow_insecure_tls: Option<bool>,
    pub enabled: Option<bool>,
    pub interval_secs: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TestSyncConfigRequest {
    pub server_url: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub api_key: Option<String>,
    pub allow_insecure_tls: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestSyncResultDto {
    pub ok: bool,
    pub host_id: Option<String>,
    pub username: Option<String>,
    pub protocol_version: Option<u32>,
    pub can_upload_media: Option<bool>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PushMediaTargetInput {
    Book { id: Uuid },
    ComicSeries { id: Uuid },
    ComicChapter { id: Uuid },
    MusicTrack { id: Uuid },
    MusicAlbum { id: Uuid },
    Video { id: Uuid },
    VideoShow { id: Uuid },
}

impl From<&PushMediaTargetInput> for LocalMediaTarget {
    fn from(value: &PushMediaTargetInput) -> Self {
        match *value {
            PushMediaTargetInput::Book { id } => Self::Book { book_id: id },
            PushMediaTargetInput::ComicSeries { id } => Self::ComicSeries { series_id: id },
            PushMediaTargetInput::ComicChapter { id } => Self::ComicChapter { chapter_id: id },
            PushMediaTargetInput::MusicTrack { id } => Self::MusicTrack { track_id: id },
            PushMediaTargetInput::MusicAlbum { id } => Self::MusicAlbum { album_id: id },
            PushMediaTargetInput::Video { id } => Self::Video { video_id: id },
            PushMediaTargetInput::VideoShow { id } => Self::VideoShow { show_id: id },
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PushMediaRequest {
    pub targets: Vec<PushMediaTargetInput>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PushMediaItemOutcome {
    Uploaded,
    AlreadyExists,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushMediaItemResultDto {
    pub item_id: Uuid,
    pub title: String,
    pub outcome: PushMediaItemOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushMediaResultDto {
    pub ok: bool,
    pub uploaded: usize,
    pub already_exists: usize,
    pub skipped: usize,
    pub failed: usize,
    pub bytes_uploaded: u64,
    pub synced_after_push: bool,
    pub items: Vec<PushMediaItemResultDto>,
}

#[derive(Debug, Clone)]
pub enum PushMediaError {
    BadRequest(String),
    NotConfigured(String),
    Forbidden(String),
    Remote(String),
}

#[derive(Debug, Deserialize)]
struct RemoteComicUploadResponse {
    #[serde(default)]
    uploaded: Vec<RemoteComicUploadItem>,
}

#[derive(Debug, Deserialize)]
struct RemoteComicUploadItem {
    series_id: Uuid,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncRunResultDto {
    pub ok: bool,
    pub pushed: usize,
    pub pulled: usize,
    pub deferred: usize,
    pub skipped_stale: usize,
    pub status: SyncStatusDto,
}

#[derive(Debug, Deserialize)]
struct RemoteLoginResponse {
    user: RemoteLoginUser,
}

#[derive(Debug, Deserialize)]
struct RemoteLoginUser {
    username: String,
    api_key: String,
}

pub struct SyncClientManager {
    config_path: PathBuf,
    cipher: RepositorySecretCipher,
    local_engine: LocalEngine,
    secure_http: Client,
    insecure_http: Client,
    config: RwLock<PersistedSyncConfig>,
    sync_mutex: Mutex<()>,
    syncing: AtomicBool,
    debounce_notify: Notify,
    config_notify: Notify,
}

impl SyncClientManager {
    pub fn open(
        config_path: PathBuf,
        encryption_key: [u8; 32],
        local_engine: LocalEngine,
        secure_http: Client,
        insecure_http: Client,
    ) -> anyhow::Result<Arc<Self>> {
        let cipher = RepositorySecretCipher::new(encryption_key);
        let cfg = load_or_default(&config_path)?;
        Ok(Arc::new(Self {
            config_path,
            cipher,
            local_engine,
            secure_http,
            insecure_http,
            config: RwLock::new(cfg),
            sync_mutex: Mutex::new(()),
            syncing: AtomicBool::new(false),
            debounce_notify: Notify::new(),
            config_notify: Notify::new(),
        }))
    }

    fn http_for(&self, allow_insecure_tls: bool) -> &Client {
        if allow_insecure_tls {
            &self.insecure_http
        } else {
            &self.secure_http
        }
    }

    fn read_cfg(&self) -> PersistedSyncConfig {
        self.config
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn write_cfg(&self, next: PersistedSyncConfig) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&next)
            .map_err(|e| format!("Failed to serialize sync config: {e}"))?;
        write_private_file_atomic(&self.config_path, &bytes)
            .map_err(|e| format!("Failed to persist sync config: {e}"))?;
        let mut guard = self.config.write().unwrap_or_else(|e| e.into_inner());
        *guard = next;
        Ok(())
    }

    pub fn status(&self) -> SyncStatusDto {
        let cfg = self.read_cfg();
        let configured = cfg.is_configured();
        SyncStatusDto {
            configured,
            enabled: cfg.enabled && configured,
            server_url: cfg.server_url,
            username: cfg.username,
            allow_insecure_tls: cfg.allow_insecure_tls,
            interval_secs: cfg.interval_secs,
            device_id: cfg.device_id,
            remote_host_id: cfg.remote_host_id,
            can_upload_media: configured && cfg.can_upload_media,
            syncing: self.syncing.load(Ordering::Relaxed),
            last_sync_at: cfg.last_sync_at,
            last_pushed: cfg.last_pushed,
            last_pulled: cfg.last_pulled,
            last_deferred: cfg.last_deferred,
            last_error: cfg.last_error,
        }
    }

    /// Signals that local state changed so the background loop schedules a debounced sync.
    pub fn notify_local_change(&self) {
        let cfg = self.read_cfg();
        if cfg.enabled && cfg.is_configured() {
            self.debounce_notify.notify_one();
        }
    }

    async fn resolve_remote_credentials(
        &self,
        server_url: &str,
        username: Option<&str>,
        password: Option<&str>,
        api_key: Option<&str>,
        allow_insecure_tls: bool,
    ) -> Result<(String, SyncInfoDto), String> {
        let client = self.http_for(allow_insecure_tls);
        let resolved_key = if let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
            key.to_string()
        } else {
            let user = username
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Username or API key is required".to_string())?;
            let pass = password
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Password or API key is required".to_string())?;
            let login_url = format!("{server_url}/api/v1/auth/login");
            let resp = client
                .post(&login_url)
                .timeout(HTTP_TIMEOUT)
                .json(&serde_json::json!({
                    "username": user,
                    "password": pass,
                }))
                .send()
                .await
                .map_err(|e| format!("Failed to reach remote server: {e}"))?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(format!("Remote login failed (HTTP {status}): {body}"));
            }
            let parsed: RemoteLoginResponse = resp
                .json()
                .await
                .map_err(|e| format!("Invalid login response from remote server: {e}"))?;
            if parsed.user.api_key.trim().is_empty() {
                return Err("Remote server did not return an API key".into());
            }
            let _ = parsed.user.username;
            parsed.user.api_key
        };

        let info_url = format!("{server_url}/api/v1/sync/info");
        let info_resp = client
            .get(&info_url)
            .timeout(HTTP_TIMEOUT)
            .header("x-api-key", &resolved_key)
            .send()
            .await
            .map_err(|e| format!("Failed to query remote sync info: {e}"))?;
        if !info_resp.status().is_success() {
            let status = info_resp.status();
            let body = info_resp.text().await.unwrap_or_default();
            return Err(format!(
                "Remote sync handshake failed (HTTP {status}): {body}"
            ));
        }
        let info: SyncInfoDto = info_resp
            .json()
            .await
            .map_err(|e| format!("Invalid sync info response: {e}"))?;
        if info.protocol_version != SYNC_PROTOCOL_VERSION {
            return Err(format!(
                "Unsupported remote sync protocol version {} (expected {})",
                info.protocol_version, SYNC_PROTOCOL_VERSION
            ));
        }
        Ok((resolved_key, info))
    }

    pub async fn test_connection(&self, req: TestSyncConfigRequest) -> TestSyncResultDto {
        let current = self.read_cfg();
        let raw_url = req
            .server_url
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&current.server_url);
        let server_url = match normalize_server_url(raw_url) {
            Ok(u) => u,
            Err(err) => {
                return TestSyncResultDto {
                    ok: false,
                    host_id: None,
                    username: None,
                    protocol_version: None,
                    can_upload_media: None,
                    error: Some(err),
                };
            }
        };
        let allow_insecure_tls = req.allow_insecure_tls.unwrap_or(current.allow_insecure_tls);
        let stored_key = if req.api_key.as_deref().is_none_or(|s| s.trim().is_empty())
            && req.password.as_deref().is_none_or(str::is_empty)
            && !current.api_key_enc.is_empty()
        {
            self.cipher.decrypt(SYNC_CIPHER_AAD, &current.api_key_enc)
        } else {
            None
        };
        let api_key_ref = req
            .api_key
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(stored_key.as_deref());

        match self
            .resolve_remote_credentials(
                &server_url,
                req.username.as_deref(),
                req.password.as_deref(),
                api_key_ref,
                allow_insecure_tls,
            )
            .await
        {
            Ok((_key, info)) => TestSyncResultDto {
                ok: true,
                host_id: Some(info.host_id),
                username: Some(info.username),
                protocol_version: Some(info.protocol_version),
                can_upload_media: Some(info.can_upload_media),
                error: None,
            },
            Err(err) => TestSyncResultDto {
                ok: false,
                host_id: None,
                username: None,
                protocol_version: None,
                can_upload_media: None,
                error: Some(err),
            },
        }
    }
    pub async fn update_config(
        &self,
        req: UpdateSyncConfigRequest,
    ) -> Result<SyncStatusDto, String> {
        let mut next = self.read_cfg();
        let allow_insecure_tls = req.allow_insecure_tls.unwrap_or(next.allow_insecure_tls);
        next.allow_insecure_tls = allow_insecure_tls;
        if let Some(interval) = req.interval_secs {
            next.interval_secs = clamp_interval(interval);
        }

        let has_new_credentials = req
            .server_url
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || req.password.as_deref().is_some_and(|s| !s.is_empty())
            || req.api_key.as_deref().is_some_and(|s| !s.trim().is_empty());

        if has_new_credentials {
            let raw_url = req
                .server_url
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&next.server_url);
            let server_url = normalize_server_url(raw_url)?;
            let stored_key = if req.api_key.as_deref().is_none_or(|s| s.trim().is_empty())
                && req.password.as_deref().is_none_or(str::is_empty)
                && !next.api_key_enc.is_empty()
            {
                self.cipher.decrypt(SYNC_CIPHER_AAD, &next.api_key_enc)
            } else {
                None
            };
            let api_key_ref = req
                .api_key
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .or(stored_key.as_deref());

            let (api_key, info) = self
                .resolve_remote_credentials(
                    &server_url,
                    req.username.as_deref(),
                    req.password.as_deref(),
                    api_key_ref,
                    allow_insecure_tls,
                )
                .await?;

            let target_changed = next.remote_host_id.as_deref() != Some(info.host_id.as_str())
                || next.username != info.username;
            next.server_url = server_url;
            next.username = info.username;
            next.api_key_enc = self
                .cipher
                .encrypt(SYNC_CIPHER_AAD, &api_key)
                .map_err(|e| format!("Failed to encrypt sync API key: {e}"))?;
            next.remote_host_id = Some(info.host_id);
            next.can_upload_media = info.can_upload_media;
            next.enabled = req.enabled.unwrap_or(true);
            next.last_error = None;
            if target_changed {
                next.local_cursor = 0;
                next.remote_cursor = 0;
            }
        } else if let Some(enabled) = req.enabled {
            if enabled && !next.is_configured() {
                return Err("Configure a remote server before enabling sync".into());
            }
            next.enabled = enabled;
        }

        self.write_cfg(next)?;
        self.config_notify.notify_one();
        Ok(self.status())
    }

    pub fn clear_config(&self) -> Result<SyncStatusDto, String> {
        let prev = self.read_cfg();
        let cleared = PersistedSyncConfig {
            device_id: prev.device_id,
            ..PersistedSyncConfig::default()
        };
        self.write_cfg(cleared)?;
        self.config_notify.notify_one();
        Ok(self.status())
    }

    pub async fn sync_now(&self) -> Result<SyncRunResultDto, String> {
        let _guard = self.sync_mutex.lock().await;
        let cfg = self.read_cfg();
        if !cfg.is_configured() {
            return Err("Sync target server is not configured".into());
        }
        let api_key = self
            .cipher
            .decrypt(SYNC_CIPHER_AAD, &cfg.api_key_enc)
            .filter(|k| !k.is_empty())
            .ok_or_else(|| {
                "Stored sync credentials cannot be decrypted; please re-bind".to_string()
            })?;

        self.syncing.store(true, Ordering::Relaxed);
        let result = self.execute_exchange(&cfg, &api_key).await;
        self.syncing.store(false, Ordering::Relaxed);

        match result {
            Ok((
                pushed,
                pulled,
                deferred,
                skipped_stale,
                next_local_cursor,
                next_remote_cursor,
                host_id,
                remote_can_upload_media,
            )) => {
                let mut updated = self.read_cfg();
                updated.local_cursor = next_local_cursor;
                updated.remote_cursor = next_remote_cursor;
                updated.remote_host_id = Some(host_id);
                if let Some(can_upload) = remote_can_upload_media {
                    updated.can_upload_media = can_upload;
                }
                updated.last_sync_at = Some(unix_now_secs());
                updated.last_pushed = pushed;
                updated.last_pulled = pulled;
                updated.last_deferred = deferred;
                updated.last_error = None;
                self.write_cfg(updated)?;
                Ok(SyncRunResultDto {
                    ok: true,
                    pushed,
                    pulled,
                    deferred,
                    skipped_stale,
                    status: self.status(),
                })
            }
            Err(err) => {
                let mut updated = self.read_cfg();
                updated.last_error = Some(err.clone());
                let _ = self.write_cfg(updated);
                Err(err)
            }
        }
    }

    async fn execute_exchange(
        &self,
        cfg: &PersistedSyncConfig,
        api_key: &str,
    ) -> Result<(usize, usize, usize, usize, i64, i64, String, Option<bool>), String> {
        let local_user_id = self
            .local_engine
            .local_user_id()
            .await
            .map_err(|e| format!("Failed to resolve local user: {e}"))?;
        let sync_svc = self.local_engine.sync_service();

        // First re-attempt any previously deferred records in case new local files were scanned.
        let _ = sync_svc.reapply_deferred(local_user_id).await;

        let (push_changes, prepared_local_seq) = sync_svc
            .prepare_client_push(local_user_id, &cfg.device_id, cfg.local_cursor)
            .await
            .map_err(|e| format!("Failed to capture local sync snapshot: {e}"))?;
        let pushed_count = push_changes.len();

        let exchange_url = format!("{}/api/v1/sync/exchange", cfg.server_url);
        let req_body = SyncExchangeRequest {
            device_id: cfg.device_id.clone(),
            since_seq: cfg.remote_cursor,
            changes: push_changes,
        };
        let resp = self
            .http_for(cfg.allow_insecure_tls)
            .post(&exchange_url)
            .timeout(HTTP_TIMEOUT)
            .header("x-api-key", api_key)
            .json(&req_body)
            .send()
            .await
            .map_err(|e| format!("Sync request failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!(
                "Remote sync exchange failed (HTTP {status}): {body}"
            ));
        }
        let ex: SyncExchangeResponse = resp
            .json()
            .await
            .map_err(|e| format!("Invalid sync exchange payload: {e}"))?;

        let pulled_count = ex.changes.len();
        let (apply_stats, after_pull_local_seq) = sync_svc
            .apply_client_pull(local_user_id, ex.changes)
            .await
            .map_err(|e| format!("Failed to apply remote sync changes: {e}"))?;

        let next_local_cursor = prepared_local_seq.max(after_pull_local_seq);
        Ok((
            pushed_count,
            pulled_count,
            apply_stats.deferred,
            apply_stats.skipped_stale + ex.push_stats.skipped_stale,
            next_local_cursor,
            ex.next_seq,
            ex.host_id,
            ex.can_upload_media,
        ))
    }

    fn update_can_upload_media(&self, can_upload: bool) {
        let mut cfg = self.read_cfg();
        if cfg.can_upload_media != can_upload {
            cfg.can_upload_media = can_upload;
            let _ = self.write_cfg(cfg);
        }
    }

    async fn fetch_remote_sync_info(
        &self,
        cfg: &PersistedSyncConfig,
        api_key: &str,
    ) -> Result<SyncInfoDto, PushMediaError> {
        let info_url = format!("{}/api/v1/sync/info", cfg.server_url);
        let resp = self
            .http_for(cfg.allow_insecure_tls)
            .get(&info_url)
            .timeout(HTTP_TIMEOUT)
            .header("x-api-key", api_key)
            .send()
            .await
            .map_err(|e| PushMediaError::Remote(format!("Failed to reach sync server: {e}")))?;
        if resp.status() == reqwest::StatusCode::FORBIDDEN
            || resp.status() == reqwest::StatusCode::UNAUTHORIZED
        {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(PushMediaError::Forbidden(format!(
                "Remote sync authentication rejected (HTTP {status}): {body}"
            )));
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(PushMediaError::Remote(format!(
                "Remote sync info failed (HTTP {status}): {body}"
            )));
        }
        resp.json::<SyncInfoDto>()
            .await
            .map_err(|e| PushMediaError::Remote(format!("Invalid remote sync info payload: {e}")))
    }

    /// Explicitly pushes selected local media files to the configured remote XMedia sync server.
    ///
    /// Flow:
    /// 1. Enforces remote admin capability (`can_upload_media`).
    /// 2. Resolves local files on disk + computes candidate content hashes.
    /// 3. Runs preflight hash deduplication (`POST /api/v1/sync/media/check`) so existing files
    ///    on the remote server are bound immediately with zero file transfer (preventing loopbacks).
    /// 4. Streams remaining files (plus sidecars) to the domain upload endpoint without holding
    ///    `sync_mutex` or enforcing the 30s state-sync timeout.
    /// 5. Triggers a follow-up `sync_now()` so deferred reading/watch progress is reapplied immediately.
    pub async fn push_media(
        &self,
        req: PushMediaRequest,
    ) -> Result<PushMediaResultDto, PushMediaError> {
        if req.targets.is_empty() {
            return Err(PushMediaError::BadRequest(
                "At least one media target is required".into(),
            ));
        }
        if req.targets.len() > MAX_PUSH_TARGETS_PER_REQUEST {
            return Err(PushMediaError::BadRequest(format!(
                "Cannot push more than {MAX_PUSH_TARGETS_PER_REQUEST} targets in one request"
            )));
        }

        let cfg = self.read_cfg();
        if !cfg.is_configured() {
            return Err(PushMediaError::NotConfigured(
                "Sync target server is not configured".into(),
            ));
        }
        let api_key = self
            .cipher
            .decrypt(SYNC_CIPHER_AAD, &cfg.api_key_enc)
            .filter(|k| !k.is_empty())
            .ok_or_else(|| {
                PushMediaError::NotConfigured(
                    "Stored sync credentials cannot be decrypted; please re-bind".into(),
                )
            })?;

        if !cfg.can_upload_media {
            let info = self.fetch_remote_sync_info(&cfg, &api_key).await?;
            self.update_can_upload_media(info.can_upload_media);
            if !info.can_upload_media {
                return Err(PushMediaError::Forbidden(
                    "Only administrator accounts on the remote sync server can push media files"
                        .into(),
                ));
            }
        }

        let local_targets: Vec<LocalMediaTarget> =
            req.targets.iter().map(LocalMediaTarget::from).collect();
        let report = self
            .local_engine
            .resolve_local_media_files(&local_targets)
            .await
            .map_err(PushMediaError::Remote)?;

        let mut items: Vec<PushMediaItemResultDto> = report
            .skipped
            .into_iter()
            .map(|s| PushMediaItemResultDto {
                item_id: s.item_id,
                title: s.title,
                outcome: PushMediaItemOutcome::Skipped,
                message: Some(s.reason),
            })
            .collect();
        let skipped = items.len();

        if report.files.is_empty() {
            return Ok(PushMediaResultDto {
                ok: true,
                uploaded: 0,
                already_exists: 0,
                skipped,
                failed: 0,
                bytes_uploaded: 0,
                synced_after_push: false,
                items,
            });
        }

        let client = self.http_for(cfg.allow_insecure_tls);
        let mut matched_indices: Vec<bool> = vec![false; report.files.len()];
        let mut remote_comic_series_by_group: HashMap<String, Uuid> = HashMap::new();

        // Group resolved files by MediaKind for batched preflight hash deduplication.
        for kind in [
            MediaKind::Book,
            MediaKind::Comic,
            MediaKind::Music,
            MediaKind::Video,
        ] {
            let kind_indices: Vec<usize> = report
                .files
                .iter()
                .enumerate()
                .filter_map(|(idx, f)| (f.media_kind == kind).then_some(idx))
                .collect();
            if kind_indices.is_empty() {
                continue;
            }
            for chunk in kind_indices.chunks(MAX_SYNC_MEDIA_CHECK_BATCH) {
                let check_req = SyncMediaCheckRequest {
                    media_kind: kind,
                    items: chunk
                        .iter()
                        .map(|&idx| SyncMediaCheckItem {
                            hashes: report.files[idx].candidate_hashes.clone(),
                        })
                        .collect(),
                    bind_existing: true,
                };
                let check_url = format!("{}/api/v1/sync/media/check", cfg.server_url);
                let resp = client
                    .post(&check_url)
                    .timeout(HTTP_TIMEOUT)
                    .header("x-api-key", &api_key)
                    .json(&check_req)
                    .send()
                    .await
                    .map_err(|e| {
                        PushMediaError::Remote(format!("Preflight media hash check failed: {e}"))
                    })?;
                if resp.status() == reqwest::StatusCode::FORBIDDEN {
                    self.update_can_upload_media(false);
                    return Err(PushMediaError::Forbidden(
                        "Remote sync server rejected media push: administrator permission required"
                            .into(),
                    ));
                }
                if resp.status() == reqwest::StatusCode::NOT_FOUND {
                    return Err(PushMediaError::Remote(
                        "Remote sync server does not support media push preflight (/api/v1/sync/media/check); please update the server"
                            .into(),
                    ));
                }
                if !resp.status().is_success() {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    return Err(PushMediaError::Remote(format!(
                        "Preflight media hash check failed (HTTP {status}): {body}"
                    )));
                }
                let check_res: SyncMediaCheckResponse = resp.json().await.map_err(|e| {
                    PushMediaError::Remote(format!("Invalid preflight media check response: {e}"))
                })?;
                for m in check_res.matches {
                    if let Some(&global_idx) = chunk.get(m.index) {
                        matched_indices[global_idx] = true;
                        if kind == MediaKind::Comic
                            && let Some(ref gk) = report.files[global_idx].group_key
                        {
                            remote_comic_series_by_group
                                .entry(gk.clone())
                                .or_insert(m.binding_id);
                        }
                    }
                }
            }
        }

        let mut uploaded = 0usize;
        let mut already_exists = 0usize;
        let mut failed = 0usize;
        let mut bytes_uploaded = 0u64;

        for (idx, file) in report.files.into_iter().enumerate() {
            if matched_indices[idx] {
                already_exists += 1;
                items.push(PushMediaItemResultDto {
                    item_id: file.item_id,
                    title: file.title,
                    outcome: PushMediaItemOutcome::AlreadyExists,
                    message: None,
                });
                continue;
            }

            let existing_remote_series = if file.media_kind == MediaKind::Comic {
                file.group_key
                    .as_deref()
                    .and_then(|gk| remote_comic_series_by_group.get(gk).copied())
            } else {
                None
            };

            match self
                .upload_single_media_file(
                    client,
                    &cfg.server_url,
                    &api_key,
                    &file,
                    existing_remote_series,
                )
                .await
            {
                Ok((sent_bytes, created_comic_series_id)) => {
                    uploaded += 1;
                    bytes_uploaded = bytes_uploaded.saturating_add(sent_bytes);
                    if file.media_kind == MediaKind::Comic
                        && let (Some(gk), Some(remote_sid)) =
                            (file.group_key.as_ref(), created_comic_series_id)
                    {
                        remote_comic_series_by_group
                            .entry(gk.clone())
                            .or_insert(remote_sid);
                    }
                    items.push(PushMediaItemResultDto {
                        item_id: file.item_id,
                        title: file.title,
                        outcome: PushMediaItemOutcome::Uploaded,
                        message: None,
                    });
                }
                Err(PushMediaError::Forbidden(msg)) => {
                    self.update_can_upload_media(false);
                    return Err(PushMediaError::Forbidden(msg));
                }
                Err(err) => {
                    failed += 1;
                    let msg = match err {
                        PushMediaError::BadRequest(m)
                        | PushMediaError::NotConfigured(m)
                        | PushMediaError::Forbidden(m)
                        | PushMediaError::Remote(m) => m,
                    };
                    items.push(PushMediaItemResultDto {
                        item_id: file.item_id,
                        title: file.title,
                        outcome: PushMediaItemOutcome::Failed,
                        message: Some(msg),
                    });
                }
            }
        }

        let mut synced_after_push = false;
        if uploaded > 0 || already_exists > 0 {
            match self.sync_now().await {
                Ok(_) => synced_after_push = true,
                Err(err) => {
                    tracing::warn!(
                        error = %err,
                        "post-push sync_now failed after media push"
                    );
                }
            }
        }

        Ok(PushMediaResultDto {
            ok: failed == 0,
            uploaded,
            already_exists,
            skipped,
            failed,
            bytes_uploaded,
            synced_after_push,
            items,
        })
    }

    async fn upload_single_media_file(
        &self,
        client: &Client,
        server_url: &str,
        api_key: &str,
        file: &ResolvedLocalMediaFile,
        comic_target_series_id: Option<Uuid>,
    ) -> Result<(u64, Option<Uuid>), PushMediaError> {
        let upload_url = match file.media_kind {
            MediaKind::Book => format!("{server_url}/api/v1/book/books/upload"),
            MediaKind::Comic => format!("{server_url}/api/v1/comic/upload"),
            MediaKind::Music => format!("{server_url}/api/v1/music/upload"),
            MediaKind::Video => format!("{server_url}/api/v1/video/upload"),
        };

        let mut form = Form::new();
        if file.media_kind == MediaKind::Comic {
            if let Some(series_id) = comic_target_series_id {
                form = form.text("target_series_id", series_id.to_string());
            } else if let Some(ref series_title) = file.series_title {
                form = form.text("series_title", series_title.clone());
            }
        }

        let (primary_part, primary_len) =
            build_streaming_file_part(&file.path, &file.upload_filename).await?;
        let mut total_sent = primary_len;
        form = form.part("file", primary_part);

        for sidecar in &file.sidecars {
            if let Ok((sidecar_part, sidecar_len)) =
                build_streaming_file_part(&sidecar.path, &sidecar.upload_filename).await
            {
                total_sent = total_sent.saturating_add(sidecar_len);
                form = form.part("file", sidecar_part);
            }
        }

        let resp = client
            .post(&upload_url)
            .timeout(MEDIA_UPLOAD_TIMEOUT)
            .header("x-api-key", api_key)
            .multipart(form)
            .send()
            .await
            .map_err(|e| PushMediaError::Remote(format!("Upload request failed: {e}")))?;

        if resp.status() == reqwest::StatusCode::FORBIDDEN {
            return Err(PushMediaError::Forbidden(
                "Remote sync server rejected media upload: administrator permission required"
                    .into(),
            ));
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(PushMediaError::Remote(format!(
                "Remote upload failed (HTTP {status}): {body}"
            )));
        }

        let created_comic_series = if file.media_kind == MediaKind::Comic {
            resp.json::<RemoteComicUploadResponse>()
                .await
                .ok()
                .and_then(|r| r.uploaded.into_iter().next().map(|item| item.series_id))
        } else {
            None
        };

        Ok((total_sent, created_comic_series))
    }

    /// Spawns the background automatic sync loop (startup sync + debounced change sync + periodic poll).
    pub fn spawn_background_loop(
        self: &Arc<Self>,
        mut shutdown_rx: watch::Receiver<bool>,
    ) -> tokio::task::JoinHandle<()> {
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            // Brief startup delay so gateway & webview settle first.
            tokio::select! {
                _ = shutdown_rx.changed() => return,
                _ = tokio::time::sleep(STARTUP_DELAY) => {}
            }
            if mgr.status().enabled
                && let Err(err) = mgr.sync_now().await
            {
                tracing::warn!(error = %err, "initial startup sync failed");
            }

            loop {
                let interval = Duration::from_secs(clamp_interval(mgr.read_cfg().interval_secs));
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    _ = mgr.config_notify.notified() => {
                        if mgr.status().enabled
                            && let Err(err) = mgr.sync_now().await
                        {
                            tracing::warn!(error = %err, "sync after config update failed");
                        }
                    }
                    _ = mgr.debounce_notify.notified() => {
                        // Coalesce rapid page turns / playback heartbeats into a single exchange.
                        tokio::select! {
                            _ = shutdown_rx.changed() => {
                                if *shutdown_rx.borrow() {
                                    break;
                                }
                            }
                            _ = tokio::time::sleep(DEBOUNCE_WINDOW) => {}
                        }
                        if mgr.status().enabled
                            && let Err(err) = mgr.sync_now().await
                        {
                            tracing::warn!(error = %err, "debounced sync failed");
                        }
                    }
                    _ = tokio::time::sleep(interval) => {
                        if mgr.status().enabled
                            && let Err(err) = mgr.sync_now().await
                        {
                            tracing::warn!(error = %err, "periodic background sync failed");
                        }
                    }
                }
            }
        })
    }
}

async fn build_streaming_file_part(
    path: &Path,
    upload_filename: &str,
) -> Result<(Part, u64), PushMediaError> {
    let file = tokio::fs::File::open(path).await.map_err(|e| {
        PushMediaError::Remote(format!(
            "Failed to open local file '{}' for upload: {e}",
            path.display()
        ))
    })?;
    let file_len = file
        .metadata()
        .await
        .map_err(|e| {
            PushMediaError::Remote(format!(
                "Failed to inspect local file '{}': {e}",
                path.display()
            ))
        })?
        .len();

    let byte_stream = stream::try_unfold(
        (file, vec![0_u8; STREAM_CHUNK_BYTES]),
        |(mut f, mut buf)| async move {
            match f.read(&mut buf).await {
                Ok(0) => Ok(None),
                Ok(n) => {
                    let chunk = Bytes::copy_from_slice(&buf[..n]);
                    Ok(Some((chunk, (f, buf))))
                }
                Err(err) => Err(err),
            }
        },
    );
    let body = reqwest::Body::wrap_stream(byte_stream);
    let part = Part::stream_with_length(body, file_len).file_name(upload_filename.to_string());
    Ok((part, file_len))
}

fn load_or_default(path: &PathBuf) -> anyhow::Result<PersistedSyncConfig> {
    if !path.exists() {
        return Ok(PersistedSyncConfig::default());
    }
    let raw =
        fs::read(path).with_context(|| format!("failed to read sync config {}", path.display()))?;
    if raw.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(PersistedSyncConfig::default());
    }
    match serde_json::from_slice::<PersistedSyncConfig>(&raw) {
        Ok(mut cfg) => {
            if cfg.device_id.trim().is_empty() {
                cfg.device_id = generate_device_id();
            }
            cfg.interval_secs = clamp_interval(cfg.interval_secs);
            Ok(cfg)
        }
        Err(err) => {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "corrupt sync_config.json ignored; using defaults"
            );
            Ok(PersistedSyncConfig::default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};
    use tempfile::TempDir;
    use tokio::net::TcpListener;
    use xmedia::{XMediaApp, XMediaConfig, XMediaInitOptions};
    use xmedia_core::application::dto::AuthCredential;
    use xmedia_core::application::dto::SetupAdminInput;
    use xmedia_core::domain::preferences::{ThemeMode, UiPreferences};

    #[tokio::test]
    async fn standalone_client_binds_and_syncs_bidirectionally_with_remote_server_over_http() {
        // 1. Start real remote xmedia-server over loopback TCP
        let srv_tmp = TempDir::new().unwrap();
        let srv_db = srv_tmp.path().join("server.db");
        let srv_app = XMediaApp::init_with_options(
            XMediaConfig {
                data_dir: srv_tmp.path().to_path_buf(),
                database_url: format!("sqlite:{}?mode=rwc", srv_db.display()),
                secret: "remote-sync-server-secret-1234567890".to_string(),
                jwt_ttl_secs: 3600,
                ffmpeg_bin: "ffmpeg".to_string(),
                external_web_dir: None,
            },
            XMediaInitOptions::default(),
        )
        .await
        .unwrap();
        let srv_session = srv_app
            .auth
            .setup_initial_admin(SetupAdminInput {
                username: "alice".to_string(),
                display_name: Some("Alice".to_string()),
                password: "password123".to_string(),
            })
            .await
            .unwrap();
        let srv_actor = srv_app
            .auth
            .authenticate(AuthCredential::Jwt(&srv_session.token), None)
            .await
            .unwrap();
        let mut srv_prefs = srv_actor.preferences.clone();
        srv_prefs.apply_ui(UiPreferences {
            theme_mode: ThemeMode::Dark,
            seed_color: Some("#2563eb".to_string()),
            ..UiPreferences::default()
        });
        srv_app
            .auth
            .update_preferences(&srv_actor, srv_prefs)
            .await
            .unwrap();

        let (_srv_arc, srv_router, _) = srv_app.into_embedded_host();
        let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
            .await
            .unwrap();
        let srv_addr = listener.local_addr().unwrap();
        let srv_url = format!("http://{srv_addr}");
        let srv_handle = tokio::spawn(async move {
            let _ = axum::serve(listener, srv_router).await;
        });

        // 2. Start standalone client LocalEngine + SyncClientManager
        let cli_tmp = TempDir::new().unwrap();
        let (local_engine, _cli_router) = LocalEngine::start(cli_tmp.path().to_path_buf(), None)
            .await
            .unwrap();
        let http = Client::builder().build().unwrap();
        let mgr = SyncClientManager::open(
            cli_tmp.path().join("sync_config.json"),
            local_engine.secret_encryption_key(),
            local_engine.clone(),
            http.clone(),
            http,
        )
        .unwrap();

        // 3. Test connection with username + password
        let test_res = mgr
            .test_connection(TestSyncConfigRequest {
                server_url: Some(srv_url.clone()),
                username: Some("alice".to_string()),
                password: Some("password123".to_string()),
                api_key: None,
                allow_insecure_tls: Some(false),
            })
            .await;
        assert!(test_res.ok, "test_connection failed: {:?}", test_res.error);
        assert_eq!(test_res.username.as_deref(), Some("alice"));

        // 4. Bind and verify API key is stored encrypted on disk
        let status = mgr
            .update_config(UpdateSyncConfigRequest {
                server_url: Some(srv_url),
                username: Some("alice".to_string()),
                password: Some("password123".to_string()),
                api_key: None,
                allow_insecure_tls: Some(false),
                enabled: Some(true),
                interval_secs: Some(120),
            })
            .await
            .unwrap();
        assert!(status.configured && status.enabled);
        let raw_disk = fs::read_to_string(cli_tmp.path().join("sync_config.json")).unwrap();
        assert!(
            !raw_disk.contains(&srv_session.user.api_key),
            "api_key must be encrypted on disk"
        );
        assert!(raw_disk.contains("enc:v1:"));

        // 5. Run sync_now -> pulls Dark UI preference from remote server into local DB
        let run = mgr.sync_now().await.unwrap();
        assert!(run.ok);
        assert!(run.pulled >= 1);
        let local_sess = local_engine.issue_auto_session().await.unwrap();
        assert_eq!(local_sess.user.preferences.ui().theme_mode, ThemeMode::Dark);
        assert_eq!(
            local_sess.user.preferences.ui().seed_color.as_deref(),
            Some("#2563eb")
        );

        srv_handle.abort();
    }
}
