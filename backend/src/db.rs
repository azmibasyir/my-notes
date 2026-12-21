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
    ensure_identity(&pool, config).await?;
    Ok(pool)
}

/// Creates the tables on first run. The schema is intentionally small; a
/// migration tool can replace this once the app grows past a starter.
async fn ensure_schema(pool: &SqlitePool) -> anyhow::Result<()> {
    let statements = [
        "CREATE TABLE IF NOT EXISTS users (
            id TEXT PRIMARY KEY,
            username TEXT NOT NULL,
            display_name TEXT NOT NULL,
            password_hash TEXT NOT NULL,
            is_owner INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            last_seen_at TEXT,
            disabled_at TEXT
        )",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_users_username
         ON users (lower(username))",
        "CREATE TABLE IF NOT EXISTS notes (
            id TEXT PRIMARY KEY,
            user_id TEXT REFERENCES users (id),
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
            user_id TEXT,
            created_at TEXT NOT NULL,
            expires_at TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_sessions_expires_at ON sessions (expires_at)",
        "CREATE TABLE IF NOT EXISTS arisan_groups (
            id TEXT PRIMARY KEY,
            user_id TEXT REFERENCES users (id),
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
            user_id TEXT REFERENCES users (id),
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
        "CREATE TABLE IF NOT EXISTS chat_conversations (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL CHECK (kind IN ('direct', 'group')),
            title TEXT NOT NULL DEFAULT '',
            direct_key TEXT,
            created_by TEXT NOT NULL REFERENCES users (id),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_chat_conversations_direct_key
         ON chat_conversations (direct_key) WHERE direct_key IS NOT NULL",
        "CREATE TABLE IF NOT EXISTS chat_conversation_members (
            conversation_id TEXT NOT NULL
                REFERENCES chat_conversations (id) ON DELETE CASCADE,
            user_id TEXT NOT NULL REFERENCES users (id),
            joined_at TEXT NOT NULL,
            last_read_message_id TEXT,
            last_read_created_at TEXT,
            last_read_at TEXT,
            hidden_at TEXT,
            hidden_before_message_id TEXT,
            hidden_before_created_at TEXT,
            PRIMARY KEY (conversation_id, user_id)
        )",
        "CREATE INDEX IF NOT EXISTS idx_chat_members_user
         ON chat_conversation_members (user_id, conversation_id)",
        "CREATE TABLE IF NOT EXISTS chat_messages (
            id TEXT PRIMARY KEY,
            conversation_id TEXT NOT NULL
                REFERENCES chat_conversations (id) ON DELETE CASCADE,
            sender_id TEXT NOT NULL REFERENCES users (id),
            body TEXT NOT NULL,
            created_at TEXT NOT NULL
        )",
        "CREATE TABLE IF NOT EXISTS ai_user_settings (
            user_id TEXT PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
            assistant_name TEXT NOT NULL DEFAULT 'Asisten',
            custom_instructions TEXT NOT NULL DEFAULT '',
            timezone TEXT NOT NULL DEFAULT 'Asia/Jakarta',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )",
        "CREATE TABLE IF NOT EXISTS ai_agents (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            instructions TEXT NOT NULL DEFAULT '',
            enabled INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            archived_at TEXT
        )",
        "CREATE INDEX IF NOT EXISTS idx_ai_agents_user
         ON ai_agents (user_id, archived_at)",
        "CREATE TABLE IF NOT EXISTS ai_conversations (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            agent_id TEXT REFERENCES ai_agents (id) ON DELETE SET NULL,
            title TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            archived_at TEXT
        )",
        "CREATE INDEX IF NOT EXISTS idx_ai_conversations_user
         ON ai_conversations (user_id, updated_at DESC)",
        "CREATE TABLE IF NOT EXISTS ai_messages (
            id TEXT PRIMARY KEY,
            conversation_id TEXT NOT NULL
                REFERENCES ai_conversations (id) ON DELETE CASCADE,
            role TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'system')),
            content TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL
                CHECK (status IN ('complete', 'pending', 'failed', 'aborted')),
            error_code TEXT,
            provider_id TEXT,
            model TEXT,
            prompt_tokens INTEGER,
            completion_tokens INTEGER,
            created_at TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_ai_messages_conversation
         ON ai_messages (conversation_id, created_at)",
        // One streaming completion per conversation, enforced by the database
        // so two concurrent sends cannot both pass the application check.
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_ai_messages_one_pending
         ON ai_messages (conversation_id) WHERE status = 'pending'",
        "CREATE TABLE IF NOT EXISTS ai_reminders (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            agent_id TEXT REFERENCES ai_agents (id) ON DELETE SET NULL,
            conversation_id TEXT
                REFERENCES ai_conversations (id) ON DELETE SET NULL,
            title TEXT NOT NULL,
            notes TEXT NOT NULL DEFAULT '',
            due_at TEXT NOT NULL,
            recurrence TEXT NOT NULL DEFAULT 'none'
                CHECK (recurrence IN ('none', 'daily', 'weekly', 'monthly')),
            status TEXT NOT NULL DEFAULT 'active'
                CHECK (status IN ('active', 'done', 'dismissed')),
            last_delivered_at TEXT,
            acknowledged_at TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_ai_reminders_user_due
         ON ai_reminders (user_id, status, due_at)",
        "CREATE TABLE IF NOT EXISTS ai_usage_events (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            conversation_id TEXT,
            message_id TEXT,
            provider_id TEXT NOT NULL,
            model TEXT NOT NULL,
            attempt_index INTEGER NOT NULL DEFAULT 0,
            status TEXT NOT NULL CHECK (status IN ('success', 'failed', 'aborted')),
            error_code TEXT,
            prompt_tokens INTEGER,
            completion_tokens INTEGER,
            token_source TEXT,
            currency TEXT,
            cost_micros INTEGER,
            latency_ms INTEGER,
            created_at TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_ai_usage_user_created
         ON ai_usage_events (user_id, created_at)",
        "CREATE INDEX IF NOT EXISTS idx_ai_usage_created
         ON ai_usage_events (created_at)",
        "CREATE TABLE IF NOT EXISTS billsplit_bills (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL,
            merchant TEXT NOT NULL,
            note TEXT NOT NULL DEFAULT '',
            items_json TEXT NOT NULL DEFAULT '[]',
            participants_json TEXT NOT NULL DEFAULT '[]',
            fees_json TEXT NOT NULL DEFAULT '{}',
            tax_included INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_billsplit_user_updated
         ON billsplit_bills (user_id, updated_at DESC)",
        "CREATE TABLE IF NOT EXISTS billsplit_shares (
            token TEXT PRIMARY KEY,
            bill_id TEXT NOT NULL REFERENCES billsplit_bills (id) ON DELETE CASCADE,
            created_at TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_billsplit_shares_bill
         ON billsplit_shares (bill_id)",
        // Per-user OCR prompt with version history. The active row is the
        // prompt used for the next scan; older rows stay for comparison.
        "CREATE TABLE IF NOT EXISTS billsplit_ocr_prompts (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            version INTEGER NOT NULL,
            prompt TEXT NOT NULL,
            note TEXT NOT NULL DEFAULT '',
            active INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            UNIQUE (user_id, version)
        )",
        "CREATE INDEX IF NOT EXISTS idx_billsplit_ocr_prompts_user
         ON billsplit_ocr_prompts (user_id, version DESC)",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_billsplit_ocr_prompts_active
         ON billsplit_ocr_prompts (user_id) WHERE active = 1",
        "CREATE TABLE IF NOT EXISTS roles (
            name TEXT PRIMARY KEY
        )",
        "CREATE TABLE IF NOT EXISTS role_permissions (
            role TEXT NOT NULL REFERENCES roles (name) ON DELETE CASCADE,
            permission TEXT NOT NULL,
            PRIMARY KEY (role, permission)
        )",
        "CREATE TABLE IF NOT EXISTS guests (
            token_hash TEXT PRIMARY KEY,
            created_at TEXT NOT NULL,
            last_seen_at TEXT NOT NULL,
            expires_at TEXT,
            ip_hash TEXT
        )",
    ];

    for statement in statements {
        pool.execute(statement).await?;
    }

    migrate_arisan_groups(pool).await?;
    migrate_chat_conversations(pool).await?;
    migrate_ai_phase3(pool).await?;
    migrate_rbac(pool).await?;
    migrate_billsplit_owner(pool).await?;

    Ok(())
}

