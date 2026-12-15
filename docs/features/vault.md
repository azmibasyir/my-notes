# Vault ("Brankas") — feature

| | |
| --- | --- |
| Status | **Implemented** — backend, frontend, and documentation |
| Audience | Product owner, contributors, security reviewers |
| Last verified | 2026-12-03 |
| Related | [Architecture](../architecture.md) · [API reference](../api.md) · [Database](../database.md) · [Decisions](../decisions.md) · [Frontend](../frontend.md) |

> **Implemented.** `vault_items` exists in SQLite, `/api/vault*` routes are mounted, the
> `/vault` page is built, and secrets are encrypted with XChaCha20-Poly1305. Verification is
> summarized in section 14. The code is the source of truth; this document explains the
> design and its limits.

## 1. Summary

The vault lets each account store:

- **Credentials** — a title, optional username, and password.
- **Bank accounts** — a bank name, account number, and account holder name.

Every stored value can be copied with one click. Secrets are encrypted at rest and are only
returned after re-entering that account's login password, for a limited unlock window. Titles
and other metadata remain plaintext so the list can render while locked. Items are isolated
per account by `user_id`; all accounts share the same encryption key file (ADR-010).

## 2. Goals

- Store and retrieve credentials and bank account numbers quickly.
- Copy any field (username, password, account number, holder name) with one click or tap.
- Encrypt secret values at rest so a stolen database or backup does not expose them.
- Require the account's login password to unlock, even when the session cookie is valid.
- Auto-lock after a short window and lock on logout or API restart.
- Keep the existing notes and arisan behavior unchanged.
- Stay within the current architecture: same-origin proxy, Rust API, SQLite, SvelteKit.

## 3. Non-goals

- Cross-account sharing, teams, or per-item permissions.
- Password generation, breach checking, or browser autofill integration.
- Importing from other password managers or exporting the vault.
- Sync across devices beyond the existing self-hosted server.
- Protecting against a compromised host, a malicious browser extension, or XSS on the page.
- Hiding metadata such as titles, usernames, bank names, or timestamps from database readers.
- A dedicated admin console, audit trail, or recovery codes.

## 4. Decisions

These are the implemented choices. See [Decisions](../decisions.md) for ADR-007, ADR-008, and
ADR-010 (per-account data with a shared key).

| Topic | Decision |
| --- | --- |
| Cipher | XChaCha20-Poly1305 AEAD |
| Key | 32 random bytes from `OsRng`, stored outside SQLite; one key shared by all accounts |
| Nonce | 24 random bytes, fresh per encryption |
| AAD | The item UUID, so ciphertext cannot be moved between rows |
| Encoding | `v1.<base64(nonce \|\| ciphertext \|\| tag)>` |
| Key file | `VAULT_KEY_FILE`, default `data/vault.key`; raw 32 bytes, mode `0600`, directory `0700` |
| Key creation | At startup, only when `vault_items` is empty |
| Missing key with rows | Hard startup error; never silently generate a new key |
| Metadata | Title, username, bank name, holder name, notes, timestamps are plaintext |
| Unlock | The account's login password again; Argon2id verify; ~350 ms delay on failure |
| Unlock throttle | Per account: 5 failures within 15 minutes block unlock for 15 minutes (`429` + `Retry-After`); in memory |
| Window | `VAULT_UNLOCK_MINUTES`, default 15, range 1–60; fixed, refreshed on unlock |
| Unlock state | In-memory map keyed by session token; never written to SQLite |
| Locks on | Explicit lock, logout, session/expiry loss, unlock expiry, process restart |
| List behavior | Returns decrypted secrets only while unlocked |
| Cache | `Cache-Control: no-store` on every vault response, including errors |
| Rotation | Not in v1 |

## 5. User experience

### 5.1 Entry points

- "Brankas" in the desktop sidebar, below Arisan.
- A vault icon in the mobile header on the notes page.
- Route: `/vault`.

### 5.2 Screens and states

**Locked gate**

- A centered card: lock icon, "Brankas terkunci", a short explanation, password input, and
  "Buka brankas".
