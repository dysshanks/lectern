//! HTTP surface for Lectern.
//!
//! Deliberately thin: routing, validation of request parameters, concurrency limits and
//! error mapping. All data access goes through `lectern-database`, so no handler can
//! invent its own query or hold a transaction open across a response.

#![forbid(unsafe_code)]

pub mod admin;
pub mod error;
pub mod files;
pub mod limits;
pub mod range;
pub mod routes;
pub mod state;

use axum::Router;
pub use error::ApiError;
pub use state::AppState;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;

/// Builds the application router. State is cloned per request, as axum expects.
pub fn app(state: AppState) -> Router {
    let static_dir = state.config.static_dir.clone();
    Router::new()
        .route("/healthz", axum::routing::get(routes::healthz))
        .route("/readyz", axum::routing::get(routes::readyz))
        .merge(routes::api_router(state.clone()))
        .merge(routes::admin_router(state.clone()))
        .fallback_service(ServeDir::new(static_dir))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
