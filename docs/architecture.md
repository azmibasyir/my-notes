# Architecture

| | |
| --- | --- |
| Status | Implemented |
| Audience | Contributors, operators, reviewers |
| Last verified | 2026-12-03 |
| Related | [API reference](api.md) · [Database](database.md) · [Frontend](frontend.md) · [Operations](operations.md) |

## 1. Purpose and scope

my-notes is a self-hosted personal application for notes, arisan (rotating savings) groups,
and an encrypted vault. It supports multiple accounts managed by a single owner, with each
account's data isolated from the others. It is not a multi-tenant SaaS: there is no public
sign-up, and the owner creates every account. This document describes the runtime shape,
component boundaries, request flows, and security posture of the code in this repository.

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
| Passwords | Argon2id (`argon2` crate) | PHC strings; verification in `spawn_blocking` |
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
- The API should not be exposed publicly without TLS and a strong owner password (seeded
  from `AUTH_PASSWORD`).

## 5. Components

### 5.1 Backend modules

| Module | Responsibility |
| --- | --- |
| `backend/src/main.rs` | Loads config, initializes tracing, opens SQLite, builds `AppState` (including `ChatHub`), starts axum, graceful shutdown |
| `backend/src/chat.rs` | Direct/group conversation handlers, membership and creator authorization, read cursors, SSE stream, broadcast delivery, per-user presence registry, validation |
| `backend/src/config.rs` | Reads and validates environment variables |
| `backend/src/db.rs` | Opens the pool, sets SQLite pragmas, creates the schema idempotently, runs schema migrations, seeds the owner, and exposes `require_owner_account` |
| `backend/src/error.rs` | `AppError` → JSON `{ "error": "..." }` with mapped HTTP status (including `403` and `409`) and `Retry-After` for `429` |
| `backend/src/identity.rs` | Username, display-name, and password validation shared by the API and CLI |
| `backend/src/login_limit.rs` | In-memory per-client login failure limiter |
| `backend/src/models.rs` | Note model, note input, validation/normalization helpers |
| `backend/src/password.rs` | Argon2id hashing and PHC verification |
| `backend/src/turnstile.rs` | Optional Cloudflare Turnstile siteverify client |
| `backend/src/vault.rs` | Vault key loading, XChaCha20-Poly1305 encrypt/decrypt, in-memory unlock state |
| `backend/src/bin/add-user.rs` | Operational CLI to create accounts, reset passwords, and promote an owner |
| `backend/src/routes/mod.rs` | `AppState`, router composition, CORS, tracing, health, owner-only routers (`/api/users*`, `/api/ai*`), sensitive-response `no-store` middleware |
| `backend/src/routes/auth.rs` | Login/logout/me, public auth config, session cookie, `require_auth`, `require_owner`, and `require_ai_owner` middleware |
| `backend/src/routes/users.rs` | Owner-only account listing, creation, enable/disable, password reset |
| `backend/src/routes/notes.rs` | Notes CRUD, filtering, tag synchronization, per-account scoping |
| `backend/src/routes/stats.rs` | Per-account note/tag counters |
| `backend/src/routes/arisan.rs` | Arisan groups, participants, settings, draws, reset operations, per-account scoping |
| `backend/src/routes/vault.rs` | Vault status/unlock/lock and encrypted item CRUD, per-account scoping |
| `backend/tests/api.rs` | HTTP integration tests: builds the real router against a temporary SQLite database for auth, accounts, notes, chat/SSE, vault, and arisan |
| `backend/tests/chat_migration.rs` | Starts `db::connect` against a legacy direct-message database and asserts conversation/read-cursor migration and idempotence |

The protected router applies `auth::require_auth` with `route_layer`. Public routes are
`GET /api/health`, `GET /api/auth/config`, `POST /api/auth/login`, and
`POST /api/auth/logout`. Every notes, stats, arisan, vault, chat, and user-management route
requires a valid session; `/api/users*` additionally passes through `auth::require_owner`, and
`/api/ai*` passes through `auth::require_ai_owner` (owner-only). Vault data routes additionally
require an active unlock. Chat routes require the caller to be a current conversation member;
non-members receive `404`, and there is no owner override. See [API reference](api.md) for the
full list.

### 5.2 Frontend modules

