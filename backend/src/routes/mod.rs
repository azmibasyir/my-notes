pub mod ai;
pub mod ai_agents;
pub mod ai_reminders;
pub mod arisan;
pub mod auth;
pub mod billsplit;
pub mod notes;
pub mod stats;
pub mod users;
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

use crate::ai::AiState;
use crate::chat;
use crate::chat::ChatHub;
use crate::config::Config;
use crate::login_limit::LoginLimiter;
use crate::rbac;
use crate::turnstile::Turnstile;
use crate::vault::VaultState;
use crate::version;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: Arc<Config>,
    pub vault: Arc<VaultState>,
    /// `None` when Turnstile is not configured; login then skips the challenge.
    pub turnstile: Option<Arc<Turnstile>>,
    pub login_limiter: Arc<LoginLimiter>,
    /// Failed vault-unlock attempts, keyed by account id. A stolen session must
    /// not be able to brute-force the login password through `/api/vault/unlock`.
    pub vault_unlock_limiter: Arc<LoginLimiter>,
    /// Live chat delivery and presence, scoped to this API process.
    pub chat: Arc<ChatHub>,
    /// Assistant configuration, provider chain, and per-minute limiter.
    pub ai: Arc<AiState>,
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

    // Account management stays behind require_auth for the session, then
    // require_owner for the permission.
    // Users management: owner + admin (`users` permission).
    let owner_only = Router::new()
        .route("/api/users", get(users::list).post(users::create))
        .route("/api/users/{id}", patch(users::update))
        .route("/api/users/{id}/password", post(users::reset_password))
        .route("/api/roles", get(users::list_roles))
        .route_layer(middleware::from_fn(auth::require_permission(
            rbac::PERM_USERS,
        )));

    // The AI assistant is owner-only: members get 403 before any handler runs.
    let ai_owner_only = Router::new()
        .route("/api/ai/config", get(ai::config))
        .route(
            "/api/ai/settings",
            get(ai::get_settings).patch(ai::update_settings),
        )
        .route(
            "/api/ai/conversations",
            get(ai::list_conversations).post(ai::create_conversation),
        )
        .route(
            "/api/ai/conversations/{id}",
            get(ai::get_conversation)
                .patch(ai::update_conversation)
                .delete(ai::delete_conversation),
        )
        .route(
            "/api/ai/conversations/{id}/messages",
            get(ai::messages).post(ai::send_message),
        )
        .route(
            "/api/ai/conversations/{id}/messages/{message_id}/retry",
            post(ai::retry_message),
        )
        .route(
            "/api/ai/agents",
            get(ai_agents::list).post(ai_agents::create),
        )
        .route(
            "/api/ai/agents/{id}",
            get(ai_agents::get)
                .patch(ai_agents::update)
                .delete(ai_agents::delete),
        )
        .route(
            "/api/ai/reminders",
            get(ai_reminders::list).post(ai_reminders::create),
        )
        .route(
            "/api/ai/reminders/{id}",
            patch(ai_reminders::update).delete(ai_reminders::delete),
        )
        .route("/api/ai/reminders/{id}/ack", post(ai_reminders::ack))
        .route("/api/ai/reminders/{id}/done", post(ai_reminders::done))
        .route("/api/ai/notifications", get(ai_reminders::notifications))
        .route("/api/ai/usage", get(ai::usage))
        .route("/api/ai/usage/all", get(ai::usage_all))
        .route_layer(middleware::from_fn(auth::require_ai_owner));

    let notes_routes = Router::new()
        .route("/api/notes", get(notes::list).post(notes::create))
        .route(
            "/api/notes/{id}",
            get(notes::get).patch(notes::update).delete(notes::delete),
        )
        .route("/api/stats", get(stats::get_stats))
        .route_layer(middleware::from_fn(auth::require_permission(
            rbac::PERM_NOTES,
        )));

    let arisan_routes = Router::new()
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
        .route_layer(middleware::from_fn(auth::require_permission(
            rbac::PERM_ARISAN,
        )));

    let vault_routes = Router::new()
        .route("/api/vault", get(vault::list).post(vault::create))
        .route(
            "/api/vault/{id}",
            patch(vault::update).delete(vault::delete),
        )
        .route("/api/vault/status", get(vault::status))
        .route("/api/vault/unlock", post(vault::unlock))
        .route("/api/vault/lock", post(vault::lock))
        .route_layer(middleware::from_fn(auth::require_permission(
            rbac::PERM_VAULT,
        )));

    let chat_routes = Router::new()
        .route("/api/chat/users", get(chat::users))
        .route(
            "/api/chat/conversations",
            get(chat::conversations).post(chat::create_group),
        )
        .route("/api/chat/conversations/direct", post(chat::start_direct))
        .route(
            "/api/chat/conversations/{id}",
            get(chat::get_conversation)
                .patch(chat::update_conversation)
                .delete(chat::delete_conversation),
        )
        .route(
            "/api/chat/conversations/{id}/messages",
            get(chat::messages).post(chat::send),
        )
        .route("/api/chat/conversations/{id}/read", post(chat::mark_read))
        .route(
            "/api/chat/conversations/{id}/members",
            post(chat::add_members),
        )
        .route(
            "/api/chat/conversations/{id}/members/{user_id}",
            delete(chat::remove_member),
        )
        .route("/api/chat/events", get(chat::events))
        .route_layer(middleware::from_fn(auth::require_permission(
            rbac::PERM_CHAT,
        )));

    // BagiBill is also open to anonymous guests (no session cookie): handled by
    // `require_auth_or_guest` instead of `require_auth`.
    let billsplit_routes = Router::new()
        .route(
            "/api/billsplit/bills",
            get(billsplit::list).post(billsplit::create),
        )
        .route(
            "/api/billsplit/bills/{id}",
            get(billsplit::get)
                .patch(billsplit::update)
                .delete(billsplit::delete),
        )
        .route(
            "/api/billsplit/receipt/parse",
            post(billsplit::parse_receipt),
        )
        .route("/api/billsplit/ocr/status", get(billsplit::ocr_status))
        .route("/api/billsplit/ocr/image", post(billsplit::ocr_image))
        .route(
            "/api/billsplit/ocr/settings",
            get(billsplit::get_ocr_settings)
                .put(billsplit::save_ocr_settings)
                .delete(billsplit::reset_ocr_settings),
        )
        .route(
            "/api/billsplit/ocr/settings/versions/{id}/activate",
            post(billsplit::activate_ocr_version),
        )
        .route(
            "/api/billsplit/ocr/settings/versions/{id}",
            delete(billsplit::delete_ocr_version),
        )
        .route(
            "/api/billsplit/bills/{id}/share",
            post(billsplit::create_share),
        )
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_billsplit,
        ));

    let protected = Router::new()
        .merge(notes_routes)
        .merge(arisan_routes)
        .merge(vault_routes)
        .merge(chat_routes)
        .route("/api/auth/me", get(auth::me))
        .merge(owner_only)
        .merge(ai_owner_only)
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_auth,
        ));

    Router::new()
        .route("/api/health", get(health))
        .route("/api/version", get(version::info))
        .route("/api/billsplit/share/{token}", get(billsplit::public_share))
        .route("/api/auth/config", get(auth::config))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .merge(protected)
        // BagiBill accepts a session OR an anonymous guest (own middleware).
        .merge(billsplit_routes)
        .layer(middleware::from_fn(no_store_sensitive))
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

/// Vault responses contain decrypted secrets (including errors), chat bodies
/// are private, the auth config decides whether login enforces a challenge, and
/// the version endpoint must refresh after a deploy, so keep all of them out
/// of browser and intermediary caches. The SSE stream keeps `no-transform` so
/// proxies do not buffer or compress it.
async fn no_store_sensitive(request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let is_events = path == "/api/chat/events";
    let is_ai = path.starts_with("/api/ai");
    let is_sensitive = path.starts_with("/api/vault")
        || path.starts_with("/api/users")
        || path.starts_with("/api/chat")
        || is_ai
        || path == "/api/auth/config"
        || path == "/api/version";
    let mut response = next.run(request).await;
    if is_events {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache, no-transform"),
        );
    } else if is_ai {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store, no-transform"),
        );
    } else if is_sensitive {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}
