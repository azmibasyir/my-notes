# Project plan

| | |
| --- | --- |
| Status | Living document — plan, not as-built documentation |
| Audience | Owner, contributors, reviewers |
| Last updated | 2026-12-04 |
| Related | [Docs index](README.md) · [Architecture](architecture.md) · [Vault feature](features/vault.md) · [Chat feature](features/chat.md) · [Decisions](decisions.md) |

## 1. Purpose

This file records **what we intend to do next and in what order**. It is deliberately
separate from [Architecture](architecture.md), which describes what the system does today.
When the two disagree, the code and architecture document describe reality; this plan
describes intent.

The vault is implemented; the phases below are kept as a record of how it was delivered and
what remains.

## 2. Current state (2026-12-07)

Implemented and documented:

- Multi-account login with opaque cookie sessions (up to 90 days), Argon2id password hashes,
  and an owner-only account-management page/API/CLI.
- Per-account isolation for notes, arisan, and vault items; cross-account ids return `404`.
- Notes CRUD with autosave, tags, pin/archive, search, filters, colors, dark mode.
- Multi-group arisan with participants, schedules, draws, cycle reset, latest-draw reset.
- Duck-race animation with sound, sprites, reduced-motion handling.
- Encrypted vault ("Brankas") for credentials and bank accounts: XChaCha20-Poly1305,
  password-gated 15-minute unlock, copy/reveal UI.
- Direct and group chat on a unified conversation model: SSE delivery, online/offline
  presence, per-member unread/read cursors, read-by detail, member-managed groups, creator
  transfer, creator-only delete, and hide-for-self direct conversations.
- SvelteKit server-side `/api/*` proxy plus dedicated streaming proxies for chat SSE and AI
  SSE; client-only rendering.
- AI assistant behind `AI_ENABLED` and restricted to the **owner account** (all `/api/ai*`
  routes return `403` for members; `/ai*` redirects and navigation entries are owner-only):
  ordered multi-provider fallback for OpenAI- and Anthropic-protocol providers, streaming
  answers over SSE, persistent conversations, per-user request/token quota and usage cost, and
  the `/ai` UI (streaming, stop, retry, rename, delete, settings). Phase 3 adds agent presets
  with tagged conversations, in-app reminders with a due banner/sidebar badge and recurring
  occurrences, and an owner-only usage/cost panel on `/users`.
- HTTP integration tests (`backend/tests/api.rs`) against a temporary SQLite database for
  auth/sessions, owner-only account management, notes, direct/group chat + SSE, vault, and
  arisan; `backend/tests/ai.rs` covers the AI routes with stub providers, and
  `backend/tests/chat_migration.rs` covers the legacy message migration.
- Playwright E2E for auth, notes, the AI assistant, agent presets, and reminders
  (`frontend/e2e/`) on an isolated API, Vite, database, and fake AI provider; see
  [E2E tests](e2e.md).
- SQLite persistence with idempotent startup schema and legacy arisan/chat migrations.
- Documentation set under `docs/`.

Known gaps (not scheduled unless promoted):

- HTTP coverage focuses on the main account, notes, chat, vault, arisan, and the AI routes;
  edge cases such as malformed payloads and migration upgrades are still thin.
- Playwright covers auth, notes, the AI assistant, agent presets, and reminders; chat,
  arisan, vault, and account management have no E2E spec, and there is no CI.
- No pagination, CSRF token, MFA, or audit log; login throttling is in-memory and per IP.
- Notes, arisan, and chat data are unencrypted at rest; vault metadata is plaintext.
- Vault unlock state is process-local; no key rotation; no per-item reveal.
- One vault key is shared by all accounts; vault isolation is application-level.
- Accounts cannot be deleted; users cannot change their own password or profile.
- Chat presence is in-memory and per API process; individual messages have no edit/delete or
  retention UI, and there are no notifications or send throttle; chat has no end-to-end
  encryption. Group deletion exists, but there is no per-message audit trail.
- Arisan relationships lack database foreign keys.
- No global `+error.svelte`; some modal accessibility gaps.
- AI assistant has no conversation search, conversation-list agent filter, older-message
  pagination, markdown rendering, notification history, or editing a reminder's agent; see
  [AI assistant](features/ai-assistant.md).

