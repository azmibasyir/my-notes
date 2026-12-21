# Database

| | |
| --- | --- |
| Status | Implemented |
| Audience | Contributors, operators |
| Last verified | 2026-12-03 |
| Engine | SQLite, single file, WAL mode |
| Related | [Architecture](architecture.md) · [API reference](api.md) · [Operations](operations.md) |

## 1. Purpose

This document describes the SQLite database used by the API: its location and settings, the
schema, relationships and indexes, how the schema is created and migrated, data lifecycle,
and backup/restore guidance. The vault stores ciphertext in `vault_items` and keeps its key
in a separate file; see [features/vault.md](features/vault.md).

## 2. Location and connection

| Setting | Value |
| --- | --- |
| Default URL | `sqlite://data/my-notes.db` |
| Effective file (dev) | `backend/data/my-notes.db` when the API runs from `backend/` |
| Config variable | `DATABASE_URL` |
| File creation | Created automatically, including the parent directory for `sqlite://` URLs |
| In-memory | `sqlite::memory:` is not used by this application |

Relative paths resolve against the **process working directory**, not the executable
location. Running `cargo run` from another directory changes where the file is created.
Always set an absolute `DATABASE_URL` in production.

### Pool and connection settings

Configured in `backend/src/db.rs`:

| Setting | Value | Effect |
| --- | --- | --- |
| `journal_mode` | `WAL` | Readers do not block a writer; produces `-wal` and `-shm` files |
| `synchronous` | `NORMAL` | Durable across process crashes; small window on OS/power loss |
| `foreign_keys` | `ON` | Enables the declared `ON DELETE CASCADE` behavior |
| `busy_timeout` | 5 seconds | A blocked writer waits up to 5 s before returning a SQLite busy error |
| `max_connections` | 5 | Upper bound on pooled connections |
| `create_if_missing` | `true` | Creates the database file on first connection |

There is no separate migration binary, no down migrations, and no schema version table.

## 3. Entity-relationship diagram

```mermaid
erDiagram
    USERS ||--o{ NOTES : "owns"
    USERS ||--o{ SESSIONS : "authenticates"
    USERS ||--o{ ARISAN_GROUPS : "owns"
    USERS ||--o{ VAULT_ITEMS : "owns"
    USERS ||--o{ CHAT_CONVERSATIONS : "creates"
    USERS ||--o{ CHAT_CONVERSATION_MEMBERS : "joins"
    USERS ||--o{ CHAT_MESSAGES : "sends"
    USERS ||--|| AI_USER_SETTINGS : "configures"
    USERS ||--o{ AI_AGENTS : "owns"
    USERS ||--o{ AI_CONVERSATIONS : "owns"
    USERS ||--o{ AI_REMINDERS : "owns"
    USERS ||--o{ AI_USAGE_EVENTS : "records"
    CHAT_CONVERSATIONS ||--o{ CHAT_CONVERSATION_MEMBERS : "has"
    CHAT_CONVERSATIONS ||--o{ CHAT_MESSAGES : "contains"
    AI_CONVERSATIONS ||--o{ AI_MESSAGES : "contains"
    NOTES ||--o{ NOTE_TAGS : "has"
    TAGS ||--o{ NOTE_TAGS : "labeled by"
    ARISAN_GROUPS ||--o{ ARISAN_PARTICIPANTS : "logical"
    ARISAN_GROUPS ||--o{ ARISAN_DRAWS : "logical"

    USERS {
        TEXT id PK
        TEXT username UK
        TEXT display_name
        TEXT password_hash
        INTEGER is_owner
        TEXT created_at
        TEXT last_seen_at
        TEXT disabled_at
    }
    NOTES {
        TEXT id PK
        TEXT user_id FK
        TEXT title
        TEXT content
        TEXT color
        INTEGER pinned
        INTEGER archived
        TEXT created_at
        TEXT updated_at
    }
    TAGS {
        INTEGER id PK
        TEXT name UK
    }
    NOTE_TAGS {
        TEXT note_id PK,FK
        INTEGER tag_id PK,FK
    }
    SESSIONS {
        TEXT token PK
        TEXT username
        TEXT user_id FK
        TEXT created_at
        TEXT expires_at
    }
    ARISAN_GROUPS {
        TEXT id PK
        TEXT user_id FK
        TEXT name
        INTEGER amount
        TEXT cadence
        TEXT next_draw_at
        INTEGER cycle
        INTEGER race_duration_seconds
        TEXT created_at
        TEXT updated_at
    }
    ARISAN_PARTICIPANTS {
        TEXT id PK
        TEXT group_id
        TEXT name
        TEXT created_at
        TEXT won_at
    }
    ARISAN_DRAWS {
        TEXT id PK
        TEXT group_id
        TEXT participant_id
        TEXT participant_name
        TEXT drawn_at
        INTEGER cycle
        TEXT prev_next_draw_at
    }
    VAULT_ITEMS {
        TEXT id PK
        TEXT user_id FK
        TEXT kind
        TEXT title
        TEXT username
        TEXT secret_enc
        TEXT bank_name
        TEXT holder_name
        TEXT notes
        TEXT created_at
        TEXT updated_at
    }
    CHAT_CONVERSATIONS {
        TEXT id PK
        TEXT kind
        TEXT title
        TEXT direct_key UK
        TEXT created_by FK
        TEXT created_at
        TEXT updated_at
    }
    CHAT_CONVERSATION_MEMBERS {
        TEXT conversation_id PK,FK
        TEXT user_id PK,FK
        TEXT joined_at
        TEXT last_read_message_id
        TEXT last_read_created_at
        TEXT last_read_at
        TEXT hidden_at
        TEXT hidden_before_message_id
        TEXT hidden_before_created_at
    }
    CHAT_MESSAGES {
        TEXT id PK
        TEXT conversation_id FK
        TEXT sender_id FK
        TEXT body
        TEXT created_at
    }
    AI_USER_SETTINGS {
        TEXT user_id PK,FK
        TEXT assistant_name
        TEXT custom_instructions
        TEXT timezone
    }
    AI_AGENTS {
        TEXT id PK
        TEXT user_id FK
        TEXT name
        TEXT instructions
        TEXT archived_at
    }
    AI_CONVERSATIONS {
        TEXT id PK
        TEXT user_id FK
        TEXT agent_id FK
        TEXT title
        TEXT archived_at
    }
    AI_MESSAGES {
        TEXT id PK
        TEXT conversation_id FK
        TEXT role
        TEXT content
        TEXT status
        TEXT error_code
        TEXT provider_id
        INTEGER prompt_tokens
        INTEGER completion_tokens
    }
    AI_REMINDERS {
        TEXT id PK
        TEXT user_id FK
        TEXT agent_id FK
        TEXT title
        TEXT due_at
        TEXT status
    }
    AI_USAGE_EVENTS {
        TEXT id PK
        TEXT user_id FK
        TEXT conversation_id FK
        TEXT message_id FK
        TEXT provider_id
        TEXT model
        TEXT status
        INTEGER cost_micros
    }
```

