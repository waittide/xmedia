use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use anyhow::Context;
use axum::Router;
use axum::http::HeaderValue;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use xmedia::{XMediaApp, XMediaConfig, XMediaInitOptions};
use xmedia_core::application::auth::AuthService;
use xmedia_core::application::dto::{AuthCredential, AuthSessionDto, SetupAdminInput};
use xmedia_core::application::library::LibraryService;
use xmedia_core::domain::error::DomainError;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::user::User;
use xmedia_core::http::{AUTH_COOKIE_NAME, configure_temp_dir};
use xmedia_core::infra::events::BroadcastEventHub;
use xmedia_core::infra::media_root::ManagedMediaRoot;

use crate::remote_common::RemoteClientError;

pub const LOCAL_ADMIN_USERNAME: &str = "local";
pub const LOCAL_ADMIN_DISPLAY_NAME: &str = "Local";
pub const LOCAL_JWT_TTL_SECS: u64 = 30 * 86_400;

pub type BoxImportFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalImportedMedia {
    pub id: String,
    pub title: String,
}

/// Direct in-process port for importing downloaded remote OPDS/Subsonic media into the
/// standalone local library without issuing loopback TCP HTTP requests.
pub trait LocalMediaImporter: Send + Sync {
    fn import_media<'a>(
        &'a self,
        kind: MediaKind,
        filename: String,
        data: Bytes,
    ) -> BoxImportFuture<'a, Result<LocalImportedMedia, RemoteClientError>>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalIdentity {
    pub username: String,
    pub jwt_secret: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_password: Option<String>,
}

impl LocalIdentity {
    pub fn load_or_create(path: &Path) -> anyhow::Result<Self> {
        if path.exists() {
            match fs::read(path) {
                Ok(raw) if raw.iter().all(|b| b.is_ascii_whitespace()) => {}
                Ok(raw) => match serde_json::from_slice::<Self>(&raw) {
                    Ok(mut parsed) => {
                        if parsed.username.trim().is_empty() {
                            parsed.username = LOCAL_ADMIN_USERNAME.to_string();
                        }
                        if parsed.jwt_secret.trim().len() >= 32 {
                            return Ok(parsed);
                        }
                    }
                    Err(err) => {
                        discard_corrupt_identity(path, &err.to_string());
                    }
                },
                Err(err) => {
                    discard_corrupt_identity(path, &err.to_string());
                }
            }
        }

        let generated = Self {
            username: LOCAL_ADMIN_USERNAME.to_string(),
            jwt_secret: format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple()),
            local_password: None,
        };
        persist_identity_atomic(path, &generated)?;
        Ok(generated)
    }

    pub fn derive_secret_encryption_key(&self) -> [u8; 32] {
        let mut sha = Sha256::new();
        sha.update(b"xmedia-app:remote-sources:aes256gcm:v1:");
        sha.update(self.jwt_secret.as_bytes());
        let digest = sha.finalize();
        let mut key = [0u8; 32];
        key.copy_from_slice(&digest);
        key
    }
}

#[derive(Clone)]
pub struct LocalEngine {
    auth: Arc<AuthService>,
    pub libraries: Arc<LibraryService>,
    pub events: Arc<BroadcastEventHub>,
    pub media_root: ManagedMediaRoot,
    pub enabled_modules: Vec<MediaKind>,
    pub data_dir: PathBuf,
    pub temp_dir: PathBuf,
    identity: LocalIdentity,
    app: Arc<XMediaApp>,
}

impl LocalEngine {
    pub async fn start(
        data_dir: PathBuf,
        external_web_dir: Option<PathBuf>,
    ) -> anyhow::Result<(Self, Router)> {
        let media_root = ManagedMediaRoot::new(&data_dir);
        Self::start_with_media_root(data_dir, external_web_dir, media_root).await
    }

