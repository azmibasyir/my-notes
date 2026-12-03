use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use chrono::{SecondsFormat, Utc};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Executor, Row, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::config::Config;

/// Opens the SQLite pool, creating the database file (and its folder) when it
/// does not exist yet.
pub async fn connect(config: &Config) -> anyhow::Result<SqlitePool> {
    ensure_parent_dir(&config.database_url)?;

    let options = SqliteConnectOptions::from_str(&config.database_url)?
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(Duration::from_secs(5));

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;

    ensure_schema(&pool).await?;
    Ok(pool)
}

/// Creates the tables on first run. The schema is intentionally small; a
/// migration tool can replace this once the app grows past a starter.
async fn ensure_schema(pool: &SqlitePool) -> anyhow::Result<()> {
    let statements = [
        "CREATE TABLE IF NOT EXISTS notes (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            content TEXT NOT NULL DEFAULT '',
            color TEXT NOT NULL DEFAULT 'default',
            pinned INTEGER NOT NULL DEFAULT 0,
            archived INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_notes_updated_at ON notes (updated_at DESC)",
        "CREATE INDEX IF NOT EXISTS idx_notes_archived ON notes (archived, pinned)",
        "CREATE TABLE IF NOT EXISTS tags (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE
        )",
        "CREATE TABLE IF NOT EXISTS note_tags (
            note_id TEXT NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
            tag_id INTEGER NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
            PRIMARY KEY (note_id, tag_id)
        )",
        "CREATE INDEX IF NOT EXISTS idx_note_tags_tag_id ON note_tags (tag_id)",
        "CREATE TABLE IF NOT EXISTS sessions (
            token TEXT PRIMARY KEY,
            username TEXT NOT NULL,
            created_at TEXT NOT NULL,
            expires_at TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_sessions_expires_at ON sessions (expires_at)",
        "CREATE TABLE IF NOT EXISTS arisan_groups (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            amount INTEGER NOT NULL DEFAULT 0,
            cadence TEXT NOT NULL DEFAULT 'weekly',
            next_draw_at TEXT NOT NULL,
            cycle INTEGER NOT NULL DEFAULT 1,
            race_duration_seconds INTEGER NOT NULL DEFAULT 30,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )",
        "CREATE TABLE IF NOT EXISTS arisan_participants (
            id TEXT PRIMARY KEY,
            group_id TEXT NOT NULL,
            name TEXT NOT NULL,
            created_at TEXT NOT NULL,
            won_at TEXT
        )",
        "CREATE TABLE IF NOT EXISTS arisan_draws (
            id TEXT PRIMARY KEY,
            group_id TEXT NOT NULL,
            participant_id TEXT NOT NULL,
            participant_name TEXT NOT NULL,
            drawn_at TEXT NOT NULL,
            cycle INTEGER NOT NULL,
            prev_next_draw_at TEXT
        )",
        "CREATE TABLE IF NOT EXISTS vault_items (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL CHECK (kind IN ('credential', 'account')),
            title TEXT NOT NULL,
            username TEXT NOT NULL DEFAULT '',
            secret_enc TEXT NOT NULL,
            bank_name TEXT NOT NULL DEFAULT '',
            holder_name TEXT NOT NULL DEFAULT '',
            notes TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_vault_items_updated
         ON vault_items (updated_at DESC)",
        "CREATE INDEX IF NOT EXISTS idx_vault_items_kind
         ON vault_items (kind, updated_at DESC)",
    ];

    for statement in statements {
        pool.execute(statement).await?;
    }

    migrate_arisan_groups(pool).await?;

    Ok(())
}

