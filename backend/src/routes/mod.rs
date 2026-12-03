pub mod arisan;
pub mod auth;
pub mod notes;
pub mod stats;
pub mod vault;

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderValue, Method, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, patch, post, put};
use serde_json::json;
use sqlx::SqlitePool;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::vault::VaultState;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: Arc<Config>,
    pub vault: Arc<VaultState>,
}

pub fn router(state: AppState) -> Router {
    let origins: Vec<HeaderValue> = state
        .config
        .cors_allowed_origins
        .iter()
        .filter_map(|origin| origin.parse().ok())
        .collect();

    let cors = CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::CONTENT_TYPE, header::ACCEPT]);

    let protected = Router::new()
        .route("/api/notes", get(notes::list).post(notes::create))
        .route(
            "/api/notes/{id}",
            get(notes::get).patch(notes::update).delete(notes::delete),
        )
        .route("/api/stats", get(stats::get_stats))
        .route("/api/arisan", get(arisan::list).post(arisan::create))
        .route(
            "/api/arisan/{id}",
            get(arisan::get).delete(arisan::delete_group),
        )
        .route("/api/arisan/{id}/settings", put(arisan::update_settings))
        .route(
            "/api/arisan/{id}/participants",
            post(arisan::add_participant),
        )
        .route(
            "/api/arisan/{id}/participants/{participant_id}",
            delete(arisan::remove_participant),
        )
        .route("/api/arisan/{id}/draw", post(arisan::draw))
        .route(
            "/api/arisan/{id}/draws/latest/reset",
            post(arisan::reset_latest_draw),
        )
        .route("/api/arisan/{id}/reset", post(arisan::reset_cycle))
        .route("/api/vault", get(vault::list).post(vault::create))
        .route(
            "/api/vault/{id}",
            patch(vault::update).delete(vault::delete),
        )
        .route("/api/vault/status", get(vault::status))
        .route("/api/vault/unlock", post(vault::unlock))
        .route("/api/vault/lock", post(vault::lock))
        .route("/api/auth/me", get(auth::me))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_auth,
        ));

    Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .merge(protected)
        .layer(middleware::from_fn(no_store_vault))
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

/// Vault responses contain decrypted secrets, including error responses, so
/// keep them out of browser and intermediary caches.
async fn no_store_vault(request: Request, next: Next) -> Response {
    let is_vault = request.uri().path().starts_with("/api/vault");
    let mut response = next.run(request).await;
    if is_vault {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        );
    }
    response
}
