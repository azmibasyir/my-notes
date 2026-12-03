# Architecture decisions

| | |
| --- | --- |
| Status | Accepted decisions (all implemented) |
| Audience | Contributors, reviewers |
| Last verified | 2026-12-03 |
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
| ADR-001 | Single user configured by environment variables | Accepted |
| ADR-002 | Opaque server-side sessions in a cookie | Accepted |
| ADR-003 | SQLite with idempotent startup schema | Accepted |
| ADR-004 | SvelteKit server proxy and client-only rendering | Accepted |
| ADR-005 | Server decides the draw; client animates it | Accepted |
| ADR-006 | Tailwind v4 with class-based dark mode | Accepted |
| ADR-007 | Encryption at rest for vault secrets | Accepted |
| ADR-008 | Re-authentication and a short vault unlock window | Accepted |

## 3. Accepted decisions

### ADR-001 — Single user configured by environment variables

**Status:** Accepted · **Recorded:** 2026-12-03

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
- Changing credentials does not revoke sessions (see ADR-001).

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
compared in constant time with a ~350 ms failure delay. The API keeps an in-memory map of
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
