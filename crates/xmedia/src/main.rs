use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::Context;
use clap::{Args, Parser, Subcommand};
use tokio::net::TcpListener;
use tracing::info;
use tracing_subscriber::EnvFilter;
use xmedia::plugin_cli::{PluginCommand, run_plugin_cli};
use xmedia::{
    DEFAULT_DEV_SECRET, XMediaApp, XMediaConfig, XMediaInitOptions,
    resolve_allow_private_ips_for_testing,
};
use xmedia_core::infra::security::generate_random_secret_hex;

#[derive(Debug, Clone, Args)]
struct ServeArgs {
    /// Socket address to listen on
    #[arg(long, env = "XMEDIA_BIND", default_value = "0.0.0.0:8090")]
    bind: SocketAddr,

    /// Data directory for managed uploads, covers, thumbnails, and default SQLite DB
    #[arg(long, env = "XMEDIA_DATA_DIR", default_value = "./data")]
    data_dir: PathBuf,

    /// Database connection URL (`sqlite:...`, `postgresql://...`, or `mysql://...`).
    /// Defaults to `sqlite:<data_dir>/xmedia.db` when omitted.
    #[arg(long, env = "XMEDIA_DATABASE_URL")]
    database_url: Option<String>,

    /// Master secret for Web JWT signing and OpenSubsonic credential encryption.
    /// When omitted, a cryptographically random 256-bit secret is generated and persisted in `<data_dir>/.secret`.
    #[arg(long, env = "XMEDIA_SECRET")]
    secret: Option<String>,

    /// JWT expiration duration in seconds (default: 7 days)
    #[arg(long, env = "XMEDIA_JWT_TTL_SECS", default_value_t = 604_800)]
    jwt_ttl_secs: u64,

    /// Explicit allowed CORS origins (repeatable or comma-separated). Cross-origin requests are denied by default.
    #[arg(
        long = "cors-allow-origin",
        env = "XMEDIA_CORS_ALLOW_ORIGINS",
        value_delimiter = ','
    )]
    cors_allow_origins: Vec<String>,

    /// Path or binary name for FFmpeg (used by Music & Video transcoding and probing)
    #[arg(long, env = "XMEDIA_FFMPEG_BIN", default_value = "ffmpeg")]
    ffmpeg_bin: String,

    /// Optional external frontend build directory (`web/dist`) overriding embedded assets
    #[arg(long, env = "XMEDIA_WEB_DIR")]
    web_dir: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Start the XMedia unified media server (default when no subcommand is given)
    Serve(ServeArgs),
    /// Validate, debug, and test XMedia Plugin v2 (.js) and JSON rule plugins locally
    Plugin {
        #[command(subcommand)]
        action: PluginCommand,
    },
}

#[derive(Debug, Parser)]
#[command(
    name = "xmedia",
    version,
    about = "Self-hosted unified multi-user media server & plugin CLI (Books, Comics, Music & Video)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    #[command(flatten)]
    serve: ServeArgs,
}

fn load_or_generate_secret(data_dir: &Path) -> anyhow::Result<String> {
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("failed to create data directory {}", data_dir.display()))?;
    let secret_path = data_dir.join(".secret");
    if secret_path.is_file() {
        let existing = std::fs::read_to_string(&secret_path)
            .with_context(|| format!("failed to read {}", secret_path.display()))?;
        let trimmed = existing.trim();
        if trimmed.len() >= 32 {
            return Ok(trimmed.to_string());
        }
    }

    let generated = generate_random_secret_hex();
    let tmp_path = data_dir.join(format!(".secret.{}.tmp", std::process::id()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    {
        let mut f = opts
            .open(&tmp_path)
            .with_context(|| format!("failed to create {}", tmp_path.display()))?;
        f.write_all(generated.as_bytes())?;
        f.sync_all()?;
    }
    if let Err(err) = std::fs::rename(&tmp_path, &secret_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err)
            .with_context(|| format!("failed to persist secret file {}", secret_path.display()));
    }
    info!(
        "generated and persisted new 256-bit master secret at {}",
        secret_path.display()
    );
    Ok(generated)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::Plugin { action }) => {
            return tokio::task::spawn_blocking(move || run_plugin_cli(action))
                .await
                .context("plugin CLI worker panicked")?;
        }
        Some(Command::Serve(args)) => run_server(args).await,
        None => run_server(cli.serve).await,
    }
}