| Path | Responsibility |
| --- | --- |
| `frontend/src/routes/+layout.ts` | Client-side auth guard, safe `next` handling, owner-only `/users` and `/ai` guards, `ssr = false` |
| `frontend/src/routes/+page.svelte` | Notes workspace: search, filters, grid, editor, FAB |
| `frontend/src/routes/login/+page.svelte` | Login form, optional Turnstile widget, post-login redirect |
| `frontend/src/routes/arisan/+page.svelte` | Arisan groups, settings, participants, draw history, race orchestration |
| `frontend/src/routes/vault/+page.svelte` | Vault lock gate, tabs, search, item grid, add/edit/delete |
| `frontend/src/routes/users/+page.svelte` | Owner-only account management: create, disable/enable, reset password |
| `frontend/src/routes/chat/+page.svelte` | Group/direct conversation list and thread, new-chat modal, member panel, SSE client, unread/read-by state, presence, polling fallback |
| `frontend/src/routes/api/[...path]/+server.ts` | Same-origin reverse proxy to the Rust API (JSON, 15 s timeout) |
| `frontend/src/routes/api/chat/events/+server.ts` | Streaming SSE proxy without a timeout; aborts upstream on client disconnect |
| `frontend/src/lib/api.ts` | Typed fetch wrapper and endpoint functions |
| `frontend/src/lib/types.ts` | Shared request/response interfaces |
| `frontend/src/lib/components/` | Sidebar, note card/editor, confirm dialog, vault components, chat new-chat modal and member panel, duck race/sprites, Turnstile widget |
| `frontend/src/lib/duck-sound.ts` | Web Audio soundscape for the duck race |
| `frontend/src/app.html` | Pre-paint theme script and viewport metadata |
| `frontend/src/app.css` | Tailwind import, dark variant, base styles, font theme |

### 5.3 Data ownership

- The browser owns only transient UI state: filters, open editors, theme, selected arisan
  group, duck-race sound preference, and decrypted vault items held in page memory.
- The API owns all durable data: accounts, notes, tags, sessions, arisan
  groups/participants/draws, vault items, and chat conversations/members/messages. The server
  also owns live presence and SSE fan-out in `ChatHub`; that state is intentionally
  memory-only.
- Every note, arisan group, and vault item carries a `user_id`. A handler only reads or
  mutates rows owned by the authenticated account; another account's row is reported as
  `404`, not `403`, so ids are not confirmed.
- Chat conversations are readable only by their current members. Every conversation-scoped
  handler checks membership and binds the caller's id; a non-member gets `404`. The owner has
  no chat override.
- Tags are a shared internal dictionary, but tag queries always join through the caller's
  notes, so each account only sees its own labels and counts.
- SQLite owns persistence and is the only state shared between API restarts. The vault key
  is a separate file; vault unlock state and chat presence are memory-only.
- There is no background worker, queue, cache, or external service.

## 6. Key request flows

### 6.1 Login and session creation

```mermaid
sequenceDiagram
    participant B as Browser
    participant S as SvelteKit server
    participant A as axum API
    participant C as Cloudflare Turnstile
    participant D as SQLite

    B->>S: POST /api/auth/login {username, password, remember, turnstileToken?}
    S->>A: POST /api/auth/login (proxied, X-Forwarded-For set)
    A->>A: rate-limit check per client IP
    opt Turnstile configured
        A->>C: POST siteverify(secret, token, remoteip)
        C-->>A: success, hostname, action, error-codes
    end
    A->>D: SELECT active user by username
    A->>A: verify Argon2id hash in spawn_blocking
    A->>D: INSERT INTO sessions (token, user_id, ...); update last_seen_at
    A-->>S: 200 {id, username, displayName, isOwner, expiresAt} + Set-Cookie
    S-->>B: 200 + Set-Cookie (forwarded)
    B->>S: GET /api/notes (cookie)
    S->>A: GET /api/notes (cookie forwarded)
    A->>D: SELECT session JOIN users, then the user's notes
    A-->>S: JSON
    S-->>B: JSON
```

The cookie is `HttpOnly` and `SameSite=Lax`. `remember=true` adds a `Max-Age`; without it the
cookie is a browser-session cookie, while the server-side expiry still applies. The token is
random, opaque, and stored in the `sessions` table together with the owning `user_id`.
Accounts live in the `users` table; all passwords are stored as Argon2id PHC strings.

