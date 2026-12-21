use std::net::IpAddr;
use std::time::Duration;

use axum::Json;
use axum::extract::{Extension, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use chrono::{Duration as ChronoDuration, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::password::verify_password;
use crate::routes::AppState;
use crate::turnstile::VerifyError;

/// Session cookie name. The token itself is the database key; the cookie is
/// `HttpOnly` so page scripts cannot read it.
pub const COOKIE_NAME: &str = "my_notes_session";

/// Identity injected by the auth middleware, readable by downstream handlers.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub is_owner: bool,
    /// Role name: `owner`, `admin`, `member`, or `guest`.
    pub role: String,
    /// Permissions granted to the role (loaded once per request).
    pub permissions: Vec<String>,
    pub expires_at: String,
    /// Opaque session token. Kept out of API responses; the vault uses it as
    /// the key for its in-memory unlock state. Empty for guests.
    pub token: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginInput {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub remember: bool,
    /// Cloudflare Turnstile token from the login widget. Only required when
    /// Turnstile is configured on the server.
    #[serde(default)]
    pub turnstile_token: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUser {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub is_owner: bool,
    pub role: String,
    pub permissions: Vec<String>,
    pub expires_at: String,
}

/// `sessions LEFT JOIN users`: the user fields are `None` when a legacy
/// session has no matching account, which the middleware treats as invalid.
type SessionRow = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<bool>,
    Option<String>,
    Option<String>,
    String,
);

/// Public settings the login page needs before anyone is authenticated.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthConfig {
    pub turnstile_enabled: bool,
    pub turnstile_site_key: Option<String>,
    /// Action name the widget must use; the API checks it on every token.
    pub turnstile_action: Option<String>,
}

pub async fn config(State(state): State<AppState>) -> Json<AuthConfig> {
    let turnstile = state.config.turnstile.as_ref();
    Json(AuthConfig {
        turnstile_enabled: turnstile.is_some(),
        turnstile_site_key: turnstile.map(|config| config.site_key.clone()),
        turnstile_action: turnstile.and_then(|config| config.action.clone()),
    })
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<LoginInput>,
) -> Result<Response, AppError> {
    let config = &state.config;
    let remote_ip = client_ip(&headers);
    let client_key = remote_ip
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "unknown".to_owned());

    if let Some(retry_after) = state.login_limiter.retry_after(&client_key) {
        return Err(AppError::TooManyRequests(retry_after));
    }

    if let Some(turnstile) = state.turnstile.as_ref() {
        let token = input.turnstile_token.as_deref().unwrap_or_default();
        match turnstile.verify(token, remote_ip).await {
            Ok(()) => {}
            Err(VerifyError::Rejected(reason)) => {
                tracing::warn!(reason, "turnstile rejected a login attempt");
                return Err(AppError::BadRequest(
                    "Verifikasi keamanan gagal. Muat ulang halaman lalu coba lagi.".to_owned(),
                ));
            }
            Err(VerifyError::Unavailable(error)) => {
                return Err(AppError::Internal(error));
            }
        }
    }

    let account: Option<(String, String, String, String, bool, String)> = sqlx::query_as(
        "SELECT id, username, display_name, password_hash, is_owner, role
         FROM users
         WHERE lower(username) = lower(?) AND disabled_at IS NULL",
    )
    .bind(input.username.trim())
    .fetch_optional(&state.pool)
    .await?;

    let Some((id, username, display_name, password_hash, is_owner, role)) = account else {
        // Keep the failure path close to a wrong password, and avoid
        // confirming whether a username exists.
        tokio::time::sleep(Duration::from_millis(350)).await;
        if let Some(retry_after) = state.login_limiter.record_failure(&client_key) {
            return Err(AppError::TooManyRequests(retry_after));
        }
        return Err(AppError::InvalidCredentials);
    };

    let password = input.password;
    let verified = tokio::task::spawn_blocking(move || verify_password(&password, &password_hash))
        .await
        .unwrap_or(false);

    if !verified {
        // Slow down guessing a little without making honest failures feel stuck.
        tokio::time::sleep(Duration::from_millis(350)).await;
        if let Some(retry_after) = state.login_limiter.record_failure(&client_key) {
            return Err(AppError::TooManyRequests(retry_after));
        }
        return Err(AppError::InvalidCredentials);
    }

    state.login_limiter.clear(&client_key);

    let now = Utc::now();
    let ttl_seconds = if input.remember {
        config.session_days * 86_400
    } else {
        config.session_short_hours * 3_600
    };
    let created_at = now.to_rfc3339_opts(SecondsFormat::Millis, true);
    let expires_at =
        (now + ChronoDuration::seconds(ttl_seconds)).to_rfc3339_opts(SecondsFormat::Millis, true);
    let token = new_token();

    // Opportunistic cleanup keeps the table from growing forever.
    sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
        .bind(&created_at)
        .execute(&state.pool)
        .await?;

    sqlx::query(
        "INSERT INTO sessions (token, username, user_id, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&token)
    .bind(&username)
    .bind(&id)
    .bind(&created_at)
    .bind(&expires_at)
    .execute(&state.pool)
    .await?;

    // Presence fallback until the chat SSE connection reports live activity.
    sqlx::query("UPDATE users SET last_seen_at = ? WHERE id = ?")
        .bind(&created_at)
        .bind(&id)
        .execute(&state.pool)
        .await?;

    let mut cookie = format!("{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Lax");
    if input.remember {
        // Without Max-Age the cookie dies with the browser session; the server
        // side expiry still bounds it.
        cookie.push_str(&format!("; Max-Age={ttl_seconds}"));
    }
    if config.cookie_secure {
        cookie.push_str("; Secure");
    }

    let permissions = crate::rbac::permissions_for_role(&state.pool, &role).await?;
    Ok((
        set_cookie_headers(&cookie)?,
        Json(SessionUser {
            id,
            username,
            display_name,
            is_owner,
            role,
            permissions,
            expires_at,
        }),
    )
        .into_response())
}

/// Runs after `require_auth`, which has already populated `AuthUser`.
pub async fn me(Extension(user): Extension<AuthUser>) -> Json<SessionUser> {
    Json(SessionUser {
        id: user.id,
        username: user.username,
        display_name: user.display_name,
        is_owner: user.is_owner,
        role: user.role,
        permissions: user.permissions,
        expires_at: user.expires_at,
    })
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    if let Some(token) = session_token(&headers) {
        sqlx::query("DELETE FROM sessions WHERE token = ?")
            .bind(&token)
            .execute(&state.pool)
            .await?;
        state.vault.lock(&token);
    }

    let mut cookie = format!("{COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    if state.config.cookie_secure {
        cookie.push_str("; Secure");
    }

    Ok((set_cookie_headers(&cookie)?, StatusCode::NO_CONTENT).into_response())
}

/// Rejects requests without a live session before they reach the handlers.
pub async fn require_auth(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let token = session_token(request.headers()).ok_or(AppError::Unauthorized)?;
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);

    let row: Option<SessionRow> = sqlx::query_as(
        "SELECT s.user_id, u.username, u.display_name, u.is_owner, u.disabled_at, u.role,
                s.expires_at
         FROM sessions s
         LEFT JOIN users u ON u.id = s.user_id
         WHERE s.token = ?",
    )
    .bind(&token)
    .fetch_optional(&state.pool)
    .await?;

    let Some((user_id, username, display_name, is_owner, disabled_at, role, expires_at)) = row
    else {
        state.vault.lock(&token);
        return Err(AppError::Unauthorized);
    };

    if expires_at <= now {
        sqlx::query("DELETE FROM sessions WHERE token = ?")
            .bind(&token)
            .execute(&state.pool)
            .await?;
        state.vault.lock(&token);
        return Err(AppError::Unauthorized);
    }

    let (Some(user_id), Some(username), Some(display_name), Some(is_owner)) =
        (user_id, username, display_name, is_owner)
    else {
        sqlx::query("DELETE FROM sessions WHERE token = ?")
            .bind(&token)
            .execute(&state.pool)
            .await?;
        state.vault.lock(&token);
        return Err(AppError::Unauthorized);
    };

    if disabled_at.is_some() {
        sqlx::query("DELETE FROM sessions WHERE token = ?")
            .bind(&token)
            .execute(&state.pool)
            .await?;
        state.vault.lock(&token);
        return Err(AppError::Unauthorized);
    }

    let role = role.unwrap_or_else(|| crate::rbac::ROLE_MEMBER.to_owned());
    let permissions = crate::rbac::permissions_for_role(&state.pool, &role).await?;
    request.extensions_mut().insert(AuthUser {
        id: user_id,
        username,
        display_name,
        is_owner,
        role,
        permissions,
        expires_at,
        token,
    });

    Ok(next.run(request).await)
}

