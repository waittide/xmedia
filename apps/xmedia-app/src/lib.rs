pub mod app_config;
pub mod app_icon;
pub(crate) mod atomic_fs;
pub mod gateway;
pub mod jellyfin_client;
pub mod local_engine;
pub mod mobile_ui;
pub mod mpv;
pub mod opds_client;
pub mod remote_common;
pub mod repositories;
pub mod subsonic_client;
pub mod sync_client;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use tauri::Manager;
use tracing_subscriber::EnvFilter;

use crate::gateway::RunningGateway;
use crate::mpv::commands::MpvManagerState;
use crate::mpv::manager::{LocalGatewayAuthContext, MpvManager};

struct GatewayLifecycleState(Mutex<Option<RunningGateway>>);

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
}

fn external_dist_dir_from_env() -> Option<PathBuf> {
    std::env::var_os("XMEDIA_APP_DIST_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Checks `--headless-gateway <addr>` CLI argument or `XMEDIA_APP_HEADLESS_ADDR` env var
/// so automated E2E tests can start the exact same standalone local gateway without a GUI display.
pub fn parse_headless_addr_from_env_and_args() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--headless-gateway" {
            return Some(args.next().unwrap_or_else(|| "127.0.0.1:0".to_string()));
        }
        if let Some(val) = arg.strip_prefix("--headless-gateway=") {
            return Some(if val.is_empty() {
                "127.0.0.1:0".to_string()
            } else {
                val.to_string()
            });
        }
    }
    std::env::var("XMEDIA_APP_HEADLESS_ADDR")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn run_headless_gateway(raw_addr: &str) -> anyhow::Result<()> {
    let bind_addr: SocketAddr = raw_addr.parse()?;
    if !bind_addr.ip().is_loopback() {
        anyhow::bail!(
            "headless standalone gateway must bind to a loopback address (got {})",
            bind_addr.ip()
        );
    }
    let data_dir = std::env::var_os("XMEDIA_APP_DATA_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("xmedia-app-headless"));
    let dist_dir = external_dist_dir_from_env();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(gateway::run_gateway_forever(bind_addr, data_dir, dist_dir))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();

    if let Some(headless_addr) = parse_headless_addr_from_env_and_args() {
        if let Err(err) = run_headless_gateway(&headless_addr) {
            eprintln!("Failed to run headless XMedia standalone gateway: {err}");
            std::process::exit(1);
        }
        return;
    }

    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            mpv::commands::mpv_capabilities,
            mpv::commands::mpv_video_load,
            mpv::commands::mpv_video_set_paused,
            mpv::commands::mpv_video_seek,
            mpv::commands::mpv_video_set_volume,
            mpv::commands::mpv_video_set_mute,
            mpv::commands::mpv_video_set_speed,
            mpv::commands::mpv_video_set_audio_track,
            mpv::commands::mpv_video_set_subtitle_track,
            mpv::commands::mpv_video_add_subtitle,
            mpv::commands::mpv_video_set_visible,
            mpv::commands::mpv_video_stop,
            mpv::commands::mpv_audio_load,
            mpv::commands::mpv_audio_set_paused,
            mpv::commands::mpv_audio_seek,
            mpv::commands::mpv_audio_set_volume,
            mpv::commands::mpv_audio_set_mute,
            mpv::commands::mpv_audio_set_speed,
            mpv::commands::mpv_audio_stop,
        ])
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("./data"));
            let dist_dir = external_dist_dir_from_env();

            let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
            #[cfg(desktop)]
            let icon_applier: Option<app_icon::IconApplier> = {
                let handle = app.handle().clone();
                Some(std::sync::Arc::new(move |variant| {
                    app_icon::apply_desktop_window_icon(&handle, variant);
                }))
            };
            #[cfg(not(desktop))]
            let icon_applier: Option<app_icon::IconApplier> = None;

            let launch_token = xmedia_core::infra::security::generate_random_secret_hex();
            let gateway: RunningGateway =
                tauri::async_runtime::block_on(gateway::start_gateway_with_options(
                    bind_addr,
                    data_dir,
                    dist_dir,
                    icon_applier,
                    Some(launch_token.clone()),
                ))?;
            let gateway_url = gateway.url.clone();
            let gateway_port = gateway.addr.port();
            let local_engine_for_mpv = gateway.local_engine.clone();
            let boot_url = format!("{gateway_url}/#_app_boot={launch_token}");
            let mobile_ui = gateway.mobile_ui().clone();
            #[cfg(desktop)]
            let initial_icon = gateway.current_app_icon();
            tracing::info!(url = %gateway_url, "started Tauri standalone local loopback gateway");

            app.manage(GatewayLifecycleState(Mutex::new(Some(gateway))));

            let external_url: tauri::Url = boot_url.parse()?;
            let main_window = if let Some(window) = app.get_webview_window("main") {
                window.navigate(external_url)?;
                window
            } else {
                #[allow(unused_mut)]
                let mut builder = tauri::WebviewWindowBuilder::new(
                    app,
                    "main",
                    tauri::WebviewUrl::External(external_url),
                );
                #[cfg(desktop)]
                {
                    builder = builder
                        .title("XMedia")
                        .inner_size(1280.0, 820.0)
                        .min_inner_size(390.0, 640.0)
                        .resizable(true)
                        .center();
                }
                builder.build()?
            };

            let gateway_auth = std::sync::Arc::new(LocalGatewayAuthContext::new(
                gateway_port,
                local_engine_for_mpv,
            ));
            let mpv_manager = std::sync::Arc::new(MpvManager::init(
                app.handle().clone(),
                &main_window,
                gateway_auth,
            ));
            let mpv_for_resize = mpv_manager.clone();
            main_window.on_window_event(move |event| {
                if matches!(event, tauri::WindowEvent::Resized(_)) {
                    mpv_for_resize.sync_video_surface_bounds();
                }
            });
            app.manage(MpvManagerState(mpv_manager));

            mobile_ui.attach_window(&main_window);

            #[cfg(desktop)]
            if initial_icon != app_icon::AppIconVariant::default() {
                app_icon::apply_desktop_window_icon(app.handle(), initial_icon);
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building XMedia Tauri application");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            if let Some(mpv_state) = app_handle.try_state::<MpvManagerState>() {
                mpv_state.0.shutdown();
            }
            if let Some(lifecycle) = app_handle.try_state::<GatewayLifecycleState>()
                && let Ok(mut guard) = lifecycle.0.lock()
                && let Some(mut gateway) = guard.take()
            {
                tauri::async_runtime::block_on(gateway.shutdown_gracefully(Duration::from_secs(5)));
            }
        }
    });
}