- The password field is focused on mount and cleared before submitting.
- A wrong password shows the API message ("Password salah.") in an alert and returns focus.
- After success, the item list appears and a countdown shows the remaining unlock time.
- While locked, no item data is fetched or rendered.
- If the status check fails, an error banner offers "Coba lagi".

**Unlocked list**

- Header: "Brankas", item count, countdown pill, "Kunci" button, theme toggle, and logout.
- Tabs: **Semua**, **Akun & sandi**, **Rekening**, with counts and `aria-pressed`.
- Search filters the loaded items by title, username, bank name, and holder name. Filtering is
  client-side and case-insensitive; notes are not searched in the UI.
- Cards in a responsive grid (1/2/3 columns); loading skeletons, per-tab empty states, and a
  distinct "Tidak ada hasil" state for a query.
- When the unlock expires while the page is open, the gate returns with an explanatory
  message and local item data is cleared.

**Item card**

- Credential: title, username (visible, copyable), password (masked, reveal, copy).
- Account: title, bank name, account number (last four digits shown, reveal, copy), holder
  name (copy).
- Notes render below the fields.
- Edit and delete actions with item-specific labels.
- Reveal state is per card and resets when the item changes or the page locks.

**Add/edit modal**

- Kind selector with two tabs: "Akun & sandi" and "Rekening".
- Credential fields: title, username (optional), password, optional notes.
- Account fields: title, bank name, account number, holder name, optional notes.
- Validation messages appear inline; server errors are shown in an alert.
- When editing, the secret field starts blank with "biarkan kosong untuk tetap"; leaving it
  blank preserves the stored ciphertext. Changing the kind requires a new secret.
- Escape, the backdrop, the close button, and Batal close the modal unless a save is in
  flight.

**Delete confirmation**

- Reuses `ConfirmDialog` with a danger style, the item title, and a permanent-deletion
  warning.

**Copy behavior**

- A copy button writes the raw value to the clipboard using `navigator.clipboard`, with a
  hidden-textarea/`execCommand` fallback.
- Success shows a brief "Disalin" state; failure shows an inline message.
- Feedback is announced with `aria-live`.
- Secrets never enter the URL, page title, browser history, or localStorage.

### 5.3 Unlock lifecycle

```mermaid
stateDiagram-v2
    [*] --> Locked
    Locked --> Unlocked: POST /api/vault/unlock<br/>correct password
    Locked --> Locked: wrong password (403)
    Unlocked --> Locked: VAULT_UNLOCK_MINUTES elapsed
    Unlocked --> Locked: POST /api/vault/lock
    Unlocked --> Locked: logout / session invalid
    Unlocked --> Locked: API restart
```

- Unlock is per session token. A second browser session must unlock separately.
- The page checks `GET /api/vault/status` on mount. It derives the countdown from `expiresAt`
  and rechecks on `visibilitychange`.
- The 1-second countdown is presentation only; the server rejects requests after expiry with
  `423`.
- Locking clears the in-memory unlock entry and the page's cached items.

## 6. Data model

Implemented in `backend/src/db.rs`; additive only.

```sql
CREATE TABLE IF NOT EXISTS vault_items (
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
);

CREATE INDEX IF NOT EXISTS idx_vault_items_updated
    ON vault_items (updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_vault_items_kind
    ON vault_items (kind, updated_at DESC);
```

Field usage by kind:

| Column | `credential` | `account` |
| --- | --- | --- |
| `title` | Required label, e.g. "Email kantor" | Required label, e.g. "BCA utama" |
| `username` | Plaintext username/email, optional | Empty |
| `secret_enc` | Encrypted password | Encrypted account number |
| `bank_name` | Empty | Plaintext bank name, required |
| `holder_name` | Empty | Plaintext account holder, required |
| `notes` | Optional plaintext note | Optional plaintext note |

`secret_enc` is the only encrypted field. Metadata stays plaintext so the list and search
work without decrypting every row. There are no foreign keys and no cascade relationships.

## 7. API

All routes require a valid session and are inside the protected router. A `no-store`
middleware applies `Cache-Control: no-store` to every `/api/vault*` response, including
errors. See [API reference](../api.md) for full examples.