/// Upgrades databases created by the single-group arisan version. The old
/// `arisan_settings` row becomes the first group, and its participants/draws
/// are attached to it before the legacy table is dropped.
async fn migrate_arisan_groups(pool: &SqlitePool) -> anyhow::Result<()> {
    let mut tx = pool.begin().await?;

    if !column_exists(&mut tx, "arisan_participants", "group_id").await? {
        sqlx::query("ALTER TABLE arisan_participants ADD COLUMN group_id TEXT")
            .execute(&mut *tx)
            .await?;
    }
    if !column_exists(&mut tx, "arisan_draws", "group_id").await? {
        sqlx::query("ALTER TABLE arisan_draws ADD COLUMN group_id TEXT")
            .execute(&mut *tx)
            .await?;
    }
    if !column_exists(&mut tx, "arisan_groups", "race_duration_seconds").await? {
        sqlx::query(
            "ALTER TABLE arisan_groups
             ADD COLUMN race_duration_seconds INTEGER NOT NULL DEFAULT 30",
        )
        .execute(&mut *tx)
        .await?;
    }
    if !column_exists(&mut tx, "arisan_draws", "prev_next_draw_at").await? {
        sqlx::query("ALTER TABLE arisan_draws ADD COLUMN prev_next_draw_at TEXT")
            .execute(&mut *tx)
            .await?;
    }

    if table_exists(&mut tx, "arisan_settings").await? {
        let legacy = sqlx::query(
            "SELECT name, amount, cadence, next_draw_at, cycle
             FROM arisan_settings WHERE id = 1",
        )
        .fetch_optional(&mut *tx)
        .await?;

        let orphans: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM arisan_participants WHERE group_id IS NULL")
                .fetch_one(&mut *tx)
                .await?;
        let orphan_draws: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM arisan_draws WHERE group_id IS NULL")
                .fetch_one(&mut *tx)
                .await?;

        if legacy.is_some() || orphans > 0 || orphan_draws > 0 {
            let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
            let group_id = Uuid::new_v4().to_string();
            let (name, amount, cadence, next_draw_at, cycle) = match legacy {
                Some(row) => (
                    row.try_get::<String, _>("name")?,
                    row.try_get::<i64, _>("amount")?,
                    row.try_get::<String, _>("cadence")?,
                    row.try_get::<String, _>("next_draw_at")?,
                    row.try_get::<i64, _>("cycle")?,
                ),
                None => (
                    "Arisan".to_owned(),
                    0,
                    "weekly".to_owned(),
                    (Utc::now() + chrono::Duration::days(7))
                        .to_rfc3339_opts(SecondsFormat::Millis, true),
                    1,
                ),
            };

            sqlx::query(
                "INSERT INTO arisan_groups
                 (id, name, amount, cadence, next_draw_at, cycle, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&group_id)
            .bind(name)
            .bind(amount)
            .bind(cadence)
            .bind(next_draw_at)
            .bind(cycle)
            .bind(&now)
            .bind(&now)
            .execute(&mut *tx)
            .await?;

            sqlx::query("UPDATE arisan_participants SET group_id = ? WHERE group_id IS NULL")
                .bind(&group_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE arisan_draws SET group_id = ? WHERE group_id IS NULL")
                .bind(&group_id)
                .execute(&mut *tx)
                .await?;
        }

        sqlx::query("DROP TABLE arisan_settings")
            .execute(&mut *tx)
            .await?;
    }

    // The old unique index was global; names are now unique per group.
    sqlx::query("DROP INDEX IF EXISTS idx_arisan_participants_name")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_arisan_participants_group_name
         ON arisan_participants (group_id, lower(name))",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_arisan_participants_group
         ON arisan_participants (group_id)",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_arisan_draws_group
         ON arisan_draws (group_id, drawn_at DESC)",
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

async fn column_exists(
    conn: &mut SqliteConnection,
    table: &str,
    column: &str,
) -> anyhow::Result<bool> {
    let rows = sqlx::query(&format!("PRAGMA table_info({table})"))
        .fetch_all(&mut *conn)
        .await?;
    for row in rows {
        if row.try_get::<String, _>("name")? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn table_exists(conn: &mut SqliteConnection, table: &str) -> anyhow::Result<bool> {
    let found: Option<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' AND name = ?")
            .bind(table)
            .fetch_optional(&mut *conn)
            .await?;
    Ok(found.is_some())
}

fn ensure_parent_dir(database_url: &str) -> anyhow::Result<()> {
    let Some(path) = database_url.strip_prefix("sqlite://") else {
        return Ok(());
    };
    let path = path.split('?').next().unwrap_or(path);
    if path.is_empty() || path == ":memory:" {
        return Ok(());
    }
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}
