mod dto;
mod handlers_media;
mod handlers_sources;
mod handlers_sync;
mod security;

#[cfg(test)]
mod tests;

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::middleware;
use axum::routing::{any, get, post, put};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, Semaphore, oneshot, watch};
use tokio::task::JoinHandle;

use crate::app_icon::{AppIconStore, AppIconVariant, IconApplier};
use crate::jellyfin_client::JellyfinClient;
use crate::local_engine::LocalEngine;
use crate::mobile_ui::MobileUiBridge;
use crate::opds_client::OpdsClient;
use crate::remote_sources::{RemoteSourceStore, SharedRemoteSourceStore};
use crate::subsonic_client::SubsonicClient;
use crate::sync_client::SyncClientManager;

pub use dto::{
    AppAppearanceResponse, AppHealthResponse, AppIconResponse, MutatedRemoteSourceResponse,
    RemoteSourcesListResponse, SubsonicAlbumsResponse, TestRemoteSourceRequest,
    TestRemoteSourceResponse,
};

pub const APP_HEADER_NAME: &str = "x-xmedia-app";
pub const APP_HEADER_VALUE: &str = "standalone";
pub const APP_LAUNCH_TOKEN_HEADER: &str = "x-xmedia-launch-token";

const MAX_CONCURRENT_IMPORTS: usize = 4;

#[derive(Clone)]
pub struct StandaloneGatewayState {
    pub local_engine: LocalEngine,
    pub sources: SharedRemoteSourceStore,
    pub sources_write_lock: Arc<Mutex<()>>,
    pub app_icon: AppIconStore,
    pub mobile_ui: MobileUiBridge,
    pub opds: OpdsClient,
    pub subsonic: SubsonicClient,
    pub jellyfin: JellyfinClient,
    pub sync_client: Arc<SyncClientManager>,
    pub expected_port: u16,
    pub launch_token: Option<String>,
}

impl StandaloneGatewayState {
    pub fn new(
        local_engine: LocalEngine,
        sources: SharedRemoteSourceStore,
        app_icon: AppIconStore,
        expected_port: u16,
    ) -> anyhow::Result<Self> {
        Self::new_with_mobile_ui(
            local_engine,
            sources,
            app_icon,
            MobileUiBridge::new(),
            expected_port,
        )
    }

    pub fn new_with_mobile_ui(
        local_engine: LocalEngine,
        sources: SharedRemoteSourceStore,
        app_icon: AppIconStore,
        mobile_ui: MobileUiBridge,
        expected_port: u16,
    ) -> anyhow::Result<Self> {
        Self::new_with_options(
            local_engine,
            sources,
            app_icon,
            mobile_ui,
            expected_port,
            None,
        )
    }

    pub fn new_with_options(
        local_engine: LocalEngine,
        sources: SharedRemoteSourceStore,
        app_icon: AppIconStore,
        mobile_ui: MobileUiBridge,
        expected_port: u16,
        launch_token: Option<String>,
    ) -> anyhow::Result<Self> {
        let secure = security::build_remote_http_client(false)?;
        let insecure = security::build_remote_http_client(true)?;
        let import_semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_IMPORTS));
        let opds = OpdsClient::new(
            secure.clone(),
            insecure.clone(),
            import_semaphore.clone(),
            local_engine.temp_dir.clone(),
        );
        let subsonic = SubsonicClient::new(
            secure.clone(),
            insecure.clone(),
            import_semaphore,
            local_engine.temp_dir.clone(),
        );
        let jellyfin = JellyfinClient::new(secure.clone(), insecure.clone());
        let sync_config_path = local_engine.data_dir.join("sync_config.json");
        let sync_client = SyncClientManager::open(
            sync_config_path,
            local_engine.secret_encryption_key(),
            local_engine.clone(),
            secure,
            insecure,
        )?;
        Ok(Self {
            local_engine,
            sources,
            sources_write_lock: Arc::new(Mutex::new(())),
            app_icon,
            mobile_ui,
            opds,
            subsonic,
            jellyfin,
            sync_client,
            expected_port,
            launch_token: launch_token.filter(|t| !t.trim().is_empty()),
        })
    }
}

pub fn format_gateway_url(addr: SocketAddr) -> String {
    let port = addr.port();
    match addr.ip() {
        IpAddr::V4(ip) => {
            let host = if ip.is_unspecified() {
                Ipv4Addr::LOCALHOST
            } else {
                ip
            };
            format!("http://{host}:{port}")
        }
        IpAddr::V6(ip) => {
            let host = if ip.is_unspecified() {
                Ipv6Addr::LOCALHOST
            } else {
                ip
            };
            format!("http://[{host}]:{port}")
        }
    }
}

