# Architecture decisions

| | |
| --- | --- |
| Status | Accepted decisions (all implemented) |
| Audience | Contributors, reviewers |
| Last verified | 2026-12-04 |
| Related | [Architecture](architecture.md) · [Vault feature](features/vault.md) |

## 1. Purpose and format

This is a lightweight ADR log. Each entry records a decision that shaped the system, the
context that forced it, and the consequences. Accepted entries describe the current code.
There are no open proposals at present; deferred ideas are listed in section 5.

Rules:

- Do not rewrite an accepted ADR. Supersede it with a new one and link both.
- Record decisions here only when they are not obvious from the code.
- Keep entries short. Details belong in the linked documents.

## 2. Index

| ID | Title | Status |
| --- | --- | --- |
| ADR-001 | Single user configured by environment variables | Superseded by ADR-010 |
| ADR-002 | Opaque server-side sessions in a cookie | Accepted |
| ADR-003 | SQLite with idempotent startup schema | Accepted |
| ADR-004 | SvelteKit server proxy and client-only rendering | Accepted |
| ADR-005 | Server decides the draw; client animates it | Accepted |
| ADR-006 | Tailwind v4 with class-based dark mode | Accepted |
| ADR-007 | Encryption at rest for vault secrets | Accepted |
| ADR-008 | Re-authentication and a short vault unlock window | Accepted |
| ADR-009 | Login throttling plus optional Turnstile | Accepted |
| ADR-010 | Per-account data with a shared vault key | Accepted |
| ADR-011 | SSE + POST chat with in-memory presence | Accepted; message model superseded by ADR-012/013 |
| ADR-012 | Unified conversations for direct and group chat | Accepted |
| ADR-013 | Per-member read cursors and derived read-by | Accepted |
| ADR-014 | RBAC roles and limited anonymous guest for BagiBill | Proposed |

## 3. Accepted decisions

### ADR-001 — Single user configured by environment variables

**Status:** Superseded by ADR-010 · **Recorded:** 2026-12-03

**Context.** The app is a personal notes tool for one person. A user table, registration,
password reset, and roles would add schema, UI, and operational surface with no benefit for
the intended deployment.

**Decision.** Read one username and password from `AUTH_USERNAME` and `AUTH_PASSWORD`.
Compare during login only. There is no users table, no registration, and no per-resource
ownership. `sessions.username` stores a snapshot of the configured username.

**Consequences.**

- Minimal auth surface and no credential storage in the database.
- Credentials rotate by editing the environment and restarting; existing sessions survive
  until expiry because the middleware does not re-check credentials.
- No multi-user, sharing, roles, MFA, or password reset.
- Login comparison is plaintext with constant-time-ish comparison; the environment is the
  trust boundary.

### ADR-002 — Opaque server-side sessions in a cookie

**Status:** Accepted · **Recorded:** 2026-12-03

**Context.** A single-user app needs a login that can last up to 90 days. JWT-style stateless
tokens would require signing keys and make revocation harder.

**Decision.** Generate a random 64-character token, store it in `sessions` with username and
expiry, and send it in an `HttpOnly`, `SameSite=Lax` cookie named `my_notes_session`.
"Remember" adds `Max-Age`; the server-side expiry is always enforced. Logout deletes the row.

**Consequences.**

- Logout and expiry are immediate on the server; no signing key to manage.
- Every protected request performs a session lookup.
- Sessions are bearer tokens; anyone with database access can read them.
- Expired rows are cleaned up at login and when presented; there is no background job.
- ADR-010 later added `user_id`; the middleware now also rejects sessions whose account is
  missing, ownerless, or disabled, and disables/resets revoke sessions.

### ADR-003 — SQLite with idempotent startup schema

**Status:** Accepted · **Recorded:** 2026-12-03

**Context.** The app is single-user and low-write. A separate database server would add
deployment complexity. The project needed to evolve the arisan schema from one global setting
to multiple groups without introducing a migration framework.

