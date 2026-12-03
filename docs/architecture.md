# Architecture

| | |
| --- | --- |
| Status | Implemented |
| Audience | Contributors, operators, reviewers |
| Last verified | 2026-12-03 |
| Related | [API reference](api.md) · [Database](database.md) · [Frontend](frontend.md) · [Operations](operations.md) |

## 1. Purpose and scope

my-notes is a personal, single-user application for notes and arisan (rotating savings)
groups. It is designed for local or self-hosted use, not multi-tenant SaaS. This document
describes the runtime shape, component boundaries, request flows, and security posture of
the code in this repository.

The frontend is a client-rendered SvelteKit application. The backend is a small JSON API.
SQLite is the only persistent store. The browser never talks to the Rust API directly in the
supported setup; it calls same-origin `/api/*` and the SvelteKit server proxies the request.

## 2. System context

```mermaid
flowchart LR
    U[User / browser]
    W[SvelteKit server<br/>adapter-node]
    A[Rust axum API]
    D[(SQLite<br/>my-notes.db)]

    U -->|HTTPS or localhost| W
    W -->|/api/* proxy<br/>server-side fetch| A
    A -->|sqlx| D
```

The SvelteKit server plays two roles:

1. Serve the compiled frontend shell and assets.
2. Proxy every `/api/*` request to the Rust API, forwarding cookies in both directions.

Because the browser sees a single origin, the session cookie is first-party and no browser
CORS configuration is needed for normal use. The API still has its own CORS allowlist for
direct access during development or debugging.

## 3. Technology stack

| Layer | Technology | Notes |
| --- | --- | --- |
| Browser UI | SvelteKit 3, Svelte 5 runes, Tailwind CSS v4, TypeScript strict | Client-only rendering (`ssr = false`) |
| Frontend server | SvelteKit + `@sveltejs/adapter-node` | Serves the app and the `/api/*` proxy |
| API | Rust 2024 edition, axum 0.8 | JSON over HTTP, cookie authentication |
| Persistence | SQLite via sqlx 0.8 | WAL mode, foreign keys on, runtime queries |
| IDs | UUID v4 as text | Generated in handlers |
| Timestamps | RFC 3339 UTC with milliseconds | Stored as text |
| Build | Cargo + Vite | Root `Makefile` wraps common commands |

## 4. Runtime topology

### Development

```mermaid
flowchart LR
    B[Browser]
    V[Vite dev server<br/>localhost:5173]
    A[axum API<br/>127.0.0.1:8090]
    D[(backend/data/my-notes.db)]

    B --> V
    V -->|/api/* proxy| A
    A --> D
```

- `make dev` starts `cargo run` for the API and `npm run dev` for the frontend.
- The API listens on `127.0.0.1:8090` by default.
- Vite listens on `5173`; the SvelteKit dev server executes the `+server.ts` proxy.
- Both processes share the SQLite file under `backend/data/` when started from `backend/`.

### Production-style deployment

```mermaid
flowchart LR
    B[Browser]
    P[Reverse proxy / TLS<br/>optional but recommended]
    W[node build<br/>PORT, default 3000]
    A[axum API<br/>8090]
    D[(SQLite)]

    B -->|HTTPS| P --> W
    W -->|API_URL| A
    A --> D
```

- `npm run build` produces `frontend/build`; run it with `node build`.
- `PORT` changes the adapter-node listen port; `ORIGIN` must match the public origin when
  adapter-node needs to trust it (for example behind a TLS terminator).
- Set `API_URL` for the frontend server so the proxy knows where the API lives.
- Set `COOKIE_SECURE=true` on the API when the public origin is HTTPS.
- The API should not be exposed publicly without TLS and a strong `AUTH_PASSWORD`.

## 5. Components

### 5.1 Backend modules

| Module | Responsibility |
| --- | --- |
| `backend/src/main.rs` | Loads config, initializes tracing, opens SQLite, builds `AppState`, starts axum, graceful shutdown |
| `backend/src/config.rs` | Reads and validates environment variables |
| `backend/src/db.rs` | Opens the pool, sets SQLite pragmas, creates the schema idempotently, runs the arisan schema migration |
| `backend/src/error.rs` | `AppError` → JSON `{ "error": "..." }` with mapped HTTP status |
| `backend/src/models.rs` | Note model, note input, validation/normalization helpers |
| `backend/src/vault.rs` | Vault key loading, XChaCha20-Poly1305 encrypt/decrypt, in-memory unlock state |
| `backend/src/routes/mod.rs` | `AppState`, router composition, CORS, tracing, health, vault `no-store` middleware |
| `backend/src/routes/auth.rs` | Single-user login/logout/me, session cookie, `require_auth` middleware |
| `backend/src/routes/notes.rs` | Notes CRUD, filtering, tag synchronization |
| `backend/src/routes/stats.rs` | Note/tag counters |
| `backend/src/routes/arisan.rs` | Arisan groups, participants, settings, draws, reset operations |
| `backend/src/routes/vault.rs` | Vault status/unlock/lock and encrypted item CRUD |

