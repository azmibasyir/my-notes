use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Duration as ChronoDuration, Months, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::error::AppError;
use crate::routes::AppState;
use crate::routes::auth::AuthUser;

const MAX_NAME_CHARS: usize = 80;
const MAX_PARTICIPANT_NAME_CHARS: usize = 60;
const MAX_PARTICIPANTS: i64 = 50;
const MAX_AMOUNT: i64 = 1_000_000_000;
const MIN_RACE_SECONDS: i64 = 5;
const MAX_RACE_SECONDS: i64 = 120;
const CADENCES: [&str; 3] = ["weekly", "biweekly", "monthly"];

const GROUP_SELECT: &str = "SELECT g.id, g.name, g.amount, g.cadence, g.next_draw_at, g.cycle,
        g.race_duration_seconds,
        (SELECT COUNT(*) FROM arisan_participants p WHERE p.group_id = g.id) AS participant_count,
        (SELECT COUNT(*) FROM arisan_participants p WHERE p.group_id = g.id AND p.won_at IS NOT NULL) AS winner_count
     FROM arisan_groups g";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ArisanGroup {
    pub id: String,
    pub name: String,
    pub amount: i64,
    pub cadence: String,
    pub next_draw_at: String,
    pub cycle: i64,
    pub race_duration_seconds: i64,
    pub participant_count: i64,
    pub winner_count: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Participant {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub won_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Draw {
    pub id: String,
    pub participant_id: String,
    pub participant_name: String,
    pub drawn_at: String,
    pub cycle: i64,
}

#[derive(Debug, sqlx::FromRow)]
struct LatestDraw {
    id: String,
    participant_id: String,
    drawn_at: String,
    prev_next_draw_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArisanList {
    pub groups: Vec<ArisanGroup>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArisanState {
    pub group: ArisanGroup,
    pub participants: Vec<Participant>,
    pub draws: Vec<Draw>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawResponse {
    pub winner: Participant,
    pub draw: Draw,
    pub group: ArisanGroup,
    pub participants: Vec<Participant>,
    pub draws: Vec<Draw>,
}

#[derive(Debug, Deserialize)]
pub struct CreateInput {
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsInput {
    pub name: Option<String>,
    pub amount: Option<i64>,
    pub cadence: Option<String>,
    pub next_draw_at: Option<String>,
    pub race_duration_seconds: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ParticipantInput {
    pub name: String,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<ArisanList>, AppError> {
    let groups = sqlx::query_as::<_, ArisanGroup>(&format!(
        "{GROUP_SELECT} WHERE g.user_id = ? ORDER BY g.created_at ASC"
    ))
    .bind(&user.id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(ArisanList { groups }))
}

pub async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<CreateInput>,
) -> Result<(StatusCode, Json<ArisanGroup>), AppError> {
    let name = match input.name {
        Some(name) => name.trim().to_owned(),
        None => String::new(),
    };
    let name = if name.is_empty() {
        "Arisan".to_owned()
    } else {
        name
    };
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::BadRequest(format!(
            "Nama arisan harus 1–{MAX_NAME_CHARS} karakter."
        )));
    }

    let now_dt = Utc::now();
    let now = iso(now_dt);
    let id = Uuid::new_v4().to_string();

    sqlx::query(
        "INSERT INTO arisan_groups
         (id, user_id, name, amount, cadence, next_draw_at, cycle, created_at, updated_at)
         VALUES (?, ?, ?, 0, 'weekly', ?, 1, ?, ?)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(&name)
    .bind(iso(now_dt + ChronoDuration::days(7)))
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(fetch_group(&state.pool, &id, &user.id).await?),
    ))
}

pub async fn get(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<ArisanState>, AppError> {
    Ok(Json(load_state(&state.pool, &id, &user.id).await?))
}

pub async fn update_settings(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(input): Json<SettingsInput>,
) -> Result<Json<ArisanGroup>, AppError> {
    let current = fetch_group(&state.pool, &id, &user.id).await?;

    let name = match input.name {
        Some(name) => name.trim().to_owned(),
        None => current.name,
    };
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::BadRequest(format!(
            "Nama arisan harus 1–{MAX_NAME_CHARS} karakter."
        )));
    }

    let amount = input.amount.unwrap_or(current.amount);
    if !(0..=MAX_AMOUNT).contains(&amount) {
        return Err(AppError::BadRequest(
            "Nominal setoran tidak valid.".to_owned(),
        ));
    }

    let cadence = match input.cadence {
        Some(cadence) => cadence.trim().to_lowercase(),
        None => current.cadence,
    };
    if !CADENCES.contains(&cadence.as_str()) {
        return Err(AppError::BadRequest(
            "Jadwal undian harus weekly, biweekly, atau monthly.".to_owned(),
        ));
    }

    let next_draw_at = match input.next_draw_at {
        Some(raw) => parse_to_iso(&raw)?,
        None => current.next_draw_at,
    };

    let race_duration_seconds = input
        .race_duration_seconds
        .unwrap_or(current.race_duration_seconds);
    if !(MIN_RACE_SECONDS..=MAX_RACE_SECONDS).contains(&race_duration_seconds) {
        return Err(AppError::BadRequest(format!(
            "Durasi animasi harus {MIN_RACE_SECONDS}–{MAX_RACE_SECONDS} detik."
        )));
    }

    let now = now_iso();
    sqlx::query(
        "UPDATE arisan_groups
         SET name = ?, amount = ?, cadence = ?, next_draw_at = ?,
             race_duration_seconds = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&name)
    .bind(amount)
    .bind(&cadence)
    .bind(&next_draw_at)
    .bind(race_duration_seconds)
    .bind(&now)
    .bind(&id)
    .bind(&user.id)
    .execute(&state.pool)
    .await?;

    Ok(Json(fetch_group(&state.pool, &id, &user.id).await?))
}

/// Deleting a group also removes its participants and draw history.
pub async fn delete_group(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    // Verify ownership before touching child rows; deleting participants of
    // another account's group would be a cross-account mutation.
    fetch_group(&state.pool, &id, &user.id).await?;

    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM arisan_participants WHERE group_id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM arisan_draws WHERE group_id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM arisan_groups WHERE id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn add_participant(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(input): Json<ParticipantInput>,
) -> Result<(StatusCode, Json<Participant>), AppError> {
    fetch_group(&state.pool, &id, &user.id).await?;

    let name = input.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > MAX_PARTICIPANT_NAME_CHARS {
        return Err(AppError::BadRequest(format!(
            "Nama peserta harus 1–{MAX_PARTICIPANT_NAME_CHARS} karakter."
        )));
    }

    let total: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM arisan_participants WHERE group_id = ?")
            .bind(&id)
            .fetch_one(&state.pool)
            .await?;
    if total >= MAX_PARTICIPANTS {
        return Err(AppError::BadRequest(format!(
            "Maksimal {MAX_PARTICIPANTS} peserta per arisan."
        )));
    }

    let duplicate: Option<String> = sqlx::query_scalar(
        "SELECT id FROM arisan_participants WHERE group_id = ? AND lower(name) = lower(?)",
    )
    .bind(&id)
    .bind(&name)
    .fetch_optional(&state.pool)
    .await?;
    if duplicate.is_some() {
        return Err(AppError::BadRequest(
            "Nama peserta itu sudah ada.".to_owned(),
        ));
    }

    let participant = Participant {
        id: Uuid::new_v4().to_string(),
        name,
        created_at: now_iso(),
        won_at: None,
    };

    sqlx::query(
        "INSERT INTO arisan_participants (id, group_id, name, created_at, won_at)
         VALUES (?, ?, ?, ?, NULL)",
    )
    .bind(&participant.id)
    .bind(&id)
    .bind(&participant.name)
    .bind(&participant.created_at)
    .execute(&state.pool)
    .await?;

    Ok((StatusCode::CREATED, Json(participant)))
}

/// Deleting is idempotent: history rows keep the participant name snapshot.
pub async fn remove_participant(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path((group_id, participant_id)): Path<(String, String)>,
) -> Result<StatusCode, AppError> {
    fetch_group(&state.pool, &group_id, &user.id).await?;

    sqlx::query("DELETE FROM arisan_participants WHERE id = ? AND group_id = ?")
        .bind(&participant_id)
        .bind(&group_id)
        .execute(&state.pool)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn draw(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<DrawResponse>, AppError> {
    let group = fetch_group(&state.pool, &id, &user.id).await?;
    let now_dt = Utc::now();
    let now = iso(now_dt);

    if group.next_draw_at > now {
        return Err(AppError::BadRequest(
            "Undian berikutnya belum jatuh tempo.".to_owned(),
        ));
    }

    let total: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM arisan_participants WHERE group_id = ?")
            .bind(&id)
            .fetch_one(&state.pool)
            .await?;
    if total < 2 {
        return Err(AppError::BadRequest(
            "Minimal 2 peserta untuk mengundi.".to_owned(),
        ));
    }

    let mut tx = state.pool.begin().await?;

    let winner = sqlx::query_as::<_, Participant>(
        "SELECT id, name, created_at, won_at FROM arisan_participants
         WHERE group_id = ? AND won_at IS NULL
         ORDER BY RANDOM()
         LIMIT 1",
    )
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(winner) = winner else {
        return Err(AppError::BadRequest(
            "Semua peserta sudah pernah menang. Mulai putaran baru.".to_owned(),
        ));
    };

    sqlx::query("UPDATE arisan_participants SET won_at = ? WHERE id = ? AND group_id = ?")
        .bind(&now)
        .bind(&winner.id)
        .bind(&id)
        .execute(&mut *tx)
        .await?;

    let draw = Draw {
        id: Uuid::new_v4().to_string(),
        participant_id: winner.id.clone(),
        participant_name: winner.name.clone(),
        drawn_at: now.clone(),
        cycle: group.cycle,
    };

    sqlx::query(
        "INSERT INTO arisan_draws
         (id, group_id, participant_id, participant_name, drawn_at, cycle, prev_next_draw_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&draw.id)
    .bind(&id)
    .bind(&draw.participant_id)
    .bind(&draw.participant_name)
    .bind(&draw.drawn_at)
    .bind(draw.cycle)
    .bind(&group.next_draw_at)
    .execute(&mut *tx)
    .await?;

    let next_draw_at = next_draw_after(&group.next_draw_at, &group.cadence, now_dt)?;
    sqlx::query(
        "UPDATE arisan_groups SET next_draw_at = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&next_draw_at)
    .bind(&now)
    .bind(&id)
    .bind(&user.id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let state_after = load_state(&state.pool, &id, &user.id).await?;

    Ok(Json(DrawResponse {
        winner: Participant {
            won_at: Some(now),
            ..winner
        },
        draw,
        group: state_after.group,
        participants: state_after.participants,
        draws: state_after.draws,
    }))
}

/// Undoes the most recent draw of the current cycle: the history row is
/// removed, the winner becomes eligible again, and the previous schedule is
/// restored so the draw can be repeated.
pub async fn reset_latest_draw(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<ArisanState>, AppError> {
    let group = fetch_group(&state.pool, &id, &user.id).await?;
    let mut tx = state.pool.begin().await?;

    let latest = sqlx::query_as::<_, LatestDraw>(
        "SELECT id, participant_id, drawn_at, prev_next_draw_at
         FROM arisan_draws
         WHERE group_id = ? AND cycle = ?
         ORDER BY drawn_at DESC, rowid DESC
         LIMIT 1",
    )
    .bind(&id)
    .bind(group.cycle)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(draw) = latest else {
        return Err(AppError::BadRequest(
            "Belum ada undian di putaran ini.".to_owned(),
        ));
    };

    sqlx::query("DELETE FROM arisan_draws WHERE id = ? AND group_id = ?")
        .bind(&draw.id)
        .bind(&id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("UPDATE arisan_participants SET won_at = NULL WHERE id = ? AND group_id = ?")
        .bind(&draw.participant_id)
        .bind(&id)
        .execute(&mut *tx)
        .await?;

    // Draws created before this column existed fall back to their draw time,
    // which is already due, so the winner can be drawn again immediately.
    let next_draw_at = draw.prev_next_draw_at.unwrap_or(draw.drawn_at);
    sqlx::query(
        "UPDATE arisan_groups SET next_draw_at = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&next_draw_at)
    .bind(now_iso())
    .bind(&id)
    .bind(&user.id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(load_state(&state.pool, &id, &user.id).await?))
}

/// Clears winner flags so everybody can be drawn again, keeping the history.
pub async fn reset_cycle(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<ArisanState>, AppError> {
    fetch_group(&state.pool, &id, &user.id).await?;
    let now = now_iso();

    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE arisan_participants SET won_at = NULL WHERE group_id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE arisan_groups SET cycle = cycle + 1, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&now)
    .bind(&id)
    .bind(&user.id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(load_state(&state.pool, &id, &user.id).await?))
}

async fn fetch_group(pool: &SqlitePool, id: &str, user_id: &str) -> Result<ArisanGroup, AppError> {
    sqlx::query_as::<_, ArisanGroup>(&format!("{GROUP_SELECT} WHERE g.id = ? AND g.user_id = ?"))
        .bind(id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Arisan tidak ditemukan.".to_owned()))
}

async fn load_state(pool: &SqlitePool, id: &str, user_id: &str) -> Result<ArisanState, AppError> {
    let group = fetch_group(pool, id, user_id).await?;

    let participants = sqlx::query_as::<_, Participant>(
        "SELECT id, name, created_at, won_at FROM arisan_participants
         WHERE group_id = ?
         ORDER BY created_at ASC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let draws = sqlx::query_as::<_, Draw>(
        "SELECT id, participant_id, participant_name, drawn_at, cycle
         FROM arisan_draws
         WHERE group_id = ?
         ORDER BY drawn_at DESC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    Ok(ArisanState {
        group,
        participants,
        draws,
    })
}

/// Returns the first scheduled date after `now`, anchored to the original
/// date. Repeated from the anchor (not from the previous result) keeps monthly
/// month-end dates from drifting (Jan 31 -> Feb 28 -> Mar 31).
fn next_draw_after(from: &str, cadence: &str, now: DateTime<Utc>) -> Result<String, AppError> {
    let base = DateTime::parse_from_rfc3339(from)
        .map_err(|error| AppError::Internal(error.into()))?
        .with_timezone(&Utc);

    for step in 1..=10_000u32 {
        let candidate = add_steps(base, cadence, step)?;
        if candidate > now {
            return Ok(iso(candidate));
        }
    }

    Err(AppError::Internal(anyhow::anyhow!(
        "arisan schedule overflow"
    )))
}

fn add_steps(base: DateTime<Utc>, cadence: &str, steps: u32) -> Result<DateTime<Utc>, AppError> {
    let next = match cadence {
        "weekly" => base + ChronoDuration::days(7 * i64::from(steps)),
        "biweekly" => base + ChronoDuration::days(14 * i64::from(steps)),
        "monthly" => base
            .checked_add_months(Months::new(steps))
            .ok_or_else(|| AppError::Internal(anyhow::anyhow!("arisan schedule overflow")))?,
        other => {
            return Err(AppError::Internal(anyhow::anyhow!(
                "unknown arisan cadence {other}"
            )));
        }
    };

    Ok(next)
}

fn parse_to_iso(raw: &str) -> Result<String, AppError> {
    let parsed = DateTime::parse_from_rfc3339(raw.trim())
        .map_err(|_| AppError::BadRequest("Tanggal undian tidak valid.".to_owned()))?;
    Ok(iso(parsed.with_timezone(&Utc)))
}

fn now_iso() -> String {
    iso(Utc::now())
}

fn iso(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(raw: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(raw)
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn advances_weekly_and_biweekly() {
        assert_eq!(
            next_draw_after(
                "2026-01-01T00:00:00.000Z",
                "weekly",
                at("2026-01-02T00:00:00.000Z")
            )
            .unwrap(),
            "2026-01-08T00:00:00.000Z"
        );
        assert_eq!(
            next_draw_after(
                "2026-01-01T00:00:00.000Z",
                "biweekly",
                at("2026-01-02T00:00:00.000Z")
            )
            .unwrap(),
            "2026-01-15T00:00:00.000Z"
        );
    }

    #[test]
    fn skips_periods_already_in_the_past() {
        assert_eq!(
            next_draw_after(
                "2026-01-01T00:00:00.000Z",
                "weekly",
                at("2026-01-20T00:00:00.000Z")
            )
            .unwrap(),
            "2026-01-22T00:00:00.000Z"
        );
    }

    #[test]
    fn keeps_the_month_end_anchor() {
        // Jan 31 -> Feb 28 (clamped) -> Mar 31, skipping the past February slot.
        assert_eq!(
            next_draw_after(
                "2026-01-31T00:00:00.000Z",
                "monthly",
                at("2026-03-05T00:00:00.000Z")
            )
            .unwrap(),
            "2026-03-31T00:00:00.000Z"
        );
        assert_eq!(
            next_draw_after(
                "2026-12-15T00:00:00.000Z",
                "monthly",
                at("2026-12-20T00:00:00.000Z")
            )
            .unwrap(),
            "2027-01-15T00:00:00.000Z"
        );
    }

    #[test]
    fn rejects_unknown_cadence() {
        assert!(
            next_draw_after(
                "2026-01-01T00:00:00.000Z",
                "daily",
                at("2026-01-02T00:00:00.000Z")
            )
            .is_err()
        );
    }

    #[test]
    fn normalizes_draw_dates_to_utc() {
        assert_eq!(
            parse_to_iso("2026-01-01T07:00:00+07:00").unwrap(),
            "2026-01-01T00:00:00.000Z"
        );
        assert!(parse_to_iso("2026-01-01").is_err());
    }
}
