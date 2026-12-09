mod crypto;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crypto::DecryptedSecret;
pub use crypto::RepositorySecretCipher;

use crate::local_engine::LocalIdentity;

const MARK_OK_THROTTLE_SECS: u64 = 60;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RepositoryProtocol {
    Opds,
    Subsonic,
    Jellyfin,
}

impl RepositoryProtocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Opds => "opds",
            Self::Subsonic => "subsonic",
            Self::Jellyfin => "jellyfin",
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Repository {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub localized_names: BTreeMap<String, String>,
    pub protocol: RepositoryProtocol,
    pub url: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub allow_insecure_tls: bool,
    #[serde(default)]
    pub last_ok_at: Option<u64>,
}

impl fmt::Debug for Repository {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted_password = if self.password.is_empty() {
            ""
        } else {
            "[REDACTED]"
        };
        f.debug_struct("Repository")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("localized_names", &self.localized_names)
            .field("protocol", &self.protocol)
            .field("url", &self.url)
            .field("username", &self.username)
            .field("password", &redacted_password)
            .field("allow_insecure_tls", &self.allow_insecure_tls)
            .field("last_ok_at", &self.last_ok_at)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepositorySummaryDto {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub localized_names: BTreeMap<String, String>,
    pub protocol: RepositoryProtocol,
    pub url: String,
    pub username: String,
    pub has_password: bool,
    pub allow_insecure_tls: bool,
    pub last_ok_at: Option<u64>,
}

impl From<&Repository> for RepositorySummaryDto {
    fn from(repo: &Repository) -> Self {
        Self {
            id: repo.id.clone(),
            name: repo.name.clone(),
            localized_names: repo.localized_names.clone(),
            protocol: repo.protocol,
            url: repo.url.clone(),
            username: repo.username.clone(),
            has_password: !repo.password.is_empty(),
            allow_insecure_tls: repo.allow_insecure_tls,
            last_ok_at: repo.last_ok_at,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersistedRepositories {
    #[serde(default, alias = "sources")]
    pub repositories: Vec<Repository>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateRepositoryInput {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub localized_names: BTreeMap<String, String>,
    pub protocol: RepositoryProtocol,
    pub url: String,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub allow_insecure_tls: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateRepositoryInput {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub localized_names: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub protocol: Option<RepositoryProtocol>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub clear_password: bool,
    #[serde(default)]
    pub allow_insecure_tls: Option<bool>,
}

#[derive(Debug, Clone)]
pub enum RepositoryStoreError {
    InvalidUrl(String),
    InvalidInput(String),
    NotFound(String),
    Io(String),
}

impl fmt::Display for RepositoryStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(msg)
            | Self::InvalidInput(msg)
            | Self::NotFound(msg)
            | Self::Io(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for RepositoryStoreError {}

pub type SharedRepositoryStore = Arc<RwLock<RepositoryStore>>;

pub struct PendingRepositoryPersist {
    storage_path: PathBuf,
    snapshot: PersistedRepositories,
    cipher: RepositorySecretCipher,
    revision: u64,
    persist_lock: Arc<Mutex<()>>,
    persisted_revision: Arc<AtomicU64>,
}

impl PendingRepositoryPersist {
    pub fn persist(self) -> Result<(), RepositoryStoreError> {
        let _guard = self
            .persist_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.persisted_revision.load(Ordering::Acquire) >= self.revision {
            return Ok(());
        }
        persist_atomic(&self.storage_path, &self.snapshot, &self.cipher)?;
        self.persisted_revision
            .fetch_max(self.revision, Ordering::AcqRel);
        Ok(())
    }
}

pub struct PendingRepositoryMutation {
    storage_path: PathBuf,
    next: PersistedRepositories,
    cipher: RepositorySecretCipher,
    summary: Option<RepositorySummaryDto>,
    removed_id: Option<String>,
    revision: u64,
    persist_lock: Arc<Mutex<()>>,
    persisted_revision: Arc<AtomicU64>,
}

impl PendingRepositoryMutation {
    pub fn persist(self) -> Result<PersistedRepositoryMutation, RepositoryStoreError> {
        let _guard = self
            .persist_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        persist_atomic(&self.storage_path, &self.next, &self.cipher)?;
        self.persisted_revision
            .fetch_max(self.revision, Ordering::AcqRel);
        Ok(PersistedRepositoryMutation {
            next: self.next,
            summary: self.summary,
            removed_id: self.removed_id,
            revision: self.revision,
        })
    }
}

pub struct PersistedRepositoryMutation {
    next: PersistedRepositories,
    summary: Option<RepositorySummaryDto>,
    removed_id: Option<String>,
    revision: u64,
}

#[derive(Debug)]
pub struct RepositoryStore {
    storage_path: PathBuf,
    data: PersistedRepositories,
    cipher: RepositorySecretCipher,
    last_ok_persisted: HashMap<String, u64>,
    revision: u64,
    persist_lock: Arc<Mutex<()>>,
    persisted_revision: Arc<AtomicU64>,
}

impl RepositoryStore {
    pub fn load(storage_path: PathBuf) -> anyhow::Result<Self> {
        let identity_dir = storage_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let identity = LocalIdentity::load_or_create(&identity_dir.join("local_identity.json"))?;
        Self::load_with_key(storage_path, identity.derive_secret_encryption_key())
    }

    pub fn load_with_key(storage_path: PathBuf, key: [u8; 32]) -> anyhow::Result<Self> {
        let cipher = RepositorySecretCipher::new(key);
        let mut migrated_from_legacy_path: Option<PathBuf> = None;

        let read_path = if storage_path.exists() {
            storage_path.clone()
        } else {
            let legacy_path = storage_path
                .parent()
                .map(|dir| dir.join("remote_sources.json"));
            if let Some(legacy) = legacy_path
                && legacy != storage_path
                && legacy.exists()
            {
                migrated_from_legacy_path = Some(legacy.clone());
                legacy
            } else {
                storage_path.clone()
            }
        };

        let mut data = match fs::read(&read_path) {
            Ok(raw) if raw.iter().all(|b| b.is_ascii_whitespace()) => {
                PersistedRepositories::default()
            }
            Ok(raw) => match serde_json::from_slice::<PersistedRepositories>(&raw) {
                Ok(parsed) => parsed,
                Err(err) => {
                    discard_corrupt_repositories_file(&read_path, &err.to_string());
                    migrated_from_legacy_path = None;
                    PersistedRepositories::default()
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                PersistedRepositories::default()
            }
            Err(err) => {
                return Err(err).with_context(|| {
                    format!("failed to read repositories file {}", read_path.display())
                });
            }
        };

        let mut last_ok_persisted = HashMap::new();
        let mut needs_migration_persist = migrated_from_legacy_path.is_some();
        for repo in &mut data.repositories {
            if let Ok(normalized) = normalize_repository_url(&repo.url) {
                repo.url = normalized;
            }
            if let Ok(normalized_names) =
                normalize_localized_names(std::mem::take(&mut repo.localized_names))
            {
                repo.localized_names = normalized_names;
            }
            match cipher.decrypt_or_migrate(&repo.id, &repo.password) {
                DecryptedSecret::Empty => {}
                DecryptedSecret::Decrypted(plain) => {
                    repo.password = plain;
                }
                DecryptedSecret::MigratedPlaintext(plain) => {
                    repo.password = plain;
                    needs_migration_persist = true;
                }
                DecryptedSecret::Undecryptable => {
                    tracing::warn!(
                        repository_id = %repo.id,
                        "repository password could not be decrypted with current local identity; clearing stale secret"
                    );
                    repo.password.clear();
                    needs_migration_persist = true;
                }
            }
            if let Some(ts) = repo.last_ok_at {
                last_ok_persisted.insert(repo.id.clone(), ts);
            }
        }

        if needs_migration_persist {
            persist_atomic(&storage_path, &data, &cipher)
                .map_err(|e| anyhow::anyhow!("failed migrating repositories.json secrets: {e}"))?;
            if let Some(legacy) = migrated_from_legacy_path {
                let _ = fs::remove_file(legacy);
            }
        }

        Ok(Self {
            storage_path,
            data,
            cipher,
            last_ok_persisted,
            revision: 0,
            persist_lock: Arc::new(Mutex::new(())),
            persisted_revision: Arc::new(AtomicU64::new(0)),
        })
    }

    pub fn open_shared(storage_path: PathBuf) -> anyhow::Result<SharedRepositoryStore> {
        Ok(Arc::new(RwLock::new(Self::load(storage_path)?)))
    }

    pub fn open_shared_with_key(
        storage_path: PathBuf,
        key: [u8; 32],
    ) -> anyhow::Result<SharedRepositoryStore> {
        Ok(Arc::new(RwLock::new(Self::load_with_key(
            storage_path,
            key,
        )?)))
    }

    pub fn storage_path(&self) -> &Path {
        &self.storage_path
    }

    pub fn count(&self) -> usize {
        self.data.repositories.len()
    }

    pub fn list_summaries(&self) -> Vec<RepositorySummaryDto> {
        self.data
            .repositories
            .iter()
            .map(RepositorySummaryDto::from)
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<Repository> {
        self.data.repositories.iter().find(|r| r.id == id).cloned()
    }

    fn make_pending_mutation(
        &self,
        next: PersistedRepositories,
        summary: Option<RepositorySummaryDto>,
        removed_id: Option<String>,
    ) -> PendingRepositoryMutation {
        PendingRepositoryMutation {
            storage_path: self.storage_path.clone(),
            next,
            cipher: self.cipher.clone(),
            summary,
            removed_id,
            revision: self.revision.saturating_add(1),
            persist_lock: self.persist_lock.clone(),
            persisted_revision: self.persisted_revision.clone(),
        }
    }

    pub fn prepare_create(
        &self,
        input: CreateRepositoryInput,
    ) -> Result<PendingRepositoryMutation, RepositoryStoreError> {
        let normalized_url = normalize_repository_url(&input.url)?;
        let localized_names = normalize_localized_names(input.localized_names)?;
        let name = {
            let trimmed = input.name.trim();
            if !trimmed.is_empty() {
                trimmed.to_string()
            } else if let Some(first_localized) = localized_names.values().next() {
                first_localized.clone()
            } else {
                default_repository_name(input.protocol, &normalized_url)
            }
        };

        let repository = Repository {
            id: Uuid::new_v4().to_string(),
            name,
            localized_names,
            protocol: input.protocol,
            url: normalized_url,
            username: input.username.unwrap_or_default().trim().to_string(),
            password: input.password.unwrap_or_default(),
            allow_insecure_tls: input.allow_insecure_tls,
            last_ok_at: None,
        };

        let summary = RepositorySummaryDto::from(&repository);
        let mut next = self.data.clone();
        next.repositories.push(repository);
        Ok(self.make_pending_mutation(next, Some(summary), None))
    }

    pub fn prepare_update(
        &self,
        id: &str,
        input: UpdateRepositoryInput,
    ) -> Result<PendingRepositoryMutation, RepositoryStoreError> {
        let mut next = self.data.clone();
        let Some(existing) = next.repositories.iter_mut().find(|r| r.id == id) else {
            return Err(RepositoryStoreError::NotFound(format!(
                "Repository '{id}' not found"
            )));
        };

        if let Some(protocol) = input.protocol {
            existing.protocol = protocol;
        }
        if let Some(raw_url) = input.url {
            existing.url = normalize_repository_url(&raw_url)?;
        }
        if let Some(raw_localized_names) = input.localized_names {
            existing.localized_names = normalize_localized_names(raw_localized_names)?;
        }
        if let Some(raw_name) = input.name {
            let trimmed = raw_name.trim();
            existing.name = if !trimmed.is_empty() {
                trimmed.to_string()
            } else if let Some(first_localized) = existing.localized_names.values().next() {
                first_localized.clone()
            } else {
                default_repository_name(existing.protocol, &existing.url)
            };
        }
        if let Some(username) = input.username {
            existing.username = username.trim().to_string();
        }
        if input.clear_password {
            existing.password.clear();
        } else if let Some(password) = input.password
            && !password.is_empty()
        {
            // Keep existing password when password is None or empty unless clear_password is set.
            existing.password = password;
        }
        if let Some(allow_insecure_tls) = input.allow_insecure_tls {
            existing.allow_insecure_tls = allow_insecure_tls;
        }

        let summary = RepositorySummaryDto::from(&*existing);
        Ok(self.make_pending_mutation(next, Some(summary), None))
    }

    pub fn prepare_delete(
        &self,
        id: &str,
    ) -> Result<PendingRepositoryMutation, RepositoryStoreError> {
        let mut next = self.data.clone();
        let before = next.repositories.len();
        next.repositories.retain(|r| r.id != id);
        if next.repositories.len() == before {
            return Err(RepositoryStoreError::NotFound(format!(
                "Repository '{id}' not found"
            )));
        }
        Ok(self.make_pending_mutation(next, None, Some(id.to_string())))
    }

    pub fn commit_mutation(
        &mut self,
        mut persisted: PersistedRepositoryMutation,
    ) -> (Option<RepositorySummaryDto>, Vec<RepositorySummaryDto>) {
        // Preserve any concurrent in-memory `last_ok_at` updates that arrived while persisting.
        let latest_ok: HashMap<&str, u64> = self
            .data
            .repositories
            .iter()
            .filter_map(|r| r.last_ok_at.map(|ts| (r.id.as_str(), ts)))
            .collect();
        for repo in &mut persisted.next.repositories {
            if let Some(&ts) = latest_ok.get(repo.id.as_str()) {
                repo.last_ok_at = Some(repo.last_ok_at.map_or(ts, |prev| prev.max(ts)));
            }
        }
        let mut summary = persisted.summary;
        if let Some(sum) = &mut summary
            && let Some(updated) = persisted.next.repositories.iter().find(|r| r.id == sum.id)
        {
            sum.last_ok_at = updated.last_ok_at;
        }
        if let Some(removed_id) = &persisted.removed_id {
            self.last_ok_persisted.remove(removed_id);
        }
        self.data = persisted.next;
        self.revision = self.revision.max(persisted.revision);
        (summary, self.list_summaries())
    }

    pub fn create(
        &mut self,
        input: CreateRepositoryInput,
    ) -> Result<(RepositorySummaryDto, Vec<RepositorySummaryDto>), RepositoryStoreError> {
        let persisted = self.prepare_create(input)?.persist()?;
        let (summary, list) = self.commit_mutation(persisted);
        Ok((
            summary.expect("create mutation always produces a summary"),
            list,
        ))
    }

    pub fn update(
        &mut self,
        id: &str,
        input: UpdateRepositoryInput,
    ) -> Result<(RepositorySummaryDto, Vec<RepositorySummaryDto>), RepositoryStoreError> {
        let persisted = self.prepare_update(id, input)?.persist()?;
        let (summary, list) = self.commit_mutation(persisted);
        Ok((
            summary.expect("update mutation always produces a summary"),
            list,
        ))
    }

    pub fn delete(&mut self, id: &str) -> Result<Vec<RepositorySummaryDto>, RepositoryStoreError> {
        let persisted = self.prepare_delete(id)?.persist()?;
        let (_, list) = self.commit_mutation(persisted);
        Ok(list)
    }

    pub fn mark_ok_throttled(&mut self, id: &str) -> Option<PendingRepositoryPersist> {
        let now = unix_timestamp_secs();
        let entry = self.data.repositories.iter_mut().find(|r| r.id == id)?;
        entry.last_ok_at = Some(now);

        let should_persist = self
            .last_ok_persisted
            .get(id)
            .is_none_or(|&prev| now.saturating_sub(prev) >= MARK_OK_THROTTLE_SECS);
        if !should_persist {
            return None;
        }

        self.last_ok_persisted.insert(id.to_string(), now);
        self.revision = self.revision.saturating_add(1);
        Some(PendingRepositoryPersist {
            storage_path: self.storage_path.clone(),
            snapshot: self.data.clone(),
            cipher: self.cipher.clone(),
            revision: self.revision,
            persist_lock: self.persist_lock.clone(),
            persisted_revision: self.persisted_revision.clone(),
        })
    }
}

pub fn normalize_localized_names(
    raw: BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, RepositoryStoreError> {
    let mut normalized = BTreeMap::new();
    for (raw_locale, raw_value) in raw {
        let locale = raw_locale.trim();
        let value = raw_value.trim();
        if locale.is_empty() || value.is_empty() {
            continue;
        }
        if locale.len() > 32
            || !locale
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        {
            return Err(RepositoryStoreError::InvalidInput(format!(
                "Invalid locale code '{locale}' for localized repository name"
            )));
        }
        if value.chars().count() > 128 {
            return Err(RepositoryStoreError::InvalidInput(
                "Localized repository name must be at most 128 characters".to_string(),
            ));
        }
        normalized.insert(locale.to_string(), value.to_string());
    }
    if normalized.len() > 32 {
        return Err(RepositoryStoreError::InvalidInput(
            "At most 32 localized repository names are supported".to_string(),
        ));
    }
    Ok(normalized)
}

pub fn is_same_origin(a: &Url, b: &Url) -> bool {
    matches!(a.scheme(), "http" | "https")
        && matches!(b.scheme(), "http" | "https")
        && a.origin().is_tuple()
        && a.origin() == b.origin()
}

pub fn normalize_repository_url(raw: &str) -> Result<String, RepositoryStoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(RepositoryStoreError::InvalidUrl(
            "Repository URL must not be empty".to_string(),
        ));
    }

    let parsed = Url::parse(trimmed)
        .map_err(|e| RepositoryStoreError::InvalidUrl(format!("Invalid repository URL: {e}")))?;

    match parsed.scheme() {
        "http" | "https" => {}
        scheme => {
            return Err(RepositoryStoreError::InvalidUrl(format!(
                "Unsupported URL scheme '{scheme}': only http and https are allowed"
            )));
        }
    }

    if parsed.host_str().is_none_or(|h| h.is_empty()) {
        return Err(RepositoryStoreError::InvalidUrl(
            "Repository URL must include a valid host".to_string(),
        ));
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(RepositoryStoreError::InvalidUrl(
            "Repository URL must not contain embedded credentials".to_string(),
        ));
    }

    if parsed.fragment().is_some() {
        return Err(RepositoryStoreError::InvalidUrl(
            "Repository URL must not contain a URL fragment".to_string(),
        ));
    }

    let serialized = if parsed.query().is_some() {
        parsed.as_str().to_string()
    } else {
        parsed.as_str().trim_end_matches('/').to_string()
    };
    Ok(serialized)
}

pub fn default_repository_name(protocol: RepositoryProtocol, normalized_url: &str) -> String {
    let label = match protocol {
        RepositoryProtocol::Opds => "OPDS",
        RepositoryProtocol::Subsonic => "Subsonic",
        RepositoryProtocol::Jellyfin => "Jellyfin",
    };
    if let Ok(parsed) = Url::parse(normalized_url)
        && let Some(host) = parsed.host_str()
    {
        return match parsed.port() {
            Some(port) => format!("{label} ({host}:{port})"),
            None => format!("{label} ({host})"),
        };
    }
    format!("{label} ({normalized_url})")
}

fn unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn discard_corrupt_repositories_file(path: &Path, reason: &str) {
    // Never rename or copy raw `repositories.json` into `.corrupt.*.bak`, since a manually edited
    // or legacy file could contain plaintext secrets.
    let _ = fs::remove_file(path);
    tracing::warn!(
        path = %path.display(),
        error = %reason,
        "repositories file was corrupt; removed without writing plaintext backup and fell back to empty list"
    );
}

fn persist_atomic(
    path: &Path,
    data: &PersistedRepositories,
    cipher: &RepositorySecretCipher,
) -> Result<(), RepositoryStoreError> {
    let mut on_disk = data.clone();
    for repo in &mut on_disk.repositories {
        if !repo.password.is_empty() {
            repo.password = cipher.encrypt(&repo.id, &repo.password)?;
        }
    }

    let payload = serde_json::to_vec_pretty(&on_disk)
        .map_err(|e| RepositoryStoreError::Io(format!("Failed to serialize repositories: {e}")))?;

    crate::atomic_fs::write_private_file_atomic(path, &payload).map_err(|e| {
        RepositoryStoreError::Io(format!(
            "Failed to atomically persist {}: {e}",
            path.display()
        ))
    })
}