    pub async fn start_with_media_root(
        data_dir: PathBuf,
        external_web_dir: Option<PathBuf>,
        media_root: ManagedMediaRoot,
    ) -> anyhow::Result<(Self, Router)> {
        fs::create_dir_all(&data_dir).with_context(|| {
            format!(
                "failed to create standalone data directory {}",
                data_dir.display()
            )
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Err(err) = fs::set_permissions(&data_dir, fs::Permissions::from_mode(0o700)) {
                tracing::warn!(
                    path = %data_dir.display(),
                    error = %err,
                    "failed to tighten permissions on standalone data directory"
                );
            }
        }

        let temp_dir = configure_temp_dir(data_dir.join("tmp")).with_context(|| {
            format!(
                "failed to prepare standalone temp directory {}",
                data_dir.join("tmp").display()
            )
        })?;

        let identity_path = data_dir.join("local_identity.json");
        let identity = LocalIdentity::load_or_create(&identity_path)?;

        let db_path = data_dir.join("xmedia.db");
        let ffmpeg_bin = std::env::var("XMEDIA_FFMPEG_BIN")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "ffmpeg".to_string());

        let app = XMediaApp::init_with_options(
            XMediaConfig {
                data_dir: data_dir.clone(),
                database_url: format!("sqlite:{}", db_path.display()),
                secret: identity.jwt_secret.clone(),
                jwt_ttl_secs: LOCAL_JWT_TTL_SECS,
                ffmpeg_bin,
                external_web_dir,
            },
            XMediaInitOptions {
                disable_open_protocols: true,
                media_root: Some(media_root.clone()),
                ..Default::default()
            },
        )
        .await?;

        let setup_status = app
            .auth
            .setup_status()
            .await
            .map_err(|e| anyhow::anyhow!("failed to inspect local auth setup status: {e}"))?;
        if setup_status.needs_setup {
            let bootstrap_password = identity
                .local_password
                .clone()
                .filter(|p| p.len() >= 6)
                .unwrap_or_else(|| format!("xm_{}", Uuid::new_v4().simple()));
            app.auth
                .setup_initial_admin(SetupAdminInput {
                    username: identity.username.clone(),
                    display_name: Some(LOCAL_ADMIN_DISPLAY_NAME.to_string()),
                    password: bootstrap_password,
                })
                .await
                .map_err(|e| anyhow::anyhow!("failed to create local admin account: {e}"))?;
            tracing::info!(
                username = %identity.username,
                "initialized standalone local admin account"
            );
        }

        let auth = app.auth.clone();
        let libraries = app.libraries.clone();
        let events = app.events.clone();
        let media_root = app.media_root.clone();
        let (app, router, enabled_modules) = app.into_embedded_host();
        let engine = Self {
            auth,
            libraries,
            events,
            media_root,
            enabled_modules,
            data_dir,
            temp_dir,
            identity,
            app,
        };

        Ok((engine, router))
    }

    pub async fn issue_auto_session(&self) -> anyhow::Result<AuthSessionDto> {
        self.auth
            .issue_local_admin_session(Some(&self.identity.username))
            .await
            .map_err(|e| anyhow::anyhow!("failed to issue local auto session: {e}"))
    }

    pub fn session_cookie_header(&self, token: &str) -> HeaderValue {
        let ttl = self.auth.token_ttl_seconds();
        let raw =
            format!("{AUTH_COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={ttl}");
        HeaderValue::from_str(&raw).unwrap_or_else(|_| HeaderValue::from_static(""))
    }

    pub fn secret_encryption_key(&self) -> [u8; 32] {
        self.identity.derive_secret_encryption_key()
    }

    pub fn sync_service(&self) -> Arc<xmedia::sync::SyncService> {
        self.app.sync.clone()
    }

    pub async fn resolve_local_media_files(
        &self,
        targets: &[xmedia::local_media_export::LocalMediaTarget],
    ) -> Result<xmedia::local_media_export::LocalMediaResolutionReport, String> {
        self.app
            .resolve_local_media_files(targets)
            .await
            .map_err(|e| format!("Failed to resolve local media files: {e}"))
    }

    pub async fn local_user_id(&self) -> anyhow::Result<xmedia_core::domain::user::UserId> {
        let actor = self
            .resolve_local_actor()
            .await
            .map_err(|e| anyhow::anyhow!("failed to resolve local actor: {e:?}"))?;
        Ok(actor.id)
    }

