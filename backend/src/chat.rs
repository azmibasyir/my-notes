//! Conversations, group membership, message delivery, and presence.
//!
//! Direct messages and groups share the same tables: a conversation has
//! members, members carry a monotonic read cursor, and messages belong to a
//! conversation. The hub only carries live events (messages, read receipts,
//! membership changes, presence); all state lives in SQLite.

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::sync::Mutex;
use std::time::Duration;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};
use tokio::sync::{broadcast, mpsc};
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

use crate::db::direct_key;
use crate::error::AppError;
use crate::routes::AppState;
use crate::routes::auth::AuthUser;

pub const MAX_BODY_CHARS: usize = 4_000;
const MAX_TITLE_CHARS: usize = 80;
const MAX_GROUP_MEMBERS: usize = 50;
const MAX_INVITE_BATCH: usize = 50;
const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 100;
const CHANNEL_CAPACITY: usize = 256;
const KEEP_ALIVE_SECONDS: u64 = 20;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub conversation_id: String,
    pub sender_id: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub enum Audience {
    /// Presence changes are visible to every authenticated account.
    All,
    /// Messages, read receipts, and membership changes concern only the
    /// members of one conversation.
    Users(Vec<String>),
}

impl Audience {
    fn includes(&self, user_id: &str) -> bool {
        match self {
            Audience::All => true,
            Audience::Users(ids) => ids.iter().any(|id| id == user_id),
        }
    }
}

/// One live event. `name` maps to the SSE `event:` field.
#[derive(Debug, Clone)]
pub struct ChatEvent {
    pub name: &'static str,
    pub data: Value,
    pub id: Option<String>,
}

#[derive(Debug, Clone)]
struct Envelope {
    audience: Audience,
    event: ChatEvent,
}

/// Delivery hub shared by every request. Cloning is cheap; `AppState` holds it
/// behind an `Arc`.
pub struct ChatHub {
    tx: broadcast::Sender<Envelope>,
    connections: Mutex<HashMap<String, usize>>,
}

impl ChatHub {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(CHANNEL_CAPACITY);
        Self {
            tx,
            connections: Mutex::new(HashMap::new()),
        }
    }

    fn subscribe(&self) -> broadcast::Receiver<Envelope> {
        self.tx.subscribe()
    }

    /// Records a live connection. Returns true when this is the user's first
    /// connection, i.e. they just came online.
    fn connect(&self, user_id: &str) -> bool {
        let mut connections = self.connections.lock().expect("chat presence lock");
        let count = connections.entry(user_id.to_owned()).or_insert(0);
        *count += 1;
        *count == 1
    }

    /// Records a closed connection. Returns true when the user has no live
    /// connections left, i.e. they just went offline.
    fn disconnect(&self, user_id: &str) -> bool {
        let mut connections = self.connections.lock().expect("chat presence lock");
        let Some(count) = connections.get_mut(user_id) else {
            return false;
        };
        if *count <= 1 {
            connections.remove(user_id);
            true
        } else {
            *count -= 1;
            false
        }
    }

    fn online_user_ids(&self) -> Vec<String> {
        let connections = self.connections.lock().expect("chat presence lock");
        let mut ids: Vec<String> = connections.keys().cloned().collect();
        ids.sort();
        ids
    }

    fn is_online(&self, user_id: &str) -> bool {
        self.connections
            .lock()
            .expect("chat presence lock")
            .contains_key(user_id)
    }

    fn broadcast(&self, audience: Audience, event: ChatEvent) {
        // A send error only means nobody is subscribed right now.
        let _ = self.tx.send(Envelope { audience, event });
    }
}