On a fresh schema, `notes`, `arisan_groups`, `vault_items`, `sessions`,
`chat_conversations`, and `chat_messages` belong to `users`; `notes` ↔ `tags` through
`note_tags` and the chat membership/message relationships also have enforced foreign keys.
Databases migrated from the single-user version get `user_id` columns without a declared
foreign key. Arisan participant/draw relationships are logical and maintained by application
code.

The AI tables are created at startup even while the feature is disabled. Deleting a
conversation cascades its messages and sets `conversation_id`/`message_id` on usage events to
`NULL`, so cost history survives conversation deletion. Full DDL and index definitions are in
[AI assistant §5](features/ai-assistant.md#5-data-model).

## 4. Tables

### 4.1 `users`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 |
| `username` | TEXT | `NOT NULL`; unique index on `lower(username)` | Stored lowercase; 3–32 chars |
| `display_name` | TEXT | `NOT NULL` | 1–60 chars |
| `password_hash` | TEXT | `NOT NULL` | Argon2id PHC string (`$argon2id$...`) |
| `is_owner` | INTEGER | `NOT NULL DEFAULT 0` | Exactly one owner is expected; enforced by app/CLI, not by the DB |
| `role` | TEXT | `NOT NULL DEFAULT 'member'` | `owner`, `admin`, `member` (kept in sync with `is_owner`); see [RBAC + Guest](initiatives/rbac-guest.md) |
| `created_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `last_seen_at` | TEXT | nullable | Updated on login and when the account's last chat SSE connection closes |
| `disabled_at` | TEXT | nullable | Non-null means login and all sessions are rejected |

The first owner is seeded from `AUTH_USERNAME`/`AUTH_PASSWORD` when the table is empty.
Disabling an account deletes its sessions. Password resets are applied to `password_hash`
and also delete the account's sessions.

**RBAC tables** ([RBAC + Guest](initiatives/rbac-guest.md)): `roles(name)`,
`role_permissions(role, permission)` with the four fixed roles and the permission matrix,
and `guests(token_hash PRIMARY KEY, created_at, last_seen_at, expires_at, ip_hash)` — one
row per anonymous BagiBill visitor (only the SHA-256 of the cookie token is stored). Guest
bills stay in `billsplit_bills` with `user_id = "guest:<token_hash>"`; the `users` FK on
`billsplit_bills.user_id` was dropped (table rebuilt by migration) so guest rows do not need
a `users` row. `users.role` is backfilled from `is_owner` on migration.

### 4.2 `notes`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 string |
| `user_id` | TEXT | `REFERENCES users(id)` on fresh schema; nullable on migrated schema | Owning account; handlers always filter by it |
| `title` | TEXT | `NOT NULL` | Fallback `"Tanpa judul"`; app truncates to 200 chars |
| `content` | TEXT | `NOT NULL DEFAULT ''` | App limit 100,000 chars |
| `color` | TEXT | `NOT NULL DEFAULT 'default'` | One of six app-validated values; no DB `CHECK` |
| `pinned` | INTEGER | `NOT NULL DEFAULT 0` | Boolean stored as 0/1 |
| `archived` | INTEGER | `NOT NULL DEFAULT 0` | Boolean stored as 0/1 |
| `created_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `updated_at` | TEXT | `NOT NULL` | Updated on every PATCH |

### 4.3 `tags`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | INTEGER | `PRIMARY KEY AUTOINCREMENT` | — |
| `name` | TEXT | `NOT NULL UNIQUE` | App normalizes to lowercase, max 24 chars |

### 4.4 `note_tags`

| Column | Type | Constraints |
| --- | --- | --- |
| `note_id` | TEXT | `NOT NULL REFERENCES notes(id) ON DELETE CASCADE` |
| `tag_id` | INTEGER | `NOT NULL REFERENCES tags(id) ON DELETE CASCADE` |
| — | — | `PRIMARY KEY (note_id, tag_id)` |

### 4.5 `sessions`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `token` | TEXT | `PRIMARY KEY` | 64 lowercase hex characters from two UUIDs |
| `username` | TEXT | `NOT NULL` | Snapshot of the username at login; used only to backfill `user_id` on migration |
| `user_id` | TEXT | nullable; no FK | Set on every new login; a session without a resolvable user is rejected and deleted |
| `created_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `expires_at` | TEXT | `NOT NULL` | Compared lexicographically against the current time |

### 4.6 `arisan_groups`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 |
| `user_id` | TEXT | `REFERENCES users(id)` on fresh schema; nullable on migrated schema | Owning account; every group lookup filters by it |
| `name` | TEXT | `NOT NULL` | Not unique; max 80 chars enforced by app |
| `amount` | INTEGER | `NOT NULL DEFAULT 0` | App range `0..=1,000,000,000` |
| `cadence` | TEXT | `NOT NULL DEFAULT 'weekly'` | `weekly`, `biweekly`, `monthly`; no DB `CHECK` |
| `next_draw_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `cycle` | INTEGER | `NOT NULL DEFAULT 1` | Incremented by cycle reset |
| `race_duration_seconds` | INTEGER | `NOT NULL DEFAULT 30` | App range 5–120; client animation only |
| `created_at` | TEXT | `NOT NULL` | — |
| `updated_at` | TEXT | `NOT NULL` | — |

### 4.7 `arisan_participants`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 |
| `group_id` | TEXT | `NOT NULL` on fresh schema; nullable on migrated legacy schema | No FK |
| `name` | TEXT | `NOT NULL` | 1–60 chars; unique per group via index |
| `created_at` | TEXT | `NOT NULL` | — |
| `won_at` | TEXT | nullable | `NULL` means still eligible in this cycle |

### 4.8 `arisan_draws`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 |
| `group_id` | TEXT | `NOT NULL` on fresh schema; nullable on migrated legacy schema | No FK |
| `participant_id` | TEXT | `NOT NULL` | No FK; can dangle if the participant is deleted |
| `participant_name` | TEXT | `NOT NULL` | Denormalized snapshot preserved after participant deletion |
| `drawn_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `cycle` | INTEGER | `NOT NULL` | Cycle active when the draw happened |
| `prev_next_draw_at` | TEXT | nullable | Scheduled date consumed by this draw; used by latest-draw reset |

### 4.9 `vault_items`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4; also bound as AEAD associated data |
| `user_id` | TEXT | `REFERENCES users(id)` on fresh schema; nullable on migrated schema | Owning account; every item query filters by it |
| `kind` | TEXT | `NOT NULL CHECK (kind IN ('credential', 'account'))` | Item type |
| `title` | TEXT | `NOT NULL` | Plaintext label; app max 120 chars |
| `username` | TEXT | `NOT NULL DEFAULT ''` | Plaintext; credential only; app max 200 chars |
| `secret_enc` | TEXT | `NOT NULL` | `v1.<base64(nonce || ciphertext || tag)>`; the only encrypted field |
| `bank_name` | TEXT | `NOT NULL DEFAULT ''` | Plaintext; account only; app max 80 chars |
| `holder_name` | TEXT | `NOT NULL DEFAULT ''` | Plaintext; account only; app max 120 chars |
| `notes` | TEXT | `NOT NULL DEFAULT ''` | Plaintext; app max 2,000 chars |
| `created_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `updated_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |

Ciphertext uses XChaCha20-Poly1305 with a 24-byte random nonce and a 16-byte tag. The 32-byte
key lives in `VAULT_KEY_FILE` (default `data/vault.key`), never in SQLite. Unlock state is
in memory only and is not persisted.

### 4.10 `chat_conversations`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 |
| `kind` | TEXT | `NOT NULL CHECK (kind IN ('direct', 'group'))` | Conversation type |
| `title` | TEXT | `NOT NULL DEFAULT ''` | Group title; empty for direct |
| `direct_key` | TEXT | nullable, unique when set | Canonical `min(id):max(id)` for direct only |
| `created_by` | TEXT | `NOT NULL REFERENCES users(id)` | Current creator; transfers on leave/removal |
| `created_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `updated_at` | TEXT | `NOT NULL` | Rename or membership change |

A partial unique index on `direct_key` makes get-or-create race-safe. Group creation writes
the conversation and all members in one transaction.

### 4.11 `chat_conversation_members`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `conversation_id` | TEXT | `NOT NULL REFERENCES chat_conversations(id) ON DELETE CASCADE`, PK | — |
| `user_id` | TEXT | `NOT NULL REFERENCES users(id)`, PK | — |
| `joined_at` | TEXT | `NOT NULL` | Used for creator transfer and display |
| `last_read_message_id` | TEXT | nullable | Read cursor id part |
| `last_read_created_at` | TEXT | nullable | Read cursor ordering part |
| `last_read_at` | TEXT | nullable | Server time the cursor last advanced |
| `hidden_at` | TEXT | nullable | Direct only; hide-for-self timestamp |
| `hidden_before_message_id` | TEXT | nullable | Latest message at hide time |
| `hidden_before_created_at` | TEXT | nullable | Ordering key for the hide cursor |

A message is read when `(message.created_at, message.id) <= (last_read_created_at,
last_read_message_id)`. The cursor is monotonic. Inviting a member initializes the cursor to
the latest message so existing history is visible but not unread.

### 4.12 `chat_messages`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 |
| `conversation_id` | TEXT | `NOT NULL REFERENCES chat_conversations(id) ON DELETE CASCADE` | Owning conversation |
| `sender_id` | TEXT | `NOT NULL REFERENCES users(id)` | Authenticated sender |
| `body` | TEXT | `NOT NULL` | Plaintext, 1–4,000 characters after trimming |
| `created_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds; ordering with `id` |

Messages are append-only; read state lives on the member row, not per message. Deleting a
group or removing the last member cascades to messages through the conversation FK. Messages
are not covered by the vault key; anyone with the database file can read them.

### 4.13 AI assistant tables

These tables are created on every startup, whether or not `AI_ENABLED` is true. Full DDL is
in [AI assistant §5](features/ai-assistant.md#5-data-model).

| Table | Purpose | Key columns |
| --- | --- | --- |
| `ai_user_settings` | Per-account assistant configuration | `user_id` PK/FK, `assistant_name`, `custom_instructions`, `timezone` |
| `ai_agents` | Saved prompt presets | `id`, `user_id` FK, `name`, `description`, `instructions`, `enabled`, `archived_at` |
| `ai_conversations` | One assistant thread per row | `id`, `user_id` FK, `agent_id` FK (nullable), `title`, `archived_at`, `updated_at` |
| `ai_messages` | User and assistant turns | `id`, `conversation_id` FK (cascade), `role`, `content`, `status` (`pending`/`complete`/`failed`/`aborted`), `error_code`, `provider_id`, `model`, token counts |
| `ai_reminders` | In-app reminders | `id`, `user_id` FK, `agent_id` FK (nullable), `title`, `notes`, `due_at`, `recurrence`, `status`, `last_delivered_at`, `acknowledged_at` |
| `ai_usage_events` | Append-only per-provider-attempt accounting | `id`, `user_id` FK, `conversation_id`/`message_id` FK (`SET NULL`), `provider_id`, `model`, `attempt_index`, `status`, token counts, `currency`, `cost_micros` |

Assistant message text is plaintext, like notes and chat. Prompts and context are composed at
request time and are not stored as extra history rows. Cost is recorded per attempt on
`ai_usage_events`; `ai_messages` keeps only token counts. Disabling the feature does not delete
existing rows.

## 5. Indexes

| Index | Table | Definition | Purpose |
| --- | --- | --- | --- |
| `idx_users_username` | `users` | `UNIQUE (lower(username))` | Case-insensitive login and uniqueness |
| `idx_notes_user_updated` | `notes` | `(user_id, updated_at DESC)` | Per-account note ordering |
| `idx_notes_updated_at` | `notes` | `(updated_at DESC)` | Legacy global ordering; retained |
| `idx_sessions_user` | `sessions` | `(user_id)` | Session cleanup when an account is disabled or reset |
| `idx_arisan_groups_user` | `arisan_groups` | `(user_id, created_at)` | Per-account group listing |
| `idx_vault_items_user_updated` | `vault_items` | `(user_id, updated_at DESC)` | Per-account item ordering |
| `idx_notes_archived` | `notes` | `(archived, pinned)` | Filtering |
| implicit unique | `tags` | `(name)` | Tag lookup and deduplication |
| `idx_note_tags_tag_id` | `note_tags` | `(tag_id)` | Tag → notes joins |
| `idx_sessions_expires_at` | `sessions` | `(expires_at)` | Expired-session cleanup |
| `idx_arisan_participants_group_name` | `arisan_participants` | `UNIQUE (group_id, lower(name))` | Per-group case-insensitive uniqueness |
| `idx_arisan_participants_group` | `arisan_participants` | `(group_id)` | Participant lookup |
| `idx_arisan_draws_group` | `arisan_draws` | `(group_id, drawn_at DESC)` | Draw history per group |
| `idx_vault_items_updated` | `vault_items` | `(updated_at DESC)` | Item ordering |
| `idx_vault_items_kind` | `vault_items` | `(kind, updated_at DESC)` | Kind tabs and filters |
| `idx_chat_conversations_direct_key` | `chat_conversations` | `UNIQUE (direct_key) WHERE direct_key IS NOT NULL` | Canonical direct get-or-create |
| `idx_chat_members_user` | `chat_conversation_members` | `(user_id, conversation_id)` | Caller's conversation list |
| `idx_chat_messages_conversation` | `chat_messages` | `(conversation_id, created_at, id)` | Paging and unread scans |
| `idx_chat_messages_sender` | `chat_messages` | `(sender_id, created_at DESC)` | Sender history |
| `idx_ai_agents_user` | `ai_agents` | `(user_id, archived_at)` | Active agent listing |
| `idx_ai_conversations_user` | `ai_conversations` | `(user_id, updated_at DESC)` | Newest-first conversation list |
| `idx_ai_messages_conversation` | `ai_messages` | `(conversation_id, created_at, id)` | Thread loading and paging |
| `idx_ai_reminders_due` | `ai_reminders` | `(user_id, status, due_at)` | Due-reminder scans |
| `idx_ai_usage_user_time` | `ai_usage_events` | `(user_id, created_at)` | Per-account usage report |
| `idx_ai_usage_provider_time` | `ai_usage_events` | `(provider_id, created_at)` | Per-provider usage report |

The legacy index `idx_arisan_participants_name` is dropped during migration when present.
There is no index on `arisan_draws.participant_id`.

## 6. Relationships and referential integrity

### Enforced

- `notes.user_id → users.id`, `arisan_groups.user_id → users.id`, and
  `vault_items.user_id → users.id` on fresh schemas (no cascade).
- `chat_conversations.created_by → users.id`; `chat_conversation_members.conversation_id →
  chat_conversations.id` with `ON DELETE CASCADE`; `chat_conversation_members.user_id →
  users.id`; `chat_messages.conversation_id → chat_conversations.id` with `ON DELETE CASCADE`;
  `chat_messages.sender_id → users.id`.
- `note_tags.note_id → notes.id` with `ON DELETE CASCADE`.
- `note_tags.tag_id → tags.id` with `ON DELETE CASCADE`.
- `ai_user_settings.user_id → users.id`; `ai_agents.user_id`, `ai_conversations.user_id`, and
  `ai_reminders.user_id → users.id`; `ai_conversations.agent_id` and `ai_reminders.agent_id →
  ai_agents.id` with `ON DELETE SET NULL`; `ai_messages.conversation_id → ai_conversations.id`
  with `ON DELETE CASCADE`.
- `ai_usage_events.user_id → users.id`; its `conversation_id` and `message_id` use
  `ON DELETE SET NULL` so accounting survives conversation deletion.
- Foreign keys are enabled at connection time with `PRAGMA foreign_keys=ON`.

Deleting a note removes its `note_tags` rows automatically. The application then deletes
`tags` rows that no longer have any `note_tags`.

Databases migrated by `ensure_identity` added `user_id` with `ALTER TABLE ... ADD COLUMN
user_id TEXT`, which cannot add a foreign key. Those columns are enforced by application
queries only.

### Logical only

- `arisan_participants.group_id → arisan_groups.id` is **not** a declared foreign key.
- `arisan_draws.group_id → arisan_groups.id` is **not** a declared foreign key.
- `arisan_draws.participant_id → arisan_participants.id` is **not** a declared foreign key.

Consequences:

- Group deletion explicitly deletes participants, draws, and the group in one transaction.
- Deleting a participant leaves draw history untouched; `participantName` keeps the display
  value and `participantId` may reference a missing row.
- Direct database writes can create orphaned participants or draws.
- There is no database-level guarantee that a draw's group and participant belong together.

### Other missing constraints

- No `CHECK` on `cadence`, `amount`, `race_duration_seconds`, booleans, or timestamp format.
- No uniqueness on `arisan_groups.name`.
- No constraint preventing multiple draws for the same group/cycle.
- Timestamps are `TEXT`; lexicographic comparison is used for expiry and due checks, so
  non-canonical formats written outside the application can break behavior.

## 7. Schema creation and migration

### Startup sequence

1. Ensure the parent directory exists for `sqlite://` URLs.
2. Open the pool with the settings in section 2.
3. Run `ensure_schema`:
   - Execute `CREATE TABLE IF NOT EXISTS` and `CREATE INDEX IF NOT EXISTS` statements one
     by one, outside a transaction.
   - Run `migrate_arisan_groups` in a transaction.
   - Run `migrate_chat_conversations`; a legacy direct-message table is rebuilt in one
     transaction, otherwise only indexes are ensured.
   - Run `migrate_ai_phase3` to add the agent/reminder columns introduced with Phase 3.
4. Run `ensure_identity` in a transaction:
   - Add `user_id` to `sessions`, `notes`, `arisan_groups`, and `vault_items` when missing.
   - Create the per-account indexes.
   - If `users` is empty, hash `AUTH_PASSWORD` with Argon2id and insert the owner from
     `AUTH_USERNAME`.
   - Backfill rows with `user_id IS NULL` to the owner, and sessions by matching
     `lower(sessions.username)` to `lower(users.username)`.
5. Require an owner account (`require_owner_account`) before serving; the `add-user` CLI can
   repair a database with accounts but no owner.
6. Load the vault key and start serving.

### `migrate_arisan_groups`

Runs on every startup and is idempotent:

1. Uses `PRAGMA table_info` to add missing columns with `ALTER TABLE`:
   - `arisan_participants.group_id` (nullable when added)
   - `arisan_draws.group_id` (nullable when added)
   - `arisan_groups.race_duration_seconds INTEGER NOT NULL DEFAULT 30`
   - `arisan_draws.prev_next_draw_at` (nullable)
2. Detects the legacy `arisan_settings` table via `sqlite_master`.
3. If legacy settings exist, or any participant/draw has `group_id IS NULL`, creates a group
   from the legacy row (or defaults: `"Arisan"`, amount 0, weekly, now + 7 days, cycle 1),
   assigns orphans to it, and drops `arisan_settings`.
4. Drops `idx_arisan_participants_name` if present.
5. Creates the per-group unique index and group/draw indexes.

### `migrate_chat_conversations`

Runs on every startup and is idempotent:

1. Uses `PRAGMA table_info` and `sqlite_master` to classify `chat_messages`.
2. If the table is absent, returns. If it already has `conversation_id`, ensures the two
   message indexes and returns.
3. If it has `recipient_id` but no `conversation_id`, rebuilds in one transaction:
   - Count old rows and create the final table under `chat_messages_new`.
   - For each distinct canonical sender/recipient pair, insert one `direct` conversation with
     `direct_key = min(id):max(id)`, creator = earliest sender, timestamps = earliest message.
   - Insert both membership rows. Each member's read cursor comes from the newest message
     **received** by that member with `read_at IS NOT NULL`.
   - Copy messages preserving id, sender, body, and `created_at`.
   - Verify the copied count equals the old count; on mismatch return an error and roll back.
   - Drop the old table, rename the new one, and create the indexes.
4. If neither shape exists, fails startup with a clear error.

The migration is forward-only and verified by `backend/tests/chat_migration.rs`. Back up the
SQLite file before deploying the version that first runs it.

### `migrate_ai_phase3`

Runs on every startup and is idempotent. Uses `PRAGMA table_info` in one transaction and adds,
when missing:

- `ai_agents.description TEXT NOT NULL DEFAULT ''`
- `ai_agents.enabled INTEGER NOT NULL DEFAULT 1`
- `ai_reminders.recurrence TEXT NOT NULL DEFAULT 'none'`
- `ai_reminders.last_delivered_at TEXT`
- `ai_reminders.acknowledged_at TEXT`

Fresh databases get the same columns from `CREATE TABLE IF NOT EXISTS`; the added columns use
defaults so existing rows stay valid. `ai_conversations.agent_id` and `ai_reminders.agent_id`
are declared `ON DELETE SET NULL`; because SQLite cannot add a foreign key to an existing table
without a rebuild, the agent archive handler also detaches rows explicitly in its transaction.

### `ensure_identity`

Runs on every startup and is idempotent:

1. Checks `PRAGMA table_info` and adds `user_id TEXT` to the four tables when absent.
2. Creates `idx_sessions_user`, `idx_notes_user_updated`, `idx_arisan_groups_user`, and
   `idx_vault_items_user_updated`.
3. Seeds the owner only when `users` is empty. Argon2 hashing runs inside the startup path;
   it is not a per-request cost.
4. Assigns legacy notes/arisan/vault rows to the owner and resolves session usernames.
   Sessions that cannot be resolved stay `NULL` and are rejected by the middleware.

The migration was verified against a copy of a legacy database: two notes, two arisan
groups, and two vault items were all assigned to the seeded owner, and the owner could log
in and read them.

### Implications for schema changes

- Editing `CREATE TABLE IF NOT EXISTS` text does **not** modify existing databases.
- New columns on existing tables need an explicit `column_exists` → `ALTER TABLE` block.
- Adding a `NOT NULL` column to a populated table needs a default or a backfill strategy.
- Fresh and migrated databases can differ in nullability (`group_id`).
- Schema creation is not atomic across all statements; an interrupted first run can leave a
  partial schema. The arisan migration itself is atomic.
- There is no down migration. The legacy `arisan_settings` table is dropped permanently.
- `vault_items` is additive and is created by `CREATE TABLE IF NOT EXISTS`; existing
  databases need no data backfill. See [features/vault.md](features/vault.md).
- Ownership columns on existing databases are nullable and lack a foreign key; use
  `user_id` filters in every new query rather than assuming the database enforces tenancy.

## 8. Data lifecycle

### Accounts

| Event | Database effect |
| --- | --- |
| First startup with an empty `users` table | Insert the owner seeded from `AUTH_USERNAME`/`AUTH_PASSWORD` |
| Owner creates an account | Insert `users` with `is_owner = 0` and an Argon2id hash |
| Login | Insert a session with `user_id`; update `last_seen_at` |
| Disable account | Set `disabled_at`; delete every session for that account |
| Enable account | Set `disabled_at = NULL` |
| Reset password | Replace `password_hash`; delete every session for that account |
| CLI `--make-owner` | Demote other owners, promote the target, clear `disabled_at`, backfill ownerless rows |
| Delete account | Not implemented; rows are retained |

### Notes and tags

| Operation | Database effect |
| --- | --- |
| Create note | Insert `notes`; for each normalized tag, upsert `tags` and insert `note_tags` |
| Update note | Update `notes` (including `updated_at`); if `tags` present, delete and re-insert `note_tags`, then remove orphan tags |
| Delete note | Delete `notes`; FK cascade removes `note_tags`; orphan tags deleted |
| Archive | Set `archived = 1`; note disappears from default lists and stats counts |

Note create/update and tag synchronization are **not** in one transaction. A failure during
tag work can leave the note saved with partial tags.

`tags` is a shared dictionary across accounts; `note_tags` still links each note only to its
own labels, and every tag query joins through the caller's notes.

### Arisan

| Operation | Database effect |
| --- | --- |
| Create group | Insert `arisan_groups` with defaults |
| Update settings | Update provided fields and `updated_at` |
| Add participant | Insert `arisan_participants` with `won_at = NULL` |
| Remove participant | Delete the participant row; draws remain |
| Draw | In a transaction: select an eligible participant, set `won_at`, insert `arisan_draws` with `cycle` and `prev_next_draw_at`, update `next_draw_at` |
| Reset latest draw | Delete the latest draw in the current cycle, clear the winner's `won_at`, restore `next_draw_at` from `prev_next_draw_at` |
| Reset cycle | Clear all `won_at`, increment `cycle`, keep history and schedule |
| Delete group | In a transaction: delete participants, draws, then the group |

### Sessions

| Event | Database effect |
| --- | --- |
| Login | Delete expired sessions, then insert a new row with `user_id` |
| Authenticated request | `SELECT` by token joined to `users`; expired, ownerless, or disabled sessions are deleted and `401` returned |
| Logout | Delete the presented token row |
| Disable/reset | Delete all sessions for the target account |
| Expiry | No background job; cleanup happens at login and when an expired token is presented |

### Chat

| Operation | Database effect |
| --- | --- |
| Create group | In one transaction: insert `chat_conversations` and one membership row per member |
| Start direct | `INSERT OR IGNORE` the canonical `direct_key`, then invite both memberships; unhide for the caller |
| Send | Insert `chat_messages` with a server-generated timestamp; membership is rechecked first |
| Open thread | No write; `SELECT` the latest page for the conversation. Opening a hidden direct conversation clears `hidden_at` |
| Mark read | Monotonic `UPDATE` of the caller's `last_read_*` cursor when the target is newer |
| Invite | Insert membership rows with the cursor at the latest message; update `updated_at` |
| Remove/leave | Delete the membership row; transfer `created_by` to the earliest remaining member if needed; delete the conversation when empty |
| Delete group | Creator only: delete `chat_conversations`; cascades remove members and messages |
| Hide direct | Set `hidden_at` and the latest message cursor for the caller only |
| SSE connect/disconnect | Update `users.last_seen_at` on the last disconnect; messages themselves are untouched |

### Vault items

| Event | Database effect |
| --- | --- |
| Create | Insert one row; `secret_enc` is encrypted before the insert |
| Update without `secret` | Update metadata only; ciphertext unchanged |
| Update with `secret` | Re-encrypt with a fresh nonce, then update the row |
| Delete | Remove the row permanently; no soft delete |
| Unlock/lock | No database write; state is in API memory keyed by session token |
| API restart | In-memory unlock state is lost; rows remain |

Losing the key file makes every `secret_enc` unreadable even though the rows and metadata
remain. There is no recovery path without a key backup.

## 9. Backup and restore

SQLite in WAL mode uses three files while running:

- `my-notes.db` — main database
- `my-notes.db-wal` — write-ahead log
- `my-notes.db-shm` — shared-memory index

### Recommended backup

Use SQLite's online backup or `VACUUM INTO` so the copy is consistent while the API is
running. For example, with the `sqlite3` CLI:

```bash
sqlite3 backend/data/my-notes.db ".backup 'backup/my-notes-2026-12-03.db'"
```

or:

```bash
sqlite3 backend/data/my-notes.db "VACUUM INTO 'backup/my-notes-2026-12-03.db'"
```

### File-copy backup

If copying files manually, stop the API first and copy the database together with `-wal` and
`-shm`, or copy only after a clean shutdown. Copying just the `.db` file while WAL has
uncheckpointed data can lose recent writes.

### Restore

1. Stop the API.
2. Replace `my-notes.db` with the backup.
3. Restore the matching `vault.key` from the same point in time. A different key makes all
   vault secrets unreadable.
4. Remove any stale `-wal`/`-shm` files that belong to the replaced database.
5. Start the API; `ensure_schema` runs and is idempotent.

### Security

The database contains personal notes, arisan data, chat messages, session tokens, and
encrypted vault secrets. Notes, arisan data, chat bodies, vault metadata, and session tokens
are **plaintext**. Only `vault_items.secret_enc` is encrypted. Protect backups with the same
care as the live file, restrict filesystem permissions, and never commit `backend/data/` or
backups to version control.

Back up `vault.key` **separately** from the database, with strict access control. A database
backup without the key cannot decrypt vault secrets; a key backup without the database cannot
restore them. If the key is missing while `vault_items` contains rows, the API refuses to
start rather than generating a new key.

## 10. Operational queries

Read-only examples for inspection:

```sql
-- counts
SELECT COUNT(*) AS notes FROM notes;
SELECT COUNT(*) AS vault_items FROM vault_items;
SELECT COUNT(*) AS chat_conversations FROM chat_conversations;
SELECT COUNT(*) AS chat_messages FROM chat_messages;
SELECT COUNT(*) AS sessions FROM sessions WHERE expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now');

-- unread chat messages per member and conversation
SELECT c.title, u.username, COUNT(m.id) AS unread
FROM chat_conversation_members cm
JOIN chat_conversations c ON c.id = cm.conversation_id
JOIN users u ON u.id = cm.user_id
LEFT JOIN chat_messages m
  ON m.conversation_id = cm.conversation_id
 AND m.sender_id <> cm.user_id
 AND (cm.last_read_created_at IS NULL
      OR m.created_at > cm.last_read_created_at
      OR (m.created_at = cm.last_read_created_at
          AND m.id > COALESCE(cm.last_read_message_id, '')))
GROUP BY cm.conversation_id, cm.user_id;

-- hidden direct conversations
SELECT conversation_id, user_id, hidden_at
FROM chat_conversation_members WHERE hidden_at IS NOT NULL;

-- arisan overview
SELECT g.name, g.cycle, COUNT(p.id) AS participants,
       SUM(CASE WHEN p.won_at IS NOT NULL THEN 1 ELSE 0 END) AS winners
FROM arisan_groups g
LEFT JOIN arisan_participants p ON p.group_id = g.id
GROUP BY g.id;

-- expired sessions
SELECT token, username, expires_at FROM sessions WHERE expires_at <= strftime('%Y-%m-%dT%H:%M:%fZ','now');
```

Do not run `DELETE`, `UPDATE`, or schema changes against a live database unless you have a
backup and understand the application-level invariants. See [Operations](operations.md).

## 11. Known gaps

- Arisan relationships lack foreign keys; integrity is enforced only by application code.
- No schema version table or migration history; migrations are ad-hoc and forward-only.
- Fresh and migrated schemas can differ in `group_id` nullability.
- Schema creation is not atomic.
- No `CHECK` constraints for enumerated or ranged values.
- Timestamps rely on canonical text formatting for comparison.
- Note/tag writes are not transactional.
- No index on `arisan_draws.participant_id`.
- Only `vault_items.secret_enc` is encrypted; vault titles, usernames, bank names, holder
  names, notes, and timestamps remain plaintext.
- Vault unlock state is in memory, so a multi-instance deployment would not share it.
- There is no key rotation command; changing the key requires re-encrypting every row.
- Vault items are isolated per account only at the application layer: every account's
  ciphertext uses the same vault key file. A database or key-file reader can decrypt all
  accounts' items, and an application bug that drops the `user_id` filter would cross the
  boundary. See [ADR-010](decisions.md#adr-010--per-account-data-with-a-shared-vault-key).
- No database-level guarantee of exactly one owner account.
- Accounts cannot be deleted, and there is no self-service password change yet.
- Chat bodies and group titles are plaintext and have no retention policy. Groups can be
  deleted by the creator; individual messages cannot be deleted or edited.
- Read-by is derived from member cursors, not stored per message; there is no audit trail of
  exactly when each reader opened a message.
- Presence is not persisted beyond `users.last_seen_at`; the online registry is in memory.
- Foreign keys do not cascade from `users`, but account deletion is not implemented.