The SvelteKit proxy drops any client-supplied `X-Forwarded-For`, `X-Real-IP`,
`CF-Connecting-IP`, or `Forwarded` header and sets `X-Forwarded-For` from
`getClientAddress()`. The API uses that value as the rate-limit key, so a browser cannot pick
its own bucket. Behind Nginx or a Cloudflare Tunnel, adapter-node must be told which header
holds the real client address (`ADDRESS_HEADER`, `XFF_DEPTH`); see
[Operations](operations.md).

### 6.2 Authenticated API call

1. The browser calls a relative `/api/...` URL.
2. SvelteKit's proxy forwards method, path, query string, body, and most headers, including
   `Cookie`, to `API_URL`.
3. `require_auth` extracts `my_notes_session`, joins the session to its account, rejects
   expired sessions and disabled accounts, and inserts `AuthUser` into request extensions.
4. The handler runs, scoping every query by `AuthUser::id`, and returns JSON.
5. The proxy forwards status, body, and `Set-Cookie` values back to the browser.

If the session is missing, expired, ownerless, or belongs to a disabled account, the API
returns `401` and the frontend sends the user to `/login?next=...`. Routes behind
`require_owner` return `403` for a valid non-owner session.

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
    A->>D: SELECT the caller's password_hash
    A->>A: verify Argon2id hash in spawn_blocking
    A->>M: store expiry for this session token
    A-->>B: 200 {unlocked, expiresAt}
    B->>A: GET /api/vault
    A->>M: check unexpired entry
    A->>D: SELECT vault_items WHERE user_id = caller
    A->>A: decrypt secret_enc (AAD = item id)
    A-->>B: 200 {items} + Cache-Control: no-store
```

- The session cookie authenticates the user; re-entering that account's login password
  unlocks the vault.
- Unlock state is keyed by the opaque session token and is never written to SQLite.
- Unlock is per account: each account unlocks with its own password, but all accounts share
  the same vault key file. Isolation is enforced by `user_id` filtering at the application
  layer, not by separate keys. See [ADR-010](decisions.md#adr-010--per-account-data-with-a-shared-vault-key).
- A wrong password returns `403`; data routes without an active unlock return `423`. Five
  failed unlocks within 15 minutes throttle that account for 15 minutes (`429` +
  `Retry-After`), independent of the login per-IP throttle.
- Lock, logout, expiry, and API restart all remove or lose the unlock entry.
- The API is a single process; a multi-instance deployment would need shared unlock state.
- Only `secret_enc` is encrypted. Titles, usernames, bank names, holder names, notes, and
  timestamps remain readable to anyone with the database.

### 6.6 Chat send, delivery, and presence

```mermaid
sequenceDiagram
    participant B as Browser
    participant S as SvelteKit server
    participant A as axum API
    participant H as ChatHub (memory)
    participant D as SQLite

    B->>S: GET /api/chat/events (cookie)
    S->>A: GET /api/chat/events (streamed, no timeout)
    A->>H: subscribe; increment connection count
    A-->>B: event: ready {onlineUserIds, lastSeen}
    A->>H: broadcast presence online (all users)

    B->>S: POST /api/chat/conversations/{id}/messages {body}
    S->>A: POST /api/chat/conversations/{id}/messages
    A->>D: require_member; INSERT chat_messages
    A->>D: SELECT current member ids
    A->>H: broadcast message to that audience
    H-->>A: fan out to live SSE subscribers
    A-->>B: 201 stored message
    A-->>B: event: message (via the open stream)

    B->>S: POST /api/chat/conversations/{id}/read {upToMessageId}
    A->>D: monotonic UPDATE of last_read_* cursor
    A->>H: broadcast read to current members (only if advanced)

    B->>S: POST /api/chat/conversations {title, memberIds}
    A->>D: INSERT conversation + memberships in one transaction
    A->>H: broadcast conversation_upsert to members