The protected router applies `auth::require_auth` with `route_layer`. Public routes are
`GET /api/health`, `POST /api/auth/login`, and `POST /api/auth/logout`. Every notes, stats,
arisan, and vault route requires a valid session. Vault data routes additionally require an
active unlock. See [API reference](api.md) for the full list.

### 5.2 Frontend modules

| Path | Responsibility |
| --- | --- |
| `frontend/src/routes/+layout.ts` | Client-side auth guard, safe `next` handling, `ssr = false` |
| `frontend/src/routes/+page.svelte` | Notes workspace: search, filters, grid, editor, FAB |
| `frontend/src/routes/login/+page.svelte` | Login form and post-login redirect |
| `frontend/src/routes/arisan/+page.svelte` | Arisan groups, settings, participants, draw history, race orchestration |
| `frontend/src/routes/vault/+page.svelte` | Vault lock gate, tabs, search, item grid, add/edit/delete |
| `frontend/src/routes/api/[...path]/+server.ts` | Same-origin reverse proxy to the Rust API |
| `frontend/src/lib/api.ts` | Typed fetch wrapper and endpoint functions |
| `frontend/src/lib/types.ts` | Shared request/response interfaces |
| `frontend/src/lib/components/` | Sidebar, note card/editor, confirm dialog, vault components, duck race/sprites |
| `frontend/src/lib/duck-sound.ts` | Web Audio soundscape for the duck race |
| `frontend/src/app.html` | Pre-paint theme script and viewport metadata |
| `frontend/src/app.css` | Tailwind import, dark variant, base styles, font theme |

### 5.3 Data ownership

- The browser owns only transient UI state: filters, open editors, theme, selected arisan
  group, duck-race sound preference, and decrypted vault items held in page memory.
- The API owns all durable data: notes, tags, sessions, arisan
  groups/participants/draws, and vault items.
- SQLite owns persistence and is the only state shared between API restarts. The vault key
  is a separate file, and vault unlock state is memory-only.
- There is no background worker, queue, cache, or external service.

## 6. Key request flows

### 6.1 Login and session creation

```mermaid
sequenceDiagram
    participant B as Browser
    participant S as SvelteKit server
    participant A as axum API
    participant D as SQLite

    B->>S: POST /api/auth/login {username, password, remember}
    S->>A: POST /api/auth/login (proxied)
    A->>A: constant-time compare against env credentials
    A->>D: INSERT INTO sessions
    A-->>S: 200 {username, expiresAt} + Set-Cookie
    S-->>B: 200 + Set-Cookie (forwarded)
    B->>S: GET /api/notes (cookie)
    S->>A: GET /api/notes (cookie forwarded)
    A->>D: SELECT session, then notes
    A-->>S: JSON
    S-->>B: JSON
```

The cookie is `HttpOnly` and `SameSite=Lax`. `remember=true` adds a `Max-Age`; without it the
cookie is a browser-session cookie, while the server-side expiry still applies. The token is
random, opaque, and stored in the `sessions` table. There is exactly one configured user.

### 6.2 Authenticated API call

1. The browser calls a relative `/api/...` URL.
2. SvelteKit's proxy forwards method, path, query string, body, and most headers, including
   `Cookie`, to `API_URL`.
3. `require_auth` extracts `my_notes_session`, looks up the session, checks expiry, and
   inserts `AuthUser` into request extensions.
4. The handler runs and returns JSON.
5. The proxy forwards status, body, and `Set-Cookie` values back to the browser.

If the session is missing or expired, the API returns `401` and the frontend sends the user to
`/login?next=...`.

### 6.3 Note autosave

- The note editor debounces edits for **700 ms**.
- A create uses `POST /api/notes`; subsequent edits use `PATCH /api/notes/{id}`.
- The parent page refreshes the list silently after a successful save.
- Empty drafts are not created.
- Closing the editor flushes a dirty draft and aborts the close if the save fails.

### 6.4 Arisan draw and duck race

1. The client checks that the group is due and has at least two participants with at least
   one eligible (not-yet-won) participant.
2. `POST /api/arisan/{id}/draw` is sent.
3. The API chooses the winner on the server, persists the draw, and returns the updated
   state plus the winner.
4. The client stores the result and renders the duck-race overlay.
5. The animation is presentation only: winner identity and persistence are already decided.
   Skipping the animation jumps to the same result.