/// Runs after `require_auth` on account-management routes. Owner always
/// passes; admin needs the `users` permission. Kept for compatibility, but
/// the router now uses `require_permission`.
pub async fn require_owner(
    Extension(user): Extension<AuthUser>,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    if !crate::rbac::role_has_permission(&user.role, &user.permissions, crate::rbac::PERM_USERS) {
        return Err(AppError::Forbidden(
            "Hanya owner atau admin yang dapat mengelola pengguna.".to_owned(),
        ));
    }
    Ok(next.run(request).await)
}

/// BagiBill gate: a valid session with the `billsplit` permission passes; a
/// session without it gets 403. Without a session cookie (and only when guest
/// mode is enabled) the request continues as an anonymous guest identified by
/// the `my_notes_guest` cookie — created on first use — with the `billsplit`
/// permission and `billsplit:guest:<hash>` as its id scope.
pub async fn require_billsplit(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let session = session_token(request.headers());
    let token = match session {
        Some(token) => token,
        None => {
            // OCR/scan endpoints cost provider quota, so they need a real
            // session even though the rest of BagiBill is open to guests.
            let path = request.uri().path();
            let guest_allowed = !path.starts_with("/api/billsplit/ocr")
                && !path.starts_with("/api/billsplit/receipt");
            if !state.config.billsplit.guest_enabled || !guest_allowed {
                return Err(AppError::Unauthorized);
            }
            // Reuse a live guest cookie; an unknown or expired one rotates to a
            // fresh token (the old guest's bills stay unreachable).
            let existing = guest_cookie_token(request.headers());
            let (guest_token, token_hash, reused) = match existing {
                Some(token) => {
                    let hash = crate::rbac::sha256_hex(&token);
                    if crate::rbac::guest_alive(&state.pool, &hash).await? {
                        (token, hash, true)
                    } else {
                        let fresh = new_token();
                        let hash = crate::rbac::sha256_hex(&fresh);
                        (fresh, hash, false)
                    }
                }
                None => {
                    let fresh = new_token();
                    let hash = crate::rbac::sha256_hex(&fresh);
                    (fresh, hash, false)
                }
            };
            if reused {
                crate::rbac::touch_guest_last_seen(&state.pool, &token_hash).await?;
            } else {
                crate::rbac::touch_guest(
                    &state.pool,
                    &token_hash,
                    state.config.billsplit.guest_ttl_days,
                )
                .await?;
            }
            request.extensions_mut().insert(AuthUser {
                id: crate::rbac::guest_scope(&token_hash),
                username: "guest".to_owned(),
                display_name: "Tamu".to_owned(),
                is_owner: false,
                role: crate::rbac::ROLE_GUEST.to_owned(),
                permissions: vec![crate::rbac::PERM_BILLSPLIT.to_owned()],
                expires_at: String::new(),
                token: String::new(),
            });
            let response = next.run(request).await;
            return Ok(with_guest_cookie(
                response,
                &guest_token,
                state.config.cookie_secure,
                state.config.billsplit.guest_ttl_days,
            ));
        }
    };

    // A real session: resolve it exactly like require_auth so the permission
    // check below has the caller's role.
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let row: Option<SessionRow> = sqlx::query_as(
        "SELECT s.user_id, u.username, u.display_name, u.is_owner, u.disabled_at, u.role,
                s.expires_at
         FROM sessions s
         LEFT JOIN users u ON u.id = s.user_id
         WHERE s.token = ?",
    )
    .bind(&token)
    .fetch_optional(&state.pool)
    .await?;
    let Some((user_id, username, display_name, is_owner, disabled_at, role, expires_at)) = row
    else {
        state.vault.lock(&token);
        return Err(AppError::Unauthorized);
    };
    if expires_at <= now || disabled_at.is_some() {
        sqlx::query("DELETE FROM sessions WHERE token = ?")
            .bind(&token)
            .execute(&state.pool)
            .await?;
        state.vault.lock(&token);
        return Err(AppError::Unauthorized);
    }
    let (Some(user_id), Some(username), Some(display_name), Some(is_owner)) =
        (user_id, username, display_name, is_owner)
    else {
        return Err(AppError::Unauthorized);
    };
    let role = role.unwrap_or_else(|| crate::rbac::ROLE_MEMBER.to_owned());
    let permissions = crate::rbac::permissions_for_role(&state.pool, &role).await?;
    if !crate::rbac::role_has_permission(&role, &permissions, crate::rbac::PERM_BILLSPLIT) {
        return Err(AppError::Forbidden(
            "Anda tidak memiliki akses ke fitur ini.".to_owned(),
        ));
    }
    request.extensions_mut().insert(AuthUser {
        id: user_id,
        username,
        display_name,
        is_owner,
        role,
        permissions,
        expires_at,
        token,
    });
    Ok(next.run(request).await)
}