| Method | Path | Purpose | Success |
| --- | --- | --- | --- |
| `GET` | `/api/vault/status` | Lock state and expiry | `200` |
| `POST` | `/api/vault/unlock` | Verify password, start/refresh the window | `200` |
| `POST` | `/api/vault/lock` | Lock immediately | `204` |
| `GET` | `/api/vault` | List items (decrypted) | `200` |
| `POST` | `/api/vault` | Create item | `201` |
| `PATCH` | `/api/vault/{id}` | Update item | `200` |
| `DELETE` | `/api/vault/{id}` | Delete item | `204` |

### 7.1 Status

```json
{ "unlocked": true, "expiresAt": "2026-12-03T07:15:00.000Z" }
```

When locked or expired: `{ "unlocked": false, "expiresAt": null }`. An expired entry is
pruned when observed.

### 7.2 Unlock

Request:

```json
{ "password": "<current login password>" }
```

- Compared against the logged-in account's Argon2id `password_hash`.
- Wrong password: sleeps 350 ms, then `403 { "error": "Password salah." }`.
- Throttle: five failures within 15 minutes return `429` with `Retry-After` for 15 minutes,
  including later attempts with the correct password. The counter is keyed by account id, not
  client IP, because the caller already holds a valid session. A successful unlock or an owner
  password reset clears it. The limiter is in memory and resets on API restart.
- Success: records now + `VAULT_UNLOCK_MINUTES` for the session token and returns the status
  body. Unlocking again refreshes the expiry.
- Missing or invalid session: `401`.

### 7.3 Lock

Clears the in-memory entry for the current session token and returns `204`. It succeeds even
if the vault was already locked.

### 7.4 List

`GET /api/vault?kind=credential|account&q=<text>`

```json
{
  "items": [
    {
      "id": "...",
      "kind": "credential",
      "title": "Email kantor",
      "username": "user@example.com",
      "secret": "<decrypted password>",
      "bankName": "",
      "holderName": "",
      "notes": "",
      "createdAt": "...",
      "updatedAt": "..."
    }
  ]
}
```

- Requires an active unlock; otherwise `423 { "error": "Brankas terkunci. Buka brankas terlebih dahulu." }`.
- An invalid `kind` returns `400`.
- `q` is trimmed and lowercased, and matches title, username, bank name, holder name, **and
  notes**. The current `/vault` page loads everything once and filters client-side, so it does
  not use `q`.
- Order: `updated_at DESC`.
- Every row is decrypted before returning; a decryption failure fails the whole request with
  `500` without including ciphertext or plaintext in the error.

### 7.5 Create

```json
{
  "kind": "credential",
  "title": "Email kantor",
  "username": "user@example.com",
  "secret": "<password>",
  "notes": ""
}
```

- `kind` must be `credential` or `account`; `title` and `secret` are required.
- Credentials: `username` is optional and trimmed (`""` allowed). Bank and holder fields are
  discarded.
- Accounts: `bankName` and `holderName` are required. The secret is normalized by removing
  whitespace and hyphens; it must then be 4–32 ASCII digits, otherwise `400`.
- Secret values are not trimmed and are limited to 500 characters.
- Other limits: title ≤ 120, username ≤ 200, bank ≤ 80, holder ≤ 120, notes ≤ 2,000
  characters (Unicode scalar counts).
- The item is encrypted with its new UUID as AAD and inserted; success returns `201` with the
  item, secret included.

### 7.6 Update

`PATCH /api/vault/{id}` accepts any subset of fields:

- Absent fields keep their stored values; absent `secret` keeps the existing ciphertext.
- A present `secret` is validated, re-encrypted with a fresh nonce, and returned.
- Changing `kind` without a new secret returns `400`; the kind switch clears fields that do
  not belong to the new kind (for example, username when switching to account).
- Switching to account requires bank and holder names, either provided or already stored.
- `404` if the item does not exist.
- `updatedAt` is refreshed.

### 7.7 Delete

`DELETE /api/vault/{id}` returns `204`; `404` if absent.