async fn run_server(args: ServeArgs) -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info")),
        )
        .init();

    let secret = match args
        .secret
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        Some(provided) => {
            if !args.bind.ip().is_loopback()
                && (provided == DEFAULT_DEV_SECRET || provided.len() < 32)
            {
                anyhow::bail!(
                    "refusing to bind non-loopback address {} with a weak or default XMEDIA_SECRET (<32 bytes); omit XMEDIA_SECRET to auto-generate a secure secret or supply a strong >=32-byte value",
                    args.bind
                );
            }
            provided
        }
        None => load_or_generate_secret(&args.data_dir)?,
    };

    let database_url = args.database_url.unwrap_or_else(|| {
        let sqlite_path = args.data_dir.join("xmedia.db");
        format!("sqlite:{}", sqlite_path.display())
    });

    let allow_private_ips = resolve_allow_private_ips_for_testing(
        args.bind,
        std::env::var("XMEDIA_ALLOW_PRIVATE_IPS_FOR_TESTING")
            .ok()
            .as_deref(),
    );

    info!("connecting database ({})", redact_db_url(&database_url));
    let app = XMediaApp::init_with_options(
        XMediaConfig {
            data_dir: args.data_dir,
            database_url,
            secret,
            jwt_ttl_secs: args.jwt_ttl_secs,
            ffmpeg_bin: args.ffmpeg_bin,
            external_web_dir: args.web_dir,
        },
        XMediaInitOptions {
            allow_permissive_cors: false,
            cors_allow_origins: args.cors_allow_origins,
            allow_private_ips,
            disable_open_protocols: false,
            ..Default::default()
        },
    )
    .await?;

    let listener = TcpListener::bind(args.bind)
        .await
        .with_context(|| format!("failed to bind {}", args.bind))?;

    app.serve(args.bind, listener, shutdown_signal()).await?;

    Ok(())
}

fn redact_db_url(url: &str) -> String {
    let without_query = url.split('?').next().unwrap_or(url);
    if let Some((scheme_and_creds, host_part)) = without_query.rsplit_once('@')
        && let Some((scheme, _)) = scheme_and_creds.split_once("://")
    {
        return format!("{scheme}://***@{host_part}");
    }
    without_query.to_string()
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
    info!("shutdown signal received, stopping xmedia server");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_defaults_to_serve_and_accepts_top_level_flags() {
        let bare = Cli::try_parse_from(["xmedia"]).expect("bare xmedia should parse");
        assert!(bare.command.is_none());
        assert_eq!(bare.serve.bind, "0.0.0.0:8090".parse().unwrap());

        let with_flags = Cli::try_parse_from([
            "xmedia",
            "--bind",
            "127.0.0.1:9000",
            "--data-dir",
            "/tmp/xmedia-test",
        ])
        .expect("top-level serve flags should parse");
        assert!(with_flags.command.is_none());
        assert_eq!(with_flags.serve.bind, "127.0.0.1:9000".parse().unwrap());
        assert_eq!(with_flags.serve.data_dir, PathBuf::from("/tmp/xmedia-test"));
    }

    #[test]
    fn cli_accepts_explicit_serve_and_plugin_subcommands() {
        let serve = Cli::try_parse_from([
            "xmedia",
            "serve",
            "--bind",
            "127.0.0.1:9001",
            "--data-dir",
            "/tmp/xmedia-serve",
        ])
        .expect("xmedia serve should parse");
        match serve.command {
            Some(Command::Serve(args)) => {
                assert_eq!(args.bind, "127.0.0.1:9001".parse().unwrap());
                assert_eq!(args.data_dir, PathBuf::from("/tmp/xmedia-serve"));
            }
            other => panic!("expected Command::Serve, got {other:?}"),
        }

        let plugin = Cli::try_parse_from(["xmedia", "plugin", "check", "/tmp/demo.js"])
            .expect("xmedia plugin check should parse");
        assert!(matches!(plugin.command, Some(Command::Plugin { .. })));

        let scraper_check =
            Cli::try_parse_from(["xmedia", "plugin", "scraper-check", "/tmp/douban.js"])
                .expect("xmedia plugin scraper-check should parse");
        assert!(matches!(
            scraper_check.command,
            Some(Command::Plugin {
                action: PluginCommand::ScraperCheck { .. }
            })
        ));

        let scraper_search = Cli::try_parse_from([
            "xmedia",
            "plugin",
            "scraper-search",
            "/tmp/douban.js",
            "Dune",
            "--target",
            "book",
            "--artist-or-author",
            "Frank Herbert",
            "--isbn",
            "9780441172719",
            "--year",
            "1965",
            "--locale",
            "zh-CN",
            "--allow-private-ips",
        ])
        .expect("xmedia plugin scraper-search should parse");
        assert!(matches!(
            scraper_search.command,
            Some(Command::Plugin {
                action: PluginCommand::ScraperSearch { .. }
            })
        ));

        let scraper_detail = Cli::try_parse_from([
            "xmedia",
            "plugin",
            "scraper-detail",
            "/tmp/douban.js",
            "12345",
            "--target",
            "book",
            "--locale",
            "en-US",
        ])
        .expect("xmedia plugin scraper-detail should parse");
        assert!(matches!(
            scraper_detail.command,
            Some(Command::Plugin {
                action: PluginCommand::ScraperDetail { .. }
            })
        ));
    }
}