/// Guest bills live in `billsplit_bills` with a `guest:<hash>` owner that has
/// no row in `users`, so the legacy `REFERENCES users (id)` foreign key has to
/// go. SQLite cannot drop a column constraint, so the table is rebuilt in one
/// transaction when the old definition is still present.
async fn migrate_billsplit_owner(pool: &SqlitePool) -> anyhow::Result<()> {
    let sql: Option<String> = sqlx::query_scalar(
        "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'billsplit_bills'",
    )
    .fetch_optional(pool)
    .await?;
    let Some(sql) = sql else {
        return Ok(());
    };
    if !sql.contains("REFERENCES users") {
        return Ok(());
    }

    let mut tx = pool.begin().await?;
    sqlx::query("PRAGMA foreign_keys = OFF")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "CREATE TABLE billsplit_bills_new (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL,
            merchant TEXT NOT NULL,
            note TEXT NOT NULL DEFAULT '',
            items_json TEXT NOT NULL DEFAULT '[]',
            participants_json TEXT NOT NULL DEFAULT '[]',
            fees_json TEXT NOT NULL DEFAULT '{}',
            tax_included INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO billsplit_bills_new
         (id, user_id, merchant, note, items_json, participants_json, fees_json,
          tax_included, created_at, updated_at)
         SELECT id, user_id, merchant, note, items_json, participants_json, fees_json,
                tax_included, created_at, updated_at
         FROM billsplit_bills",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query("DROP TABLE billsplit_bills")
        .execute(&mut *tx)
        .await?;
    sqlx::query("ALTER TABLE billsplit_bills_new RENAME TO billsplit_bills")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_billsplit_user_updated
         ON billsplit_bills (user_id, updated_at DESC)",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    tracing::info!("rebuilt billsplit_bills without the users foreign key for guest bills");
    Ok(())
}

