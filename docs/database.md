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
    NOTES ||--o{ NOTE_TAGS : "has"
    TAGS ||--o{ NOTE_TAGS : "labeled by"
    ARISAN_GROUPS ||--o{ ARISAN_PARTICIPANTS : "logical"
    ARISAN_GROUPS ||--o{ ARISAN_DRAWS : "logical"

    NOTES {
        TEXT id PK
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
        TEXT created_at
        TEXT expires_at
    }
    ARISAN_GROUPS {
        TEXT id PK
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
```

Only `notes` ↔ `tags` through `note_tags` has enforced foreign keys. The arisan relationships
are logical and maintained by application code.

## 4. Tables

### 4.1 `notes`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 string |
| `title` | TEXT | `NOT NULL` | Fallback `"Tanpa judul"`; app truncates to 200 chars |
| `content` | TEXT | `NOT NULL DEFAULT ''` | App limit 100,000 chars |
| `color` | TEXT | `NOT NULL DEFAULT 'default'` | One of six app-validated values; no DB `CHECK` |
| `pinned` | INTEGER | `NOT NULL DEFAULT 0` | Boolean stored as 0/1 |
| `archived` | INTEGER | `NOT NULL DEFAULT 0` | Boolean stored as 0/1 |
| `created_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `updated_at` | TEXT | `NOT NULL` | Updated on every PATCH |

### 4.2 `tags`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | INTEGER | `PRIMARY KEY AUTOINCREMENT` | — |
| `name` | TEXT | `NOT NULL UNIQUE` | App normalizes to lowercase, max 24 chars |

### 4.3 `note_tags`

| Column | Type | Constraints |
| --- | --- | --- |
| `note_id` | TEXT | `NOT NULL REFERENCES notes(id) ON DELETE CASCADE` |
| `tag_id` | INTEGER | `NOT NULL REFERENCES tags(id) ON DELETE CASCADE` |
| — | — | `PRIMARY KEY (note_id, tag_id)` |

### 4.4 `sessions`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `token` | TEXT | `PRIMARY KEY` | 64 lowercase hex characters from two UUIDs |
| `username` | TEXT | `NOT NULL` | Snapshot of `AUTH_USERNAME` at login; not checked again |
| `created_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `expires_at` | TEXT | `NOT NULL` | Compared lexicographically against the current time |

There is no users table and no foreign key to one.

### 4.5 `arisan_groups`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 |
| `name` | TEXT | `NOT NULL` | Not unique; max 80 chars enforced by app |
| `amount` | INTEGER | `NOT NULL DEFAULT 0` | App range `0..=1,000,000,000` |
| `cadence` | TEXT | `NOT NULL DEFAULT 'weekly'` | `weekly`, `biweekly`, `monthly`; no DB `CHECK` |
| `next_draw_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `cycle` | INTEGER | `NOT NULL DEFAULT 1` | Incremented by cycle reset |
| `race_duration_seconds` | INTEGER | `NOT NULL DEFAULT 30` | App range 5–120; client animation only |
| `created_at` | TEXT | `NOT NULL` | — |
| `updated_at` | TEXT | `NOT NULL` | — |

### 4.6 `arisan_participants`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 |
| `group_id` | TEXT | `NOT NULL` on fresh schema; nullable on migrated legacy schema | No FK |
| `name` | TEXT | `NOT NULL` | 1–60 chars; unique per group via index |
| `created_at` | TEXT | `NOT NULL` | — |
| `won_at` | TEXT | nullable | `NULL` means still eligible in this cycle |

### 4.7 `arisan_draws`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4 |
| `group_id` | TEXT | `NOT NULL` on fresh schema; nullable on migrated legacy schema | No FK |
| `participant_id` | TEXT | `NOT NULL` | No FK; can dangle if the participant is deleted |
| `participant_name` | TEXT | `NOT NULL` | Denormalized snapshot preserved after participant deletion |
| `drawn_at` | TEXT | `NOT NULL` | UTC RFC 3339 milliseconds |
| `cycle` | INTEGER | `NOT NULL` | Cycle active when the draw happened |
| `prev_next_draw_at` | TEXT | nullable | Scheduled date consumed by this draw; used by latest-draw reset |

### 4.8 `vault_items`

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | TEXT | `PRIMARY KEY` | UUID v4; also bound as AEAD associated data |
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

## 5. Indexes

| Index | Table | Definition | Purpose |
| --- | --- | --- | --- |
| `idx_notes_updated_at` | `notes` | `(updated_at DESC)` | Note ordering |
| `idx_notes_archived` | `notes` | `(archived, pinned)` | Filtering |
| implicit unique | `tags` | `(name)` | Tag lookup and deduplication |
| `idx_note_tags_tag_id` | `note_tags` | `(tag_id)` | Tag → notes joins |
| `idx_sessions_expires_at` | `sessions` | `(expires_at)` | Expired-session cleanup |
| `idx_arisan_participants_group_name` | `arisan_participants` | `UNIQUE (group_id, lower(name))` | Per-group case-insensitive uniqueness |
| `idx_arisan_participants_group` | `arisan_participants` | `(group_id)` | Participant lookup |
| `idx_arisan_draws_group` | `arisan_draws` | `(group_id, drawn_at DESC)` | Draw history per group |
| `idx_vault_items_updated` | `vault_items` | `(updated_at DESC)` | Item ordering |
| `idx_vault_items_kind` | `vault_items` | `(kind, updated_at DESC)` | Kind tabs and filters |

The legacy index `idx_arisan_participants_name` is dropped during migration when present.
There is no index on `arisan_draws.participant_id`.

## 6. Relationships and referential integrity

### Enforced

- `note_tags.note_id → notes.id` with `ON DELETE CASCADE`.
- `note_tags.tag_id → tags.id` with `ON DELETE CASCADE`.
- Foreign keys are enabled at connection time with `PRAGMA foreign_keys=ON`.

Deleting a note removes its `note_tags` rows automatically. The application then deletes
`tags` rows that no longer have any `note_tags`.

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
4. Start serving.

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

## 8. Data lifecycle

### Notes and tags

| Operation | Database effect |
| --- | --- |
| Create note | Insert `notes`; for each normalized tag, upsert `tags` and insert `note_tags` |
| Update note | Update `notes` (including `updated_at`); if `tags` present, delete and re-insert `note_tags`, then remove orphan tags |
| Delete note | Delete `notes`; FK cascade removes `note_tags`; orphan tags deleted |
| Archive | Set `archived = 1`; note disappears from default lists and stats counts |

Note create/update and tag synchronization are **not** in one transaction. A failure during
tag work can leave the note saved with partial tags.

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
| Login | Delete expired sessions, then insert a new row |
| Authenticated request | `SELECT` by token; expired rows are deleted and `401` returned |
| Logout | Delete the presented token row |
| Expiry | No background job; cleanup happens at login and when an expired token is presented |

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

The database contains personal notes, arisan data, session tokens, and encrypted vault
secrets. Notes, arisan data, vault metadata, and session tokens are **plaintext**. Only
`vault_items.secret_enc` is encrypted. Protect backups with the same care as the live file,
restrict filesystem permissions, and never commit `backend/data/` or backups to version
control.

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
SELECT COUNT(*) AS sessions FROM sessions WHERE expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now');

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