    pub async fn verify_local_admin_token(&self, token: &str) -> bool {
        matches!(
            self.auth
                .authenticate(AuthCredential::Jwt(token), None)
                .await,
            Ok(user) if user.is_active && user.role.is_admin()
        )
    }

    pub async fn import_media_from_path(
        &self,
        kind: MediaKind,
        filename: String,
        src_path: &Path,
    ) -> Result<LocalImportedMedia, RemoteClientError> {
        let actor = self.resolve_local_actor().await?;
        let (id, title) = self
            .app
            .import_local_media_from_path(&actor, kind, filename, src_path)
            .await
            .map_err(|err| map_import_error(kind.as_str(), err))?;
        if let Err(err) = self.app.sync.reapply_deferred(actor.id).await {
            tracing::warn!(
                error = %err,
                "failed to reapply deferred sync records after path-based local import"
            );
        }
        Ok(LocalImportedMedia { id, title })
    }

    async fn resolve_local_actor(&self) -> Result<User, RemoteClientError> {
        let session = self
            .issue_auto_session()
            .await
            .map_err(|e| RemoteClientError::Internal(format!("Local auth session failed: {e}")))?;
        self.auth
            .authenticate(AuthCredential::Jwt(&session.token), None)
            .await
            .map_err(|e| RemoteClientError::Internal(format!("Local actor lookup failed: {e}")))
    }
}

impl LocalMediaImporter for LocalEngine {
    fn import_media<'a>(
        &'a self,
        kind: MediaKind,
        filename: String,
        data: Bytes,
    ) -> BoxImportFuture<'a, Result<LocalImportedMedia, RemoteClientError>> {
        Box::pin(async move {
            let actor = self.resolve_local_actor().await?;
            let (id, title) = self
                .app
                .import_local_media(&actor, kind, filename, data)
                .await
                .map_err(|err| map_import_error(kind.as_str(), err))?;
            if let Err(err) = self.app.sync.reapply_deferred(actor.id).await {
                tracing::warn!(error = %err, "failed to reapply deferred sync records after local import");
            }
            Ok(LocalImportedMedia { id, title })
        })
    }
}

fn map_import_error(label: &str, err: DomainError) -> RemoteClientError {
    match err {
        DomainError::Validation(msg) => {
            RemoteClientError::BadRequest(format!("Local {label} import invalid: {msg}"))
        }
        DomainError::UnsupportedFormat(msg) => {
            RemoteClientError::Unsupported(format!("Local {label} import unsupported: {msg}"))
        }
        DomainError::Conflict(msg) => {
            RemoteClientError::BadRequest(format!("Local {label} import conflict: {msg}"))
        }
        DomainError::NotFound(msg)
        | DomainError::Unauthorized(msg)
        | DomainError::Forbidden(msg)
        | DomainError::TooManyRequests(msg) => {
            RemoteClientError::BadRequest(format!("Local {label} import rejected: {msg}"))
        }
        DomainError::RangeNotSatisfiable { total_size } => RemoteClientError::BadRequest(format!(
            "Local {label} import range error (total_size={total_size})"
        )),
        DomainError::Storage(msg) | DomainError::Persistence(msg) => {
            RemoteClientError::Internal(format!("Local {label} import failed: {msg}"))
        }
    }
}

fn discard_corrupt_identity(path: &Path, reason: &str) {
    let _ = fs::remove_file(path);
    tracing::warn!(
        path = %path.display(),
        error = %reason,
        "local identity file was corrupt; removed without writing plaintext backup and regenerated"
    );
}

