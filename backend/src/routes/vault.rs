use std::time::Duration;

use axum::Extension;
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::password::verify_password;
use crate::routes::AppState;
use crate::routes::auth::AuthUser;
use crate::vault::VaultState;

const MAX_TITLE: usize = 120;
const MAX_USERNAME: usize = 200;
const MAX_SECRET: usize = 500;
const MAX_BANK: usize = 80;
const MAX_HOLDER: usize = 120;
const MAX_NOTES: usize = 2_000;

const SELECT_ITEMS: &str = "SELECT id, kind, title, username, secret_enc, bank_name, holder_name, \
     notes, created_at, updated_at FROM vault_items";

#[derive(Debug, sqlx::FromRow)]
struct VaultRow {
    id: String,
    kind: String,
    title: String,
    username: String,
    secret_enc: String,
    bank_name: String,
    holder_name: String,
    notes: String,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultItem {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub username: String,
    pub secret: String,
    pub bank_name: String,
    pub holder_name: String,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct VaultList {
    pub items: Vec<VaultItem>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    pub unlocked: bool,
    pub expires_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UnlockInput {
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub kind: Option<String>,
    pub q: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultItemInput {
    pub kind: Option<String>,
    pub title: Option<String>,
    pub username: Option<String>,
    pub secret: Option<String>,
    pub bank_name: Option<String>,
    pub holder_name: Option<String>,
    pub notes: Option<String>,
}

impl VaultRow {
    fn into_item(self, vault: &VaultState) -> Result<VaultItem, AppError> {
        let secret = vault
            .decrypt(&self.id, &self.secret_enc)
            .map_err(AppError::Internal)?;
        Ok(VaultItem {
            id: self.id,
            kind: self.kind,
            title: self.title,
            username: self.username,
            secret,
            bank_name: self.bank_name,
            holder_name: self.holder_name,
            notes: self.notes,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

pub async fn status(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Json<VaultStatus> {
    Json(status_body(state.vault.expires_at(&user.token)))
}

pub async fn unlock(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<UnlockInput>,
) -> Result<Json<VaultStatus>, AppError> {
    if let Some(retry_after) = state.vault_unlock_limiter.retry_after(&user.id) {
        return Err(AppError::TooManyUnlocks(retry_after));
    }

    // Each account unlocks with its own login password. The encryption key
    // itself is shared, so this is application-level isolation, not
    // cryptographic separation between accounts.
    let stored: Option<String> = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
        .bind(&user.id)
        .fetch_optional(&state.pool)
        .await?;
    let Some(stored) = stored else {
        return Err(AppError::Unauthorized);
    };

    let password = input.password;
    let verified = tokio::task::spawn_blocking(move || verify_password(&password, &stored))
        .await
        .unwrap_or(false);

    if !verified {
        tokio::time::sleep(Duration::from_millis(350)).await;
        // Key the limiter by account, not client IP: the caller already holds
        // a valid session and could rotate addresses to bypass an IP throttle.
        if let Some(retry_after) = state.vault_unlock_limiter.record_failure(&user.id) {
            return Err(AppError::TooManyUnlocks(retry_after));
        }
        return Err(AppError::Forbidden("Password salah.".to_owned()));
    }

    state.vault_unlock_limiter.clear(&user.id);

    let expires_at = state
        .vault
        .unlock(&user.token, state.config.vault_unlock_minutes);
    Ok(Json(status_body(Some(expires_at))))
}

pub async fn lock(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> StatusCode {
    state.vault.lock(&user.token);
    StatusCode::NO_CONTENT
}

pub async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(params): Query<ListQuery>,
) -> Result<Json<VaultList>, AppError> {
    require_unlocked(&state, &user.token)?;

    let kind_filter = match params.kind.as_deref() {
        Some(raw) => Some(clean_kind(raw)?),
        None => None,
    };
    let query_text = params.q.unwrap_or_default().trim().to_lowercase();

    let rows = sqlx::query_as::<_, VaultRow>(&format!(
        "{SELECT_ITEMS} WHERE user_id = ? ORDER BY updated_at DESC"
    ))
    .bind(&user.id)
    .fetch_all(&state.pool)
    .await?;

    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        if let Some(kind) = &kind_filter
            && &row.kind != kind
        {
            continue;
        }
        if !query_text.is_empty() && !matches_metadata(&row, &query_text) {
            continue;
        }
        items.push(row.into_item(&state.vault)?);
    }

    Ok(Json(VaultList { items }))
}

pub async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<VaultItemInput>,
) -> Result<(StatusCode, Json<VaultItem>), AppError> {
    require_unlocked(&state, &user.token)?;

    let kind = clean_kind(input.kind.as_deref().unwrap_or_default())?;
    let title = required(input.title, "Judul", MAX_TITLE)?;
    let notes = optional(input.notes, "Catatan", MAX_NOTES)?.unwrap_or_default();
    let raw_secret = input.secret.unwrap_or_default();
    let raw_secret = clean_secret(raw_secret)?;

    let (username, bank_name, holder_name, secret) = match kind.as_str() {
        "credential" => (
            optional(input.username, "Username", MAX_USERNAME)?.unwrap_or_default(),
            String::new(),
            String::new(),
            raw_secret,
        ),
        _ => (
            String::new(),
            required(input.bank_name, "Nama bank", MAX_BANK)?,
            required(input.holder_name, "Atas nama", MAX_HOLDER)?,
            normalize_account_number(&raw_secret)?,
        ),
    };

    let id = Uuid::new_v4().to_string();
    let now = now_iso();
    let secret_enc = state
        .vault
        .encrypt(&id, &secret)
        .map_err(AppError::Internal)?;

    sqlx::query(
        "INSERT INTO vault_items
         (id, user_id, kind, title, username, secret_enc, bank_name, holder_name, notes,
          created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(&kind)
    .bind(&title)
    .bind(&username)
    .bind(&secret_enc)
    .bind(&bank_name)
    .bind(&holder_name)
    .bind(&notes)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(VaultItem {
            id,
            kind,
            title,
            username,
            secret,
            bank_name,
            holder_name,
            notes,
            created_at: now.clone(),
            updated_at: now,
        }),
    ))
}

pub async fn update(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(input): Json<VaultItemInput>,
) -> Result<Json<VaultItem>, AppError> {
    require_unlocked(&state, &user.token)?;

    let row =
        sqlx::query_as::<_, VaultRow>(&format!("{SELECT_ITEMS} WHERE id = ? AND user_id = ?"))
            .bind(&id)
            .bind(&user.id)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::NotFound("Item brankas tidak ditemukan.".to_owned()))?;

    let kind = match input.kind.as_deref() {
        Some(raw) => clean_kind(raw)?,
        None => row.kind.clone(),
    };
    let title = match input.title {
        Some(raw) => required(Some(raw), "Judul", MAX_TITLE)?,
        None => row.title.clone(),
    };
    let notes = match input.notes {
        Some(raw) => optional(Some(raw), "Catatan", MAX_NOTES)?.unwrap_or_default(),
        None => row.notes.clone(),
    };
    let new_secret = match input.secret {
        Some(raw) => Some(clean_secret(raw)?),
        None => None,
    };

    if kind != row.kind && new_secret.is_none() {
        return Err(AppError::BadRequest(
            "Isi ulang password atau nomor rekening saat mengganti jenis item.".to_owned(),
        ));
    }

    let (username, bank_name, holder_name, secret) = match kind.as_str() {
        "credential" => {
            let username = match input.username {
                Some(raw) => optional(Some(raw), "Username", MAX_USERNAME)?.unwrap_or_default(),
                None => row.username.clone(),
            };
            (username, String::new(), String::new(), new_secret)
        }
        _ => {
            let bank_name = match input.bank_name {
                Some(raw) => required(Some(raw), "Nama bank", MAX_BANK)?,
                None if !row.bank_name.is_empty() => row.bank_name.clone(),
                None => {
                    return Err(AppError::BadRequest(
                        "Nama bank wajib diisi untuk rekening.".to_owned(),
                    ));
                }
            };
            let holder_name = match input.holder_name {
                Some(raw) => required(Some(raw), "Atas nama", MAX_HOLDER)?,
                None if !row.holder_name.is_empty() => row.holder_name.clone(),
                None => {
                    return Err(AppError::BadRequest(
                        "Atas nama wajib diisi untuk rekening.".to_owned(),
                    ));
                }
            };
            let secret = match new_secret {
                Some(raw) => Some(normalize_account_number(&raw)?),
                None => None,
            };
            (String::new(), bank_name, holder_name, secret)
        }
    };

    let secret_enc = match &secret {
        Some(plain) => state
            .vault
            .encrypt(&id, plain)
            .map_err(AppError::Internal)?,
        None => row.secret_enc.clone(),
    };
    let updated_at = now_iso();

    sqlx::query(
        "UPDATE vault_items
         SET kind = ?, title = ?, username = ?, secret_enc = ?, bank_name = ?,
             holder_name = ?, notes = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&kind)
    .bind(&title)
    .bind(&username)
    .bind(&secret_enc)
    .bind(&bank_name)
    .bind(&holder_name)
    .bind(&notes)
    .bind(&updated_at)
    .bind(&id)
    .bind(&user.id)
    .execute(&state.pool)
    .await?;

    let secret = match secret {
        Some(plain) => plain,
        None => state
            .vault
            .decrypt(&id, &secret_enc)
            .map_err(AppError::Internal)?,
    };

    Ok(Json(VaultItem {
        id,
        kind,
        title,
        username,
        secret,
        bank_name,
        holder_name,
        notes,
        created_at: row.created_at,
        updated_at,
    }))
}

pub async fn delete(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    require_unlocked(&state, &user.token)?;

    let result = sqlx::query("DELETE FROM vault_items WHERE id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(
            "Item brankas tidak ditemukan.".to_owned(),
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

fn require_unlocked(state: &AppState, token: &str) -> Result<DateTime<Utc>, AppError> {
    state.vault.expires_at(token).ok_or_else(|| {
        AppError::Locked("Brankas terkunci. Buka brankas terlebih dahulu.".to_owned())
    })
}

fn status_body(expires_at: Option<DateTime<Utc>>) -> VaultStatus {
    VaultStatus {
        unlocked: expires_at.is_some(),
        expires_at: expires_at.map(|value| value.to_rfc3339_opts(SecondsFormat::Millis, true)),
    }
}

fn clean_kind(raw: &str) -> Result<String, AppError> {
    match raw.trim().to_lowercase().as_str() {
        "credential" => Ok("credential".to_owned()),
        "account" => Ok("account".to_owned()),
        _ => Err(AppError::BadRequest(
            "Jenis item harus credential atau account.".to_owned(),
        )),
    }
}

fn required(value: Option<String>, label: &str, max: usize) -> Result<String, AppError> {
    let value = value.unwrap_or_default().trim().to_owned();
    if value.is_empty() {
        return Err(AppError::BadRequest(format!("{label} wajib diisi.")));
    }
    if value.chars().count() > max {
        return Err(AppError::BadRequest(format!(
            "{label} maksimal {max} karakter."
        )));
    }
    Ok(value)
}

fn optional(value: Option<String>, label: &str, max: usize) -> Result<Option<String>, AppError> {
    match value {
        None => Ok(None),
        Some(raw) => {
            let value = raw.trim().to_owned();
            if value.chars().count() > max {
                return Err(AppError::BadRequest(format!(
                    "{label} maksimal {max} karakter."
                )));
            }
            Ok(Some(value))
        }
    }
}

fn clean_secret(raw: String) -> Result<String, AppError> {
    if raw.is_empty() {
        return Err(AppError::BadRequest(
            "Password atau nomor rekening wajib diisi.".to_owned(),
        ));
    }
    if raw.chars().count() > MAX_SECRET {
        return Err(AppError::BadRequest(format!(
            "Isi rahasia maksimal {MAX_SECRET} karakter."
        )));
    }
    Ok(raw)
}

fn normalize_account_number(raw: &str) -> Result<String, AppError> {
    let normalized: String = raw
        .chars()
        .filter(|character| !character.is_whitespace() && *character != '-')
        .collect();
    if !(4..=32).contains(&normalized.len()) || !normalized.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::BadRequest(
            "Nomor rekening harus 4–32 digit (spasi dan tanda hubung diabaikan).".to_owned(),
        ));
    }
    Ok(normalized)
}

fn matches_metadata(row: &VaultRow, query: &str) -> bool {
    [
        &row.title,
        &row.username,
        &row.bank_name,
        &row.holder_name,
        &row.notes,
    ]
    .iter()
    .any(|value| value.to_lowercase().contains(query))
}

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}