### 7.8 Status codes

| Status | Meaning |
| --- | --- |
| `200` / `201` / `204` | Success |
| `400` | Validation failure |
| `401` | No valid session |
| `403` | Wrong unlock password |
| `404` | Item not found |
| `423 Locked` | Vault is locked; unlock first |
| `429` | Unlock throttled for this account; includes `Retry-After` |
| `500` | Internal/database/crypto failure |

## 8. Cryptography and key management

### 8.1 Construction

- XChaCha20-Poly1305 with the `chacha20poly1305` crate.
- 32-byte key; 24-byte nonce from `OsRng` for every create and every secret update.
- The item UUID is passed as associated data for both encryption and decryption.
- Format: `v1.` followed by standard base64 of `nonce || ciphertext || tag` (16-byte tag
  included by the AEAD).
- Decryption checks the version prefix, base64 validity, and minimum length. Failures return
  an error that becomes `500`; details are logged on the server without the ciphertext or
  plaintext.
- Tests cover UTF-8 round-trips (including empty strings), nonce uniqueness, tamper
  rejection, AAD binding, wrong-key failure, expiry, and locking.

### 8.2 Key file

- `VAULT_KEY_FILE`, default `data/vault.key` relative to the process working directory.
- Exactly 32 raw bytes. Read at startup; a different length is a startup error.
- If missing and the vault is empty, the API generates a key with `OsRng`, writes it with
  `create_new` and mode `0600`, and creates the parent directory with mode `0700` when needed.
- If missing while `vault_items` has rows, startup fails with
  "vault key file is missing; existing vault items cannot be decrypted". No path or key
  material is included.
- Never logged, never returned by an endpoint, never stored in SQLite, and ignored by git
  (`/backend/data/vault.key`).

### 8.3 Backup implications

- A database backup alone is insufficient; the key file is required to decrypt.
- Back up the key separately from the database and test a restore.
- Losing the key means losing all vault secrets permanently; there is no recovery path.
- Restoring a database with a different key yields `500` on reads; restore the matching key.

### 8.4 In-memory unlock state

```text
VaultState {
  cipher: XChaCha20Poly1305,
  unlocks: Mutex<HashMap<session_token, DateTime<Utc>>>,
}
```

- Insert or refresh on successful unlock.
- `expires_at` returns the active expiry and removes the entry if it has passed.
- Remove on explicit lock and on logout.
- Session middleware also removes the entry when a session is missing or expired.
- A process restart empties the map, which re-locks everything.
- No unlock state is written to SQLite.

This assumes one API process. With multiple instances, a session unlocked on instance A would
appear locked on instance B.

### 8.5 Configuration

| Variable | Default | Validation / purpose |
| --- | --- | --- |
| `VAULT_KEY_FILE` | `data/vault.key` | Non-empty path; relative to the process working directory |
| `VAULT_UNLOCK_MINUTES` | `15` | Integer 1–60; unlock window length |

Neither value nor the key is exposed to the frontend.

## 9. Frontend

### 9.1 Files

| File | Purpose |
| --- | --- |
| `frontend/src/routes/vault/+page.svelte` | Page shell, status/unlock, tabs, search, countdown, CRUD state |
| `frontend/src/lib/components/VaultUnlock.svelte` | Locked gate |
| `frontend/src/lib/components/VaultItemCard.svelte` | Item display, reveal, copy, edit, delete |
| `frontend/src/lib/components/VaultItemModal.svelte` | Add/edit form |
| `frontend/src/lib/components/CopyButton.svelte` | Clipboard write + feedback |
| `frontend/src/lib/api.ts` | Vault request functions and `ApiError` |
| `frontend/src/lib/types.ts` | `VaultItem`, `VaultList`, `VaultStatus`, `VaultItemInput`, `VaultKind` |
| `frontend/src/lib/components/Sidebar.svelte` | Brankas navigation link |
| `frontend/src/routes/+page.svelte` | Mobile header vault link |

### 9.2 Navigation

- "Brankas" sits below Arisan in the desktop sidebar.
- The notes mobile header has a vault icon link.
- The route sits behind the existing layout guard; the vault adds its own unlock gate on top
  of session auth.