**Decision.** Use one SQLite file with WAL, `foreign_keys=ON`, `busy_timeout=5s`, and a pool
of 5. Create tables and indexes with `CREATE ... IF NOT EXISTS` at startup. Evolve existing
tables with `PRAGMA table_info` checks and `ALTER TABLE` inside a transaction. There is no
`schema_migrations` table.

**Consequences.**

- Zero external services; the file can be backed up with SQLite tooling.
- Schema changes require hand-written, idempotent migration code.
- Fresh and migrated databases can differ (for example `group_id` nullability).
- Schema creation is not atomic across statements; the arisan migration is atomic.
- No down migrations; recovery from a bad migration is restore-from-backup.
- WAL allows concurrent readers but only one writer.

### ADR-004 — SvelteKit server proxy and client-only rendering

**Status:** Accepted · **Recorded:** 2026-12-03

**Context.** The API and the web app can run on different ports. Cookies must be first-party,
and the browser should not need to know the API location. The app is interactive and
personal, so server-rendering the notes adds little.

**Decision.** Disable SSR and prerendering. The browser calls same-origin `/api/*`. A
SvelteKit `+server.ts` route proxies those requests server-side to `API_URL`, forwarding
cookies and multiple `Set-Cookie` headers. The Rust API remains the security boundary; the
layout guard only chooses which screen to show.

**Consequences.**

- One browser origin, first-party cookies, no browser CORS or credential configuration.
- `API_URL` stays server-side and never enters the client bundle.
- The initial shell is blank until JS runs; unauthenticated users can briefly see it.
- The proxy adds a hop and a 15-second timeout; API failures surface as `502`.
- The proxy must keep forwarding cookies and headers correctly when routes change.

### ADR-005 — Server decides the draw; client animates it

**Status:** Accepted · **Recorded:** 2026-12-03

**Context.** The duck race is a presentation of a draw. Letting the animation decide the
winner would make the result depend on rendering, timing, and client state, and would risk
inconsistent results across devices.

**Decision.** `POST /api/arisan/{id}/draw` selects and persists the winner in SQLite and
returns the updated state. The client animates toward that known winner. Skipping or
reduced-motion jumps to the same result. `raceDurationSeconds` is stored per group but used
only for animation timing.

**Consequences.**

- Results are authoritative, reproducible, and survive a refresh.
- The animation is cosmetic; bugs in it cannot change who won.
- The draw is immediate on the server; the configured duration does not delay the API.
- Winner selection uses SQLite `ORDER BY RANDOM()`, which is not cryptographically secure.

### ADR-006 — Tailwind v4 with class-based dark mode

**Status:** Accepted · **Recorded:** 2026-12-03

**Context.** The UI is utility-first and needs a theme toggle independent of the OS setting,
without a flash of the wrong theme on load.

**Decision.** Use Tailwind v4 through `@tailwindcss/vite`, with no `tailwind.config.js`.
Declare the dark variant with `@custom-variant dark (&:where(.dark, .dark *))`. Apply the
saved `dark` class to `<html>` in a pre-paint inline script in `app.html`, defaulting to
`prefers-color-scheme`. Store the choice in `my-notes-theme`.

**Consequences.**

- One styling system with no config file to maintain.
- No theme flash on reload.
- Theme toggling logic is duplicated in pages; there is no shared theme store.
- Class strings used dynamically must remain statically discoverable (see `colors.ts`).

### ADR-009 — Login throttling plus optional Turnstile

**Status:** Accepted · **Recorded:** 2026-12-03 · **Implemented:** yes

**Context.** The login endpoint compared credentials in constant time and added a 350 ms
failure delay, but nothing stopped an attacker from trying passwords indefinitely. The app is
often deployed on a small VPS or home connection, where a brute-force attempt is plausible.

**Decision.** Two independent layers:

1. An in-memory limiter keyed by client IP: 5 failed credentials within 15 minutes block the
   key for 15 minutes. Blocked requests return `429` with `Retry-After`; a successful login
   clears the counter. The key is the first hop of `X-Forwarded-For`, which the SvelteKit
   proxy overwrites using `getClientAddress()` so browsers cannot choose their own bucket.