fn guest_cookie_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        let value = value.trim();
        (name.trim() == crate::rbac::GUEST_COOKIE_NAME && !value.is_empty())
            .then(|| value.to_owned())
    })
}

fn with_guest_cookie(mut response: Response, token: &str, secure: bool, ttl_days: i64) -> Response {
    let mut cookie = format!(
        "{}={token}; Path=/; HttpOnly; SameSite=Lax",
        crate::rbac::GUEST_COOKIE_NAME
    );
    if ttl_days > 0 {
        cookie.push_str(&format!("; Max-Age={}", ttl_days * 86_400));
    }
    if secure {
        cookie.push_str("; Secure");
    }
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

/// Result of the `require_permission` middleware closure.
type PermissionFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<Response, AppError>> + Send>>;

/// Returns a middleware that requires `permission` on the authenticated user.
/// The owner always passes.
pub fn require_permission(
    permission: &'static str,
) -> impl Fn(Extension<AuthUser>, Request, Next) -> PermissionFuture + Clone + Send + Sync + 'static
{
    move |Extension(user): Extension<AuthUser>, request: Request, next: Next| {
        Box::pin(async move {
            if !crate::rbac::role_has_permission(&user.role, &user.permissions, permission) {
                return Err(AppError::Forbidden(
                    "Anda tidak memiliki akses ke fitur ini.".to_owned(),
                ));
            }
            Ok(next.run(request).await)
        })
    }
}

/// The AI assistant, agents, reminders, and usage are owner-only.
pub async fn require_ai_owner(
    Extension(user): Extension<AuthUser>,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    if !user.is_owner {
        return Err(AppError::Forbidden(
            "Asisten AI hanya tersedia untuk owner.".to_owned(),
        ));
    }
    Ok(next.run(request).await)
}

fn set_cookie_headers(cookie: &str) -> Result<HeaderMap, AppError> {
    let value = HeaderValue::from_str(cookie).map_err(|error| AppError::Internal(error.into()))?;
    let mut headers = HeaderMap::new();
    headers.insert(header::SET_COOKIE, value);
    Ok(headers)
}

/// Two UUID v4s give 244 random bits, comfortably above a session token need.
fn new_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn session_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        let value = value.trim();
        (name.trim() == COOKIE_NAME && !value.is_empty()).then(|| value.to_owned())
    })
}