### 9.3 Client behavior

- Do not fetch items until `GET /api/vault/status` reports unlocked.
- On `423` from any vault call, clear local item data and show the gate.
- On `401`, redirect to `/login?next=/vault`.
- On `403` during unlock, show the message and keep the gate.
- Keep decrypted values in component memory only; clear them on lock (and when the page
  unmounts).
- Mask secrets by default; reveal is explicit and per card.
- Countdown to `expiresAt`; on expiry, lock locally without waiting for the server.
- Disable autofill and spellcheck where appropriate on secret inputs.
- No secrets in `localStorage`, `sessionStorage`, URLs, the page title, or `console`.

## 10. Security and threat model

### Protected against

- **Database file theft or backup leak:** secrets are ciphertext without the key file.
- **Stolen session cookie:** the vault remains locked without the account's password.
- **Another account reading your items through the API:** every query is scoped by
  `user_id`; cross-account ids return `404`.
- **Ciphertext swapping between rows:** the item UUID is bound as AAD.
- **Casual shoulder surfing:** secrets are masked by default.
- **Accidental caching or logging:** vault responses are `no-store`; request bodies are not
  logged; secrets do not appear in error messages.

### Not protected against

- **Database plus key file access:** the key is shared, so an attacker with both can decrypt
  every account's secret values. Isolation between accounts is application-level only.
- A compromised host, root access, or process memory inspection.
- XSS or a malicious browser extension running on the page.
- Clipboard snooping by other apps.
- Screenshots or screen recording.
- A user who leaves an unlocked browser unattended during the unlock window.
- Traffic interception if TLS is not used.
- Anyone who can read both the database file and the key file.

### Implemented controls

- `Cache-Control: no-store` on all vault responses, including errors.
- No request-body or secret logging; internal errors are logged without sensitive values.
- Explicit length limits on every field; payloads are bounded.
- Argon2id password verification with a 350 ms failure delay.
- Key path and key bytes are not included in client-facing errors or startup messages.
- No external services, analytics, or breach-check calls.

### Residual risk statement

This design protects data at rest and raises the bar for a stolen session. It does not turn a
compromised personal device into a secure enclave. The UI should be read that way: the vault
helps if the database or a session is stolen, not if the device itself is controlled by an
attacker.

## 11. Failure modes

| Failure | Observed behavior |
| --- | --- |
| Vault locked, request arrives | `423`; client shows the gate |
| Wrong unlock password | `403`, ~350 ms delay, no entry created |
| Unlock expired | `expires_at` prunes it; next request returns `423` |
| API restart | In-memory map empty; all sessions locked |
| Key file missing with rows | Startup fails with a path-free error |
| Key file missing, vault empty | A new key is generated and written |
| Key file wrong length or unreadable | Startup fails with a path-free error |
| Ciphertext corrupt or wrong key | Decryption fails → `500`; no plaintext leak |
| Database write fails during create/update | `500`; no partial item (single statement) |
| Empty secret on create | `400` |
| Empty secret on update | Treated as present by the API; UI omits the field instead |
| Kind change without a new secret | `400` |
| Re-unlock while unlocked | Window is refreshed |
| Logout while unlocked | Unlock entry removed |
| Session expiry | Unlock entry is removed by the auth middleware |
| Clock change | Expiry uses server wall-clock time in UTC |

## 12. Implementation summary

### Backend

- `backend/src/vault.rs` — key load/create, encrypt/decrypt, unlock map, tests.
- `backend/src/db.rs` — `vault_items` table and indexes.
- `backend/src/error.rs` — `Forbidden` (403) and `Locked` (423).
- `backend/src/config.rs` — `VAULT_KEY_FILE`, `VAULT_UNLOCK_MINUTES`.
- `backend/src/routes/vault.rs` — status, unlock, lock, list, create, update, delete.
- `backend/src/routes/mod.rs` — routes, `AppState.vault`, `no-store` middleware.
- `backend/src/routes/auth.rs` — token on `AuthUser`; unlock cleanup on logout/session loss.
- `backend/src/main.rs` — vault initialization at startup.
- Dependencies: `base64`, `chacha20poly1305`, `rand`.