2. Optional Cloudflare Turnstile. When both keys are configured, the login page renders a
   widget (site key fetched from `GET /api/auth/config`) and the API verifies each single-use
   token against siteverify, checking `action=login` and an optional pinned hostname. Missing
   or invalid tokens are rejected before the credential comparison; siteverify outages fail
   closed.

**Consequences.**

- Turnstile is opt-in and needs no frontend rebuild; leaving the keys empty keeps local
  development simple.
- The limiter needs an accurate client address. Behind Nginx or a Cloudflare Tunnel,
  adapter-node must be configured with `ADDRESS_HEADER`/`XFF_DEPTH`/`CF-Connecting-IP`, or all
  users share one bucket.
- Limiter state is process-local and resets on restart; it does not protect multiple replicas
  and is not persisted.
- Vault unlock is outside both layers; it still relies on the 350 ms delay.
- A successful login from an allowed IP clears failures for that IP, so shared NAT addresses
  can help each other through the window.

### ADR-010 — Per-account data with a shared vault key

**Status:** Accepted · **Recorded:** 2026-12-03 · **Implemented:** yes · Supersedes ADR-001

**Context.** Notes, arisan, and vault data originally belonged to the single environment
configured user. The app now needs several accounts on one instance, with each account's data
private, but without turning into a multi-tenant SaaS. A future chat feature also needs
stable user identities. A fully separate vault key per account would require key storage per
account and a migration of existing encrypted rows.

**Decision.**

1. Accounts live in a `users` table with a unique, lower-cased `username`, Argon2id
   `password_hash`, `is_owner`, and `disabled_at`. `AUTH_USERNAME` / `AUTH_PASSWORD` only
   seed the first owner when the table is empty.
2. Only the owner can create, disable, enable, or reset accounts (`/api/users*`, plus the
   `add-user` CLI for recovery). There is no public registration and no account deletion.
3. `sessions.user_id`, `notes.user_id`, `arisan_groups.user_id`, and `vault_items.user_id`
   scope every query. Cross-account ids return `404`, not `403`. `tags` stays a shared
   dictionary but is always joined through the caller's notes.
4. The vault keeps one shared key file. Each account unlocks with its own login password, and
   rows are filtered by `user_id`, but all secret values are encrypted with the same key.

**Consequences.**

- One instance can host a household or small team without cross-account data leakage through
  the API.
- Existing single-user databases migrate in place: the seeded owner receives all rows with a
  null `user_id`, and sessions are reattached by username.
- Vault isolation is application-level. Someone with both the database and the key file can
  decrypt every account's secrets; per-account keys are deferred.
- The owner is a trusted administrator: it can see account metadata and reset passwords, but
  not other accounts' notes, arisan data, or vault items through the API.
- Disabling or resetting an account revokes its sessions; deleting accounts is not
  implemented.
- The schema does not enforce a single owner row; the CLI maintains that convention.

### ADR-011 — SSE + POST chat with in-memory presence

**Status:** Accepted · **Recorded:** 2026-12-03 · **Implemented:** yes

