use axum::Json;
use axum::extract::{Extension, State};
use serde::Serialize;

use crate::error::AppError;
use crate::routes::AppState;
use crate::routes::auth::AuthUser;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct TagCount {
    pub name: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total: i64,
    pub pinned: i64,
    pub archived: i64,
    pub tags: Vec<TagCount>,
}

/// Counts for the sidebar plus the tag cloud for active (non-archived) notes.
pub async fn get_stats(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<Stats>, AppError> {
    let (total, pinned, archived): (i64, i64, i64) = sqlx::query_as(
        "SELECT
            COALESCE(SUM(CASE WHEN archived = 0 THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN archived = 0 AND pinned = 1 THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN archived = 1 THEN 1 ELSE 0 END), 0)
         FROM notes
         WHERE user_id = ?",
    )
    .bind(&user.id)
    .fetch_one(&state.pool)
    .await?;

    let tags = sqlx::query_as::<_, TagCount>(
        "SELECT t.name AS name, COUNT(nt.note_id) AS count
         FROM tags t
         JOIN note_tags nt ON nt.tag_id = t.id
         JOIN notes n ON n.id = nt.note_id AND n.archived = 0 AND n.user_id = ?
         GROUP BY t.id
         ORDER BY count DESC, t.name ASC",
    )
    .bind(&user.id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(Stats {
        total,
        pinned,
        archived,
        tags,
    }))
}