/// Roles and permissions. Creates `users.role` on older databases, backfills it
/// from `is_owner`, and seeds the fixed roles/permissions (idempotent). New
/// databases get the tables from `CREATE TABLE` and only get the seed rows.
async fn migrate_rbac(pool: &SqlitePool) -> anyhow::Result<()> {
    const ROLES: [&str; 4] = ["owner", "admin", "member", "guest"];

    let mut tx = pool.begin().await?;

    if !column_exists(&mut tx, "users", "role").await? {
        sqlx::query("ALTER TABLE users ADD COLUMN role TEXT NOT NULL DEFAULT 'member'")
            .execute(&mut *tx)
            .await?;
        // Owner keeps every permission; everyone else becomes a member.
        sqlx::query("UPDATE users SET role = 'owner' WHERE is_owner = 1")
            .execute(&mut *tx)
            .await?;
    }

    for role in ROLES {
        sqlx::query("INSERT OR IGNORE INTO roles (name) VALUES (?)")
            .bind(role)
            .execute(&mut *tx)
            .await?;
    }

    let granted: [(&str, &[&str]); 4] = [
        // owner: every permission
        (
            "owner",
            &[
                "notes",
                "arisan",
                "vault",
                "chat",
                "billsplit",
                "invoice",
                "kontrakan",
                "users",
                "ai",
            ],
        ),
        // admin: every feature + user management, without AI
        (
            "admin",
            &[
                "notes",
                "arisan",
                "vault",
                "chat",
                "billsplit",
                "invoice",
                "kontrakan",
                "users",
            ],
        ),
        // member: regular features
        (
            "member",
            &[
                "notes",
                "arisan",
                "vault",
                "chat",
                "billsplit",
                "invoice",
                "kontrakan",
            ],
        ),
        // guest: BagiBill only
        ("guest", &["billsplit"]),
    ];

    for (role, perms) in granted {
        for permission in perms {
            sqlx::query("INSERT OR IGNORE INTO role_permissions (role, permission) VALUES (?, ?)")
                .bind(role)
                .bind(permission)
                .execute(&mut *tx)
                .await?;
        }
    }

    // Keep the legacy is_owner flag in sync for any rows whose role was set
    // through the users API or the CLI.
    sqlx::query("UPDATE users SET is_owner = CASE WHEN role = 'owner' THEN 1 ELSE 0 END")
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(())
}