fn persist_identity_atomic(path: &Path, identity: &LocalIdentity) -> anyhow::Result<()> {
    let payload = serde_json::to_vec_pretty(identity)?;
    crate::atomic_fs::write_private_file_atomic(path, &payload)
        .with_context(|| format!("failed to atomically persist {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use xmedia_core::application::dto::UpdateUserInput;

    #[test]
    fn local_identity_persists_and_reloads_stably_and_recovers_from_corruption() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("local_identity.json");

        let first = LocalIdentity::load_or_create(&path).unwrap();
        assert_eq!(first.username, LOCAL_ADMIN_USERNAME);
        assert!(first.jwt_secret.len() >= 32);
        assert!(first.local_password.is_none());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        let second = LocalIdentity::load_or_create(&path).unwrap();
        assert_eq!(second.jwt_secret, first.jwt_secret);

        // Corrupt identity file is backed up and regenerated cleanly.
        fs::write(&path, b"{corrupt").unwrap();
        let recovered = LocalIdentity::load_or_create(&path).unwrap();
        assert_eq!(recovered.username, LOCAL_ADMIN_USERNAME);
        assert!(recovered.jwt_secret.len() >= 32);
        assert_ne!(recovered.jwt_secret, first.jwt_secret);
    }

    #[tokio::test]
    async fn local_engine_auto_session_survives_password_change_and_restart() {
        let tmp = TempDir::new().unwrap();
        let (engine, _router) = LocalEngine::start(tmp.path().to_path_buf(), None)
            .await
            .unwrap();

        assert!(!engine.enabled_modules.is_empty());
        assert!(engine.temp_dir.is_dir());

        let session = engine.issue_auto_session().await.unwrap();
        assert_eq!(session.user.username, LOCAL_ADMIN_USERNAME);
        assert!(!session.token.is_empty());

        let cookie = engine.session_cookie_header(&session.token);
        let cookie_str = cookie.to_str().unwrap();
        assert!(cookie_str.contains("xmedia_token="));
        assert!(cookie_str.contains("HttpOnly"));
        assert!(cookie_str.contains("SameSite=Strict"));

        // Change admin password via AuthService and restart LocalEngine (even with wiped identity)
        let actor = engine
            .auth
            .authenticate(AuthCredential::Jwt(&session.token), None)
            .await
            .unwrap();
        engine
            .auth
            .update_user(
                &actor,
                actor.id,
                UpdateUserInput {
                    display_name: None,
                    role: None,
                    is_active: None,
                    password: Some("NewStrongPassword123!".into()),
                },
            )
            .await
            .unwrap();

        // Delete local_identity.json to simulate identity drift/recreation across a full restart
        drop(engine);
        drop(_router);
        let _ = fs::remove_file(tmp.path().join("local_identity.json"));

        let (restarted, _router2) = LocalEngine::start(tmp.path().to_path_buf(), None)
            .await
            .unwrap();
        let after_restart = restarted.issue_auto_session().await.unwrap();
        assert_eq!(after_restart.user.username, LOCAL_ADMIN_USERNAME);
        assert!(!after_restart.token.is_empty());
    }

    #[tokio::test]
    async fn local_media_importer_imports_book_in_process_without_tcp_server() {
        let tmp = TempDir::new().unwrap();
        let (engine, _router) = LocalEngine::start(tmp.path().to_path_buf(), None)
            .await
            .unwrap();
        let importer: &dyn LocalMediaImporter = &engine;
        let imported = importer
            .import_media(
                MediaKind::Book,
                "Sample Novel.txt".to_string(),
                Bytes::from_static(b"Chapter 1\n\nHello in-process import!"),
            )
            .await
            .unwrap();
        assert!(!imported.id.is_empty());
        assert_eq!(imported.title, "Sample Novel");
    }

    #[tokio::test]
    async fn local_engine_disables_open_protocol_server_routes() {
        use axum::body::Body;
        use axum::http::{Request, StatusCode};
        use tower_service::Service;

        let tmp = TempDir::new().unwrap();
        let (_engine, mut router) = LocalEngine::start(tmp.path().to_path_buf(), None)
            .await
            .unwrap();

        let ping_res = router
            .call(
                Request::builder()
                    .uri("/api/v1/ping")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ping_res.status(), StatusCode::OK);

        for disabled_uri in [
            "/opds/book/v1.2",
            "/opds/book/v2",
            "/opds/comic/v1.2",
            "/rest/ping.view",
            "/jellyfin/System/Info/Public",
        ] {
            let res = router
                .call(
                    Request::builder()
                        .uri(disabled_uri)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                res.status(),
                StatusCode::NOT_FOUND,
                "standalone local engine must not expose server protocol route {disabled_uri}"
            );
        }
    }
}
