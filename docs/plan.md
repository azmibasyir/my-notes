# Project plan

| | |
| --- | --- |
| Status | Living document — plan, not as-built documentation |
| Audience | Owner, contributors, reviewers |
| Last updated | 2026-12-03 |
| Related | [Docs index](README.md) · [Architecture](architecture.md) · [Vault feature](features/vault.md) · [Decisions](decisions.md) |

## 1. Purpose

This file records **what we intend to do next and in what order**. It is deliberately
separate from [Architecture](architecture.md), which describes what the system does today.
When the two disagree, the code and architecture document describe reality; this plan
describes intent.

The vault is implemented; the phases below are kept as a record of how it was delivered and
what remains.

## 2. Current state (2026-12-03)

Implemented and documented:

- Single-user login with opaque cookie sessions (up to 90 days).
- Notes CRUD with autosave, tags, pin/archive, search, filters, colors, dark mode.
- Multi-group arisan with participants, schedules, draws, cycle reset, latest-draw reset.
- Duck-race animation with sound, sprites, reduced-motion handling.
- Encrypted vault ("Brankas") for credentials and bank accounts: XChaCha20-Poly1305,
  password-gated 15-minute unlock, copy/reveal UI.
- SvelteKit server-side `/api/*` proxy; client-only rendering.
- SQLite persistence with idempotent startup schema and legacy arisan migration.
- Documentation set under `docs/`.

Known gaps (not scheduled unless promoted):

- No HTTP/integration tests for the Rust handlers.
- No frontend test suite beyond `svelte-check`; no CI.
- No pagination, rate limiting, CSRF token, MFA, or audit log.
- Notes and arisan data are unencrypted at rest; vault metadata is plaintext.
- Vault unlock state is process-local; no key rotation; no per-item reveal.
- Arisan relationships lack database foreign keys.
- No global `+error.svelte`; some modal accessibility gaps.

## 3. Guiding constraints

- Single user; keep the architecture small.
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

## 5. Decision gates

No gates are open. The resolved decisions are recorded in
[Decisions §5](decisions.md#5-resolved-points-and-deferrals). Future vault changes that alter
the cipher, AAD, key handling, secret delivery, or unlock semantics should add a new ADR
rather than editing ADR-007/ADR-008.

## 6. Backlog (unscheduled)

Candidate improvements, not committed:

- HTTP/integration tests for handlers with a real SQLite database.
- CI running `cargo test`, `cargo clippy`, and `svelte-check`.
- Pagination or incremental loading for notes.
- Shared UI primitives (Button, Input, Toast) and a shared theme store.
- Global `+error.svelte`.
- Modal focus trapping, scroll locking, and Escape handling.
- Rate limiting and unlock attempt throttling (relevant to the vault).
- Vault key rotation tooling and a per-item reveal endpoint.
- Structured audit events for vault access (local only, no external service).
- Foreign keys for arisan participants/draws.

## 7. Out of scope

- Multi-user, sharing, roles, or teams.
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
