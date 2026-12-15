use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

use crate::ai::{
    self, CompletionContext, CompletionMsg, Settings, build_request, check_quota, ensure_settings,
    normalize_timezone, now_iso, run_completion,
};
use crate::error::AppError;
use crate::routes::AppState;
use crate::routes::auth::AuthUser;

const MAX_TITLE_CHARS: usize = 120;
const MAX_ASSISTANT_NAME_CHARS: usize = 40;
const MAX_INSTRUCTIONS_CHARS: usize = 4_000;
const DEFAULT_PAGE_SIZE: u32 = 50;
const MAX_PAGE_SIZE: u32 = 100;
const STALE_PENDING_MINUTES: i64 = 5;

// ---------------------------------------------------------------------------
// Config and settings
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    id: String,
    label: String,
    model: String,
    protocol: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaInfo {
    requests_used: i64,
    tokens_used: i64,
    requests_remaining: i64,
    tokens_remaining: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigResponse {
    enabled: bool,
    assistant_name: String,
    providers: Vec<ProviderInfo>,
    max_message_chars: usize,
    context_messages: usize,
    daily_requests: i64,
    daily_tokens: i64,
    quota: Option<QuotaInfo>,
}

pub async fn config(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<ConfigResponse>, AppError> {
    let settings = ensure_settings(&state.pool, &user.id).await?;
    let ready = state.ai.is_ready();

    let providers = if ready {
        state
            .ai
            .config
            .enabled_providers()
            .map(|provider| ProviderInfo {
                id: provider.id.clone(),
                label: provider.label().to_owned(),
                model: provider.model.clone(),
                protocol: provider.protocol.as_str(),
            })
            .collect()
    } else {
        Vec::new()
    };

    let quota = if ready {
        let since = ai::day_start_utc(&settings.timezone, Utc::now());
        let totals = ai::usage_since(&state.pool, &user.id, since).await?;
        Some(QuotaInfo {
            requests_used: totals.requests,
            tokens_used: totals.tokens,
            requests_remaining: (state.ai.config.daily_requests_per_user - totals.requests).max(0),
            tokens_remaining: (state.ai.config.daily_tokens_per_user - totals.tokens).max(0),
        })
    } else {
        None
    };

    Ok(Json(ConfigResponse {
        enabled: ready,
        assistant_name: settings.assistant_name,
        providers,
        max_message_chars: state.ai.config.max_message_chars,
        context_messages: state.ai.config.context_messages,
        daily_requests: state.ai.config.daily_requests_per_user,
        daily_tokens: state.ai.config.daily_tokens_per_user,
        quota,
    }))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsResponse {
    assistant_name: String,
    custom_instructions: String,
    timezone: String,
}

impl From<Settings> for SettingsResponse {
    fn from(settings: Settings) -> Self {
        Self {
            assistant_name: settings.assistant_name,
            custom_instructions: settings.custom_instructions,
            timezone: settings.timezone,
        }
    }
}

pub async fn get_settings(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<SettingsResponse>, AppError> {
    let settings = ensure_settings(&state.pool, &user.id).await?;
    Ok(Json(settings.into()))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsInput {
    pub assistant_name: Option<String>,
    pub custom_instructions: Option<String>,
    pub timezone: Option<String>,
}

pub async fn update_settings(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<SettingsInput>,
) -> Result<Json<SettingsResponse>, AppError> {
    let mut settings = ensure_settings(&state.pool, &user.id).await?;

    if let Some(name) = input.assistant_name {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_ASSISTANT_NAME_CHARS {
            return Err(AppError::BadRequest(format!(
                "Nama asisten harus 1–{MAX_ASSISTANT_NAME_CHARS} karakter."
            )));
        }
        settings.assistant_name = name.to_owned();
    }
    if let Some(instructions) = input.custom_instructions {
        if instructions.chars().count() > MAX_INSTRUCTIONS_CHARS {
            return Err(AppError::BadRequest(format!(
                "Instruksi maksimal {MAX_INSTRUCTIONS_CHARS} karakter."
            )));
        }
        settings.custom_instructions = instructions.trim().to_owned();
    }
    if let Some(timezone) = input.timezone {
        settings.timezone = normalize_timezone(&timezone)
            .ok_or_else(|| AppError::BadRequest("Zona waktu tidak dikenal.".to_owned()))?;
    }

    sqlx::query(
        "UPDATE ai_user_settings
         SET assistant_name = ?, custom_instructions = ?, timezone = ?, updated_at = ?
         WHERE user_id = ?",
    )
    .bind(&settings.assistant_name)
    .bind(&settings.custom_instructions)
    .bind(&settings.timezone)
    .bind(now_iso())
    .bind(&user.id)
    .execute(&state.pool)
    .await?;

    Ok(Json(settings.into()))
}

// ---------------------------------------------------------------------------
// Conversations
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    id: String,
    title: String,
    agent_id: Option<String>,
    agent_name: Option<String>,
    created_at: String,
    updated_at: String,
    archived_at: Option<String>,
    last_message: Option<String>,
    last_message_role: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    id: String,
    role: String,
    content: String,
    status: String,
    error_code: Option<String>,
    provider_id: Option<String>,
    model: Option<String>,
    prompt_tokens: Option<i64>,
    completion_tokens: Option<i64>,
    created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationsResponse {
    conversations: Vec<ConversationSummary>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationResponse {
    conversation: ConversationSummary,
    messages: Vec<Message>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagesResponse {
    messages: Vec<Message>,
}

#[derive(Debug, Deserialize)]
pub struct ConversationListQuery {
    pub archived: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateConversationInput {
    pub title: Option<String>,
    pub agent_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConversationInput {
    pub title: Option<String>,
    pub archived: Option<bool>,
}

const SELECT_CONVERSATION: &str = "SELECT c.id, c.title, c.agent_id, a.name, c.created_at, \
     c.updated_at, c.archived_at, \
     (SELECT m.content FROM ai_messages m WHERE m.conversation_id = c.id
      ORDER BY m.rowid DESC LIMIT 1) AS last_message, \
     (SELECT m.role FROM ai_messages m WHERE m.conversation_id = c.id
      ORDER BY m.rowid DESC LIMIT 1) AS last_message_role \
     FROM ai_conversations c \
     LEFT JOIN ai_agents a ON a.id = c.agent_id";

type ConversationRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

pub async fn list_conversations(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(params): Query<ConversationListQuery>,
) -> Result<Json<ConversationsResponse>, AppError> {
    let archived = params.archived.unwrap_or(false);
    let sql = format!(
        "{SELECT_CONVERSATION} WHERE c.user_id = ? AND c.archived_at IS {} NULL \
         ORDER BY c.updated_at DESC LIMIT 200",
        if archived { "NOT" } else { "" }
    );
    let rows = sqlx::query_as::<_, ConversationRow>(&sql)
        .bind(&user.id)
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(ConversationsResponse {
        conversations: rows.into_iter().map(conversation_from_row).collect(),
    }))
}

pub async fn create_conversation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<CreateConversationInput>,
) -> Result<(StatusCode, Json<ConversationSummary>), AppError> {
    let title = input.title.unwrap_or_default().trim().to_owned();
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::BadRequest(format!(
            "Judul maksimal {MAX_TITLE_CHARS} karakter."
        )));
    }
    if let Some(agent_id) = input.agent_id.as_deref() {
        let exists: Option<(String,)> = sqlx::query_as(
            "SELECT id FROM ai_agents
             WHERE id = ? AND user_id = ? AND archived_at IS NULL",
        )
        .bind(agent_id)
        .bind(&user.id)
        .fetch_optional(&state.pool)
        .await?;
        if exists.is_none() {
            return Err(AppError::NotFound("Agen tidak ditemukan.".to_owned()));
        }
    }

    let id = Uuid::new_v4().to_string();
    let now = now_iso();
    sqlx::query(
        "INSERT INTO ai_conversations
         (id, user_id, agent_id, title, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(input.agent_id.as_deref())
    .bind(&title)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let summary = fetch_conversation(&state.pool, &id, &user.id).await?;
    Ok((StatusCode::CREATED, Json(summary)))
}

pub async fn get_conversation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<ConversationResponse>, AppError> {
    let summary = fetch_conversation(&state.pool, &id, &user.id).await?;
    let messages = fetch_messages(&state.pool, &id, None, DEFAULT_PAGE_SIZE).await?;
    Ok(Json(ConversationResponse {
        conversation: summary,
        messages,
    }))
}

pub async fn update_conversation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(input): Json<UpdateConversationInput>,
) -> Result<Json<ConversationSummary>, AppError> {
    let current = fetch_conversation(&state.pool, &id, &user.id).await?;
    let title = match input.title {
        Some(title) => {
            let title = title.trim();
            if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
                return Err(AppError::BadRequest(format!(
                    "Judul harus 1–{MAX_TITLE_CHARS} karakter."
                )));
            }
            title.to_owned()
        }
        None => current.title,
    };
    let archived_at = match input.archived {
        Some(true) => Some(now_iso()),
        Some(false) => None,
        None => current.archived_at,
    };

    sqlx::query(
        "UPDATE ai_conversations SET title = ?, archived_at = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&title)
    .bind(&archived_at)
    .bind(now_iso())
    .bind(&id)
    .bind(&user.id)
    .execute(&state.pool)
    .await?;

    Ok(Json(fetch_conversation(&state.pool, &id, &user.id).await?))
}

pub async fn delete_conversation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    let result = sqlx::query("DELETE FROM ai_conversations WHERE id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Percakapan tidak ditemukan.".to_owned()));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn fetch_conversation(
    pool: &SqlitePool,
    id: &str,
    user_id: &str,
) -> Result<ConversationSummary, AppError> {
    let row = sqlx::query_as::<_, ConversationRow>(&format!(
        "{SELECT_CONVERSATION} WHERE c.id = ? AND c.user_id = ?"
    ))
    .bind(id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Percakapan tidak ditemukan.".to_owned()))?;
    Ok(conversation_from_row(row))
}

fn conversation_from_row(row: ConversationRow) -> ConversationSummary {
    ConversationSummary {
        id: row.0,
        title: row.1,
        agent_id: row.2,
        agent_name: row.3,
        created_at: row.4,
        updated_at: row.5,
        archived_at: row.6,
        last_message: row.7,
        last_message_role: row.8,
    }
}

// ---------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct MessagesQuery {
    pub before: Option<String>,
    pub limit: Option<u32>,
}

const SELECT_MESSAGE: &str = "SELECT id, role, content, status, error_code, provider_id, \
     model, prompt_tokens, completion_tokens, created_at FROM ai_messages";

type MessageRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<i64>,
    String,
);

pub async fn messages(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Query(params): Query<MessagesQuery>,
) -> Result<Json<MessagesResponse>, AppError> {
    ensure_owned_conversation(&state.pool, &id, &user.id).await?;
    let limit = params
        .limit
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, MAX_PAGE_SIZE);
    let messages = fetch_messages(&state.pool, &id, params.before.as_deref(), limit).await?;
    Ok(Json(MessagesResponse { messages }))
}

async fn fetch_messages(
    pool: &SqlitePool,
    conversation_id: &str,
    before: Option<&str>,
    limit: u32,
) -> Result<Vec<Message>, AppError> {
    let rows = if let Some(before) = before {
        let cutoff: Option<(i64,)> =
            sqlx::query_as("SELECT rowid FROM ai_messages WHERE id = ? AND conversation_id = ?")
                .bind(before)
                .bind(conversation_id)
                .fetch_optional(pool)
                .await?;
        let (cutoff,) =
            cutoff.ok_or_else(|| AppError::BadRequest("Pesan awal tidak ditemukan.".to_owned()))?;
        sqlx::query_as::<_, MessageRow>(&format!(
            "{SELECT_MESSAGE} WHERE conversation_id = ? AND rowid < ?
             ORDER BY rowid DESC LIMIT ?"
        ))
        .bind(conversation_id)
        .bind(cutoff)
        .bind(i64::from(limit))
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as::<_, MessageRow>(&format!(
            "{SELECT_MESSAGE} WHERE conversation_id = ? ORDER BY rowid DESC LIMIT ?"
        ))
        .bind(conversation_id)
        .bind(i64::from(limit))
        .fetch_all(pool)
        .await?
    };

    Ok(rows
        .into_iter()
        .rev()
        .map(|row| Message {
            id: row.0,
            role: row.1,
            content: row.2,
            status: row.3,
            error_code: row.4,
            provider_id: row.5,
            model: row.6,
            prompt_tokens: row.7,
            completion_tokens: row.8,
            created_at: row.9,
        })
        .collect())
}

#[derive(Debug, Deserialize)]
pub struct SendMessageInput {
    pub content: String,
}

pub async fn send_message(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(input): Json<SendMessageInput>,
) -> Result<Response, AppError> {
    if !state.ai.is_ready() {
        return Err(AppError::ServiceUnavailable(
            "Fitur AI belum diaktifkan.".to_owned(),
        ));
    }
    ensure_owned_conversation(&state.pool, &id, &user.id).await?;

    let content = input.content.trim().to_owned();
    if content.is_empty() || content.chars().count() > state.ai.config.max_message_chars {
        return Err(AppError::BadRequest(format!(
            "Pesan harus 1–{} karakter.",
            state.ai.config.max_message_chars
        )));
    }

    // Only count the request once it is valid and owned, so bad input does not
    // consume the per-minute limiter or the daily quota.
    let settings = ensure_settings(&state.pool, &user.id).await?;
    check_limits(&state, &user, &settings).await?;
    clear_stale_pending(&state.pool, &id).await?;
    ensure_no_pending(&state.pool, &id).await?;

    let user_message_id = Uuid::new_v4().to_string();
    let now = now_iso();
    sqlx::query(
        "INSERT INTO ai_messages (id, conversation_id, role, content, status, created_at)
         VALUES (?, ?, 'user', ?, 'complete', ?)",
    )
    .bind(&user_message_id)
    .bind(&id)
    .bind(&content)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let derived_title = derive_title(&content);
    sqlx::query(
        "UPDATE ai_conversations
         SET title = CASE WHEN title = '' THEN ? ELSE title END, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&derived_title)
    .bind(&now)
    .bind(&id)
    .bind(&user.id)
    .execute(&state.pool)
    .await?;

    begin_completion(state, user, id, user_message_id).await
}

pub async fn retry_message(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path((conversation_id, message_id)): Path<(String, String)>,
) -> Result<Response, AppError> {
    if !state.ai.is_ready() {
        return Err(AppError::ServiceUnavailable(
            "Fitur AI belum diaktifkan.".to_owned(),
        ));
    }
    ensure_owned_conversation(&state.pool, &conversation_id, &user.id).await?;

    let target: Option<(String, String, i64)> = sqlx::query_as(
        "SELECT role, status, rowid FROM ai_messages WHERE id = ? AND conversation_id = ?",
    )
    .bind(&message_id)
    .bind(&conversation_id)
    .fetch_optional(&state.pool)
    .await?;
    let target_rowid = match target {
        Some((role, status, rowid)) if role == "assistant" && status == "failed" => rowid,
        Some(_) => {
            return Err(AppError::BadRequest(
                "Hanya jawaban yang gagal yang bisa diulang.".to_owned(),
            ));
        }
        None => return Err(AppError::NotFound("Pesan tidak ditemukan.".to_owned())),
    };
    // Rebuilding the prompt always uses the visible history, so retrying an
    // older failure would silently answer a newer turn. Keep retry scoped to
    // the last message.
    let newer: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ai_messages WHERE conversation_id = ? AND rowid > ?",
    )
    .bind(&conversation_id)
    .bind(target_rowid)
    .fetch_one(&state.pool)
    .await?;
    if newer > 0 {
        return Err(AppError::BadRequest(
            "Hanya jawaban gagal terakhir yang bisa diulang.".to_owned(),
        ));
    }

    let settings = ensure_settings(&state.pool, &user.id).await?;
    check_limits(&state, &user, &settings).await?;
    clear_stale_pending(&state.pool, &conversation_id).await?;
    ensure_no_pending(&state.pool, &conversation_id).await?;

    let user_message_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM ai_messages
         WHERE conversation_id = ? AND role = 'user'
         ORDER BY rowid DESC LIMIT 1",
    )
    .bind(&conversation_id)
    .fetch_optional(&state.pool)
    .await?;
    let user_message_id = user_message_id
        .ok_or_else(|| AppError::BadRequest("Belum ada pesan pengguna.".to_owned()))?;

    begin_completion(state, user, conversation_id, user_message_id).await
}

