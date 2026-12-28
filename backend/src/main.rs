use std::{net::Ipv4Addr, process::ExitCode};

use anyhow::Context;
use tokio::net::TcpListener;
use vinyl_verwaltung::{
    check,
    config::Config,
    healthcheck,
    http::{self, PORT},
    maintenance,
    state::App,
    telemetry,
};

#[tokio::main]
async fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        None => serve_or_report().await,
        Some("healthcheck") => match healthcheck::run(PORT).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error:#}");
                ExitCode::FAILURE
            }
        },
        Some("check-sources") => match check_sources().await {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) => {
                eprintln!("{error:#}");
                ExitCode::FAILURE
            }
        },
        Some(command) => {
            eprintln!(
                "unknown command '{command}'. Usage: vinyl-verwaltung [healthcheck | check-sources]"
            );
            ExitCode::FAILURE
        }
    }
}

async fn serve_or_report() -> ExitCode {
    telemetry::init();
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            for problem in error.problems {
                tracing::error!("configuration error: {problem}");
            }
            return ExitCode::FAILURE;
        }
    };
    match serve(config).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

async fn check_sources() -> anyhow::Result<bool> {
    let config = Config::from_env()?;
    check::run(&config).await
}

async fn serve(config: Config) -> anyhow::Result<()> {
    let app = App::start(config).await?;
    let router = http::router(app.clone()).await?;
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))
        .await
        .with_context(|| format!("cannot listen on port {PORT}"))?;
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        port = PORT,
        app_url = %app.config.app_url,
        "started"
    );
    let maintenance = tokio::spawn(maintenance::run_forever(app.clone()));
    http::serve(listener, router).await?;
    maintenance.abort();

    // Writes the WAL back into the main database file.
    app.db.close().await;
    tracing::info!("stopped");
    Ok(())
}