> **Model superseded 2026-12-04.** Item 2 below (direct messages with no conversation table)
> was replaced by [ADR-012](#adr-012--unified-conversations-for-direct-and-group-chat) and
> [ADR-013](#adr-013--per-member-read-cursors-and-derived-read-by). The transport, presence,
> fan-out, keep-alive, and proxy decisions remain in force.

**Context.** Accounts need to message each other and see who is online. WebSockets add a
second protocol, connection upgrade handling, and proxy configuration; the existing stack
already has an HTTP API and a SvelteKit proxy. Chat volume is small (a household or small
team), and SQLite is already the only store. Presence does not need to survive a restart.

**Decision.**

1. **Transport.** Server-to-client delivery uses Server-Sent Events on
   `GET /api/chat/events`; client-to-server sending uses ordinary authenticated
   `POST /api/chat/messages`. There is no WebSocket and no separate database.
2. **Model.** Messages are append-only rows in `chat_messages` (`sender_id`, `recipient_id`,
   `body`, `created_at`, `read_at`). There is no conversations table: a conversation is the
   pair of accounts, and unread is `read_at IS NULL`. Paging uses `before`/`after` cursors on
   `(created_at, id)`.
3. **Presence.** `ChatHub` keeps a `Mutex<HashMap<user_id, connection_count>>` in the API
   process. The first connection broadcasts online; the last disconnect writes
   `users.last_seen_at` and broadcasts offline. Presence is per process and resets on restart.
4. **Fan-out.** A bounded `tokio::sync::broadcast` channel (capacity 256) carries events with
   an audience (`All` or specific accounts). A lagged subscriber receives a `resync` event
   instead of a replay; the client refetches conversations and the open thread. There is no
   `Last-Event-ID` replay — the database remains the source of truth.
5. **Liveness.** The stream sends a keep-alive comment every 20 seconds and rechecks the
   session at the same interval; an invalid session emits `unauthorized` and closes. Responses
   set `Cache-Control: no-cache, no-transform` and `X-Accel-Buffering: no`.
6. **Frontend proxy.** `/api/chat/events` has a dedicated SvelteKit proxy route that streams
   without a timeout. The generic `/api/[...path]` proxy aborts at 15 seconds and buffers
   JSON, so it cannot carry the stream.
7. **Client behavior.** Sending is optimistic and reconciled by message id. When the stream is
   unavailable the page falls back to 15-second polling. Read receipts are debounced.
8. **Storage security.** Messages are plaintext at rest in the SQLite database; end-to-end
   encryption is deferred. This is stated in the UI and operations docs.

**Consequences.**

- No new infrastructure or protocol upgrade; the same cookie session and error model apply.
- The API must stay a single process for presence to be coherent. Multiple replicas would
  need a shared pub/sub layer and a shared presence store.
- Delivery is best-effort: a disconnected client misses broadcasts and catches up from the
  database with `after` cursors. Messages are never lost once committed.
- Write paths are simple and testable; there is no typing indicator, push notification,
  delivery queue, or send throttle in v1.
- Streaming through a reverse proxy requires buffering off and a read timeout above the
  20-second keep-alive; documented in [Operations §5.6](operations.md#56-chat-sse-through-a-reverse-proxy).

### ADR-012 — Unified conversations for direct and group chat

**Status:** Accepted · **Recorded:** 2026-12-04 · **Implemented:** yes

**Context.** Chat was direct-only: `chat_messages` stored `sender_id` and `recipient_id`, a
conversation was the pair of accounts, and unread state was a nullable `read_at` per message.
Adding groups would either duplicate authorization, paging, presence, and delivery logic for a
second message shape or force a later migration. Direct and group chat have the same core
needs, so one model is simpler in code and in the database.

**Decision.**

1. **Three tables.** `chat_conversations` (kind, title, canonical `direct_key`, creator),
   `chat_conversation_members` (membership, read and hide cursors), and `chat_messages`
   (`conversation_id`, `sender_id`, body, timestamp). Messages are append-only.
2. **Canonical direct key.** A direct conversation stores `direct_key = min(a, b) + ":" +
   max(a, b)` under a partial unique index. `POST /conversations/direct` is get-or-create and
   race-safe; there is at most one direct conversation per pair.
3. **Membership is authorization.** Every conversation route requires the caller to be a
   current member; non-members receive `404`. SSE audiences are the member ids read at the
   time of the action.
4. **Member-managed groups.** Any account can create a group. Any member can rename, invite,
   and remove another member. Any member can leave. Only the current creator can delete the
   group. If the creator leaves or is removed, ownership transfers to the earliest-joined
   remaining member; if nobody remains, the conversation is deleted.
5. **New members see history without old unread.** Their cursor is initialized to the latest
   message.
6. **Direct hide is per caller.** `DELETE` on a direct conversation stores a hide timestamp
   and cursor for the caller; the other participant keeps the conversation. A newer message
   makes it reappear, and start/detail clear the hidden state.
7. **Legacy migration.** `migrate_chat_conversations` rebuilds old direct messages into the
   new tables in one transaction, preserving ids/timestamps and deriving cursors from
   `read_at`, with a row-count check. Migration is forward-only.

**Consequences.**

- One paging, unread, presence, and SSE implementation serves both kinds.
- A group has at most 50 members; group messages fan out to all members.
- Removing a member is powerful: any member can do it. The creator-only delete rule and
  ownership transfer are the safeguards against an orphaned group.
- Direct deletion is not global deletion; each participant can remove the conversation from
  their own list while the other keeps it.
- Every deployment that migrates direct messages must back up SQLite first and deploy the
  backend and frontend together.

### ADR-013 — Per-member read cursors and derived read-by

**Status:** Accepted · **Recorded:** 2026-12-04 · **Implemented:** yes

**Context.** Group chat needs unread counts per member and "who has read this message". A
per-message `read_at` column works for exactly two participants but grows into a read-receipt
row per member per message for groups.

**Decision.**

1. Store one cursor per membership: `last_read_message_id`, `last_read_created_at`, and
   `last_read_at`. A message is read by that member when
   `(message.created_at, message.id) <= (last_read_created_at, last_read_message_id)`.
2. Read updates are monotonic. A stale cursor returns `204` without writing or broadcasting.
3. Unread counts are a query over messages after the caller's cursor, excluding the caller's
   own messages.
4. Read-by is derived in the client from `ConversationDetail.members`; there is no read-row
   table and no per-message fan-out.
5. Inviting a member initializes the cursor to the latest message so history is visible but
   not unread.

**Consequences.**

- Storage stays proportional to membership, not to messages × members.
- The cursor must always be compared as a tuple; using only the UUID or only the timestamp can
  misorder messages written in the same millisecond.
- Read-by is "has read at least up to this position", not an immutable per-message receipt. A
  member who reads a later message is correctly treated as having read earlier ones.
- Changing the cursor scheme later requires a data migration; the `(created_at, id)` ordering
  is part of the API contract.

### ADR-014 — RBAC roles and limited anonymous guest for BagiBill

**Status:** Proposed · **Recorded:** 2026-12-21 · **Related:** [RBAC + Guest initiative](initiatives/rbac-guest.md)

**Context.** Only an `is_owner` bit exists (owner vs member). Anonymous visitors should be
able to split a bill without an account, with bounded storage, and user management should be
delegatable beyond the single owner.

**Decision.** Four fixed roles: `owner`, `admin`, `member`, `guest` (`users.role`, `roles`,
`role_permissions`). Enforce per-route permissions in the Rust API via
`require_permission(perm)`; owner always passes. A **guest** is a request without a session
cookie on BagiBill routes only: the API issues an opaque `my_notes_guest` HttpOnly cookie
token, stores only its SHA-256 in a `guests` table, and scopes bills as
`user_id = "guest:<hash>"`. Guest bill count is limited by `BILLSPLIT_GUEST_MAX_BILLS`
(default 5, `0` = unlimited), with optional expiry `BILLSPLIT_GUEST_TTL_DAYS` (default 30).
Guest data lives in SQLite, not in the cookie. AI stays owner-only; user management is
owner + admin (admin cannot modify owners); kontrakan is not available to guests.

**Consequences.**

- Guest bills are ordinary rows in `billsplit_bills` (the `users` FK is dropped for
  `user_id`); public share links keep working.
- Logging in as a user does not migrate guest bills in v1.
- The `invoice`/`kontrakan` Go proxies enforce `invoice`/`kontrakan` permissions before
  forwarding.


## 4. Vault decisions

### ADR-007 — Encrypt vault secrets at rest

**Status:** Accepted · **Recorded:** 2026-12-03 · **Implemented:** yes

**Context.** The vault stores passwords and bank account numbers. The database and its
backups are plaintext, so filesystem access would otherwise expose every secret.

**Decision.** Encrypt each secret with **XChaCha20-Poly1305** using a 32-byte key in a
separate file. Use a fresh 24-byte random nonce per encryption and the item's UUID as AEAD
associated data, so a ciphertext cannot be moved to another item. Store
`v1.<base64(nonce || ciphertext || tag)>`. The key file is `VAULT_KEY_FILE`
(default `data/vault.key`), created with `0600` on first startup only if `vault_items` is
empty; a missing key with existing rows is a startup error. Keep metadata (title, username,
bank name, holder name, notes, timestamps) in plaintext. Decrypt only in the API process.
There is no key-check row: a wrong key surfaces as a decryption failure (`500`).

**Consequences.**

- Database or backup theft alone does not reveal secrets; the key file is also required.
- Key loss means permanent loss of vault contents; back up the key separately and securely.
- No key rotation in v1; rotating would require re-encrypting every row.
- Plaintext metadata is searchable and renderable while locked, but reveals what is stored.
- The threat model excludes a compromised running host or process memory.
- The database alone can be inspected without exposing secrets, but the key file must never
  be committed or served.

### ADR-008 — Require re-authentication and a short unlock window

**Status:** Accepted · **Recorded:** 2026-12-03 · **Implemented:** yes

**Context.** A 90-day session cookie means a stolen laptop or an unlocked browser could reach
the vault without knowing the login password.

**Decision.** Vault secrets are locked by default. Unlocking requires the login password,
verified against the account's Argon2id hash (ADR-010) with a ~350 ms failure delay. The API
keeps an in-memory map of
`session token → expires_at`, fixed at `VAULT_UNLOCK_MINUTES` (default 15, allowed 1–60) and
refreshed on each unlock. Lock on explicit lock, logout, session expiry, unlock expiry, and
API restart. Return `423` while locked, `403` for a wrong unlock password, and
`Cache-Control: no-store` on all vault responses. `GET /api/vault` returns decrypted secrets
only while unlocked.

**Consequences.**

- A stolen session cookie alone does not expose vault contents; the password is also needed.
- The unlock state and decrypted values live in process memory; a host compromise or memory
  dump can expose them.
- The API must run as a single process; replicas would not share unlock state.
- Users pay an extra password prompt per unlock window.
- Restart forces re-unlock, which is acceptable for a personal app.
- Any page holding the decrypted list in memory keeps it until reload or lock.

## 5. Resolved points and deferrals

These were open during planning and are now decided. They are recorded so the choices are not
mistaken for accidents.

| Topic | Decision |
| --- | --- |
| Cipher mode | XChaCha20-Poly1305 with a 24-byte random nonce (larger nonce safety margin than 12-byte ChaCha20). |
| Secret delivery | `GET /api/vault` returns decrypted secrets while unlocked; there is no per-item reveal endpoint. |
| Key location | Default `backend/data/vault.key`, overridable with `VAULT_KEY_FILE`; operators are told to back it up separately. |
| Metadata | Titles, usernames, bank/holder names, and notes stay plaintext for list rendering and search. |
| Key validation | No key-check record; a wrong key produces `500` on decryption. |
| Field rules | Title required (≤120); credential username optional (≤200); account bank (≤80) and holder (≤120) required; secret ≤500, account numbers normalized to 4–32 digits; notes ≤2,000. |
| Search | The API supports `q` over plaintext metadata plus notes; the current page filters the loaded list client-side. |
| Multi-instance | A single API process is an accepted constraint for in-memory unlock state. |

Deferred, not in v1:

- Key rotation or re-encryption tooling.
- Encrypting metadata or hiding item counts while locked.
- Per-item secret reveal, pagination, export/import, or clipboard auto-clear.
- Sharing unlock state across replicas.
- Importing existing plaintext notes into the vault.

## 6. Related documents

- [Architecture](architecture.md)
- [API reference](api.md)
- [Database](database.md)
- [Frontend](frontend.md)
- [Vault feature](features/vault.md)
- [Chat feature](features/chat.md)