impl Default for ChatHub {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatUser {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub online: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatUsers {
    pub users: Vec<ChatUser>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMember {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub online: bool,
    pub last_seen_at: Option<String>,
    pub joined_at: String,
    pub last_read_message_id: Option<String>,
    pub last_read_created_at: Option<String>,
    pub last_read_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectPeer {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub online: bool,
    pub last_seen_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
    pub member_count: usize,
    pub member_ids: Vec<String>,
    pub online_count: usize,
    pub unread_count: i64,
    pub last_message: Option<ChatMessage>,
    pub direct_peer: Option<DirectPeer>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationDetail {
    #[serde(flatten)]
    pub summary: ConversationSummary,
    pub members: Vec<ChatMember>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationResponse {
    pub conversation: ConversationDetail,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationsResponse {
    pub conversations: Vec<ConversationSummary>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagesResponse {
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateGroupInput {
    pub title: String,
    pub member_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartDirectInput {
    pub user_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConversationInput {
    pub title: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendInput {
    pub body: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadInput {
    pub up_to_message_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddMembersInput {
    pub user_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagesQuery {
    pub before: Option<String>,
    pub after: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone)]
struct ConversationRow {
    id: String,
    kind: String,
    title: String,
    created_by: String,
    created_at: String,
    updated_at: String,
}

impl ConversationRow {
    fn is_direct(&self) -> bool {
        self.kind == "direct"
    }
}

/// `GET /api/chat/users` — every active account except the caller.
pub async fn users(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<ChatUsers>, AppError> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT id, username, display_name
         FROM users
         WHERE id <> ? AND disabled_at IS NULL
         ORDER BY display_name COLLATE NOCASE ASC, username ASC",
    )
    .bind(&user.id)
    .fetch_all(&state.pool)
    .await?;

    let users = rows
        .into_iter()
        .map(|(id, username, display_name)| ChatUser {
            online: state.chat.is_online(&id),
            id,
            username,
            display_name,
        })
        .collect();
    Ok(Json(ChatUsers { users }))
}

/// `GET /api/chat/conversations` — every conversation the caller belongs to,
/// newest activity first. Hidden direct conversations reappear as soon as a
/// newer message arrives.
pub async fn conversations(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<ConversationsResponse>, AppError> {
    let rows = sqlx::query(
        "SELECT c.id, c.kind, c.title, c.created_by, c.created_at, c.updated_at,
                lm.id AS last_id, lm.conversation_id AS last_conversation_id,
                lm.sender_id AS last_sender_id, lm.body AS last_body,
                lm.created_at AS last_created_at,
                (SELECT COUNT(*)
                 FROM chat_messages x
                 WHERE x.conversation_id = c.id
                   AND x.sender_id <> ?
                   AND (me.last_read_created_at IS NULL
                        OR x.created_at > me.last_read_created_at
                        OR (x.created_at = me.last_read_created_at
                            AND x.id > COALESCE(me.last_read_message_id, '')))) AS unread
         FROM chat_conversations c
         JOIN chat_conversation_members me
           ON me.conversation_id = c.id AND me.user_id = ?
         LEFT JOIN chat_messages lm ON lm.id = (
             SELECT id FROM chat_messages
             WHERE conversation_id = c.id
             ORDER BY created_at DESC, id DESC
             LIMIT 1
         )
         WHERE c.kind = 'group'
            OR me.hidden_at IS NULL
            OR (lm.id IS NOT NULL
                AND (me.hidden_before_created_at IS NULL
                     OR lm.created_at > me.hidden_before_created_at
                     OR (lm.created_at = me.hidden_before_created_at
                         AND lm.id > me.hidden_before_message_id)))
         ORDER BY COALESCE(lm.created_at, c.updated_at) DESC, c.id DESC",
    )
    .bind(&user.id)
    .bind(&user.id)
    .fetch_all(&state.pool)
    .await?;

    let members_by_conversation = load_members_for_user(&state.pool, &state.chat, &user.id).await?;

    let mut conversations = Vec::with_capacity(rows.len());
    for row in rows {
        let id: String = row.try_get("id")?;
        let kind: String = row.try_get("kind")?;
        let members = members_by_conversation
            .get(&id)
            .cloned()
            .unwrap_or_default();
        let last_message = match row.try_get::<Option<String>, _>("last_id")? {
            Some(message_id) => Some(ChatMessage {
                id: message_id,
                conversation_id: row.try_get("last_conversation_id")?,
                sender_id: row.try_get("last_sender_id")?,
                body: row.try_get("last_body")?,
                created_at: row.try_get("last_created_at")?,
            }),
            None => None,
        };
        conversations.push(summary_from_parts(
            ConversationRow {
                id,
                kind,
                title: row.try_get("title")?,
                created_by: row.try_get("created_by")?,
                created_at: row.try_get("created_at")?,
                updated_at: row.try_get("updated_at")?,
            },
            members,
            last_message,
            row.try_get("unread")?,
            &user.id,
        ));
    }

    Ok(Json(ConversationsResponse { conversations }))
}

/// `POST /api/chat/conversations` — create a group.
pub async fn create_group(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<CreateGroupInput>,
) -> Result<(StatusCode, Json<ConversationResponse>), AppError> {
    let title = clean_title(&input.title)?;
    let invited = validated_new_members(&state.pool, &input.member_ids, &user.id, 1).await?;
    if invited.len() + 1 > MAX_GROUP_MEMBERS {
        return Err(AppError::BadRequest(format!(
            "Grup maksimal {MAX_GROUP_MEMBERS} anggota."
        )));
    }

    let now = now_iso();
    let conversation_id = Uuid::new_v4().to_string();
    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "INSERT INTO chat_conversations
         (id, kind, title, direct_key, created_by, created_at, updated_at)
         VALUES (?, 'group', ?, NULL, ?, ?, ?)",
    )
    .bind(&conversation_id)
    .bind(&title)
    .bind(&user.id)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let mut member_ids = vec![user.id.clone()];
    member_ids.extend(invited);
    for member_id in &member_ids {
        sqlx::query(
            "INSERT INTO chat_conversation_members
             (conversation_id, user_id, joined_at)
             VALUES (?, ?, ?)",
        )
        .bind(&conversation_id)
        .bind(member_id)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    state.chat.broadcast(
        Audience::Users(member_ids),
        conversation_event("conversation_upsert", &conversation_id),
    );

    let detail = conversation_detail(&state.pool, &state.chat, &conversation_id, &user.id).await?;
    Ok((
        StatusCode::CREATED,
        Json(ConversationResponse {
            conversation: detail,
        }),
    ))
}

/// `POST /api/chat/conversations/direct` — get-or-create a direct conversation.
pub async fn start_direct(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<StartDirectInput>,
) -> Result<Json<ConversationResponse>, AppError> {
    require_peer(&state.pool, &input.user_id, &user.id).await?;

    let key = direct_key(&user.id, &input.user_id);
    let now = now_iso();
    let new_id = Uuid::new_v4().to_string();
    let mut tx = state.pool.begin().await?;
    let inserted = sqlx::query(
        "INSERT OR IGNORE INTO chat_conversations
         (id, kind, title, direct_key, created_by, created_at, updated_at)
         VALUES (?, 'direct', '', ?, ?, ?, ?)",
    )
    .bind(&new_id)
    .bind(&key)
    .bind(&user.id)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        > 0;

    let conversation_id: String =
        sqlx::query_scalar("SELECT id FROM chat_conversations WHERE direct_key = ?")
            .bind(&key)
            .fetch_one(&mut *tx)
            .await?;

    for member_id in [&user.id, &input.user_id] {
        sqlx::query(
            "INSERT OR IGNORE INTO chat_conversation_members
             (conversation_id, user_id, joined_at)
             VALUES (?, ?, ?)",
        )
        .bind(&conversation_id)
        .bind(member_id)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    // Opening a hidden direct conversation makes it visible again.
    sqlx::query(
        "UPDATE chat_conversation_members
         SET hidden_at = NULL, hidden_before_message_id = NULL,
             hidden_before_created_at = NULL
         WHERE conversation_id = ? AND user_id = ?",
    )
    .bind(&conversation_id)
    .bind(&user.id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    if inserted {
        state.chat.broadcast(
            Audience::Users(vec![user.id.clone(), input.user_id.clone()]),
            conversation_event("conversation_upsert", &conversation_id),
        );
    }

    let detail = conversation_detail(&state.pool, &state.chat, &conversation_id, &user.id).await?;
    Ok(Json(ConversationResponse {
        conversation: detail,
    }))
}

/// `GET /api/chat/conversations/{id}` — detail with member read cursors.
pub async fn get_conversation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(conversation_id): Path<String>,
) -> Result<Json<ConversationResponse>, AppError> {
    let row = fetch_conversation(&state.pool, &conversation_id).await?;
    require_member(&state.pool, &conversation_id, &user.id).await?;

    // Deep-linking into a hidden direct conversation reveals it again.
    if row.is_direct() {
        sqlx::query(
            "UPDATE chat_conversation_members
             SET hidden_at = NULL, hidden_before_message_id = NULL,
                 hidden_before_created_at = NULL
             WHERE conversation_id = ? AND user_id = ?",
        )
        .bind(&conversation_id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    }

    let detail = conversation_detail(&state.pool, &state.chat, &conversation_id, &user.id).await?;
    Ok(Json(ConversationResponse {
        conversation: detail,
    }))
}

/// `PATCH /api/chat/conversations/{id}` — any member can rename a group.
pub async fn update_conversation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(conversation_id): Path<String>,
    Json(input): Json<UpdateConversationInput>,
) -> Result<Json<ConversationResponse>, AppError> {
    let row = fetch_conversation(&state.pool, &conversation_id).await?;
    require_member(&state.pool, &conversation_id, &user.id).await?;
    if row.is_direct() {
        return Err(AppError::BadRequest(
            "Percakapan langsung tidak bisa diganti judulnya.".to_owned(),
        ));
    }
    let title = clean_title(&input.title)?;
    let now = now_iso();
    sqlx::query("UPDATE chat_conversations SET title = ?, updated_at = ? WHERE id = ?")
        .bind(&title)
        .bind(&now)
        .bind(&conversation_id)
        .execute(&state.pool)
        .await?;

    let member_ids = conversation_member_ids(&state.pool, &conversation_id).await?;
    state.chat.broadcast(
        Audience::Users(member_ids),
        conversation_event("conversation_upsert", &conversation_id),
    );

    let detail = conversation_detail(&state.pool, &state.chat, &conversation_id, &user.id).await?;
    Ok(Json(ConversationResponse {
        conversation: detail,
    }))
}

/// `DELETE /api/chat/conversations/{id}` — the creator deletes a group; a
/// participant hides a direct conversation for themselves.
pub async fn delete_conversation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(conversation_id): Path<String>,
) -> Result<StatusCode, AppError> {
    let row = fetch_conversation(&state.pool, &conversation_id).await?;
    require_member(&state.pool, &conversation_id, &user.id).await?;

    if row.is_direct() {
        let cursor = latest_message_cursor(&state.pool, &conversation_id).await?;
        sqlx::query(
            "UPDATE chat_conversation_members
             SET hidden_at = ?, hidden_before_message_id = ?,
                 hidden_before_created_at = ?
             WHERE conversation_id = ? AND user_id = ?",
        )
        .bind(now_iso())
        .bind(cursor.as_ref().map(|(_, id)| id))
        .bind(cursor.as_ref().map(|(created_at, _)| created_at))
        .bind(&conversation_id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
        state.chat.broadcast(
            Audience::Users(vec![user.id.clone()]),
            conversation_event("conversation_removed", &conversation_id),
        );
        return Ok(StatusCode::NO_CONTENT);
    }

    if row.created_by != user.id {
        return Err(AppError::Forbidden(
            "Hanya pembuat grup yang bisa menghapus grup.".to_owned(),
        ));
    }

    let member_ids = conversation_member_ids(&state.pool, &conversation_id).await?;
    state.chat.broadcast(
        Audience::Users(member_ids),
        conversation_event("conversation_removed", &conversation_id),
    );
    sqlx::query("DELETE FROM chat_conversations WHERE id = ?")
        .bind(&conversation_id)
        .execute(&state.pool)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/chat/conversations/{id}/messages` — oldest → newest.
pub async fn messages(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(conversation_id): Path<String>,
    Query(query): Query<MessagesQuery>,
) -> Result<Json<MessagesResponse>, AppError> {
    require_member(&state.pool, &conversation_id, &user.id).await?;
    if query.before.is_some() && query.after.is_some() {
        return Err(AppError::BadRequest(
            "Gunakan salah satu parameter before atau after.".to_owned(),
        ));
    }

    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let cursor = match query.before.as_deref().or(query.after.as_deref()) {
        Some(id) => Some(message_cursor(&state.pool, &conversation_id, id).await?),
        None => None,
    };

    let mut sql = String::from(
        "SELECT id, conversation_id, sender_id, body, created_at
         FROM chat_messages
         WHERE conversation_id = ?",
    );
    if cursor.is_some() {
        let (operator, direction) = if query.before.is_some() {
            ("<", "DESC")
        } else {
            (">", "ASC")
        };
        sql.push_str(&format!(
            " AND (created_at {operator} ? OR (created_at = ? AND id {operator} ?))"
        ));
        if query.after.is_some() {
            sql.push_str(" ORDER BY created_at ASC, id ASC");
        } else {
            sql.push_str(&format!(" ORDER BY created_at {direction}, id {direction}"));
        }
    } else {
        sql.push_str(" ORDER BY created_at DESC, id DESC");
    }
    sql.push_str(" LIMIT ?");

    let mut statement = sqlx::query_as::<_, ChatMessage>(&sql).bind(&conversation_id);
    if let Some((created_at, id)) = cursor {
        statement = statement.bind(created_at.clone()).bind(created_at).bind(id);
    }
    let mut rows = statement.bind(limit).fetch_all(&state.pool).await?;

    // `before` and the initial load are queried newest-first; return them in
    // reading order. `after` is already oldest-first.
    if query.after.is_none() {
        rows.reverse();
    }
    Ok(Json(MessagesResponse { messages: rows }))
}

/// `POST /api/chat/conversations/{id}/messages` — persist and push a message.
pub async fn send(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(conversation_id): Path<String>,
    Json(input): Json<SendInput>,
) -> Result<(StatusCode, Json<ChatMessage>), AppError> {
    require_member(&state.pool, &conversation_id, &user.id).await?;
    let body = clean_body(&input.body)?;

    let message = ChatMessage {
        id: Uuid::new_v4().to_string(),
        conversation_id: conversation_id.clone(),
        sender_id: user.id.clone(),
        body,
        created_at: now_iso(),
    };

    sqlx::query(
        "INSERT INTO chat_messages
         (id, conversation_id, sender_id, body, created_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&message.id)
    .bind(&message.conversation_id)
    .bind(&message.sender_id)
    .bind(&message.body)
    .bind(&message.created_at)
    .execute(&state.pool)
    .await?;

    let member_ids = conversation_member_ids(&state.pool, &conversation_id).await?;
    state
        .chat
        .broadcast(Audience::Users(member_ids), message_event(&message));

    Ok((StatusCode::CREATED, Json(message)))
}

/// `POST /api/chat/conversations/{id}/read` — advance the member cursor.
pub async fn mark_read(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(conversation_id): Path<String>,
    Json(input): Json<ReadInput>,
) -> Result<StatusCode, AppError> {
    require_member(&state.pool, &conversation_id, &user.id).await?;
    let (cursor_created_at, cursor_id) =
        message_cursor(&state.pool, &conversation_id, &input.up_to_message_id).await?;
    let read_at = now_iso();

    let updated = sqlx::query(
        "UPDATE chat_conversation_members
         SET last_read_message_id = ?, last_read_created_at = ?, last_read_at = ?,
             hidden_at = NULL, hidden_before_message_id = NULL,
             hidden_before_created_at = NULL
         WHERE conversation_id = ? AND user_id = ?
           AND (last_read_created_at IS NULL
                OR last_read_created_at < ?
                OR (last_read_created_at = ?
                    AND (last_read_message_id IS NULL
                         OR last_read_message_id < ?)))",
    )
    .bind(&cursor_id)
    .bind(&cursor_created_at)
    .bind(&read_at)
    .bind(&conversation_id)
    .bind(&user.id)
    .bind(&cursor_created_at)
    .bind(&cursor_created_at)
    .bind(&cursor_id)
    .execute(&state.pool)
    .await?
    .rows_affected();

    if updated > 0 {
        let member_ids = conversation_member_ids(&state.pool, &conversation_id).await?;
        state.chat.broadcast(
            Audience::Users(member_ids),
            ChatEvent {
                name: "read",
                data: json!({
                    "conversationId": conversation_id,
                    "userId": user.id,
                    "lastReadMessageId": cursor_id,
                    "lastReadCreatedAt": cursor_created_at,
                    "readAt": read_at,
                }),
                id: None,
            },
        );
    }

    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/chat/conversations/{id}/members` — any member can invite.
pub async fn add_members(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(conversation_id): Path<String>,
    Json(input): Json<AddMembersInput>,
) -> Result<Json<ConversationResponse>, AppError> {
    let row = fetch_conversation(&state.pool, &conversation_id).await?;
    require_member(&state.pool, &conversation_id, &user.id).await?;
    if row.is_direct() {
        return Err(AppError::BadRequest(
            "Percakapan langsung tidak bisa menambah anggota.".to_owned(),
        ));
    }

    let ids = dedupe_ids(&input.user_ids);
    if ids.len() > MAX_INVITE_BATCH {
        return Err(AppError::BadRequest(format!(
            "Maksimal {MAX_INVITE_BATCH} anggota per undangan."
        )));
    }
    let existing = conversation_member_ids(&state.pool, &conversation_id).await?;
    let existing_set: HashSet<&str> = existing.iter().map(String::as_str).collect();
    let mut new_ids = Vec::new();
    for id in ids {
        if id == user.id || existing_set.contains(id.as_str()) {
            continue;
        }
        require_active_user(&state.pool, &id).await?;
        new_ids.push(id);
    }

    if existing.len() + new_ids.len() > MAX_GROUP_MEMBERS {
        return Err(AppError::BadRequest(format!(
            "Grup maksimal {MAX_GROUP_MEMBERS} anggota."
        )));
    }

    if new_ids.is_empty() {
        let detail =
            conversation_detail(&state.pool, &state.chat, &conversation_id, &user.id).await?;
        return Ok(Json(ConversationResponse {
            conversation: detail,
        }));
    }

    let now = now_iso();
    let cursor = latest_message_cursor(&state.pool, &conversation_id).await?;
    let mut tx = state.pool.begin().await?;
    for member_id in &new_ids {
        sqlx::query(
            "INSERT INTO chat_conversation_members
             (conversation_id, user_id, joined_at, last_read_message_id,
              last_read_created_at, last_read_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&conversation_id)
        .bind(member_id)
        .bind(&now)
        .bind(cursor.as_ref().map(|(_, id)| id))
        .bind(cursor.as_ref().map(|(created_at, _)| created_at))
        .bind(cursor.as_ref().map(|_| &now))
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE chat_conversations SET updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(&conversation_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let mut audience = existing;
    audience.extend(new_ids);
    state.chat.broadcast(
        Audience::Users(audience),
        conversation_event("conversation_upsert", &conversation_id),
    );

    let detail = conversation_detail(&state.pool, &state.chat, &conversation_id, &user.id).await?;
    Ok(Json(ConversationResponse {
        conversation: detail,
    }))
}

/// `DELETE /api/chat/conversations/{id}/members/{user_id}` — any member can
/// remove another member; a member can remove themselves to leave. Removing
/// the creator transfers ownership.
pub async fn remove_member(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path((conversation_id, target_id)): Path<(String, String)>,
) -> Result<StatusCode, AppError> {
    let row = fetch_conversation(&state.pool, &conversation_id).await?;
    require_member(&state.pool, &conversation_id, &user.id).await?;
    if row.is_direct() {
        return Err(AppError::BadRequest(
            "Percakapan langsung tidak punya anggota yang bisa dikeluarkan.".to_owned(),
        ));
    }

    let members = conversation_member_ids(&state.pool, &conversation_id).await?;
    if !members.iter().any(|id| id == &target_id) {
        return Err(AppError::NotFound("Anggota tidak ditemukan.".to_owned()));
    }

    let now = now_iso();
    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "DELETE FROM chat_conversation_members
         WHERE conversation_id = ? AND user_id = ?",
    )
    .bind(&conversation_id)
    .bind(&target_id)
    .execute(&mut *tx)
    .await?;

    let remaining: Vec<String> = sqlx::query_scalar(
        "SELECT user_id FROM chat_conversation_members
         WHERE conversation_id = ?
         ORDER BY joined_at ASC, user_id ASC",
    )
    .bind(&conversation_id)
    .fetch_all(&mut *tx)
    .await?;

    if remaining.is_empty() {
        sqlx::query("DELETE FROM chat_conversations WHERE id = ?")
            .bind(&conversation_id)
            .execute(&mut *tx)
            .await?;
    } else {
        let new_creator = if row.created_by == target_id {
            Some(remaining[0].clone())
        } else {
            None
        };
        if let Some(new_creator) = new_creator {
            sqlx::query(
                "UPDATE chat_conversations
                 SET created_by = ?, updated_at = ? WHERE id = ?",
            )
            .bind(new_creator)
            .bind(&now)
            .bind(&conversation_id)
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query("UPDATE chat_conversations SET updated_at = ? WHERE id = ?")
                .bind(&now)
                .bind(&conversation_id)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;

    state.chat.broadcast(
        Audience::Users(vec![target_id.clone()]),
        conversation_event("conversation_removed", &conversation_id),
    );
    if !remaining.is_empty() {
        state.chat.broadcast(
            Audience::Users(remaining),
            conversation_event("conversation_upsert", &conversation_id),
        );
    }

    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/chat/events` — authenticated SSE stream.
pub async fn events(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Response, AppError> {
    let hub = state.chat.clone();
    let user_id = user.id.clone();
    let token = user.token.clone();

    if hub.connect(&user_id) {
        hub.broadcast(Audience::All, presence_event(&user_id, true, None));
    }

    let ready = match ready_payload(&state.pool, &hub).await {
        Ok(payload) => payload,
        Err(error) => {
            if hub.disconnect(&user_id) {
                let now = now_iso();
                let _ = sqlx::query("UPDATE users SET last_seen_at = ? WHERE id = ?")
                    .bind(&now)
                    .bind(&user_id)
                    .execute(&state.pool)
                    .await;
                hub.broadcast(Audience::All, presence_event(&user_id, false, Some(&now)));
            }
            return Err(error);
        }
    };

    let (tx, rx) = mpsc::channel::<Result<Event, Infallible>>(CHANNEL_CAPACITY);
    let mut subscriber = hub.subscribe();
    let pool = state.pool.clone();
    let stream_user_id = user_id.clone();

    tokio::spawn(async move {
        let ready_event = Event::default().event("ready").data(ready.to_string());
        if tx.send(Ok(ready_event)).await.is_err() {
            cleanup_stream(&hub, &pool, &stream_user_id).await;
            return;
        }

        let mut ticker = tokio::time::interval(Duration::from_secs(KEEP_ALIVE_SECONDS));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticker.tick().await; // consume the immediate first tick

        loop {
            tokio::select! {
                _ = tx.closed() => break,
                received = subscriber.recv() => match received {
                    Ok(envelope) => {
                        if envelope.audience.includes(&stream_user_id)
                            && tx.send(Ok(to_sse(envelope.event))).await.is_err()
                        {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        // The client was too slow. Tell it to refetch instead of
                        // pretending the dropped events never happened.
                        tracing::debug!(skipped, "chat stream lagged; requesting resync");
                        let resync = Event::default().event("resync").data("{}");
                        if tx.send(Ok(resync)).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                },
                _ = ticker.tick() => {
                    if !session_is_valid(&pool, &token).await {
                        let unauthorized = Event::default().event("unauthorized").data("{}");
                        let _ = tx.send(Ok(unauthorized)).await;
                        break;
                    }
                    if tx.send(Ok(Event::default().comment("keep-alive"))).await.is_err() {
                        break;
                    }
                }
            }
        }

        cleanup_stream(&hub, &pool, &stream_user_id).await;
    });

    let mut response = Sse::new(ReceiverStream::new(rx)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache, no-transform"),
    );
    headers.insert(
        header::HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    Ok(response)
}

async fn cleanup_stream(hub: &ChatHub, pool: &SqlitePool, user_id: &str) {
    if !hub.disconnect(user_id) {
        return;
    }
    let now = now_iso();
    if sqlx::query("UPDATE users SET last_seen_at = ? WHERE id = ?")
        .bind(&now)
        .bind(user_id)
        .execute(pool)
        .await
        .is_ok()
    {
        hub.broadcast(Audience::All, presence_event(user_id, false, Some(&now)));
    }
}

async fn ready_payload(pool: &SqlitePool, hub: &ChatHub) -> Result<Value, AppError> {
    let rows: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT id, last_seen_at FROM users WHERE disabled_at IS NULL")
            .fetch_all(pool)
            .await?;
    let last_seen: HashMap<String, String> = rows
        .into_iter()
        .filter_map(|(id, seen)| seen.map(|seen| (id, seen)))
        .collect();

    Ok(json!({
        "onlineUserIds": hub.online_user_ids(),
        "lastSeen": last_seen,
    }))
}

async fn session_is_valid(pool: &SqlitePool, token: &str) -> bool {
    let row: Option<(Option<String>, Option<String>, String)> = sqlx::query_as(
        "SELECT s.user_id, u.disabled_at, s.expires_at
         FROM sessions s
         LEFT JOIN users u ON u.id = s.user_id
         WHERE s.token = ?",
    )
    .bind(token)
    .fetch_optional(pool)
    .await
    .unwrap_or(None);

    matches!(row, Some((Some(_), None, expires_at)) if expires_at > now_iso())
}

async fn fetch_conversation(
    pool: &SqlitePool,
    conversation_id: &str,
) -> Result<ConversationRow, AppError> {
    let row: Option<(String, String, String, String, String, String)> = sqlx::query_as(
        "SELECT id, kind, title, created_by, created_at, updated_at
         FROM chat_conversations WHERE id = ?",
    )
    .bind(conversation_id)
    .fetch_optional(pool)
    .await?;

    row.map(
        |(id, kind, title, created_by, created_at, updated_at)| ConversationRow {
            id,
            kind,
            title,
            created_by,
            created_at,
            updated_at,
        },
    )
    .ok_or_else(|| AppError::NotFound("Percakapan tidak ditemukan.".to_owned()))
}

async fn require_member(
    pool: &SqlitePool,
    conversation_id: &str,
    user_id: &str,
) -> Result<(), AppError> {
    let exists: Option<String> = sqlx::query_scalar(
        "SELECT user_id FROM chat_conversation_members
         WHERE conversation_id = ? AND user_id = ?",
    )
    .bind(conversation_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    exists
        .map(|_| ())
        .ok_or_else(|| AppError::NotFound("Percakapan tidak ditemukan.".to_owned()))
}

async fn conversation_member_ids(
    pool: &SqlitePool,
    conversation_id: &str,
) -> Result<Vec<String>, AppError> {
    let ids = sqlx::query_scalar(
        "SELECT user_id FROM chat_conversation_members
         WHERE conversation_id = ? ORDER BY joined_at ASC, user_id ASC",
    )
    .bind(conversation_id)
    .fetch_all(pool)
    .await?;
    Ok(ids)
}

async fn conversation_detail(
    pool: &SqlitePool,
    hub: &ChatHub,
    conversation_id: &str,
    me: &str,
) -> Result<ConversationDetail, AppError> {
    let row = fetch_conversation(pool, conversation_id).await?;
    require_member(pool, conversation_id, me).await?;
    let members = load_members(pool, hub, conversation_id).await?;
    let last_message: Option<ChatMessage> = sqlx::query_as(
        "SELECT id, conversation_id, sender_id, body, created_at
         FROM chat_messages WHERE conversation_id = ?
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(conversation_id)
    .fetch_optional(pool)
    .await?;
    let unread: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM chat_messages x
         JOIN chat_conversation_members me
           ON me.conversation_id = x.conversation_id AND me.user_id = ?
         WHERE x.conversation_id = ?
           AND x.sender_id <> ?
           AND (me.last_read_created_at IS NULL
                OR x.created_at > me.last_read_created_at
                OR (x.created_at = me.last_read_created_at
                    AND x.id > COALESCE(me.last_read_message_id, '')))",
    )
    .bind(me)
    .bind(conversation_id)
    .bind(me)
    .fetch_one(pool)
    .await?;

    let summary = summary_from_parts(row, members.clone(), last_message, unread, me);
    Ok(ConversationDetail { summary, members })
}

fn summary_from_parts(
    row: ConversationRow,
    members: Vec<ChatMember>,
    last_message: Option<ChatMessage>,
    unread_count: i64,
    me: &str,
) -> ConversationSummary {
    let member_ids: Vec<String> = members.iter().map(|member| member.id.clone()).collect();
    let online_count = members.iter().filter(|member| member.online).count();
    let direct_peer = if row.is_direct() {
        members
            .iter()
            .find(|member| member.id != me)
            .map(|member| DirectPeer {
                id: member.id.clone(),
                username: member.username.clone(),
                display_name: member.display_name.clone(),
                online: member.online,
                last_seen_at: member.last_seen_at.clone(),
            })
    } else {
        None
    };

    ConversationSummary {
        id: row.id,
        kind: row.kind,
        title: row.title,
        created_by: row.created_by,
        created_at: row.created_at,
        updated_at: row.updated_at,
        member_count: members.len(),
        member_ids,
        online_count,
        unread_count,
        last_message,
        direct_peer,
    }
}

async fn load_members(
    pool: &SqlitePool,
    hub: &ChatHub,
    conversation_id: &str,
) -> Result<Vec<ChatMember>, AppError> {
    let rows = sqlx::query(
        "SELECT u.id, u.username, u.display_name, u.last_seen_at,
                m.joined_at, m.last_read_message_id, m.last_read_created_at,
                m.last_read_at
         FROM chat_conversation_members m
         JOIN users u ON u.id = m.user_id
         WHERE m.conversation_id = ?
         ORDER BY u.display_name COLLATE NOCASE ASC, u.username ASC",
    )
    .bind(conversation_id)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(member_from_row)
        .map(|result| {
            result
                .map(|mut member| {
                    member.online = hub.is_online(&member.id);
                    member
                })
                .map_err(AppError::from)
        })
        .collect()
}

async fn load_members_for_user(
    pool: &SqlitePool,
    hub: &ChatHub,
    user_id: &str,
) -> Result<HashMap<String, Vec<ChatMember>>, AppError> {
    let rows = sqlx::query(
        "SELECT m.conversation_id, u.id, u.username, u.display_name, u.last_seen_at,
                m.joined_at, m.last_read_message_id, m.last_read_created_at,
                m.last_read_at
         FROM chat_conversation_members m
         JOIN users u ON u.id = m.user_id
         WHERE m.conversation_id IN (
             SELECT conversation_id FROM chat_conversation_members WHERE user_id = ?
         )
         ORDER BY u.display_name COLLATE NOCASE ASC, u.username ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut grouped: HashMap<String, Vec<ChatMember>> = HashMap::new();
    for row in rows {
        let conversation_id: String = row.try_get("conversation_id")?;
        let mut member = member_from_row(row)?;
        member.online = hub.is_online(&member.id);
        grouped.entry(conversation_id).or_default().push(member);
    }
    Ok(grouped)
}

fn member_from_row(row: sqlx::sqlite::SqliteRow) -> Result<ChatMember, sqlx::Error> {
    Ok(ChatMember {
        id: row.try_get("id")?,
        username: row.try_get("username")?,
        display_name: row.try_get("display_name")?,
        online: false,
        last_seen_at: row.try_get("last_seen_at")?,
        joined_at: row.try_get("joined_at")?,
        last_read_message_id: row.try_get("last_read_message_id")?,
        last_read_created_at: row.try_get("last_read_created_at")?,
        last_read_at: row.try_get("last_read_at")?,
    })
}

async fn latest_message_cursor(
    pool: &SqlitePool,
    conversation_id: &str,
) -> Result<Option<(String, String)>, AppError> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT created_at, id FROM chat_messages
         WHERE conversation_id = ?
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(conversation_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

async fn message_cursor(
    pool: &SqlitePool,
    conversation_id: &str,
    message_id: &str,
) -> Result<(String, String), AppError> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT created_at, id FROM chat_messages
         WHERE id = ? AND conversation_id = ?",
    )
    .bind(message_id)
    .bind(conversation_id)
    .fetch_optional(pool)
    .await?;
    row.ok_or_else(|| AppError::NotFound("Pesan tidak ditemukan.".to_owned()))
}

async fn require_peer(pool: &SqlitePool, peer_id: &str, me: &str) -> Result<(), AppError> {
    if peer_id == me {
        return Err(AppError::BadRequest(
            "Tidak bisa memulai percakapan dengan diri sendiri.".to_owned(),
        ));
    }
    require_active_user(pool, peer_id).await
}

async fn require_active_user(pool: &SqlitePool, user_id: &str) -> Result<(), AppError> {
    let exists: Option<String> =
        sqlx::query_scalar("SELECT id FROM users WHERE id = ? AND disabled_at IS NULL")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    exists
        .map(|_| ())
        .ok_or_else(|| AppError::NotFound("Pengguna tidak ditemukan.".to_owned()))
}

async fn validated_new_members(
    pool: &SqlitePool,
    raw_ids: &[String],
    me: &str,
    minimum: usize,
) -> Result<Vec<String>, AppError> {
    let ids = dedupe_ids(raw_ids);
    if ids.iter().any(|id| id == me) {
        return Err(AppError::BadRequest(
            "Tidak perlu menambahkan diri sendiri.".to_owned(),
        ));
    }
    if ids.len() < minimum {
        return Err(AppError::BadRequest(
            "Pilih minimal satu anggota lain untuk grup.".to_owned(),
        ));
    }
    if ids.len() > MAX_GROUP_MEMBERS - 1 {
        return Err(AppError::BadRequest(format!(
            "Grup maksimal {MAX_GROUP_MEMBERS} anggota."
        )));
    }
    for id in &ids {
        require_active_user(pool, id).await?;
    }
    Ok(ids)
}

fn dedupe_ids(raw_ids: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for id in raw_ids {
        if seen.insert(id.clone()) {
            ids.push(id.clone());
        }
    }
    ids
}

fn clean_title(raw: &str) -> Result<String, AppError> {
    let title = raw.trim();
    if title.is_empty() {
        return Err(AppError::BadRequest(
            "Nama grup tidak boleh kosong.".to_owned(),
        ));
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::BadRequest(format!(
            "Nama grup maksimal {MAX_TITLE_CHARS} karakter."
        )));
    }
    Ok(title.to_owned())
}

fn clean_body(raw: &str) -> Result<String, AppError> {
    let body = raw.trim();
    if body.is_empty() {
        return Err(AppError::BadRequest("Pesan tidak boleh kosong.".to_owned()));
    }
    if body.chars().count() > MAX_BODY_CHARS {
        return Err(AppError::BadRequest(format!(
            "Pesan maksimal {MAX_BODY_CHARS} karakter."
        )));
    }
    Ok(body.to_owned())
}

fn message_event(message: &ChatMessage) -> ChatEvent {
    ChatEvent {
        name: "message",
        data: json!({
            "id": message.id,
            "conversationId": message.conversation_id,
            "senderId": message.sender_id,
            "body": message.body,
            "createdAt": message.created_at,
        }),
        id: Some(message.id.clone()),
    }
}

fn conversation_event(name: &'static str, conversation_id: &str) -> ChatEvent {
    ChatEvent {
        name,
        data: json!({ "conversationId": conversation_id }),
        id: None,
    }
}

fn presence_event(user_id: &str, online: bool, last_seen_at: Option<&str>) -> ChatEvent {
    ChatEvent {
        name: "presence",
        data: json!({
            "userId": user_id,
            "online": online,
            "lastSeenAt": last_seen_at,
        }),
        id: None,
    }
}

fn to_sse(event: ChatEvent) -> Event {
    let mut sse = Event::default()
        .event(event.name)
        .data(event.data.to_string());
    if let Some(id) = event.id {
        sse = sse.id(id);
    }
    sse
}

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_is_trimmed_and_limited() {
        assert_eq!(clean_body("  hello  ").unwrap(), "hello");
        assert!(clean_body("   ").is_err());
        assert!(clean_body(&"x".repeat(MAX_BODY_CHARS)).is_ok());
        assert!(clean_body(&"x".repeat(MAX_BODY_CHARS + 1)).is_err());
    }

    #[test]
    fn title_is_trimmed_and_limited() {
        assert_eq!(clean_title("  Keluarga  ").unwrap(), "Keluarga");
        assert!(clean_title(" ").is_err());
        assert!(clean_title(&"x".repeat(MAX_TITLE_CHARS)).is_ok());
        assert!(clean_title(&"x".repeat(MAX_TITLE_CHARS + 1)).is_err());
    }

    #[test]
    fn member_ids_are_deduped_in_order() {
        let ids = vec!["a".to_owned(), "b".to_owned(), "a".to_owned()];
        assert_eq!(dedupe_ids(&ids), vec!["a".to_owned(), "b".to_owned()]);
    }

    #[test]
    fn presence_counts_connections_per_user() {
        let hub = ChatHub::new();
        assert!(!hub.is_online("alice"));

        assert!(hub.connect("alice"));
        assert!(!hub.connect("alice"));
        assert!(hub.is_online("alice"));

        assert!(!hub.disconnect("alice"));
        assert!(hub.is_online("alice"));
        assert!(hub.disconnect("alice"));
        assert!(!hub.is_online("alice"));

        // Disconnecting an unknown account is a no-op.
        assert!(!hub.disconnect("bob"));
    }

    #[test]
    fn audience_filters_conversation_events() {
        assert!(Audience::All.includes("alice"));
        let group = Audience::Users(vec!["alice".to_owned(), "bob".to_owned()]);
        assert!(group.includes("alice"));
        assert!(!group.includes("carol"));
    }

    #[test]
    fn message_event_carries_an_sse_id() {
        let message = ChatMessage {
            id: "m1".to_owned(),
            conversation_id: "c1".to_owned(),
            sender_id: "a".to_owned(),
            body: "hello".to_owned(),
            created_at: now_iso(),
        };
        let event = message_event(&message);
        assert_eq!(event.name, "message");
        assert_eq!(event.id.as_deref(), Some("m1"));
        assert_eq!(event.data["body"], "hello");
        assert_eq!(event.data["conversationId"], "c1");
    }
}