async fn begin_completion(
    state: AppState,
    user: AuthUser,
    conversation_id: String,
    user_message_id: String,
) -> Result<Response, AppError> {
    let assistant_message_id = Uuid::new_v4().to_string();
    let created_at = now_iso();
    if let Err(error) = sqlx::query(
        "INSERT INTO ai_messages
         (id, conversation_id, role, content, status, created_at)
         VALUES (?, ?, 'assistant', '', 'pending', ?)",
    )
    .bind(&assistant_message_id)
    .bind(&conversation_id)
    .bind(&created_at)
    .execute(&state.pool)
    .await
    {
        if let sqlx::Error::Database(database) = &error
            && database.is_unique_violation()
        {
            return Err(AppError::Conflict(
                "Masih ada jawaban yang sedang diproses.".to_owned(),
            ));
        }
        return Err(error.into());
    }

    let request =
        match build_request(&state.pool, &state.ai.config, &user.id, &conversation_id).await {
            Ok(request) => request,
            Err(error) => {
                mark_message_failed(&state.pool, &assistant_message_id, "context_error").await;
                return Err(error);
            }
        };

    let ctx = CompletionContext {
        user_id: user.id.clone(),
        conversation_id: conversation_id.clone(),
        assistant_message_id: assistant_message_id.clone(),
        assistant_created_at: created_at,
        request,
    };

    let (internal_tx, mut internal_rx) = mpsc::channel::<CompletionMsg>(64);
    tokio::spawn(run_completion(
        Arc::clone(&state.ai),
        state.pool.clone(),
        ctx,
        internal_tx,
    ));

    let wait = Duration::from_secs(state.ai.config.request_timeout_seconds.saturating_add(15));
    let first = match tokio::time::timeout(wait, internal_rx.recv()).await {
        Ok(Some(message)) => message,
        Ok(None) => {
            mark_message_failed(&state.pool, &assistant_message_id, "provider_error").await;
            return Err(AppError::BadGateway(
                "Provider AI tidak mengembalikan jawaban.".to_owned(),
            ));
        }
        Err(_) => {
            mark_message_failed(&state.pool, &assistant_message_id, "provider_timeout").await;
            return Err(AppError::GatewayTimeout);
        }
    };

    match first {
        CompletionMsg::Ready { provider_id, model } => {
            let (sse_tx, sse_rx) = mpsc::channel::<Result<Event, Infallible>>(64);
            let meta = Event::default().event("meta").data(
                serde_json::json!({
                    "userMessageId": user_message_id,
                    "assistantMessageId": assistant_message_id,
                    "providerId": provider_id,
                    "model": model,
                })
                .to_string(),
            );
            if sse_tx.send(Ok(meta)).await.is_err() {
                return Err(AppError::Internal(anyhow::anyhow!(
                    "stream receiver closed"
                )));
            }
            tokio::spawn(forward_completion(internal_rx, sse_tx));
            Ok(stream_response(sse_rx))
        }
        CompletionMsg::Failed { timed_out, .. } => {
            let code = if timed_out {
                "provider_timeout"
            } else {
                "provider_error"
            };
            mark_message_failed(&state.pool, &assistant_message_id, code).await;
            if timed_out {
                Err(AppError::GatewayTimeout)
            } else {
                Err(AppError::BadGateway(
                    "Semua provider AI gagal memproses permintaan.".to_owned(),
                ))
            }
        }
        CompletionMsg::Delta(_) | CompletionMsg::Done(_) => {
            mark_message_failed(&state.pool, &assistant_message_id, "provider_error").await;
            Err(AppError::BadGateway(
                "Provider AI mengembalikan urutan stream yang tidak valid.".to_owned(),
            ))
        }
    }
}

