//! Role-based access control helpers: role names, permission lookup, and the
//! anonymous guest scope used by BagiBill.
//!
//! Roles are fixed (`owner`, `admin`, `member`, `guest`); which permissions a
//! role has lives in the `role_permissions` table and is seeded by
//! `db::migrate_rbac`. The owner always passes every permission check.

use chrono::{SecondsFormat, Utc};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

pub const ROLE_OWNER: &str = "owner";
pub const ROLE_ADMIN: &str = "admin";
pub const ROLE_MEMBER: &str = "member";
pub const ROLE_GUEST: &str = "guest";

/// Permission keys used across the API. Each maps to one route group.
pub const PERM_NOTES: &str = "notes";
pub const PERM_ARISAN: &str = "arisan";
pub const PERM_VAULT: &str = "vault";
pub const PERM_CHAT: &str = "chat";
pub const PERM_BILLSPLIT: &str = "billsplit";
pub const PERM_INVOICE: &str = "invoice";
pub const PERM_KONTRAKAN: &str = "kontrakan";
pub const PERM_USERS: &str = "users";
pub const PERM_AI: &str = "ai";

/// Cookie that identifies an anonymous BagiBill guest device.
pub const GUEST_COOKIE_NAME: &str = "my_notes_guest";

/// The `user_id` scope stored on rows owned by a guest, derived from the
/// hashed cookie token (`guest:<sha256 hex>`). Guest rows never collide with a
/// user UUID.
pub fn guest_scope(token_hash: &str) -> String {
    format!("guest:{token_hash}")
}

/// `user_id` of a guest bill row.
pub fn is_guest_scope(scope: &str) -> bool {
    scope.starts_with("guest:")
}

pub fn sha256_hex(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Permissions granted to a role, sorted. Unknown roles get none.
pub async fn permissions_for_role(pool: &SqlitePool, role: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT permission FROM role_permissions WHERE role = ? ORDER BY permission")
        .bind(role)
        .fetch_all(pool)
        .await
}

/// Whether a role has a permission. The owner always passes.
pub fn role_has_permission(role: &str, permissions: &[String], permission: &str) -> bool {
    role == ROLE_OWNER || permissions.iter().any(|p| p == permission)
}

/// Creates or refreshes a guest row for `token_hash`. Returns its expiry
/// (RFC 3339) when the guest has a TTL, otherwise `None`.
pub async fn touch_guest(
    pool: &SqlitePool,
    token_hash: &str,
    ttl_days: i64,
) -> sqlx::Result<Option<String>> {
    let now = Utc::now();
    let now_iso = now.to_rfc3339_opts(SecondsFormat::Millis, true);
    let expires_at = if ttl_days > 0 {
        Some((now + chrono::Duration::days(ttl_days)).to_rfc3339_opts(SecondsFormat::Millis, true))
    } else {
        None
    };
    sqlx::query(
        "INSERT INTO guests (token_hash, created_at, last_seen_at, expires_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(token_hash) DO UPDATE SET last_seen_at = excluded.last_seen_at,
             expires_at = excluded.expires_at",
    )
    .bind(token_hash)
    .bind(&now_iso)
    .bind(&now_iso)
    .bind(&expires_at)
    .execute(pool)
    .await?;
    Ok(expires_at)
}

/// Updates `last_seen_at` for a live guest row without touching its expiry.
pub async fn touch_guest_last_seen(pool: &SqlitePool, token_hash: &str) -> sqlx::Result<()> {
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    sqlx::query("UPDATE guests SET last_seen_at = ? WHERE token_hash = ?")
        .bind(now)
        .bind(token_hash)
        .execute(pool)
        .await?;
    Ok(())
}

/// Whether a guest row exists, is not expired, and is still valid.
pub async fn guest_alive(pool: &SqlitePool, token_hash: &str) -> sqlx::Result<bool> {
    let row: Option<(Option<String>,)> =
        sqlx::query_as("SELECT expires_at FROM guests WHERE token_hash = ?")
            .bind(token_hash)
            .fetch_optional(pool)
            .await?;
    let Some((expires_at,)) = row else {
        return Ok(false);
    };
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    Ok(match expires_at {
        Some(expiry) => expiry > now,
        None => true,
    })
}

/// Deletes expired guest rows (and their bills) and returns how many guests
/// were removed. Called on startup and opportunistically.
pub async fn purge_expired_guests(pool: &SqlitePool) -> sqlx::Result<u64> {
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let expired: Vec<String> = sqlx::query_scalar(
        "SELECT token_hash FROM guests WHERE expires_at IS NOT NULL AND expires_at <= ?",
    )
    .bind(&now)
    .fetch_all(pool)
    .await?;
    for hash in &expired {
        let scope = guest_scope(hash);
        sqlx::query("DELETE FROM billsplit_bills WHERE user_id = ?")
            .bind(&scope)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM guests WHERE token_hash = ?")
            .bind(hash)
            .execute(pool)
            .await?;
    }
    Ok(expired.len() as u64)
}

/// Counts bills already owned by a guest scope.
pub async fn guest_bill_count(pool: &SqlitePool, scope: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM billsplit_bills WHERE user_id = ?")
        .bind(scope)
        .fetch_one(pool)
        .await
}
