use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{Duration as ChronoDuration, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::routes::AppState;

/// Session cookie name. The token itself is the database key; the cookie is
/// `HttpOnly` so page scripts cannot read it.
pub const COOKIE_NAME: &str = "my_notes_session";

/// Identity injected by the auth middleware, readable by downstream handlers.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub username: String,
    pub expires_at: String,
    /// Opaque session token. Kept out of API responses; the vault uses it as
    /// the key for its in-memory unlock state.
    pub token: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginInput {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub remember: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUser {
    pub username: String,
    pub expires_at: String,
}

pub async fn login(
    State(state): State<AppState>,
    Json(input): Json<LoginInput>,
) -> Result<Response, AppError> {
    let config = &state.config;
    let username_ok = constant_time_eq(
        input.username.trim().as_bytes(),
        config.auth_username.as_bytes(),
    );
    let password_ok = constant_time_eq(input.password.as_bytes(), config.auth_password.as_bytes());

    if !(username_ok && password_ok) {
        // Slow down guessing a little without making honest failures feel stuck.
        tokio::time::sleep(Duration::from_millis(350)).await;
        return Err(AppError::InvalidCredentials);
    }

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
        "INSERT INTO sessions (token, username, created_at, expires_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&token)
    .bind(&config.auth_username)
    .bind(&created_at)
    .bind(&expires_at)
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

    Ok((
        set_cookie_headers(&cookie)?,
        Json(SessionUser {
            username: config.auth_username.clone(),
            expires_at,
        }),
    )
        .into_response())
}

/// Runs after `require_auth`, which has already populated `AuthUser`.
pub async fn me(Extension(user): Extension<AuthUser>) -> Json<SessionUser> {
    Json(SessionUser {
        username: user.username,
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

    let row: Option<(String, String)> =
        sqlx::query_as("SELECT username, expires_at FROM sessions WHERE token = ?")
            .bind(&token)
            .fetch_optional(&state.pool)
            .await?;

    let Some((username, expires_at)) = row else {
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

    request.extensions_mut().insert(AuthUser {
        username,
        expires_at,
        token,
    });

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

/// Compares byte slices without exiting early on the first mismatch.
pub(crate) fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right) {
        diff |= a ^ b;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_equal_values() {
        assert!(constant_time_eq(b"rahasia-123", b"rahasia-123"));
        assert!(!constant_time_eq(b"rahasia-123", b"rahasia-124"));
        assert!(!constant_time_eq(b"short", b"longer"));
    }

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
}
