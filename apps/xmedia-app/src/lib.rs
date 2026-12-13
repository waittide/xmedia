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

#[cfg(not(any(target_os = "ios", target_os = "android")))]
use std::net::SocketAddr;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

mod native;

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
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

#[cfg(not(any(target_os = "ios", target_os = "android")))]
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

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn run() -> anyhow::Result<()> {
    init_tracing();
    if let Some(addr) = parse_headless_addr_from_env_and_args() {
        return run_headless_gateway(&addr);
    }
    native::desktop()
}
