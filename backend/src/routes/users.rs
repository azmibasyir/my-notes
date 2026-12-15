use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::error::AppError;
use crate::identity::{clean_display_name, clean_password, clean_username};
use crate::password::hash_password;
use crate::routes::AppState;
use crate::routes::auth::AuthUser;

#[derive(Debug, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct UserSummary {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub is_owner: bool,
    pub created_at: String,
    pub last_seen_at: Option<String>,
    pub disabled_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UserList {
    pub users: Vec<UserSummary>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateUserInput {
    pub username: String,
    pub display_name: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateUserInput {
    pub display_name: Option<String>,
    pub disabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordInput {
    pub password: String,
}

/// Owner-only: every account, including disabled ones.
pub async fn list(State(state): State<AppState>) -> Result<Json<UserList>, AppError> {
    let users = sqlx::query_as::<_, UserSummary>(
        "SELECT id, username, display_name, is_owner, created_at, last_seen_at, disabled_at
         FROM users
         ORDER BY is_owner DESC, created_at ASC",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(UserList { users }))
}

pub async fn create(
    State(state): State<AppState>,
    Json(input): Json<CreateUserInput>,
) -> Result<(StatusCode, Json<UserSummary>), AppError> {
    let username = clean_username(&input.username).map_err(AppError::BadRequest)?;
    let display_name = clean_display_name(&input.display_name).map_err(AppError::BadRequest)?;
    let password = clean_password(&input.password).map_err(AppError::BadRequest)?;

    let existing: Option<String> =
        sqlx::query_scalar("SELECT id FROM users WHERE lower(username) = lower(?)")
            .bind(&username)
            .fetch_optional(&state.pool)
            .await?;
    if existing.is_some() {
        return Err(AppError::Conflict("Username sudah dipakai.".to_owned()));
    }

    let password_hash = hash_async(password).await?;
    let id = Uuid::new_v4().to_string();
    let now = now_iso();

    let result = sqlx::query(
        "INSERT INTO users (id, username, display_name, password_hash, is_owner, created_at)
         VALUES (?, ?, ?, ?, 0, ?)",
    )
    .bind(&id)
    .bind(&username)
    .bind(&display_name)
    .bind(&password_hash)
    .bind(&now)
    .execute(&state.pool)
    .await;

    if let Err(sqlx::Error::Database(error)) = &result
        && error.is_unique_violation()
    {
        return Err(AppError::Conflict("Username sudah dipakai.".to_owned()));
    }
    result?;

    let user = fetch_user(&state.pool, &id).await?;
    Ok((StatusCode::CREATED, Json(user)))
}

/// Changes the display name and/or disables an account. Disabling revokes the
/// target's sessions immediately. The owner cannot disable an owner account,
/// which keeps at least one operator able to log in.
pub async fn update(
    State(state): State<AppState>,
    Extension(current): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(input): Json<UpdateUserInput>,
) -> Result<Json<UserSummary>, AppError> {
    let target = fetch_user(&state.pool, &id).await?;

    let display_name = match input.display_name {
        Some(raw) => clean_display_name(&raw).map_err(AppError::BadRequest)?,
        None => target.display_name.clone(),
    };

    let disabled = input.disabled.unwrap_or(target.disabled_at.is_some());
    if disabled && target.disabled_at.is_none() && target.is_owner {
        return Err(AppError::BadRequest(
            "Akun owner tidak dapat dinonaktifkan.".to_owned(),
        ));
    }
    if disabled && target.id == current.id {
        return Err(AppError::BadRequest(
            "Tidak dapat menonaktifkan akun yang sedang dipakai.".to_owned(),
        ));
    }

    let disabled_at = if disabled {
        target.disabled_at.clone().or_else(|| Some(now_iso()))
    } else {
        None
    };

    sqlx::query("UPDATE users SET display_name = ?, disabled_at = ? WHERE id = ?")
        .bind(&display_name)
        .bind(&disabled_at)
        .bind(&id)
        .execute(&state.pool)
        .await?;

    if disabled {
        sqlx::query("DELETE FROM sessions WHERE user_id = ?")
            .bind(&id)
            .execute(&state.pool)
            .await?;
    }

    Ok(Json(fetch_user(&state.pool, &id).await?))
}

/// Sets a new password and revokes the target's sessions. The owner resets
/// their own password from the CLI so a forgotten password still has a
/// recovery path outside the API.
pub async fn reset_password(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<ResetPasswordInput>,
) -> Result<StatusCode, AppError> {
    let target = fetch_user(&state.pool, &id).await?;
    let password = clean_password(&input.password).map_err(AppError::BadRequest)?;
    let password_hash = hash_async(password).await?;

    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(&password_hash)
        .bind(&id)
        .execute(&state.pool)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;
    // A password reset is an account-recovery action; do not leave the account
    // locked out of its vault by an earlier failed-unlock throttle.
    state.vault_unlock_limiter.clear(&id);

    tracing::info!(user = %target.username, "password reset by owner");
    Ok(StatusCode::NO_CONTENT)
}

async fn fetch_user(pool: &SqlitePool, id: &str) -> Result<UserSummary, AppError> {
    sqlx::query_as::<_, UserSummary>(
        "SELECT id, username, display_name, is_owner, created_at, last_seen_at, disabled_at
         FROM users WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Pengguna tidak ditemukan.".to_owned()))
}

async fn hash_async(password: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|error| AppError::Internal(error.into()))?
        .map_err(AppError::Internal)
}

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}