pub struct RunningGateway {
    pub addr: SocketAddr,
    pub url: String,
    pub local_engine: LocalEngine,
    app_icon: AppIconStore,
    mobile_ui: MobileUiBridge,
    shutdown_tx: Option<oneshot::Sender<()>>,
    sync_shutdown_tx: Option<watch::Sender<bool>>,
    handle: Option<JoinHandle<()>>,
    sync_handle: Option<JoinHandle<()>>,
}

impl RunningGateway {
    pub fn current_app_icon(&self) -> AppIconVariant {
        self.app_icon.current()
    }

    pub fn mobile_ui(&self) -> &MobileUiBridge {
        &self.mobile_ui
    }

    pub async fn shutdown(mut self) {
        self.shutdown_gracefully(Duration::from_secs(5)).await;
    }

    pub async fn shutdown_gracefully(&mut self, timeout: Duration) {
        if let Some(tx) = self.sync_shutdown_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.handle.take()
            && tokio::time::timeout(timeout, handle).await.is_err()
        {
            tracing::warn!("timed out waiting for standalone local gateway shutdown");
        }
        if let Some(handle) = self.sync_handle.take() {
            handle.abort();
        }
    }
}

impl Drop for RunningGateway {
    fn drop(&mut self) {
        if let Some(tx) = self.sync_shutdown_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.sync_handle.take() {
            handle.abort();
        }
    }
}

pub fn build_gateway_router(state: StandaloneGatewayState, xmedia_router: Router) -> Router {
    let public_app_router = Router::new()
        .route("/_app", any(dto::app_not_found))
        .route("/_app/", any(dto::app_not_found))
        .route("/_app/health", get(handlers_sources::app_health))
        .route(
            "/_app/appearance",
            put(handlers_sources::set_app_appearance),
        )
        .route(
            "/_app/fullscreen",
            put(handlers_sources::set_app_fullscreen),
        )
        .route(
            "/_app/media-session",
            put(handlers_sources::set_app_media_session),
        )
        .route(
            "/_app/system-font/{slot}",
            get(handlers_sources::get_app_system_font),
        )
        .route(
            "/_app/icon",
            get(handlers_sources::get_app_icon).put(handlers_sources::set_app_icon),
        )
        .route(
            "/_app/auto-session",
            post(handlers_sources::app_auto_session),
        )
        .route("/_app/{*path}", any(dto::app_not_found))
        .with_state(state.clone());

    let protected_app_router = Router::new()
        .route(
            "/_app/remote-sources",
            get(handlers_sources::list_remote_sources).post(handlers_sources::create_remote_source),
        )
        .route(
            "/_app/remote-sources/test",
            post(handlers_sources::test_remote_source),
        )
        .route(
            "/_app/remote-sources/{id}",
            put(handlers_sources::update_remote_source)
                .delete(handlers_sources::delete_remote_source),
        )
        .route("/_app/sync/status", get(handlers_sync::get_sync_status))
        .route(
            "/_app/sync/config",
            put(handlers_sync::update_sync_config).delete(handlers_sync::clear_sync_config),
        )
        .route("/_app/sync/test", post(handlers_sync::test_sync_config))
        .route("/_app/sync/now", post(handlers_sync::trigger_sync_now))
        .route("/_app/opds/{id}/browse", get(handlers_media::opds_browse))
        .route(
            "/_app/opds/{id}/proxy-image",
            get(handlers_media::opds_proxy_image),
        )
        .route("/_app/opds/{id}/import", post(handlers_media::opds_import))
        .route(
            "/_app/subsonic/{id}/albums",
            get(handlers_media::subsonic_list_albums),
        )
        .route(
            "/_app/subsonic/{id}/albums/{album_id}",
            get(handlers_media::subsonic_get_album),
        )
        .route(
            "/_app/subsonic/{id}/search",
            get(handlers_media::subsonic_search),
        )
        .route(
            "/_app/subsonic/{id}/cover/{cover_id}",
            get(handlers_media::subsonic_proxy_cover),
        )
        .route(
            "/_app/subsonic/{id}/stream/{song_id}",
            get(handlers_media::subsonic_proxy_stream).head(handlers_media::subsonic_proxy_stream),
        )
        .route(
            "/_app/subsonic/{id}/import/{song_id}",
            post(handlers_media::subsonic_import_song),
        )
        .route(
            "/_app/jellyfin/{id}/items",
            get(handlers_media::jellyfin_list_items),
        )
        .route(
            "/_app/jellyfin/{id}/shows/{show_id}",
            get(handlers_media::jellyfin_get_show),
        )
        .route(
            "/_app/jellyfin/{id}/image/{item_id}",
            get(handlers_media::jellyfin_proxy_image),
        )
        .route(
            "/_app/jellyfin/{id}/stream/{item_id}",
            get(handlers_media::jellyfin_proxy_stream).head(handlers_media::jellyfin_proxy_stream),
        )
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            security::guard_app_session,
        ))
        .with_state(state.clone());

    public_app_router
        .merge(protected_app_router)
        .merge(xmedia_router.layer(middleware::from_fn_with_state(
            state.clone(),
            handlers_sync::notify_local_sync_on_mutation,
        )))
        .layer(middleware::from_fn_with_state(
            state,
            security::guard_app_loopback_request,
        ))
}

