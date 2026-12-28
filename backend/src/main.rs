use std::{net::Ipv4Addr, process::ExitCode, sync::Arc};

use anyhow::Context;
use tokio::net::TcpListener;
use vinyl_verwaltung::{
    config::Config,
    data_dir::DataDir,
    db, healthcheck,
    http::{self, PORT},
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
        Some(command) => {
            eprintln!("unknown command '{command}'. Usage: vinyl-verwaltung [healthcheck]");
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

async fn serve(config: Config) -> anyhow::Result<()> {
    let data_dir = DataDir::prepare(&config.data_dir).await?;
    let db = db::open(data_dir.root()).await?;
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))
        .await
        .with_context(|| format!("cannot listen on port {PORT}"))?;
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        port = PORT,
        app_url = %config.app_url,
        "started"
    );

    let router = http::router(Arc::new(App {
        config,
        data_dir,
        db: db.clone(),
    }));
    http::serve(listener, router).await?;

    // Writes the WAL back into the main database file.
    db.close().await;
    tracing::info!("stopped");
    Ok(())
}