```

- The SSE route is authenticated by the same cookie middleware and must bypass the generic
  15-second JSON proxy; it has a dedicated streaming route.
- The hub filters events by audience. Presence is a live-connection count: the first
  connection broadcasts online, the last disconnect writes `users.last_seen_at` and
  broadcasts offline.
- A direct conversation is keyed by a canonical `min(id):max(id)` pair with a partial unique
  index, so concurrent starts converge on one conversation. A group message fans out to the
  member list read at send time; a removed member stops receiving events immediately.
- The server re-checks the session on each 20-second keep-alive tick and ends the stream with
  an `unauthorized` event when it expires.
- The database is the source of truth. After a reconnect the client receives a fresh `ready`
  snapshot and fetches `after=<last known message id>`; the server does not replay a
  `Last-Event-ID` buffer. Slow subscribers get a `resync` event instead of a gap.
- If SSE is unavailable, the client polls the REST endpoints every 15 seconds. Presence then
  degrades to the last known snapshot until the stream returns.

## 7. Authentication and authorization

- **Model:** multiple accounts stored in the `users` table. `AUTH_USERNAME` and
  `AUTH_PASSWORD` only seed the first owner when the table is empty; after that the
  environment variables are ignored. There is no public sign-up. The owner creates accounts
  through `POST /api/users` or the `add-user` CLI.
- **Roles:** `is_owner = 1` grants access to `/api/users*` and `/api/ai*`; `is_owner = 0`
  accounts use notes, arisan, vault, and chat data scoped to themselves. There is no
  per-item sharing. The owner does not see member notes or chats.
  **RBAC (see [RBAC + Guest initiative](initiatives/rbac-guest.md)):** roles `owner`,
  `admin`, `member`, `guest` with per-route permissions (`notes`, `arisan`, `vault`, `chat`,
  `billsplit`, `invoice`, `kontrakan`, `users`, `ai`) loaded from `role_permissions` and
  enforced by `/api/*` middleware. AI stays owner-only; user management is owner + admin;
  guests can only use BagiBill (cookie-token identity, configurable bill limit, optional TTL).
- **Passwords:** stored as Argon2id PHC strings. Login verifies the hash inside
  `spawn_blocking` so the async runtime is not blocked.
- **Account lifecycle:** disabling an account deletes its sessions and blocks login; the
  owner account cannot be disabled. A password reset by the owner also deletes that
  account's sessions.
- **Session storage:** opaque token in the `sessions` table, with `user_id`, `username`,
  `created_at`, and `expires_at`. `require_auth` joins `users` and rejects sessions whose
  account is missing, ownerless, or disabled.
- **Session lifetime:** `SESSION_DAYS` (default 90, max 90) with "remember"; otherwise
  `SESSION_SHORT_HOURS` (default 12, max 720).
- **Cookie:** `my_notes_session`; `HttpOnly`, `SameSite=Lax`, `Path=/`, optional `Secure`
  via `COOKIE_SECURE`.
- **Enforcement:** the Rust API is the security boundary. The SvelteKit guard only decides
  which page to show; it never grants data access.
- **Logout:** deletes the session row, clears the vault unlock entry, and clears the cookie.
  The client returns to `/login`.
- **Vault unlock:** requires the logged-in account's password again. Successful unlocks
  last `VAULT_UNLOCK_MINUTES` (default 15) per session token and are held only in memory.
- **Login throttling:** failed attempts incur a 350 ms delay. The API also keeps an
  in-memory limiter per client IP: 5 failures within 15 minutes block that IP for 15 minutes
  (`429` with `Retry-After`); a successful login clears the counter. The limiter is
  process-local, so it resets on restart and is not shared across replicas.
- **Turnstile (optional):** when `TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET_KEY` are set, the
  login page renders a Cloudflare widget and the API verifies each token server-side
  (single use, `action=login`, optional hostname pin). Missing/invalid tokens are rejected
  before the credential comparison; if siteverify is unreachable the API fails closed.
  Vault unlock is not covered by Turnstile or the limiter.
- **Unknown usernames:** login runs the same 350 ms delay and failure accounting as a wrong
  password, so the response does not reveal whether an account exists.

Authorization is coarse: `/api/users*` and `/api/ai*` are owner-only, and all other data routes
are scoped to the authenticated account's `user_id`. Cross-account ids return `404`. The vault
adds a second factor of knowledge (the account password) for its data, not per-item permissions.
The [RBAC + Guest initiative](initiatives/rbac-guest.md) adds role-based permission
middleware and an anonymous guest scope for BagiBill (cookie token → hashed row in `guests`,
bills stored in SQLite under `guest:<hash>` with a configurable count limit).

## 8. Data and persistence

- One SQLite database, default `backend/data/my-notes.db`. It holds accounts, notes, arisan,
  vault rows, sessions, and chat history.
- WAL journal mode, foreign keys enabled, `busy_timeout` 5 seconds, pool max 5 connections.
- Schema is created at startup with `CREATE TABLE IF NOT EXISTS` statements. There is no
  migrations table; column additions (arisan groups, per-account `user_id`) use
  `PRAGMA table_info` checks in `ensure_schema` / `ensure_identity`.
- On first start with an empty `users` table, the owner is seeded from `AUTH_*` and existing
  notes, arisan groups, vault items, and sessions are backfilled to that owner. The API
  refuses to serve if no owner account exists (`db::require_owner_account`).
- Chat history is append-only in `chat_messages`; the only chat updates are member read
  cursors, group metadata, and hide-for-self cursors. Online presence is derived from memory
  and is lost on restart (except `users.last_seen_at`).
- See [Database](database.md) for tables, indexes, relationships, and backup guidance.

## 9. Security posture

### Strengths

- Session cookies are opaque, `HttpOnly`, and `SameSite=Lax`; the token is not readable by
  page scripts.
- Passwords are stored as salted Argon2id hashes, never in plaintext or reversible form.
- Login uses a small failure delay, per-IP throttling, and optional Turnstile bot protection.
- Every notes, arisan, vault, stats, chat, and AI query is scoped by `user_id`; owner-only
  routes are gated by `require_owner` or `require_ai_owner`. There is no public sign-up path.
- Chat responses and the SSE stream are marked `no-store` / `no-transform`; conversations
  are readable only by their current members, and non-members receive `404`.
- The API logs method/path/status via `TraceLayer`, not request bodies; credentials are not
  written to logs by the application.
- CORS is restricted to configured origins.
- All SQL uses bound parameters.
- The browser never receives account passwords or hashes; only the session cookie.
- No secrets are stored in the frontend bundle. `API_URL` is server-only.
- Vault secrets are encrypted at rest with XChaCha20-Poly1305, a random 24-byte nonce per
  write, and the item id as associated data. The key is a separate 32-byte file (`0600`).
- Vault responses, including errors, send `Cache-Control: no-store`.
- Vault data requires a fresh password unlock; a stolen session cookie alone is insufficient.

### Residual risks and non-goals

- Multi-account, but not multi-tenant: no organizations, no per-item sharing, and no
  finer-grained roles. Every account can see only its own data, while the owner manages
  accounts.
- The vault key file is shared by all accounts. Vault isolation is an application-level
  `user_id` filter, not cryptographic separation; anyone with the key file and database can
  decrypt every account's secret values. See
  [ADR-010](decisions.md#adr-010--per-account-data-with-a-shared-vault-key).
- Notes, arisan data, and chat messages are stored **in plaintext** in SQLite. Anyone with
  the database file can read every account's data and conversations.
- Vault metadata (title, username, bank name, holder name, notes, timestamps) is also
  plaintext; only the password/account-number value is encrypted.
- Losing the vault key file makes vault secrets permanently unrecoverable. Back it up
  separately from the database.
- A compromised host, process memory, browser extension, XSS, or clipboard monitor can read
  decrypted vault data while it is in use.
- No CSRF token. `SameSite=Lax` plus JSON content types mitigates common cross-site form
  attacks, but this is not a complete CSRF defense.
- Login throttling is in-memory, per process, and per IP; there is no account lockout or
  MFA. Password reset exists only as an owner action, not self-service. Vault unlock has
  only the 350 ms delay and is not rate-limited. Chat sending has no throttle and no
  moderation tools.
- Chat presence is visible instance-wide by design; it reveals who is connected. Presence
  and SSE fan-out are per process, so a restart briefly shows everyone offline.
- Any group member can remove another member, and only the creator can delete a group.
  Removing the creator transfers ownership; there is no separate admin role or audit trail
  for membership changes.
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
| Account disabled by the owner | Its sessions are deleted; API returns `401` and login is refused. | Ask the owner to re-enable the account. |
| No owner account in `users` | API refuses to start (`require_owner_account`). | Run the `add-user` CLI with `--make-owner`; see [Operations](operations.md). |
| Database locked | sqlx waits up to 5 s, then returns an error; API maps it to `500`. | Reduce concurrent writers; check for stuck processes. |
| SQLite file missing | API creates the file and schema at startup. | None. |
| Invalid config | API fails at startup with a validation message. | Fix `.env`; see [Operations](operations.md). |
| Proxy timeout (15 s) | JSON requests fail as `502` from the proxy. The chat SSE route has no timeout. | Check API latency and database health. |
| SSE stream blocked or buffered | Chat still loads, but live updates stop; the page falls back to 15 s polling. | Check the frontend proxy and reverse-proxy buffering; see [Operations](operations.md). |
| Backend restart | Sessions persist in SQLite, so logins survive. Vault unlock state and chat presence reset; clients reconnect. | Unlock the vault again; chat reconnects automatically. |
| Vault key missing with existing items | API refuses to start with `vault key file is missing; existing vault items cannot be decrypted`. | Restore the matching key file; do not generate a new one. |
| Vault key wrong length/unreadable | API refuses to start with a path-free error. | Restore a valid 32-byte key file with `0600`. |
| Vault locked | Data routes return `423`; client shows the password gate. | Unlock with that account's login password. |
| Vault ciphertext corrupt or encrypted with another key | `500`; details are logged without plaintext or ciphertext. | Restore the database/key pair from the same backup. |
| Clock skew | Session/vault expiry and arisan due checks are enforced server-side; the client clock drives UI countdowns only. | Fix host clock if behavior is inconsistent. |

## 11. Known limitations

- Multiple accounts, but only the owner can create, disable, enable, or reset them; accounts
  cannot be deleted, and users cannot change their own password or display name.
- `users.username` is unique and normalized to lower case, but the schema does not enforce a
  single owner row; keep one owner by convention and through the `add-user` CLI.
- List endpoints are unpaginated and return full result sets.
- No API versioning.
- Integration tests cover the main HTTP flows against a temporary SQLite database
  (`backend/tests/api.rs`); edge-case coverage is still thin. The frontend has
  `svelte-check` only.
- No CI configuration.
- The SPA shell is client-rendered; unauthenticated users can briefly see the shell before
  the guard redirects. Data remains protected by the API.
- There is no global `+error.svelte`; unmatched routes use SvelteKit defaults.
- Some modals lack full focus trapping and scroll locking (see [Frontend](frontend.md)).
- Arisan relationships are logical; the schema does not declare foreign keys for participants
  and draws (see [Database](database.md)).
- No metrics, tracing spans, or structured audit events beyond HTTP method/path/status logs.
- Login throttling is process-local; restarting the API clears it. No account lockout, MFA,
  or self-service password reset.
- Notes, arisan data, chat messages, group titles, and vault metadata are unencrypted at
  rest. Only vault secret values are encrypted, and all accounts share one vault key.
- Vault unlock state and chat presence are process-local; multiple API instances would not
  share them.
- There is no vault key rotation command.
- Chat has no message delete/retention, attachments, typing indicators, public invite links,
  or send throttle.

## 12. Directory map

```text
my-notes/
├── backend/
│   ├── src/
│   │   ├── main.rs              # bootstrap, tracing, shutdown
│   │   ├── config.rs            # env parsing/validation
│   │   ├── db.rs                # pool, pragmas, schema, identity + chat migrations
│   │   ├── error.rs             # AppError → JSON
│   │   ├── identity.rs          # username/display name/password validation
│   │   ├── models.rs            # Note model + validation
│   │   ├── password.rs          # Argon2id hash/verify
│   │   ├── vault.rs             # key file, crypto, unlock state
│   │   ├── chat.rs              # conversations, read cursors, SSE hub, presence
│   │   ├── bin/add-user.rs      # account CLI (create/reset/promote)
│   │   └── routes/
│   │       ├── mod.rs           # AppState, router, CORS, no-store
│   │       ├── auth.rs          # login/logout/me, session/owner middleware
│   │       ├── users.rs         # owner-only account management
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
│   │   ├── routes/              # /, /login, /arisan, /vault, /users, /chat, /api/*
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
- [Chat feature](features/chat.md)
