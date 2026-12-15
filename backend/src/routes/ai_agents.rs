//! Reusable prompt presets ("agents") for the AI assistant.
//!
//! An agent only contributes instructions to conversations created from it;
//! it never runs on its own and cannot grant access to any other account.

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::ai::now_iso;
use crate::error::AppError;
use crate::routes::AppState;
use crate::routes::auth::AuthUser;

const MAX_AGENTS: i64 = 20;
const MAX_NAME_CHARS: usize = 40;
const MAX_DESCRIPTION_CHARS: usize = 200;
const MAX_INSTRUCTIONS_CHARS: usize = 8_000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentResponse {
    id: String,
    name: String,
    description: String,
    instructions: String,
    enabled: bool,
    created_at: String,
    updated_at: String,
}

type AgentRow = (String, String, String, String, i64, String, String);

const SELECT_AGENT: &str = "SELECT id, name, description, instructions, enabled, \
     created_at, updated_at FROM ai_agents";

fn from_row(row: AgentRow) -> AgentResponse {
    AgentResponse {
        id: row.0,
        name: row.1,
        description: row.2,
        instructions: row.3,
        enabled: row.4 != 0,
        created_at: row.5,
        updated_at: row.6,
    }
}

pub async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<serde_json::Value>, AppError> {
    let rows = sqlx::query_as::<_, AgentRow>(&format!(
        "{SELECT_AGENT} WHERE user_id = ? AND archived_at IS NULL
         ORDER BY enabled DESC, updated_at DESC"
    ))
    .bind(&user.id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(serde_json::json!({
        "agents": rows.into_iter().map(from_row).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAgentInput {
    name: String,
    description: Option<String>,
    instructions: String,
}

pub async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<CreateAgentInput>,
) -> Result<(StatusCode, Json<AgentResponse>), AppError> {
    let name = validate_name(&input.name)?;
    let description = validate_description(input.description.as_deref().unwrap_or(""))?;
    let instructions = validate_instructions(&input.instructions)?;

    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ai_agents WHERE user_id = ? AND archived_at IS NULL",
    )
    .bind(&user.id)
    .fetch_one(&state.pool)
    .await?;
    if count >= MAX_AGENTS {
        return Err(AppError::BadRequest(format!(
            "Maksimal {MAX_AGENTS} agen aktif."
        )));
    }

    let id = Uuid::new_v4().to_string();
    let now = now_iso();
    sqlx::query(
        "INSERT INTO ai_agents
         (id, user_id, name, description, instructions, enabled, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, 1, ?, ?)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(&name)
    .bind(&description)
    .bind(&instructions)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let agent = fetch_agent(&state.pool, &id, &user.id).await?;
    Ok((StatusCode::CREATED, Json(agent)))
}

pub async fn get(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<AgentResponse>, AppError> {
    Ok(Json(fetch_agent(&state.pool, &id, &user.id).await?))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAgentInput {
    name: Option<String>,
    description: Option<String>,
    instructions: Option<String>,
    enabled: Option<bool>,
}

pub async fn update(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(input): Json<UpdateAgentInput>,
) -> Result<Json<AgentResponse>, AppError> {
    let current = fetch_agent(&state.pool, &id, &user.id).await?;

    let name = match input.name {
        Some(name) => validate_name(&name)?,
        None => current.name,
    };
    let description = match input.description {
        Some(description) => validate_description(&description)?,
        None => current.description,
    };
    let instructions = match input.instructions {
        Some(instructions) => validate_instructions(&instructions)?,
        None => current.instructions,
    };
    let enabled = input.enabled.unwrap_or(current.enabled);

    sqlx::query(
        "UPDATE ai_agents
         SET name = ?, description = ?, instructions = ?, enabled = ?, updated_at = ?
         WHERE id = ? AND user_id = ? AND archived_at IS NULL",
    )
    .bind(&name)
    .bind(&description)
    .bind(&instructions)
    .bind(if enabled { 1_i64 } else { 0_i64 })
    .bind(now_iso())
    .bind(&id)
    .bind(&user.id)
    .execute(&state.pool)
    .await?;

    Ok(Json(fetch_agent(&state.pool, &id, &user.id).await?))
}

/// Archives the agent and detaches it from conversations and reminders, so
/// they continue under the default assistant instead of a hidden preset.
pub async fn delete(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    fetch_agent(&state.pool, &id, &user.id).await?;
    let now = now_iso();
    let mut tx = state.pool.begin().await?;

    sqlx::query("UPDATE ai_conversations SET agent_id = NULL WHERE agent_id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE ai_reminders SET agent_id = NULL WHERE agent_id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE ai_agents SET archived_at = ?, updated_at = ?
         WHERE id = ? AND user_id = ? AND archived_at IS NULL",
    )
    .bind(&now)
    .bind(&now)
    .bind(&id)
    .bind(&user.id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn fetch_agent(
    pool: &SqlitePool,
    id: &str,
    user_id: &str,
) -> Result<AgentResponse, AppError> {
    let row = sqlx::query_as::<_, AgentRow>(&format!(
        "{SELECT_AGENT} WHERE id = ? AND user_id = ? AND archived_at IS NULL"
    ))
    .bind(id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Agen tidak ditemukan.".to_owned()))?;
    Ok(from_row(row))
}

fn validate_name(raw: &str) -> Result<String, AppError> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::BadRequest(format!(
            "Nama agen harus 1–{MAX_NAME_CHARS} karakter."
        )));
    }
    Ok(name.to_owned())
}

fn validate_description(raw: &str) -> Result<String, AppError> {
    let description = raw.trim();
    if description.chars().count() > MAX_DESCRIPTION_CHARS {
        return Err(AppError::BadRequest(format!(
            "Deskripsi agen maksimal {MAX_DESCRIPTION_CHARS} karakter."
        )));
    }
    Ok(description.to_owned())
}

fn validate_instructions(raw: &str) -> Result<String, AppError> {
    let instructions = raw.trim();
    if instructions.is_empty() || instructions.chars().count() > MAX_INSTRUCTIONS_CHARS {
        return Err(AppError::BadRequest(format!(
            "Instruksi agen harus 1–{MAX_INSTRUCTIONS_CHARS} karakter."
        )));
    }
    Ok(instructions.to_owned())
}
