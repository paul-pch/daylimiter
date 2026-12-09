//! Serveur Daylimiter : interface web embarquée, API REST, flux SSE et MCP
//! (streamable HTTP), au-dessus de `daylimiter-core`.

mod app;
mod assets;
mod config;
mod mcp;
mod rest;
mod sse;

use axum::Router;
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use tokio_util::sync::CancellationToken;

pub use app::App;
pub use config::Config;
pub use mcp::DaylimiterMcp;

/// Paramètres des tools MCP (exposés pour les tests).
pub mod mcp_params {
    pub use crate::mcp::{
        AddTaskParams, DeleteTaskParams, ListTasksParams, StatusParam, UpdateTaskParams,
    };
}

/// Routeur complet. `shutdown` termine les flux longs (SSE, sessions MCP) pour
/// que l'arrêt propre n'attende pas indéfiniment.
pub fn router(app: App, shutdown: CancellationToken) -> Router {
    Router::new()
        .route("/", get(assets::index))
        .route("/assets/{*path}", get(assets::asset))
        .route("/healthz", get(|| async { "ok" }))
        .nest("/api", rest::router())
        .route("/api/events", get(sse::events))
        .route_service("/mcp", mcp::service(app.clone(), shutdown.child_token()))
        .layer(axum::Extension(shutdown))
        .layer(middleware::from_fn(loopback_host_only))
        .with_state(app)
}

/// Refuse tout `Host` autre que la boucle locale (protection DNS rebinding).
async fn loopback_host_only(req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if is_loopback_host(host) {
        next.run(req).await
    } else {
        (StatusCode::FORBIDDEN, "host non autorisé").into_response()
    }
}

fn is_loopback_host(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host.rsplit_once(':').map_or(host, |(name, _)| name)
    };
    matches!(name, "localhost" | "127.0.0.1" | "::1")
}

#[cfg(test)]
mod tests {
    #[test]
    fn loopback_hosts() {
        for ok in [
            "localhost",
            "localhost:7420",
            "127.0.0.1:7420",
            "[::1]:7420",
        ] {
            assert!(super::is_loopback_host(ok), "{ok}");
        }
        for ko in ["", "evil.com", "evil.com:7420", "127.0.0.1.evil.com"] {
            assert!(!super::is_loopback_host(ko), "{ko}");
        }
    }
}
