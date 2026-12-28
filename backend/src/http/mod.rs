//! HTTP server: routing, middleware and the embedded frontend.

mod frontend;
mod headers;
mod health;

use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{Request, Response, StatusCode},
    middleware::map_response_with_state,
    routing::{any, get},
};
use tokio::net::TcpListener;
use tower_http::{catch_panic::CatchPanicLayer, timeout::TimeoutLayer, trace::TraceLayer};
use tracing::Span;

use crate::{error::ApiError, state::AppState};

/// The container exposes exactly one port.
pub const PORT: u16 = 8080;

/// Longer than the slowest upstream call including retries.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

pub fn router(state: AppState) -> Router {
    router_with_frontend::<frontend::Frontend>(state)
}

fn router_with_frontend<F: rust_embed::Embed + 'static>(state: AppState) -> Router {
    let app = Router::new()
        .route("/api", any(not_found))
        .route("/api/{*path}", any(not_found))
        .route("/auth/{*path}", any(not_found))
        .fallback(frontend::serve::<F>)
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(make_span)
                .on_request(())
                .on_response(log_response)
                .on_failure(()),
        );

    Router::new()
        // Not traced: the container health check would flood the log.
        .route("/healthz", get(health::healthz))
        .merge(app)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::GATEWAY_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(CatchPanicLayer::new())
        .layer(map_response_with_state(
            state.clone(),
            headers::add_security_headers,
        ))
        .with_state(state)
}

/// Serves until SIGTERM or Ctrl-C, then lets running requests finish.
pub async fn serve(listener: TcpListener, router: Router) -> std::io::Result<()> {
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
}

async fn shutdown_signal() {
    let interrupt = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "cannot listen for Ctrl-C");
            std::future::pending::<()>().await;
        }
    };
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
    tracing::info!("shutting down");
}

async fn not_found() -> ApiError {
    ApiError::NotFound
}

/// Records the path only. Query strings can hold login codes and search terms.
fn make_span(request: &Request<Body>) -> Span {
    tracing::info_span!(
        "request",
        method = %request.method(),
        path = request.uri().path(),
    )
}

fn log_response(response: &Response<Body>, latency: Duration, _span: &Span) {
    tracing::info!(
        status = response.status().as_u16(),
        duration_ms = u64::try_from(latency.as_millis()).unwrap_or(u64::MAX),
        "response"
    );
}

#[cfg(test)]
mod tests;