### Next (proposed) — RBAC roles + limited anonymous guest

Design approved (see [RBAC + Guest initiative](initiatives/rbac-guest.md) and ADR-014):
four roles `owner`/`admin`/`member`/`guest` with per-route permissions enforced in the Rust
API, user management for owner + admin, AI owner-only, and an anonymous **guest** that can
use BagiBill only (opaque cookie token, bills stored in SQLite under `guest:<hash>`,
configurable bill limit default 5 and TTL default 30 days). Not implemented yet.

## 3. Guiding constraints

- Owner-controlled multi-account model with isolated per-account data (approved 2026-12-03);
  keep the architecture small.
- Rust API remains the security boundary; the frontend guard only routes screens.
- SQLite is the only persistent store; schema changes must be idempotent.
- Do not break existing notes or arisan data.
- No secrets, tokens, or real personal data in documentation, fixtures, or logs.
- Do not claim a feature is implemented until code, tests, and docs agree.
- Any feature that touches credentials requires an explicit security review.

## 4. Roadmap

### Phase A — Documentation baseline

**Status:** Done (2026-12-03)

Deliverables:

- `docs/README.md`, `architecture.md`, `api.md`, `database.md`, `frontend.md`,
  `operations.md`, `decisions.md`, `features/vault.md`.
- Root README links to the docs index.
- Link/anchor, endpoint, schema, and config verification completed.

Exit criteria: all links resolve, endpoints and schema match code, no secrets in docs.

### Phase B — Vault decisions

**Status:** Done (2026-12-03)

