use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::{Note, NoteInput, clean_color, clean_content, clean_title, normalize_tags};
use crate::routes::AppState;
use crate::routes::auth::AuthUser;

/// Shared projection: tags are aggregated into a single unit-separated string
/// so listing notes stays a single query.
const SELECT_NOTES: &str = "SELECT n.id, n.title, n.content, n.color, n.pinned, n.archived, \
     n.created_at, n.updated_at, \
     COALESCE(GROUP_CONCAT(t.name, char(31)), '') AS tags_raw \
     FROM notes n \
     LEFT JOIN note_tags nt ON nt.note_id = n.id \
     LEFT JOIN tags t ON t.id = nt.tag_id";

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub q: Option<String>,
    pub tag: Option<String>,
    pub archived: Option<bool>,
    pub pinned: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct NotesResponse {
    pub notes: Vec<Note>,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(params): Query<ListQuery>,
) -> Result<Json<NotesResponse>, AppError> {
    let archived = params.archived.unwrap_or(false);
    let only_pinned = params.pinned.unwrap_or(false);
    let query_text = params.q.unwrap_or_default().trim().to_owned();
    let tag = params
        .tag
        .map(|tag| tag.trim().to_lowercase())
        .filter(|tag| !tag.is_empty());

    let mut sql = String::from(SELECT_NOTES);
    sql.push_str(" WHERE n.user_id = ? AND n.archived = ?");
    if only_pinned {
        sql.push_str(" AND n.pinned = 1");
    }
    if !query_text.is_empty() {
        sql.push_str(" AND (n.title LIKE ? OR n.content LIKE ?)");
    }
    if tag.is_some() {
        sql.push_str(
            " AND EXISTS (
                SELECT 1 FROM note_tags nt2
                JOIN tags t2 ON t2.id = nt2.tag_id
                WHERE nt2.note_id = n.id AND t2.name = ?
            )",
        );
    }
    sql.push_str(" GROUP BY n.id ORDER BY n.pinned DESC, n.updated_at DESC");

    let mut query = sqlx::query_as::<_, Note>(&sql)
        .bind(&user.id)
        .bind(archived);
    if !query_text.is_empty() {
        let pattern = format!("%{query_text}%");
        query = query.bind(pattern.clone()).bind(pattern);
    }
    if let Some(tag) = tag {
        query = query.bind(tag);
    }

    let notes = query
        .fetch_all(&state.pool)
        .await?
        .into_iter()
        .map(Note::hydrate)
        .collect();

    Ok(Json(NotesResponse { notes }))
}

pub async fn get(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<Note>, AppError> {
    let note = fetch_note(&state.pool, &id, &user.id).await?;
    Ok(Json(note))
}

pub async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<NoteInput>,
) -> Result<(StatusCode, Json<Note>), AppError> {
    let title = clean_title(input.title.unwrap_or_default());
    let content = clean_content(input.content.unwrap_or_default())?;
    let color = clean_color(input.color.as_deref())?;
    let tags = normalize_tags(input.tags.unwrap_or_default());
    let pinned = input.pinned.unwrap_or(false);
    let archived = input.archived.unwrap_or(false);

    let id = Uuid::new_v4().to_string();
    let now = now_iso();

    sqlx::query(
        "INSERT INTO notes
         (id, user_id, title, content, color, pinned, archived, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(&title)
    .bind(&content)
    .bind(&color)
    .bind(pinned)
    .bind(archived)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    sync_tags(&state.pool, &id, &tags).await?;

    let note = fetch_note(&state.pool, &id, &user.id).await?;
    Ok((StatusCode::CREATED, Json(note)))
}

pub async fn update(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(input): Json<NoteInput>,
) -> Result<Json<Note>, AppError> {
    let mut note = fetch_note(&state.pool, &id, &user.id).await?;

    if let Some(title) = input.title {
        note.title = clean_title(title);
    }
    if let Some(content) = input.content {
        note.content = clean_content(content)?;
    }
    if let Some(color) = input.color.as_deref() {
        note.color = clean_color(Some(color))?;
    }
    if let Some(pinned) = input.pinned {
        note.pinned = pinned;
    }
    if let Some(archived) = input.archived {
        note.archived = archived;
    }
    let tags = input.tags.map(normalize_tags);
    let now = now_iso();

    sqlx::query(
        "UPDATE notes
         SET title = ?, content = ?, color = ?, pinned = ?, archived = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&note.title)
    .bind(&note.content)
    .bind(&note.color)
    .bind(note.pinned)
    .bind(note.archived)
    .bind(&now)
    .bind(&id)
    .bind(&user.id)
    .execute(&state.pool)
    .await?;

    if let Some(tags) = tags.as_ref() {
        sync_tags(&state.pool, &id, tags).await?;
        remove_orphan_tags(&state.pool).await?;
    }

    let note = fetch_note(&state.pool, &id, &user.id).await?;
    Ok(Json(note))
}

pub async fn delete(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    let result = sqlx::query("DELETE FROM notes WHERE id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Catatan tidak ditemukan.".to_owned()));
    }

    remove_orphan_tags(&state.pool).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn fetch_note(pool: &SqlitePool, id: &str, user_id: &str) -> Result<Note, AppError> {
    let sql = format!("{SELECT_NOTES} WHERE n.id = ? AND n.user_id = ? GROUP BY n.id");
    let note = sqlx::query_as::<_, Note>(&sql)
        .bind(id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Catatan tidak ditemukan.".to_owned()))?;
    Ok(note.hydrate())
}

/// Replaces the tag set of a note, creating any tag that does not exist yet.
async fn sync_tags(pool: &SqlitePool, note_id: &str, tags: &[String]) -> Result<(), AppError> {
    sqlx::query("DELETE FROM note_tags WHERE note_id = ?")
        .bind(note_id)
        .execute(pool)
        .await?;

    for tag in tags {
        let (tag_id,): (i64,) = sqlx::query_as(
            "INSERT INTO tags (name) VALUES (?)
             ON CONFLICT (name) DO UPDATE SET name = excluded.name
             RETURNING id",
        )
        .bind(tag)
        .fetch_one(pool)
        .await?;

        sqlx::query("INSERT OR IGNORE INTO note_tags (note_id, tag_id) VALUES (?, ?)")
            .bind(note_id)
            .bind(tag_id)
            .execute(pool)
            .await?;
    }

    Ok(())
}

async fn remove_orphan_tags(pool: &SqlitePool) -> Result<(), AppError> {
    sqlx::query(
        "DELETE FROM tags
         WHERE NOT EXISTS (SELECT 1 FROM note_tags nt WHERE nt.tag_id = tags.id)",
    )
    .execute(pool)
    .await?;
    Ok(())
}

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}