async fn forward_completion(
    mut rx: mpsc::Receiver<CompletionMsg>,
    tx: mpsc::Sender<Result<Event, Infallible>>,
) {
    while let Some(message) = rx.recv().await {
        let event = match message {
            CompletionMsg::Delta(text) => Event::default()
                .event("delta")
                .data(serde_json::json!({ "text": text }).to_string()),
            CompletionMsg::Done(payload) => {
                let _ = tx
                    .send(Ok(Event::default().event("done").data(payload.to_string())))
                    .await;
                break;
            }
            CompletionMsg::Failed { code, .. } => Event::default()
                .event("error")
                .data(serde_json::json!({ "code": code }).to_string()),
            CompletionMsg::Ready { .. } => continue,
        };
        if tx.send(Ok(event)).await.is_err() {
            break;
        }
    }
}

fn stream_response(rx: mpsc::Receiver<Result<Event, Infallible>>) -> Response {
    let mut response = Sse::new(ReceiverStream::new(rx)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-transform"),
    );
    headers.insert(
        header::HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    response
}

async fn check_limits(
    state: &AppState,
    user: &AuthUser,
    settings: &Settings,
) -> Result<(), AppError> {
    if let Some(retry) = state.ai.check_rate(&user.id) {
        return Err(AppError::RateLimited(retry));
    }
    check_quota(&state.pool, settings, &state.ai.config, &user.id).await?;
    Ok(())
}

async fn ensure_owned_conversation(
    pool: &SqlitePool,
    conversation_id: &str,
    user_id: &str,
) -> Result<(), AppError> {
    let found: Option<(String,)> =
        sqlx::query_as("SELECT id FROM ai_conversations WHERE id = ? AND user_id = ?")
            .bind(conversation_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    if found.is_none() {
        return Err(AppError::NotFound("Percakapan tidak ditemukan.".to_owned()));
    }
    Ok(())
}

async fn clear_stale_pending(pool: &SqlitePool, conversation_id: &str) -> Result<(), AppError> {
    let cutoff = (Utc::now() - chrono::Duration::minutes(STALE_PENDING_MINUTES))
        .to_rfc3339_opts(SecondsFormat::Millis, true);
    sqlx::query(
        "UPDATE ai_messages SET status = 'failed', error_code = 'stale'
         WHERE conversation_id = ? AND status = 'pending' AND created_at < ?",
    )
    .bind(conversation_id)
    .bind(cutoff)
    .execute(pool)
    .await?;
    Ok(())
}

async fn ensure_no_pending(pool: &SqlitePool, conversation_id: &str) -> Result<(), AppError> {
    let pending: Option<(String,)> = sqlx::query_as(
        "SELECT id FROM ai_messages
         WHERE conversation_id = ? AND status = 'pending' LIMIT 1",
    )
    .bind(conversation_id)
    .fetch_optional(pool)
    .await?;
    if pending.is_some() {
        return Err(AppError::Conflict(
            "Masih ada jawaban yang sedang diproses.".to_owned(),
        ));
    }
    Ok(())
}

async fn mark_message_failed(pool: &SqlitePool, message_id: &str, code: &str) {
    let _ = sqlx::query(
        "UPDATE ai_messages SET status = 'failed', error_code = ?
         WHERE id = ? AND status = 'pending'",
    )
    .bind(code)
    .bind(message_id)
    .execute(pool)
    .await;
}

fn derive_title(content: &str) -> String {
    let flattened = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut title: String = flattened.chars().take(60).collect();
    if flattened.chars().count() > 60 {
        title.push('…');
    }
    if title.is_empty() {
        "Percakapan baru".to_owned()
    } else {
        title
    }
}

// ---------------------------------------------------------------------------
// Usage
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct UsageQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    #[serde(rename = "groupBy")]
    pub group_by: Option<String>,
}

pub async fn usage(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(params): Query<UsageQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    usage_report(&state.pool, Some(&user.id), params).await
}

pub async fn usage_all(
    State(state): State<AppState>,
    Query(params): Query<UsageQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    usage_report(&state.pool, None, params).await
}

async fn usage_report(
    pool: &SqlitePool,
    user_id: Option<&str>,
    params: UsageQuery,
) -> Result<Json<serde_json::Value>, AppError> {
    let now = Utc::now();
    let from = parse_timestamp(params.from.as_deref())?
        .unwrap_or_else(|| now - chrono::Duration::days(30));
    let to = parse_timestamp(params.to.as_deref())?.unwrap_or(now);
    if from > to {
        return Err(AppError::BadRequest(
            "Rentang waktu tidak valid.".to_owned(),
        ));
    }
    let group = match params.group_by.as_deref().unwrap_or("provider") {
        "provider" => "provider_id, model, currency",
        "model" => "model, currency",
        "day" => "substr(created_at, 1, 10), currency",
        _ => {
            return Err(AppError::BadRequest(
                "groupBy harus provider, model, atau day.".to_owned(),
            ));
        }
    };

    let select_group = match params.group_by.as_deref().unwrap_or("provider") {
        "model" => "NULL AS provider_id, model, currency, NULL AS day",
        "day" => "NULL AS provider_id, NULL AS model, currency, substr(created_at, 1, 10) AS day",
        _ => "provider_id, model, currency, NULL AS day",
    };

    let user_filter = if user_id.is_some() {
        " AND user_id = ?"
    } else {
        ""
    };
    let sql = format!(
        "SELECT {select_group},
                SUM(CASE WHEN status = 'success' THEN 1 ELSE 0 END) AS success_count,
                SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END) AS failed_count,
                SUM(CASE WHEN status = 'aborted' THEN 1 ELSE 0 END) AS aborted_count,
                COALESCE(SUM(prompt_tokens), 0) AS prompt_tokens,
                COALESCE(SUM(completion_tokens), 0) AS completion_tokens,
                SUM(cost_micros) AS cost_micros,
                AVG(latency_ms) AS avg_latency_ms
         FROM ai_usage_events
         WHERE created_at >= ? AND created_at <= ?{user_filter}
         GROUP BY {group}
         ORDER BY success_count DESC"
    );

    let mut query = sqlx::query(&sql)
        .bind(from.to_rfc3339_opts(SecondsFormat::Millis, true))
        .bind(to.to_rfc3339_opts(SecondsFormat::Millis, true));
    if let Some(user_id) = user_id {
        query = query.bind(user_id);
    }
    let rows = query.fetch_all(pool).await?;

    let rows: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "providerId": row.try_get::<Option<String>, _>("provider_id").ok().flatten(),
                "model": row.try_get::<Option<String>, _>("model").ok().flatten(),
                "day": row.try_get::<Option<String>, _>("day").ok().flatten(),
                "currency": row.try_get::<Option<String>, _>("currency").ok().flatten(),
                "successCount": row.try_get::<i64, _>("success_count").unwrap_or(0),
                "failedCount": row.try_get::<i64, _>("failed_count").unwrap_or(0),
                "abortedCount": row.try_get::<i64, _>("aborted_count").unwrap_or(0),
                "promptTokens": row.try_get::<i64, _>("prompt_tokens").unwrap_or(0),
                "completionTokens": row.try_get::<i64, _>("completion_tokens").unwrap_or(0),
                "costMicros": row.try_get::<Option<i64>, _>("cost_micros").ok().flatten(),
                "avgLatencyMs": row.try_get::<Option<f64>, _>("avg_latency_ms").ok().flatten(),
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "from": from.to_rfc3339_opts(SecondsFormat::Millis, true),
        "to": to.to_rfc3339_opts(SecondsFormat::Millis, true),
        "groupBy": params.group_by.as_deref().unwrap_or("provider"),
        "rows": rows,
    })))
}

fn parse_timestamp(raw: Option<&str>) -> Result<Option<DateTime<Utc>>, AppError> {
    match raw {
        None => Ok(None),
        Some(value) => DateTime::parse_from_rfc3339(value)
            .map(|value| Some(value.with_timezone(&Utc)))
            .map_err(|_| AppError::BadRequest("Timestamp tidak valid.".to_owned())),
    }
}
