//! In-app reminders for the AI assistant.
//!
//! Reminders never call a provider by themselves. Due items are computed on
//! read and injected into the next assistant request as user data.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use chrono::{
    DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone,
    Utc,
};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::ai::{ensure_settings, now_iso};
use crate::error::AppError;
use crate::routes::AppState;
use crate::routes::auth::AuthUser;

const MAX_REMINDERS: i64 = 200;
const MAX_TITLE_CHARS: usize = 120;
const MAX_NOTES_CHARS: usize = 1_000;
const NOTIFICATION_LIMIT: i64 = 20;
const MAX_RECURRENCE_STEPS: usize = 10_000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderResponse {
    id: String,
    title: String,
    notes: String,
    due_at: String,
    recurrence: String,
    status: String,
    agent_id: Option<String>,
    agent_name: Option<String>,
    last_delivered_at: Option<String>,
    acknowledged_at: Option<String>,
    created_at: String,
    updated_at: String,
}

type ReminderRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
);

const SELECT_REMINDER: &str = "SELECT r.id, r.title, r.notes, r.due_at, r.recurrence, \
     r.status, r.agent_id, a.name, r.last_delivered_at, r.acknowledged_at, \
     r.created_at, r.updated_at \
     FROM ai_reminders r LEFT JOIN ai_agents a ON a.id = r.agent_id";

fn from_row(row: ReminderRow) -> ReminderResponse {
    ReminderResponse {
        id: row.0,
        title: row.1,
        notes: row.2,
        due_at: row.3,
        recurrence: row.4,
        status: row.5,
        agent_id: row.6,
        agent_name: row.7,
        last_delivered_at: row.8,
        acknowledged_at: row.9,
        created_at: row.10,
        updated_at: row.11,
    }
}

#[derive(Debug, Deserialize)]
pub struct ReminderListQuery {
    pub status: Option<String>,
    #[serde(rename = "dueBefore")]
    pub due_before: Option<String>,
    #[serde(rename = "agentId")]
    pub agent_id: Option<String>,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(params): Query<ReminderListQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    if let Some(status) = params.status.as_deref()
        && !matches!(status, "active" | "done" | "dismissed")
    {
        return Err(AppError::BadRequest(
            "status harus active, done, atau dismissed.".to_owned(),
        ));
    }
    let due_before = match params.due_before.as_deref() {
        Some(raw) => Some(normalize_timestamp(raw)?),
        None => None,
    };

