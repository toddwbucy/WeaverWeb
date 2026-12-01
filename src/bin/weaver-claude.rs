//! weaver-claude: Claude Code beside the console (Spec 2.16 and 8.4), run
//! by its own unit and never by the server. Reads its config, binds its
//! socket, and answers the server's asks until `SIGTERM` or `SIGINT`, when
//! the run in flight is stopped. The config's path has no default: a
//! default would be a box path in the repository.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;
use weaver_web::claude::config::ClaudeConfig;
use weaver_web::claude::run::Bounds;
use weaver_web::claude::service::{self, Service};

#[derive(Parser)]
#[command(
    name = "weaver-claude",
    about = "Claude Code beside the console: runs it on the drafts folder and keeps its one credential."
)]
struct Args {
    /// Path to weaver-claude's TOML config.
    #[arg(long)]
    config: PathBuf,
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "weaver_web=info".into()),
        )
        .init();
    let args = Args::parse();
    let cfg = match ClaudeConfig::load(&args.config) {
        Ok(cfg) => cfg,
        Err(e) => {
            tracing::error!("weaver-claude cannot start: {e:#}");
            return ExitCode::FAILURE;
        }
    };
    let listener = match service::bind(&cfg.socket) {
        Ok(listener) => listener,
        Err(e) => {
            tracing::error!("weaver-claude cannot bind its socket: {e:#}");
            return ExitCode::FAILURE;
        }
    };
    let (stop_tx, stop_rx) = watch::channel(false);
    let (Ok(mut term), Ok(mut int)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) else {
        tracing::error!("weaver-claude cannot take its stop signals");
        return ExitCode::FAILURE;
    };
    tokio::spawn(async move {
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
        let _ = stop_tx.send(true);
    });
    tracing::info!("weaver-claude listens");
    service::serve(listener, Service::new(cfg, Bounds::default()), stop_rx).await;
    tracing::info!("weaver-claude stopped");
    ExitCode::SUCCESS
}
