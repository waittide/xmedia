use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::atomic_fs::write_private_file_atomic;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppConfig {
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_dir: Option<String>,
    #[cfg(target_os = "android")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_tree: Option<String>,
}

impl AppConfig {
    fn select_directory(&mut self, value: Option<String>) {
        #[cfg(target_os = "android")]
        {
            // Document providers cannot supply paths suitable for native decoders.
            // Keep the active local root intact when a tree is selected.
            if value
                .as_deref()
                .is_some_and(|s| s.starts_with("content://"))
            {
                self.storage_tree = value;
                return;
            }
            self.storage_tree = None;
        }
        self.storage_dir = value;
    }
    pub fn normalized_storage_dir(&self) -> Option<PathBuf> {
        self.storage_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    }
}

#[derive(Clone)]
pub struct AppConfigStore {
    path: PathBuf,
    inner: Arc<RwLock<AppConfig>>,
}

impl AppConfigStore {
    pub fn open(path: PathBuf) -> Self {
        let initial = load_app_config(&path);
        Self {
            path,
            inner: Arc::new(RwLock::new(initial)),
        }
    }

    pub fn snapshot(&self) -> AppConfig {
        self.inner.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn onboarding_completed(&self) -> bool {
        self.inner
            .read()
            .map(|g| g.onboarding_completed)
            .unwrap_or(false)
    }

    pub fn storage_dir(&self) -> Option<String> {
        let cfg = self.inner.read().ok()?;
        #[cfg(target_os = "android")]
        if cfg.storage_tree.is_some() {
            return cfg.storage_tree.clone();
        }
        cfg.storage_dir.clone()
    }

    pub fn set_storage_dir(&self, storage_dir: Option<String>) -> std::io::Result<AppConfig> {
        let cleaned = clean_optional_dir(storage_dir);
        let next = {
            let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
            let mut candidate = guard.clone();
            candidate.select_directory(cleaned);
            persist_app_config(&self.path, &candidate)?;
            *guard = candidate.clone();
            candidate
        };
        Ok(next)
    }

    pub fn set_onboarding_completed(
        &self,
        completed: bool,
        storage_dir_update: Option<Option<String>>,
    ) -> std::io::Result<AppConfig> {
        let next = {
            let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
            let mut candidate = guard.clone();
            candidate.onboarding_completed = completed;
            if let Some(dir_opt) = storage_dir_update {
                candidate.select_directory(clean_optional_dir(dir_opt));
            }
            persist_app_config(&self.path, &candidate)?;
            *guard = candidate.clone();
            candidate
        };
        Ok(next)
    }
}

fn clean_optional_dir(raw: Option<String>) -> Option<String> {
    raw.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn load_app_config(path: &Path) -> AppConfig {
    let raw = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return AppConfig::default(),
        Err(err) => {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "failed to read standalone app_config.json; falling back to defaults"
            );
            return AppConfig::default();
        }
    };
    match serde_json::from_str::<AppConfig>(&raw) {
        Ok(mut cfg) => {
            cfg.storage_dir = clean_optional_dir(cfg.storage_dir);
            cfg
        }
        Err(err) => {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "standalone app_config.json is corrupt; falling back to defaults"
            );
            AppConfig::default()
        }
    }
}

fn persist_app_config(path: &Path, cfg: &AppConfig) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(cfg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    write_private_file_atomic(path, &json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn app_config_defaults_persist_and_recover_from_corrupt_json() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("app_config.json");

        let store = AppConfigStore::open(path.clone());
        assert!(!store.onboarding_completed());
        assert_eq!(store.storage_dir(), None);

        let updated = store
            .set_onboarding_completed(true, Some(Some("  /tmp/xmedia-media  ".into())))
            .unwrap();
        assert!(updated.onboarding_completed);
        assert_eq!(updated.storage_dir.as_deref(), Some("/tmp/xmedia-media"));

        let reloaded = AppConfigStore::open(path.clone());
        assert!(reloaded.onboarding_completed());
        assert_eq!(reloaded.storage_dir().as_deref(), Some("/tmp/xmedia-media"));

        reloaded.set_storage_dir(Some("   ".into())).unwrap();
        assert_eq!(reloaded.storage_dir(), None);

        fs::write(&path, b"{corrupt").unwrap();
        let recovered = AppConfigStore::open(path);
        assert!(!recovered.onboarding_completed());
        assert_eq!(recovered.storage_dir(), None);
    }
}