    let rows = sqlx::query_as::<_, ReminderRow>(&format!(
        "{SELECT_REMINDER}
         WHERE r.user_id = ?
           AND (? IS NULL OR r.status = ?)
           AND (? IS NULL OR r.agent_id = ?)
           AND (? IS NULL OR r.due_at <= ?)
         ORDER BY CASE r.status WHEN 'active' THEN 0 ELSE 1 END,
                  r.due_at ASC, r.updated_at DESC"
    ))
    .bind(&user.id)
    .bind(params.status.as_deref())
    .bind(params.status.as_deref())
    .bind(params.agent_id.as_deref())
    .bind(params.agent_id.as_deref())
    .bind(due_before.as_deref())
    .bind(due_before.as_deref())
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(serde_json::json!({
        "reminders": rows.into_iter().map(from_row).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateReminderInput {
    title: String,
    notes: Option<String>,
    due_at: String,
    recurrence: Option<String>,
    agent_id: Option<String>,
}

pub async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<CreateReminderInput>,
) -> Result<(StatusCode, Json<ReminderResponse>), AppError> {
    let title = validate_title(&input.title)?;
    let notes = validate_notes(input.notes.as_deref().unwrap_or(""))?;
    let due_at = normalize_timestamp(&input.due_at)?;
    let recurrence = validate_recurrence(input.recurrence.as_deref().unwrap_or("none"))?;
    if let Some(agent_id) = input.agent_id.as_deref() {
        ensure_owned_agent(&state.pool, agent_id, &user.id).await?;
    }

    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ai_reminders WHERE user_id = ? AND status = 'active'",
    )
    .bind(&user.id)
    .fetch_one(&state.pool)
    .await?;
    if count >= MAX_REMINDERS {
        return Err(AppError::BadRequest(format!(
            "Maksimal {MAX_REMINDERS} pengingat aktif."
        )));
    }

    let id = Uuid::new_v4().to_string();
    let now = now_iso();
    sqlx::query(
        "INSERT INTO ai_reminders
         (id, user_id, agent_id, title, notes, due_at, recurrence, status,
          created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, 'active', ?, ?)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(input.agent_id.as_deref())
    .bind(&title)
    .bind(&notes)
    .bind(&due_at)
    .bind(&recurrence)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(fetch_reminder(&state.pool, &id, &user.id).await?),
    ))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReminderInput {
    title: Option<String>,
    notes: Option<String>,
    due_at: Option<String>,
    recurrence: Option<String>,
}

pub async fn update(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(input): Json<UpdateReminderInput>,
) -> Result<Json<ReminderResponse>, AppError> {
    let current = fetch_reminder(&state.pool, &id, &user.id).await?;
    if current.status != "active" {
        return Err(AppError::BadRequest(
            "Pengingat yang sudah selesai tidak bisa diubah.".to_owned(),
        ));
    }

    let title = match input.title {
        Some(title) => validate_title(&title)?,
        None => current.title,
    };
    let notes = match input.notes {
        Some(notes) => validate_notes(&notes)?,
        None => current.notes,
    };
    let due_at = match input.due_at {
        Some(due_at) => normalize_timestamp(&due_at)?,
        None => current.due_at,
    };
    let recurrence = match input.recurrence {
        Some(recurrence) => validate_recurrence(&recurrence)?,
        None => current.recurrence,
    };

    sqlx::query(
        "UPDATE ai_reminders
         SET title = ?, notes = ?, due_at = ?, recurrence = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&title)
    .bind(&notes)
    .bind(&due_at)
    .bind(&recurrence)
    .bind(now_iso())
    .bind(&id)
    .bind(&user.id)
    .execute(&state.pool)
    .await?;

    Ok(Json(fetch_reminder(&state.pool, &id, &user.id).await?))
}

/// Acknowledges a due reminder. Recurring reminders advance to their next
/// occurrence; one-off reminders stay visible only in history from now on.
pub async fn ack(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<ReminderResponse>, AppError> {
    let current = fetch_reminder(&state.pool, &id, &user.id).await?;
    if current.status != "active" {
        return Err(AppError::BadRequest(
            "Pengingat ini sudah tidak aktif.".to_owned(),
        ));
    }
    let now = Utc::now();
    let due = DateTime::parse_from_rfc3339(&current.due_at)
        .map_err(|_| AppError::Internal(anyhow::anyhow!("invalid stored reminder due_at")))?
        .with_timezone(&Utc);
    if due > now {
        return Err(AppError::BadRequest(
            "Pengingat belum jatuh tempo.".to_owned(),
        ));
    }

    let stamp = now.to_rfc3339_opts(SecondsFormat::Millis, true);
    if current.recurrence == "none" {
        sqlx::query(
            "UPDATE ai_reminders
             SET acknowledged_at = ?, last_delivered_at = ?, updated_at = ?
             WHERE id = ? AND user_id = ?",
        )
        .bind(&stamp)
        .bind(&stamp)
        .bind(&stamp)
        .bind(&id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    } else {
        let settings = ensure_settings(&state.pool, &user.id).await?;
        let next = next_occurrence(
            &current.due_at,
            &current.recurrence,
            &settings.timezone,
            now,
        )?;
        sqlx::query(
            "UPDATE ai_reminders
             SET due_at = ?, acknowledged_at = NULL, last_delivered_at = ?, updated_at = ?
             WHERE id = ? AND user_id = ?",
        )
        .bind(&next)
        .bind(&stamp)
        .bind(&stamp)
        .bind(&id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    }

    Ok(Json(fetch_reminder(&state.pool, &id, &user.id).await?))
}

pub async fn done(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<ReminderResponse>, AppError> {
    let now = now_iso();
    let result = sqlx::query(
        "UPDATE ai_reminders
         SET status = 'done', acknowledged_at = COALESCE(acknowledged_at, ?), updated_at = ?
         WHERE id = ? AND user_id = ? AND status = 'active'",
    )
    .bind(&now)
    .bind(&now)
    .bind(&id)
    .bind(&user.id)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(
            "Pengingat aktif tidak ditemukan.".to_owned(),
        ));
    }
    Ok(Json(fetch_reminder(&state.pool, &id, &user.id).await?))
}

pub async fn delete(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    let result = sqlx::query("DELETE FROM ai_reminders WHERE id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Pengingat tidak ditemukan.".to_owned()));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Due, unacknowledged reminders for the banner and the sidebar badge.
pub async fn notifications(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<serde_json::Value>, AppError> {
    let rows = sqlx::query_as::<_, ReminderRow>(&format!(
        "{SELECT_REMINDER}
         WHERE r.user_id = ? AND r.status = 'active'
           AND r.acknowledged_at IS NULL AND r.due_at <= ?
         ORDER BY r.due_at ASC LIMIT ?"
    ))
    .bind(&user.id)
    .bind(now_iso())
    .bind(NOTIFICATION_LIMIT)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(serde_json::json!({
        "reminders": rows.into_iter().map(from_row).collect::<Vec<_>>()
    })))
}

async fn fetch_reminder(
    pool: &SqlitePool,
    id: &str,
    user_id: &str,
) -> Result<ReminderResponse, AppError> {
    let row = sqlx::query_as::<_, ReminderRow>(&format!(
        "{SELECT_REMINDER} WHERE r.id = ? AND r.user_id = ?"
    ))
    .bind(id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Pengingat tidak ditemukan.".to_owned()))?;
    Ok(from_row(row))
}

async fn ensure_owned_agent(pool: &SqlitePool, id: &str, user_id: &str) -> Result<(), AppError> {
    let found: Option<(String,)> = sqlx::query_as(
        "SELECT id FROM ai_agents
         WHERE id = ? AND user_id = ? AND archived_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    if found.is_none() {
        return Err(AppError::NotFound("Agen tidak ditemukan.".to_owned()));
    }
    Ok(())
}

fn validate_title(raw: &str) -> Result<String, AppError> {
    let title = raw.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::BadRequest(format!(
            "Judul pengingat harus 1–{MAX_TITLE_CHARS} karakter."
        )));
    }
    Ok(title.to_owned())
}

fn validate_notes(raw: &str) -> Result<String, AppError> {
    let notes = raw.trim();
    if notes.chars().count() > MAX_NOTES_CHARS {
        return Err(AppError::BadRequest(format!(
            "Catatan pengingat maksimal {MAX_NOTES_CHARS} karakter."
        )));
    }
    Ok(notes.to_owned())
}

fn validate_recurrence(raw: &str) -> Result<String, AppError> {
    match raw {
        "none" | "daily" | "weekly" | "monthly" => Ok(raw.to_owned()),
        _ => Err(AppError::BadRequest(
            "recurrence harus none, daily, weekly, atau monthly.".to_owned(),
        )),
    }
}

fn normalize_timestamp(raw: &str) -> Result<String, AppError> {
    DateTime::parse_from_rfc3339(raw)
        .map(|value| {
            value
                .with_timezone(&Utc)
                .to_rfc3339_opts(SecondsFormat::Millis, true)
        })
        .map_err(|_| AppError::BadRequest("Waktu pengingat tidak valid.".to_owned()))
}

/// Advances a reminder's UTC due time by one interval in the user's timezone,
/// repeating until the result is after `now`.
fn next_occurrence(
    due_at: &str,
    recurrence: &str,
    timezone: &str,
    now: DateTime<Utc>,
) -> Result<String, AppError> {
    let tz: Tz = timezone.parse().unwrap_or(chrono_tz::UTC);
    let due = DateTime::parse_from_rfc3339(due_at)
        .map_err(|_| AppError::Internal(anyhow::anyhow!("invalid stored reminder due_at")))?
        .with_timezone(&tz);
    let mut local = due.naive_local();

    for _ in 0..MAX_RECURRENCE_STEPS {
        local = advance_local(local, recurrence)?;
        let Some(next) = local_to_utc(tz, local) else {
            return Err(AppError::Internal(anyhow::anyhow!(
                "cannot resolve reminder recurrence in timezone"
            )));
        };
        if next > now {
            return Ok(next.to_rfc3339_opts(SecondsFormat::Millis, true));
        }
    }

    Err(AppError::Internal(anyhow::anyhow!(
        "reminder recurrence did not advance"
    )))
}

fn advance_local(local: NaiveDateTime, recurrence: &str) -> Result<NaiveDateTime, AppError> {
    match recurrence {
        "daily" => local
            .checked_add_signed(Duration::days(1))
            .ok_or_else(|| AppError::Internal(anyhow::anyhow!("reminder date overflow"))),
        "weekly" => local
            .checked_add_signed(Duration::days(7))
            .ok_or_else(|| AppError::Internal(anyhow::anyhow!("reminder date overflow"))),
        "monthly" => add_month(local),
        _ => Err(AppError::BadRequest(
            "recurrence harus none, daily, weekly, atau monthly.".to_owned(),
        )),
    }
}

fn add_month(local: NaiveDateTime) -> Result<NaiveDateTime, AppError> {
    let (year, month) = if local.month() == 12 {
        (local.year() + 1, 1)
    } else {
        (local.year(), local.month() + 1)
    };
    let day = local.day().min(days_in_month(year, month));
    NaiveDate::from_ymd_opt(year, month, day)
        .map(|date| date.and_time(local.time()))
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("reminder date overflow")))
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|date| date.pred_opt())
        .map(|date| date.day())
        .unwrap_or(28)
}

/// Resolves a wall-clock time in `tz`. DST gaps are rare for reminders; when
/// the exact time does not exist, the first valid hour after it is used.
fn local_to_utc(tz: Tz, local: NaiveDateTime) -> Option<DateTime<Utc>> {
    for hours in 0..4 {
        let candidate = local.checked_add_signed(Duration::hours(hours))?;
        match tz.from_local_datetime(&candidate) {
            LocalResult::Single(value) | LocalResult::Ambiguous(value, _) => {
                return Some(value.with_timezone(&Utc));
            }
            LocalResult::None => continue,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(value: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(value)
            .expect("timestamp")
            .with_timezone(&Utc)
    }

    #[test]
    fn monthly_recurrence_clamps_short_months() {
        let next = next_occurrence(
            "2026-01-31T02:00:00.000Z",
            "monthly",
            "Asia/Jakarta",
            at("2026-02-01T00:00:00Z"),
        )
        .expect("next occurrence");
        assert_eq!(next, "2026-02-28T02:00:00.000Z");
    }

    #[test]
    fn weekly_recurrence_keeps_local_wall_time_across_dst() {
        let next = next_occurrence(
            "2026-03-07T14:00:00.000Z",
            "weekly",
            "America/New_York",
            at("2026-03-08T00:00:00Z"),
        )
        .expect("next occurrence");
        // 09:00 EST on Mar 7 becomes 09:00 EDT on Mar 14 (13:00 UTC).
        assert_eq!(next, "2026-03-14T13:00:00.000Z");
    }

    #[test]
    fn missed_recurrences_advance_past_now() {
        let next = next_occurrence(
            "2026-01-01T00:00:00.000Z",
            "daily",
            "Asia/Jakarta",
            at("2026-01-10T12:00:00Z"),
        )
        .expect("next occurrence");
        assert_eq!(next, "2026-01-11T00:00:00.000Z");
    }
}