### Frontend

- Types and API functions, `ApiError` with HTTP status.
- `VaultUnlock`, `VaultItemCard`, `VaultItemModal`, `CopyButton`, `/vault` page.
- Sidebar and mobile-header navigation.
- `401`/`403`/`423` handling, countdown, auto-lock, lock-now.

### Documentation

- This document, [API reference](../api.md), [Database](../database.md),
  [Architecture](../architecture.md), [Frontend](../frontend.md),
  [Operations](../operations.md), [Decisions](../decisions.md), and the root README.

## 13. Resolved points and deferrals

Resolved during implementation:

| Topic | Resolution |
| --- | --- |
| Cipher | XChaCha20-Poly1305 with a 24-byte nonce |
| AAD | Item UUID |
| Secret delivery | List returns decrypted secrets while unlocked |
| Key location | `backend/data/vault.key`, overridable with `VAULT_KEY_FILE` |
| Key creation | Startup, only when the vault is empty |
| Metadata | Plaintext |
| Key check | None; a wrong key surfaces as a decryption failure |
| Field rules | As listed in section 7.5 |
| Unlock behavior | Fixed window, refreshed on re-unlock |
| Multi-instance | Single process only |

Deferred:

- Key rotation and re-encryption tooling.
- Encrypting metadata or hiding item counts while locked.
- Per-item secret reveal, pagination, export/import, and clipboard auto-clear.
- Sharing unlock state across replicas.
- Importing existing plaintext notes into the vault.
- Unlock-attempt rate limiting beyond the fixed failure delay.

## 14. Verification performed

On 2026-12-03:

- `cargo test`: 51 tests passed in the current suite (42 unit tests, including vault crypto,
  tamper, AAD, wrong-key, expiry, and lock; 9 HTTP integration tests, including vault
  unlock/lock and cross-account denial).
- `npm run check`: 198 files, 0 errors, 0 warnings.
- `npm run build`: adapter-node production build succeeded.
- End-to-end API run against a temporary database and key:
  - Locked list returns `423` with `Cache-Control: no-store`.
  - Wrong unlock returns `403 Password salah.`; the correct password returns an expiry.
  - Credential and account creation return `201`; the account number is normalized.
  - Database inspection shows `v1.` ciphertext and no plaintext secrets.
  - The key file is 32 bytes with mode `0600`; the data directory is `0700`.
  - PATCH preserves an absent secret and re-encrypts a present one.
  - Lock, logout, and login again all leave the vault locked.
  - Validation failures return `400`; a missing item returns `404`.
  - A missing key with existing rows makes startup exit non-zero without leaking the path.
  - Restarting with the same key, then unlocking, returns the stored secrets intact.

Not covered by automated tests: the frontend vault UI has no unit, component, or E2E suite;
it was verified with `svelte-check`, a production build, and manual API checks. The backend
vault flow (unlock, lock, create/list, cross-account denial) is covered by
`backend/tests/api.rs`.

## 15. Rollout notes and limitations

- The feature is additive; existing notes and arisan data are unaffected.
- No existing table changes were required.
- Back up the database **and** the key file; a mismatch makes vault reads fail.
- Run one API process; unlock state is process-local.
- Metadata is plaintext, so anyone with database access learns what is stored even without
  the key.
- The list endpoint returns all decrypted secrets at once while unlocked; there is no
  per-item reveal endpoint or pagination.
- There is no key rotation. Treat the current key as permanent for this database.
- Use synthetic values for any future demo or test run; do not put production secrets in a
  scratch database.

## 16. Related documents

- [Architecture](../architecture.md) — system context and the vault unlock sequence.
- [API reference](../api.md) — endpoint contracts and examples.
- [Database](../database.md) — schema, indexes, and key backup notes.
- [Decisions](../decisions.md) — ADR-007, ADR-008, and deferrals.
- [Frontend](../frontend.md) — `/vault` page and component behavior.
- [Operations](../operations.md) — key file, backups, and troubleshooting.