The animation, audio, sprites, and reduced-motion handling are detailed in
[Frontend](frontend.md#11-duck-race).

### 6.5 Vault unlock and item access

```mermaid
sequenceDiagram
    participant B as Browser
    participant A as axum API
    participant M as In-memory unlock map
    participant D as SQLite

    B->>A: POST /api/vault/unlock {password}
    A->>A: constant-time compare with AUTH_PASSWORD
    A->>M: store expiry for this session token
    A-->>B: 200 {unlocked, expiresAt}
    B->>A: GET /api/vault
    A->>M: check unexpired entry
    A->>D: SELECT vault_items
    A->>A: decrypt secret_enc (AAD = item id)
    A-->>B: 200 {items} + Cache-Control: no-store
```

- The session cookie authenticates the user; the unlock password gates the vault.
- Unlock state is keyed by the opaque session token and is never written to SQLite.
- A wrong password returns `403`; data routes without an active unlock return `423`.
- Lock, logout, expiry, and API restart all remove or lose the unlock entry.
- The API is a single process; a multi-instance deployment would need shared unlock state.
- Only `secret_enc` is encrypted. Titles, usernames, bank names, holder names, notes, and
  timestamps remain readable to anyone with the database.

## 7. Authentication and authorization

- **Model:** one user, configured by `AUTH_USERNAME` and `AUTH_PASSWORD` environment
  variables. There is no users table and no role system.
- **Session storage:** opaque token in the `sessions` table, with `username`, `created_at`,
  and `expires_at`.
- **Session lifetime:** `SESSION_DAYS` (default 90, max 90) with "remember"; otherwise
  `SESSION_SHORT_HOURS` (default 12, max 720).
- **Cookie:** `my_notes_session`; `HttpOnly`, `SameSite=Lax`, `Path=/`, optional `Secure`
  via `COOKIE_SECURE`.
- **Enforcement:** the Rust API is the security boundary. The SvelteKit guard only decides
  which page to show; it never grants data access.
- **Logout:** deletes the session row, clears the vault unlock entry, and clears the cookie.
  The client returns to `/login`.
- **Vault unlock:** requires the login password again. Successful unlocks last
  `VAULT_UNLOCK_MINUTES` (default 15) per session token and are held only in memory.
- **Login/unlock throttling:** failed attempts incur a 350 ms delay. There is no account
  lockout or rate limiter.
- **Constant-time comparison:** username, password, and unlock comparisons do not exit on the
  first mismatching byte (length differences still return early).

There is no authorization beyond "authenticated single user": any valid session can access
all notes and arisan data of that user. The vault adds a second factor of knowledge (the
login password) for its data, not per-item permissions.

## 8. Data and persistence

- One SQLite database, default `backend/data/my-notes.db`.
- WAL journal mode, foreign keys enabled, `busy_timeout` 5 seconds, pool max 5 connections.
- Schema is created at startup with `CREATE TABLE IF NOT EXISTS` statements. There is no
  migrations table; the arisan group migration uses `PRAGMA table_info` checks.
- See [Database](database.md) for tables, indexes, relationships, and backup guidance.

## 9. Security posture

### Strengths

- Session cookies are opaque, `HttpOnly`, and `SameSite=Lax`; the token is not readable by
  page scripts.
- Login uses constant-time comparison and a small failure delay.
- The API logs method/path/status via `TraceLayer`, not request bodies; credentials are not
  written to logs by the application.
- CORS is restricted to configured origins.
- All SQL uses bound parameters.
- The browser never receives the API credentials; only the session cookie.
- No secrets are stored in the frontend bundle. `API_URL` is server-only.
- Vault secrets are encrypted at rest with XChaCha20-Poly1305, a random 24-byte nonce per
  write, and the item id as associated data. The key is a separate 32-byte file (`0600`).
- Vault responses, including errors, send `Cache-Control: no-store`.
- Vault data requires a fresh password unlock; a stolen session cookie alone is insufficient.

### Residual risks and non-goals

- Single-user design; no multi-tenancy, roles, or per-resource authorization.
- Notes and arisan data are stored **in plaintext** in SQLite. Anyone with the database file
  can read them.
- Vault metadata (title, username, bank name, holder name, notes, timestamps) is also
  plaintext; only the password/account-number value is encrypted.
- Losing the vault key file makes vault secrets permanently unrecoverable. Back it up
  separately from the database.
- A compromised host, process memory, browser extension, XSS, or clipboard monitor can read
  decrypted vault data while it is in use.
- No CSRF token. `SameSite=Lax` plus JSON content types mitigates common cross-site form
  attacks, but this is not a complete CSRF defense.
- No rate limiting beyond the login/unlock delay; no audit log, MFA, or password reset.
- No API versioning; changing response shapes can break the frontend.
- XSS would expose data because the SPA can call the API with the user's cookie. The app does
  not use `{@html}`, and Svelte escapes interpolated values by default, but dependencies and
  future code must preserve this.
- Running over plain HTTP exposes the session cookie and request bodies on the network.
  Use HTTPS, `COOKIE_SECURE=true`, and avoid exposing port 8090 publicly.
- Backups contain personal data and encrypted vault secrets; protect them and the key file
  accordingly. See [features/vault.md](features/vault.md).

## 10. Failure modes

| Failure | Observed behavior | Operator action |
| --- | --- | --- |
| API process down | Proxy returns `502` JSON `{ "error": "Tidak dapat terhubung ke server API." }`; pages show an error banner. | Start the API; check `API_URL` and port. |
| Session expired or cookie missing | API returns `401`; pages redirect to `/login?next=...`. | Log in again. |
| Database locked | sqlx waits up to 5 s, then returns an error; API maps it to `500`. | Reduce concurrent writers; check for stuck processes. |
| SQLite file missing | API creates the file and schema at startup. | None. |
| Invalid config | API fails at startup with a validation message. | Fix `.env`; see [Operations](operations.md). |
| Proxy timeout (15 s) | Request fails as `502` from the proxy. | Check API latency and database health. |
| Backend restart | Sessions persist in SQLite, so logins survive. Vault unlock state resets, so the vault locks. | Unlock the vault again. |
| Vault key missing with existing items | API refuses to start with `vault key file is missing; existing vault items cannot be decrypted`. | Restore the matching key file; do not generate a new one. |
| Vault key wrong length/unreadable | API refuses to start with a path-free error. | Restore a valid 32-byte key file with `0600`. |
| Vault locked | Data routes return `423`; client shows the password gate. | Unlock with the login password. |
| Vault ciphertext corrupt or encrypted with another key | `500`; details are logged without plaintext or ciphertext. | Restore the database/key pair from the same backup. |
| Clock skew | Session/vault expiry and arisan due checks are enforced server-side; the client clock drives UI countdowns only. | Fix host clock if behavior is inconsistent. |

## 11. Known limitations

- Single user, no roles or sharing.
- List endpoints are unpaginated and return full result sets.
- No API versioning.
- No integration tests for HTTP handlers; backend coverage is unit tests plus manual checks.
  The frontend has `svelte-check` only.
- No CI configuration.
- The SPA shell is client-rendered; unauthenticated users can briefly see the shell before
  the guard redirects. Data remains protected by the API.
- There is no global `+error.svelte`; unmatched routes use SvelteKit defaults.
- Some modals lack full focus trapping and scroll locking (see [Frontend](frontend.md)).
- Arisan relationships are logical; the schema does not declare foreign keys for participants
  and draws (see [Database](database.md)).
- No metrics, tracing spans, or structured audit events beyond HTTP method/path/status logs.
- No rate limiting, account lockout, MFA, or password reset.
- Notes, arisan data, and vault metadata are unencrypted at rest. Only vault secret values
  are encrypted.
- Vault unlock state is process-local; multiple API instances would not share it.
- There is no vault key rotation command.

## 12. Directory map

```text
my-notes/
├── backend/
│   ├── src/
│   │   ├── main.rs              # bootstrap, tracing, shutdown
│   │   ├── config.rs            # env parsing/validation
│   │   ├── db.rs                # pool, pragmas, schema, migration
│   │   ├── error.rs             # AppError → JSON
│   │   ├── models.rs            # Note model + validation
│   │   ├── vault.rs             # key file, crypto, unlock state
│   │   └── routes/
│   │       ├── mod.rs           # AppState, router, CORS, no-store
│   │       ├── auth.rs          # login/logout/me, session middleware
│   │       ├── notes.rs         # notes CRUD
│   │       ├── stats.rs         # counters
│   │       ├── arisan.rs        # arisan groups/draws
│   │       └── vault.rs         # vault status/unlock/CRUD
│   ├── data/                    # SQLite file + vault.key (gitignored)
│   ├── Cargo.toml
│   └── .env.example
├── frontend/
│   ├── src/
│   │   ├── app.html             # theme pre-paint, viewport
│   │   ├── app.css              # Tailwind v4, dark variant, base styles
│   │   ├── env.ts               # API_URL declaration
│   │   ├── routes/              # /, /login, /arisan, /vault, /api/[...path]
│   │   └── lib/                 # api, types, format, colors, duck-sound, components
│   ├── static/audio/            # duck-quack.mp3
│   ├── vite.config.ts           # SvelteKit + Tailwind + adapter-node
│   └── package.json
├── duck-sample/                 # visual reference gallery (not bundled)
├── docs/                        # this documentation set
├── Makefile
└── README.md
```

## 13. Related documents

- [API reference](api.md)
- [Database](database.md)
- [Frontend](frontend.md)
- [Operations](operations.md)
- [Architecture decisions](decisions.md)
- [Vault feature](features/vault.md)