pub async fn start_gateway(
    bind_addr: SocketAddr,
    data_dir: PathBuf,
    external_web_dir: Option<PathBuf>,
) -> anyhow::Result<RunningGateway> {
    start_gateway_with_icon_applier(bind_addr, data_dir, external_web_dir, None).await
}

pub async fn start_gateway_with_icon_applier(
    bind_addr: SocketAddr,
    data_dir: PathBuf,
    external_web_dir: Option<PathBuf>,
    icon_applier: Option<IconApplier>,
) -> anyhow::Result<RunningGateway> {
    start_gateway_with_options(bind_addr, data_dir, external_web_dir, icon_applier, None).await
}

pub async fn start_gateway_with_options(
    bind_addr: SocketAddr,
    data_dir: PathBuf,
    external_web_dir: Option<PathBuf>,
    icon_applier: Option<IconApplier>,
    launch_token: Option<String>,
) -> anyhow::Result<RunningGateway> {
    let app_icon_path = data_dir.join("app_icon.txt");
    let sources_path = data_dir.join("remote_sources.json");
    let (local_engine, xmedia_router) = LocalEngine::start(data_dir, external_web_dir).await?;
    let sources = RemoteSourceStore::open_shared_with_key(
        sources_path,
        local_engine.secret_encryption_key(),
    )?;
    let mobile_ui = MobileUiBridge::new();
    let effective_applier: Option<IconApplier> = icon_applier.or_else(|| {
        let bridge = mobile_ui.clone();
        Some(Arc::new(move |variant| {
            bridge.apply_app_icon(variant);
        }))
    });
    let app_icon = AppIconStore::open(app_icon_path, effective_applier);
    mobile_ui.apply_app_icon(app_icon.current());

    let listener = TcpListener::bind(bind_addr).await?;
    let addr = listener.local_addr()?;
    let url = format_gateway_url(addr);

    let state = StandaloneGatewayState::new_with_options(
        local_engine.clone(),
        sources,
        app_icon.clone(),
        mobile_ui.clone(),
        addr.port(),
        launch_token,
    )?;
    let sync_client = state.sync_client.clone();
    let router = build_gateway_router(state, xmedia_router);

    let (sync_shutdown_tx, sync_shutdown_rx) = watch::channel(false);
    let sync_handle = sync_client.spawn_background_loop(sync_shutdown_rx);

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let handle = tokio::spawn(async move {
        let server = axum::serve(listener, router).with_graceful_shutdown(async move {
            let _ = shutdown_rx.await;
        });
        if let Err(err) = server.await {
            tracing::error!(error = %err, "standalone local loopback gateway exited with error");
        }
    });

    Ok(RunningGateway {
        addr,
        url,
        local_engine,
        app_icon,
        mobile_ui,
        shutdown_tx: Some(shutdown_tx),
        sync_shutdown_tx: Some(sync_shutdown_tx),
        handle: Some(handle),
        sync_handle: Some(sync_handle),
    })
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}

pub async fn run_gateway_forever(
    bind_addr: SocketAddr,
    data_dir: PathBuf,
    external_web_dir: Option<PathBuf>,
) -> anyhow::Result<()> {
    let app_icon_path = data_dir.join("app_icon.txt");
    let sources_path = data_dir.join("remote_sources.json");
    let (local_engine, xmedia_router) = LocalEngine::start(data_dir, external_web_dir).await?;
    let sources = RemoteSourceStore::open_shared_with_key(
        sources_path,
        local_engine.secret_encryption_key(),
    )?;
    let app_icon = AppIconStore::open(app_icon_path, None);

    let listener = TcpListener::bind(bind_addr).await?;
    let addr = listener.local_addr()?;
    let url = format_gateway_url(addr);

    let state = StandaloneGatewayState::new(local_engine, sources, app_icon, addr.port())?;
    let sync_client = state.sync_client.clone();
    let router = build_gateway_router(state, xmedia_router);

    let (sync_shutdown_tx, sync_shutdown_rx) = watch::channel(false);
    let _sync_handle = sync_client.spawn_background_loop(sync_shutdown_rx);

    tracing::info!(%url, "XMedia standalone local loopback gateway listening");
    println!("XMEDIA_GATEWAY_URL={url}");
    let _ = std::io::Write::flush(&mut std::io::stdout());

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    let _ = sync_shutdown_tx.send(true);
    Ok(())
}
