//! weaver-wire-test: a draft's test run with no network (Spec 2.16 and
//! 8.4), run by its own unit and never by the server. Makes itself not
//! dumpable, reads its config, refuses to start where a fixture is not its
//! pin or the Python is not the version the config names, binds its socket,
//! and answers the server's `test` asks until `SIGTERM` or `SIGINT`. The
//! config's path has no default: a default would be a box path in the
//! repository.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;
use weaver_web::claude::service;
use weaver_web::claude::tester::{self, Limits, Tester, TesterConfig};

#[derive(Parser)]
#[command(
    name = "weaver-wire-test",
    about = "A draft's test run with no network, under the agent's one Python."
)]
struct Args {
    /// Path to weaver-wire-test's TOML config.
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
    if let Err(e) = tester::not_dumpable() {
        tracing::error!("weaver-wire-test cannot make itself not dumpable: {e}");
        return ExitCode::FAILURE;
    }
    let cfg = match TesterConfig::load(&args.config) {
        Ok(cfg) => cfg,
        Err(e) => {
            tracing::error!("weaver-wire-test cannot start: {e:#}");
            return ExitCode::FAILURE;
        }
    };
    let socket = cfg.socket.clone();
    let tester = match Tester::new(cfg, Limits::default()).await {
        Ok(tester) => Arc::new(tester),
        Err(e) => {
            tracing::error!("weaver-wire-test cannot start: {e:#}");
            return ExitCode::FAILURE;
        }
    };
    let listener = match service::bind(&socket) {
        Ok(listener) => listener,
        Err(e) => {
            tracing::error!("weaver-wire-test cannot bind its socket: {e:#}");
            return ExitCode::FAILURE;
        }
    };
    let (stop_tx, stop_rx) = watch::channel(false);
    let (Ok(mut term), Ok(mut int)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) else {
        tracing::error!("weaver-wire-test cannot take its stop signals");
        return ExitCode::FAILURE;
    };
    tokio::spawn(async move {
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
        let _ = stop_tx.send(true);
    });
    tracing::info!("weaver-wire-test listens");
    tester::serve(listener, tester, stop_rx).await;
    tracing::info!("weaver-wire-test stopped");
    ExitCode::SUCCESS
}
