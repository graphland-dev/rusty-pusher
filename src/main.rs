//! rustypusher: a free, Pusher-compatible WebSockets server.

mod app;
mod app_manager;
#[cfg(feature = "aws")]
mod aws;
mod cache;
mod cluster;
mod config;
mod conn;
mod debugger;
mod frame;
mod http;
mod limiter;
mod metrics;
mod namespace;
mod redis;
mod server;
mod session;
mod util;
mod webhooks;

use anyhow::Result;
use clap::{Parser, Subcommand};
use config::Options;
use server::Server;
use tokio::signal::unix::{SignalKind, signal};
use tracing_subscriber::EnvFilter;

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Path to a JSON configuration file.
    #[arg(long, global = true)]
    config: Option<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Start the server (the default).
    Start,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let (Some(Command::Start) | None) = cli.command;
    // Variables that are already set take precedence over the .env file.
    let _ = dotenvy::dotenv();
    let options = Options::load(cli.config.as_deref())?;

    let level = if options.debug { "rustypusher=debug,info" } else { "info" };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));
    tracing_subscriber::fmt().with_env_filter(filter).with_target(false).init();

    let _ = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().install_default();

    // Every connection is a file descriptor; the usual soft limit of 1024 is far too low.
    match rlimit::increase_nofile_limit(u64::MAX) {
        Ok(limit) => tracing::debug!(limit, "open file limit"),
        Err(error) => tracing::warn!(%error, "cannot raise the open file limit"),
    }

    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(run(options))
}

async fn run(options: Options) -> Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut hangup = signal(SignalKind::hangup())?;

    let server = Server::start(options).await?;
    let o = &server.options;
    let scheme = if o.ssl_cert.is_empty() { "" } else { " with TLS" };
    tracing::info!("listening on {}:{}{scheme}", o.host, o.port);
    tracing::info!("usage and metrics on {}:{}", o.metrics_host, o.metrics_port);
    if server.debugger.is_some() {
        let scheme = if o.ssl_cert.is_empty() { "http" } else { "https" };
        tracing::info!("debugger on {scheme}://localhost:{}{}/debugger", o.port, o.path_prefix);
    }

    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
        _ = hangup.recv() => {}
    }
    tracing::info!("closing; clients are asked to reconnect");
    tokio::select! {
        _ = server.stop() => {}
        // A second Ctrl+C skips the grace period.
        _ = interrupt.recv() => {}
    }
    Ok(())
}