/// Adds the phase 3 agent and reminder fields to databases created by an
/// earlier AI schema. New databases get them from `CREATE TABLE`.
async fn migrate_ai_phase3(pool: &SqlitePool) -> anyhow::Result<()> {
    let mut tx = pool.begin().await?;

    if !column_exists(&mut tx, "ai_agents", "description").await? {
        sqlx::query("ALTER TABLE ai_agents ADD COLUMN description TEXT NOT NULL DEFAULT ''")
            .execute(&mut *tx)
            .await?;
    }
    if !column_exists(&mut tx, "ai_agents", "enabled").await? {
        sqlx::query("ALTER TABLE ai_agents ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1")
            .execute(&mut *tx)
            .await?;
    }
    if !column_exists(&mut tx, "ai_reminders", "recurrence").await? {
        sqlx::query(
            "ALTER TABLE ai_reminders
             ADD COLUMN recurrence TEXT NOT NULL DEFAULT 'none'",
        )
        .execute(&mut *tx)
        .await?;
    }
    if !column_exists(&mut tx, "ai_reminders", "last_delivered_at").await? {
        sqlx::query("ALTER TABLE ai_reminders ADD COLUMN last_delivered_at TEXT")
            .execute(&mut *tx)
            .await?;
    }
    if !column_exists(&mut tx, "ai_reminders", "acknowledged_at").await? {
        sqlx::query("ALTER TABLE ai_reminders ADD COLUMN acknowledged_at TEXT")
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(())
}

/// Canonical key for a direct conversation. UUIDs only contain hex and
/// hyphens, so `:` cannot collide with an id.
pub fn direct_key(a: &str, b: &str) -> String {
    if a <= b {
        format!("{a}:{b}")
    } else {
        format!("{b}:{a}")
    }
}

/// Adds multi-account ownership to databases created by the single-user
/// version. The owner is seeded once from `AUTH_USERNAME`/`AUTH_PASSWORD`,
/// then every legacy row without an owner is assigned to it.
async fn ensure_identity(pool: &SqlitePool, config: &Config) -> anyhow::Result<()> {
    let mut tx = pool.begin().await?;

    for table in ["sessions", "notes", "arisan_groups", "vault_items"] {
        if !column_exists(&mut tx, table, "user_id").await? {
            sqlx::query(&format!("ALTER TABLE {table} ADD COLUMN user_id TEXT"))
                .execute(&mut *tx)
                .await?;
        }
    }

    let indexes = [
        "CREATE INDEX IF NOT EXISTS idx_sessions_user ON sessions (user_id)",
        "CREATE INDEX IF NOT EXISTS idx_notes_user_updated ON notes (user_id, updated_at DESC)",
        "CREATE INDEX IF NOT EXISTS idx_arisan_groups_user ON arisan_groups (user_id, created_at)",
        "CREATE INDEX IF NOT EXISTS idx_vault_items_user_updated
         ON vault_items (user_id, updated_at DESC)",
    ];
    for statement in indexes {
        sqlx::query(statement).execute(&mut *tx).await?;
    }

    let user_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&mut *tx)
        .await?;

    let owner_id: Option<String> = if user_count == 0 {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        let password_hash = crate::password::hash_password(&config.auth_password)?;
        sqlx::query(
            "INSERT INTO users (id, username, display_name, password_hash, is_owner, role, created_at)
             VALUES (?, ?, ?, ?, 1, 'owner', ?)",
        )
        .bind(&id)
        .bind(config.auth_username.trim())
        .bind(config.auth_username.trim())
        .bind(password_hash)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        Some(id)
    } else {
        sqlx::query_scalar("SELECT id FROM users WHERE is_owner = 1 LIMIT 1")
            .fetch_optional(&mut *tx)
            .await?
    };

    if let Some(owner_id) = owner_id.as_deref() {
        for table in ["notes", "arisan_groups", "vault_items"] {
            sqlx::query(&format!(
                "UPDATE {table} SET user_id = ? WHERE user_id IS NULL"
            ))
            .bind(owner_id)
            .execute(&mut *tx)
            .await?;
        }

        // Usernames match case-insensitively. Sessions that cannot be
        // attributed keep a NULL user_id and are rejected by the middleware.
        sqlx::query(
            "UPDATE sessions
             SET user_id = (
                 SELECT id FROM users
                 WHERE lower(users.username) = lower(sessions.username)
             )
             WHERE user_id IS NULL",
        )
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

/// Returns the owner id, or an error when no owner account exists. The server
/// refuses to start in that state; the CLI can repair it.
pub async fn require_owner_account(pool: &SqlitePool) -> anyhow::Result<String> {
    sqlx::query_scalar("SELECT id FROM users WHERE is_owner = 1 LIMIT 1")
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| {
            anyhow::anyhow!(
                "no owner account exists; run `add-user --make-owner --username <name>`"
            )
        })
}

/// Assigns legacy rows and sessions without an owner to `owner_id`. Used by
/// the recovery CLI after it promotes an account.
pub async fn backfill_owner(pool: &SqlitePool, owner_id: &str) -> anyhow::Result<()> {
    for table in ["notes", "arisan_groups", "vault_items"] {
        sqlx::query(&format!(
            "UPDATE {table} SET user_id = ? WHERE user_id IS NULL"
        ))
        .bind(owner_id)
        .execute(pool)
        .await?;
    }
    sqlx::query(
        "UPDATE sessions
         SET user_id = (
             SELECT id FROM users
             WHERE lower(users.username) = lower(sessions.username)
         )
         WHERE user_id IS NULL",
    )
    .execute(pool)
    .await?;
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

/// Rebuilds the direct-only chat table into conversations. Everything happens
/// in one transaction so a failed run leaves the legacy table untouched.
async fn migrate_chat_conversations(pool: &SqlitePool) -> anyhow::Result<()> {
    let mut tx = pool.begin().await?;

    if !table_exists(&mut tx, "chat_messages").await? {
        tx.commit().await?;
        return Ok(());
    }

    let has_conversation = column_exists(&mut tx, "chat_messages", "conversation_id").await?;
    if has_conversation {
        sqlx::query(
            "CREATE INDEX IF NOT EXISTS idx_chat_messages_conversation
             ON chat_messages (conversation_id, created_at, id)",
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "CREATE INDEX IF NOT EXISTS idx_chat_messages_sender
             ON chat_messages (sender_id, created_at DESC)",
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(());
    }

    if !column_exists(&mut tx, "chat_messages", "recipient_id").await? {
        anyhow::bail!("Tabel chat_messages tidak dikenali; migrasi chat dihentikan.");
    }

    let old_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_messages")
        .fetch_one(&mut *tx)
        .await?;

    sqlx::query("DROP TABLE IF EXISTS chat_messages_new")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "CREATE TABLE chat_messages_new (
            id TEXT PRIMARY KEY,
            conversation_id TEXT NOT NULL
                REFERENCES chat_conversations (id) ON DELETE CASCADE,
            sender_id TEXT NOT NULL REFERENCES users (id),
            body TEXT NOT NULL,
            created_at TEXT NOT NULL
        )",
    )
    .execute(&mut *tx)
    .await?;

    let pairs: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT
             CASE WHEN sender_id < recipient_id THEN sender_id ELSE recipient_id END,
             CASE WHEN sender_id < recipient_id THEN recipient_id ELSE sender_id END
         FROM chat_messages",
    )
    .fetch_all(&mut *tx)
    .await?;

    for (a, b) in pairs {
        if a == b {
            anyhow::bail!("Pesan chat lama memiliki pengirim dan penerima yang sama.");
        }

        let earliest: (String, String) = sqlx::query_as(
            "SELECT sender_id, created_at FROM chat_messages
             WHERE (sender_id = ? AND recipient_id = ?)
                OR (sender_id = ? AND recipient_id = ?)
             ORDER BY created_at ASC, id ASC
             LIMIT 1",
        )
        .bind(&a)
        .bind(&b)
        .bind(&b)
        .bind(&a)
        .fetch_one(&mut *tx)
        .await?;

        let key = direct_key(&a, &b);
        let conversation_id = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT OR IGNORE INTO chat_conversations
             (id, kind, title, direct_key, created_by, created_at, updated_at)
             VALUES (?, 'direct', '', ?, ?, ?, ?)",
        )
        .bind(&conversation_id)
        .bind(&key)
        .bind(&earliest.0)
        .bind(&earliest.1)
        .bind(&earliest.1)
        .execute(&mut *tx)
        .await?;
        let conversation_id: String =
            sqlx::query_scalar("SELECT id FROM chat_conversations WHERE direct_key = ?")
                .bind(&key)
                .fetch_one(&mut *tx)
                .await?;

        for (member, peer) in [(&a, &b), (&b, &a)] {
            let cursor: Option<(String, String, String)> = sqlx::query_as(
                "SELECT id, created_at, read_at FROM chat_messages
                 WHERE sender_id = ? AND recipient_id = ? AND read_at IS NOT NULL
                 ORDER BY created_at DESC, id DESC
                 LIMIT 1",
            )
            .bind(peer)
            .bind(member)
            .fetch_optional(&mut *tx)
            .await?;

            sqlx::query(
                "INSERT OR IGNORE INTO chat_conversation_members
                 (conversation_id, user_id, joined_at, last_read_message_id,
                  last_read_created_at, last_read_at)
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(&conversation_id)
            .bind(member)
            .bind(&earliest.1)
            .bind(cursor.as_ref().map(|row| &row.0))
            .bind(cursor.as_ref().map(|row| &row.1))
            .bind(cursor.as_ref().map(|row| &row.2))
            .execute(&mut *tx)
            .await?;
        }

        sqlx::query(
            "INSERT INTO chat_messages_new
             (id, conversation_id, sender_id, body, created_at)
             SELECT id, ?, sender_id, body, created_at
             FROM chat_messages
             WHERE (sender_id = ? AND recipient_id = ?)
                OR (sender_id = ? AND recipient_id = ?)",
        )
        .bind(&conversation_id)
        .bind(&a)
        .bind(&b)
        .bind(&b)
        .bind(&a)
        .execute(&mut *tx)
        .await?;
    }

    let new_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_messages_new")
        .fetch_one(&mut *tx)
        .await?;
    if new_count != old_count {
        anyhow::bail!("Migrasi chat tidak lengkap: {new_count} dari {old_count} pesan tersalin.");
    }

    sqlx::query("DROP TABLE chat_messages")
        .execute(&mut *tx)
        .await?;
    sqlx::query("ALTER TABLE chat_messages_new RENAME TO chat_messages")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "CREATE INDEX idx_chat_messages_conversation
         ON chat_messages (conversation_id, created_at, id)",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "CREATE INDEX idx_chat_messages_sender
         ON chat_messages (sender_id, created_at DESC)",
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