All planning questions were resolved before coding; see
[Decisions §5](decisions.md#5-resolved-points-and-deferrals) and ADR-007/ADR-008.

Outcomes:

1. XChaCha20-Poly1305 with a 24-byte nonce.
2. Item UUID bound as AEAD associated data.
3. The list returns decrypted secrets while unlocked; no per-item reveal endpoint.
4. Key file defaults to `backend/data/vault.key`, overridable via `VAULT_KEY_FILE`.
5. Metadata stays plaintext.
6. No key-check record; a wrong key surfaces as a `500` decryption failure.
7. Field limits and account-number rules are fixed in the API.
8. Fixed unlock window, refreshed on re-unlock.
9. A single API process is an accepted constraint.
10. Key rotation is deferred.

### Phase C — Vault backend

**Status:** Done (2026-12-03)

Delivered:

- `VAULT_KEY_FILE` and `VAULT_UNLOCK_MINUTES` in config, with validation.
- `vault.rs`: XChaCha20-Poly1305, versioned encoding, AAD binding, key load/create, in-memory
  unlock map, unit tests.
- `vault_items` table and indexes in `ensure_schema`.
- `403` and `423` error variants and a `no-store` middleware for `/api/vault*`.
- Routes: status, unlock, lock, list, create, update, delete.
- Unlock cleanup on logout and session loss.
- Startup failure when the key is missing but items exist.

Verification: `cargo test` passed 23 tests; API checks confirmed ciphertext at rest, key
permissions, restart behavior, and validation errors.

### Phase D — Vault frontend

**Status:** Done (2026-12-03)

Delivered:

- `/vault` page with locked gate, tabs, local search, item cards, add/edit modal, and delete
  confirmation.
- `CopyButton` with clipboard fallback and feedback; mask/reveal behavior.
- Unlock countdown, auto-lock, and "Kunci".
- Navigation entries in the sidebar and notes mobile header.
- `401` → login, `403` → inline error, `423` → return to the gate.
- Decrypted state cleared on lock.

Verification: `svelte-check` reported 0 errors and 0 warnings across 198 files; the
adapter-node build succeeded. Manual UI verification remains the only coverage.

### Phase E — Verification and rollout

**Status:** Done (2026-12-03)

- Crypto, API, and UI checks recorded in [Vault feature §14](features/vault.md#14-verification-performed).
- Key file confirmed gitignored and created with `0600` in a `0700` directory.
- Docs updated from **Proposed** to **Implemented**.
- Backup/restore with and without the key is documented in
  [Operations](operations.md#7-backup-and-restore); a live restore drill is still recommended
  before relying on the vault for real credentials.

### Phase F — Multi-account identity and per-account ownership

**Status:** Done (2026-12-03) — prerequisite for chat

Delivered:

- `users` table, Argon2id password hashing, and shared validation in `identity.rs`.
- `sessions.user_id`; `require_auth` joins accounts and rejects disabled ones.
- `AUTH_*` seeds the first owner only; later accounts are created by the owner or `add-user`.
- Owner-only `/api/users*` endpoints and `/users` UI (create, disable/enable, reset password).
- `user_id` on notes, arisan groups, and vault items; all queries scoped; 404 cross-account.
- In-place migration/backfill of legacy rows to the seeded owner.
- Vault unlock verifies the logged-in account's password while keeping one shared key
  (ADR-010).

Verification: `cargo test` (38 tests), clippy `-D warnings`, `svelte-check`, and
`npm run build` passed. API/CLI/migration-copy smoke tests covered owner and non-owner access,
isolation, session revocation, password reset, and a migrated database.

### Phase G — 1:1 chat and presence

**Status:** Done (2026-12-03); message model superseded by Phase I on 2026-12-04

Delivered:

- `chat_messages` table and indexes in `ensure_schema`; append-only, no conversation row.
- `chat.rs`: users, conversations, message paging (`before`/`after`), send, mark-read, and
  the SSE event stream.
- In-memory `ChatHub`: connection counting per account, online/offline broadcast, a bounded
  broadcast channel, `resync` on lag, 20-second keep-alive and session recheck.
- Protected routes `/api/chat/*`; `no-store` except the streaming endpoint, which uses
  `no-cache, no-transform`; `X-Accel-Buffering: no`.
- Frontend `/chat` page with two-pane/mobile layout, `?with=` deep link, optimistic send,
  unread badges, read receipts, presence, polling fallback, and navigation entries.
- Dedicated `/api/chat/events` SvelteKit proxy without the generic 15-second timeout.
- ADR-011.

Verification: `cargo test` (42 tests), clippy `-D warnings`, `svelte-check` (0 errors,
0 warnings), and `npm run build` passed. API smoke tests covered send/paging/read/isolation,
SSE `ready`/`message`/`presence`, and the built adapter-node SSE proxy. A two-browser manual
acceptance run is not recorded.

### Phase H — HTTP integration tests

**Status:** Done (2026-12-03)

Delivered:

- `backend/tests/api.rs` builds the real router with a temporary SQLite database, vault key,
  owner seed, and in-memory hub. Each test is isolated in its own temp directory.
- Helpers cover JSON requests, session cookies, login, and member creation.
- Nine tests: public health/401 guards, login -> me -> logout, owner account management and
  disabled-account login, per-account notes isolation, chat send/list/read/isolation,
  `before`/`after` paging, SSE `ready` + online presence + headers, vault unlock/lock and
  cross-account denial, and arisan group/draw/latest-reset scoping.
- `make test` runs the Rust suite; dev-dependencies are `tower`, `http-body-util`, and
  `tempfile`.

Verification: `cargo test` (42 unit + 9 integration), `cargo clippy --all-targets -D
warnings`, and `cargo fmt --check` pass.

### Phase I — Group chat on unified conversations

**Status:** Done (2026-12-04)

Delivered:

- `chat_conversations`, `chat_conversation_members`, and the rebuilt `chat_messages` schema;
  canonical partial-unique `direct_key`; `(created_at, id)` ordering.
- Idempotent `migrate_chat_conversations` and `backend/tests/chat_migration.rs`.
- Conversation REST API: create group, get-or-create direct, detail, rename, hide/delete,
  paged messages, send, read, invite, remove/leave.
- Membership authorization with non-member `404`; any member can rename/invite/remove; only
  the current creator can delete; creator transfer to the earliest-joined remaining member.
- Per-member read cursors and derived read-by; new members start at the latest message.
- Direct hide-for-self with automatic resurfacing on a new message.
- SSE audiences per conversation, `conversation_upsert`/`conversation_removed`, updated
  `message`/`read` payloads.
- Frontend conversation-keyed page, **Grup**/**Langsung** sections, new-chat modal, member
  panel, group sender names, read-by popover, direct hide confirmation.
- ADR-012 and ADR-013.

Verification: `cargo test` (44 unit + 13 integration + 1 migration), clippy `-D warnings`,
`cargo fmt --check`, `npm run check` (0 errors, 0 warnings), and `npm run build` pass. The
multi-browser acceptance run is still a manual checklist item.

## 5. Decision gates

**Resolved gate — multi-user chat (2026-12-03).** The owner approved: per-account data
isolation for notes, arisan, and vault; owner-only account creation (no public registration);
SSE + POST; and a per-account vault that shares one encryption key. The identity/prerequisite
work shipped as Phase F and is recorded in
[ADR-010](decisions.md#adr-010--per-account-data-with-a-shared-vault-key);
[ADR-001](decisions.md#adr-001--single-user-configured-by-environment-variables) is
superseded. Chat shipped as Phase G and is recorded in
[ADR-011](decisions.md#adr-011--sse--post-chat-with-in-memory-presence); see
[features/chat.md](features/chat.md).

**Resolved gate — group chat (2026-12-04).** The owner chose unified conversations,
member-managed groups (any member can rename/invite/remove; only the creator deletes),
standard v1 group features, and per-member read detail. Group chat shipped as Phase I and is
recorded in [ADR-012](decisions.md#adr-012--unified-conversations-for-direct-and-group-chat)
and [ADR-013](decisions.md#adr-013--per-member-read-cursors-and-derived-read-by).

The resolved vault decisions are recorded in
[Decisions §5](decisions.md#5-resolved-points-and-deferrals). Future vault changes that alter
the cipher, AAD, key handling, secret delivery, or unlock semantics should add a new ADR
rather than editing ADR-007/ADR-008.

## 6. Backlog (unscheduled)

Candidate improvements, not committed. Items that have been reviewed and given an id,
acceptance criteria, and a status live in the [improvements tracker](improvements.md); the list
below keeps older, unscoped ideas.

- Broader HTTP coverage: malformed payloads, pagination edges, migration/upgrade paths, and
  login-throttle behavior through the router.
- CI running `cargo test`, `cargo clippy`, `svelte-check`, and `playwright test`.
- Pagination or incremental loading for notes.
- Shared UI primitives (Button, Input, Toast) and a shared theme store.
- Global `+error.svelte`.
- Modal focus trapping, scroll locking, and Escape handling.
- Rate limiting and unlock attempt throttling (relevant to the vault).
- Vault key rotation tooling and a per-item reveal endpoint.
- Structured audit events for vault access (local only, no external service).
- Foreign keys for arisan participants/draws.
- Self-service password change/profile, and account deletion/export.
- Per-account vault keys (cryptographic isolation) and key rotation.
- Chat follow-ups: send throttle, message edit/deletion/retention, desktop notifications,
  typing indicator, group avatars/public invite links, conversation search, end-to-end
  encryption, and a multi-browser acceptance script ([feature](features/chat.md)).
- AI assistant follow-ups: T2 in-process reminder delivery, conversation search and agent
  filtering, older-message pagination in the UI, markdown rendering with sanitization, and
  provider circuit breaking. Phases 1–3 (backend, `/ai`, agents, reminders, owner usage) are
  implemented behind `AI_ENABLED`; see
  [features/ai-assistant.md](features/ai-assistant.md).

## 7. Out of scope

- Cross-account sharing, collaborative editing, organizations/teams, or owner views over
  member data. The approved model gives each account isolated notes, arisan, and vault items;
  cross-account access stays out of scope.
- External sync, cloud storage, or third-party secret services.
- Password generation, breach checking, or browser autofill integration.
- Mobile apps or a browser extension.
- Compliance claims (ISO 27001, OJK, SOC 2) without evidence and audit.

## 8. Related documents

- [Docs index](README.md)
- [Architecture](architecture.md)
- [API reference](api.md)
- [Database](database.md)
- [Frontend](frontend.md)
- [Operations](operations.md)
- [Decisions](decisions.md)
- [Vault feature](features/vault.md)
- [Chat feature](features/chat.md)
