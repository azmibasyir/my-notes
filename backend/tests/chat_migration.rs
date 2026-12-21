//! The direct-message schema predates conversations. This test builds a legacy
//! database, runs the startup migration, and verifies history and read cursors
//! survive without changing ids or timestamps.

use std::str::FromStr;

use my_notes_api::ai::config::AiConfig;
use my_notes_api::config::Config;
use my_notes_api::db;
use sqlx::Row;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tempfile::TempDir;

const OWNER_ID: &str = "00000000-0000-0000-0000-000000000001";
const PEER_ID: &str = "00000000-0000-0000-0000-000000000002";
const M1: &str = "00000000-0000-0000-0000-000000000101";
const M2: &str = "00000000-0000-0000-0000-000000000102";
const M3: &str = "00000000-0000-0000-0000-000000000103";
const T1: &str = "2026-12-01T10:00:00.000Z";
const T2: &str = "2026-12-01T10:01:00.000Z";
const T3: &str = "2026-12-01T10:02:00.000Z";
const R1: &str = "2026-12-01T10:00:05.000Z";
const R2: &str = "2026-12-01T10:01:05.000Z";

fn config(dir: &TempDir) -> Config {
    Config {
        http_addr: "127.0.0.1:0".parse().expect("socket address"),
        database_url: format!("sqlite://{}", dir.path().join("legacy.db").display()),
        cors_allowed_origins: vec!["http://localhost:5173".to_owned()],
        log_level: "error".to_owned(),
        auth_username: "owner".to_owned(),
        auth_password: "owner-password-123".to_owned(),
        session_days: 90,
        session_short_hours: 12,
        cookie_secure: false,
        vault_key_file: dir.path().join("vault.key"),
        vault_unlock_minutes: 15,
        turnstile: None,
        ai: AiConfig::disabled(),
        ocr: Default::default(),
        billsplit: Default::default(),
    }
}

async fn legacy_database(config: &Config) {
    let options = SqliteConnectOptions::from_str(&config.database_url)
        .expect("sqlite options")
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("legacy pool");

    sqlx::query(
        "CREATE TABLE users (
            id TEXT PRIMARY KEY,
            username TEXT NOT NULL,
            display_name TEXT NOT NULL,
            password_hash TEXT NOT NULL,
            is_owner INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            last_seen_at TEXT,
            disabled_at TEXT
        )",
    )
    .execute(&pool)
    .await
    .expect("users table");
    for (id, username, is_owner) in [(OWNER_ID, "owner", 1), (PEER_ID, "peer", 0)] {
        sqlx::query(
            "INSERT INTO users
             (id, username, display_name, password_hash, is_owner, created_at)
             VALUES (?, ?, ?, 'x', ?, ?)",
        )
        .bind(id)
        .bind(username)
        .bind(username)
        .bind(is_owner)
        .bind(T1)
        .execute(&pool)
        .await
        .expect("user row");
    }

    sqlx::query(
        "CREATE TABLE chat_messages (
            id TEXT PRIMARY KEY,
            sender_id TEXT NOT NULL,
            recipient_id TEXT NOT NULL,
            body TEXT NOT NULL,
            created_at TEXT NOT NULL,
            read_at TEXT
        )",
    )
    .execute(&pool)
    .await
    .expect("legacy chat table");

    for (id, sender, recipient, body, created_at, read_at) in [
        (M1, OWNER_ID, PEER_ID, "first", T1, Some(R1)),
        (M2, OWNER_ID, PEER_ID, "second", T2, Some(R2)),
        (M3, PEER_ID, OWNER_ID, "third", T3, None),
    ] {
        sqlx::query(
            "INSERT INTO chat_messages
             (id, sender_id, recipient_id, body, created_at, read_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(sender)
        .bind(recipient)
        .bind(body)
        .bind(created_at)
        .bind(read_at)
        .execute(&pool)
        .await
        .expect("message row");
    }

    pool.close().await;
}

#[tokio::test]
async fn legacy_direct_messages_become_a_conversation() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let config = config(&dir);
    legacy_database(&config).await;

    let pool = db::connect(&config).await.expect("migrated database");

    let conversation: (String, String) =
        sqlx::query_as("SELECT kind, direct_key FROM chat_conversations")
            .fetch_one(&pool)
            .await
            .expect("conversation");
    assert_eq!(conversation.0, "direct");
    assert_eq!(
        conversation.1,
        format!("{OWNER_ID}:{PEER_ID}"),
        "canonical direct key"
    );

    let members: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_conversation_members")
        .fetch_one(&pool)
        .await
        .expect("member count");
    assert_eq!(members, 2);

    let messages: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT id, body, created_at FROM chat_messages ORDER BY created_at ASC, id ASC",
    )
    .fetch_all(&pool)
    .await
    .expect("messages");
    assert_eq!(
        messages,
        vec![
            (M1.to_owned(), "first".to_owned(), T1.to_owned()),
            (M2.to_owned(), "second".to_owned(), T2.to_owned()),
            (M3.to_owned(), "third".to_owned(), T3.to_owned()),
        ]
    );

    let peer_cursor: (Option<String>, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT last_read_message_id, last_read_created_at, last_read_at
         FROM chat_conversation_members WHERE user_id = ?",
    )
    .bind(PEER_ID)
    .fetch_one(&pool)
    .await
    .expect("peer cursor");
    assert_eq!(
        peer_cursor,
        (
            Some(M2.to_owned()),
            Some(T2.to_owned()),
            Some(R2.to_owned())
        )
    );

    let owner_cursor: Option<String> = sqlx::query_scalar(
        "SELECT last_read_message_id FROM chat_conversation_members WHERE user_id = ?",
    )
    .bind(OWNER_ID)
    .fetch_one(&pool)
    .await
    .expect("owner cursor");
    assert!(owner_cursor.is_none());

    // The legacy read_at/recipient_id columns are gone.
    let columns: Vec<String> = sqlx::query("PRAGMA table_info(chat_messages)")
        .fetch_all(&pool)
        .await
        .expect("table info")
        .into_iter()
        .map(|row| row.get::<String, _>("name"))
        .collect();
    assert!(!columns.iter().any(|column| column == "recipient_id"));
    assert!(!columns.iter().any(|column| column == "read_at"));
    assert!(columns.iter().any(|column| column == "conversation_id"));

    let unread_for_owner: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM chat_messages msg
         JOIN chat_conversation_members me
           ON me.conversation_id = msg.conversation_id AND me.user_id = ?
         WHERE msg.sender_id <> ?
           AND (me.last_read_created_at IS NULL
                OR msg.created_at > me.last_read_created_at
                OR (msg.created_at = me.last_read_created_at
                    AND msg.id > COALESCE(me.last_read_message_id, '')))",
    )
    .bind(OWNER_ID)
    .bind(OWNER_ID)
    .fetch_one(&pool)
    .await
    .expect("owner unread");
    assert_eq!(unread_for_owner, 1);

    pool.close().await;

    // A second startup is a no-op.
    let pool = db::connect(&config).await.expect("idempotent startup");
    let conversations: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_conversations")
        .fetch_one(&pool)
        .await
        .expect("conversation count");
    let messages: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_messages")
        .fetch_one(&pool)
        .await
        .expect("message count");
    assert_eq!(conversations, 1);
    assert_eq!(messages, 3);
    pool.close().await;
}