/// Reads the first hop of `X-Forwarded-For`. The SvelteKit proxy overwrites
/// this header with `getClientAddress()`, so a browser cannot pick its own
/// rate-limit bucket.
fn client_ip(headers: &HeaderMap) -> Option<IpAddr> {
    let raw = headers.get("x-forwarded-for")?.to_str().ok()?;
    raw.split(',').next()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_the_session_cookie() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("theme=dark; my_notes_session=abc123; other=1"),
        );
        assert_eq!(session_token(&headers).as_deref(), Some("abc123"));
    }

    #[test]
    fn ignores_empty_or_missing_cookies() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("my_notes_session=; theme=dark"),
        );
        assert_eq!(session_token(&headers), None);
        assert_eq!(session_token(&HeaderMap::new()), None);
    }

    #[test]
    fn tokens_are_unique_and_long_enough() {
        let first = new_token();
        assert_eq!(first.len(), 64);
        assert_ne!(first, new_token());
    }

    #[test]
    fn reads_the_first_forwarded_hop() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("203.0.113.7, 10.0.0.1"),
        );
        assert_eq!(
            client_ip(&headers).map(|ip| ip.to_string()).as_deref(),
            Some("203.0.113.7")
        );
    }

    #[test]
    fn ignores_missing_or_invalid_forwarded_headers() {
        assert_eq!(client_ip(&HeaderMap::new()), None);

        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", HeaderValue::from_static("not-an-ip"));
        assert_eq!(client_ip(&headers), None);
    }
}
