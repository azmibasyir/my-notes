# Operations

| | |
| --- | --- |
| Status | Implemented |
| Audience | Operators, self-hosters, maintainers |
| Last verified | 2026-12-04 |
| Related | [Architecture](architecture.md) · [Database](database.md) · [API reference](api.md) |

## 1. Purpose

This document covers running, configuring, deploying, backing up, and troubleshooting
my-notes. It assumes a self-hosted installation with one owner account and any number of
owner-created accounts. The vault stores encrypted secrets in the database with a local key
file shared by all accounts; see [features/vault.md](features/vault.md) for the design. Direct
and group chat messages, group titles, and membership are stored in the same database, in
plaintext; live delivery uses a long-lived SSE connection. See
[features/chat.md](features/chat.md) and §5.6.

## 2. Prerequisites

| Requirement | Version / notes |
| --- | --- |
| Rust | 1.85 or newer (edition 2024) |
| Cargo | Installed with Rust |
| Node.js | 20 or newer |
| npm | Installed with Node |
| Operating system | macOS or Linux; SQLite is bundled through sqlx |
| Ports | API `8090`, Vite `5173`, built frontend `3000` by default |
| Optional | `sqlite3` CLI for backups and inspection |

No external database server is required. The API creates the SQLite file and schema on first
start.

## 3. Quick start (development)

```bash
# from the repository root
make install

# create backend/.env from the example, then set the initial owner credentials
cp backend/.env.example backend/.env
# edit backend/.env: AUTH_USERNAME, AUTH_PASSWORD (used to seed the first owner)

make dev
```

Open <http://localhost:5173>.

`make dev` runs the API and Vite together and stops both on Ctrl-C. To run them separately:

```bash
make api   # Rust API on 127.0.0.1:8090
make web   # Vite on 5173
```

## 4. Configuration

### 4.1 Backend

Configuration is read by `backend/src/config.rs`. `dotenvy` loads `backend/.env` when present;
existing process environment variables take precedence. Unset, empty, or whitespace-only
values fall back to defaults, except `AUTH_PASSWORD`, which is used verbatim.

| Variable | Default | Required | Validation / notes |
| --- | --- | --- | --- |
| `HTTP_ADDR` | `127.0.0.1:8090` | No | Must parse as a socket address |
| `DATABASE_URL` | `sqlite://data/my-notes.db` | No | Relative paths resolve from the process working directory |
| `CORS_ALLOWED_ORIGINS` | localhost/127.0.0.1 on 5173 and 4173 | No | Comma-separated; each must start with `http://` or `https://`; at least one required |
| `LOG_LEVEL` | `info` | No | `debug`, `info`, `warn`, or `error` |
| `AUTH_USERNAME` | none | **Yes** | Non-empty after trimming; seeds the first owner only |
| `AUTH_PASSWORD` | none | **Yes** | At least 8 characters; not trimmed; seeds the first owner only |
| `SESSION_DAYS` | `90` | No | Integer 1–90; remembered sessions |
| `SESSION_SHORT_HOURS` | `12` | No | Integer 1–720; sessions without "remember" |
| `COOKIE_SECURE` | `false` | No | Truthy: `true`, `1`, `yes`, `on`; adds `Secure` to cookies |
| `VAULT_KEY_FILE` | `data/vault.key` | No | Path to the 32-byte vault key; relative paths resolve from the process working directory |
| `VAULT_UNLOCK_MINUTES` | `15` | No | Integer 1–60; how long an unlock lasts per session |
| `TURNSTILE_SITE_KEY` | empty | No | Public Turnstile site key; must be set together with the secret |
| `TURNSTILE_SECRET_KEY` | empty | No | Server-side secret; never reaches the browser |
| `TURNSTILE_EXPECTED_HOSTNAME` | empty | No | If set, the verified token must name this exact hostname |
| `TURNSTILE_ACTION` | `login` | No | Action checked on the verified token; must match the widget |
| `AI_ENABLED` | `false` | No | Truthy values enable the assistant; when false, `/api/ai/config` reports `enabled=false` and sends return `503`. The assistant is owner-only regardless of this flag |
| `BILLSPLIT_GUEST_ENABLED` | `true` | No | Allow anonymous BagiBill guests (see [RBAC + Guest](initiatives/rbac-guest.md)) |
| `BILLSPLIT_GUEST_MAX_BILLS` | `5` | No | Max bills per guest device; `0` = unlimited |
| `BILLSPLIT_GUEST_TTL_DAYS` | `30` | No | Guest cookie/data lifetime in days; `0` = never expires |
| `AI_PROVIDERS` | empty | When enabled | JSON array of up to 8 ordered providers; required when `AI_ENABLED=true` |
| `AI_RPM_PER_USER` | `10` | No | Integer 1–1000; AI requests per account per minute |
| `AI_DAILY_REQUESTS_PER_USER` | `100` | No | AI requests per account per local day (user timezone) |
| `AI_DAILY_TOKENS_PER_USER` | `100000` | No | AI tokens per account per local day |
| `AI_REQUEST_TIMEOUT_SECONDS` | `60` | No | Integer 1–300; total provider request timeout |
| `AI_FIRST_TOKEN_TIMEOUT_SECONDS` | `20` | No | Integer 1–`AI_REQUEST_TIMEOUT_SECONDS`; time allowed before the first streamed token |
| `RUST_LOG` | unset | No | If set, overrides `LOG_LEVEL` |

`AUTH_USERNAME` and `AUTH_PASSWORD` are **only used to seed the first owner** when the
`users` table is empty. They are still validated on every startup, so they must remain set
even after seeding, but changing them later has no effect on existing accounts or sessions.
Accounts and Argon2id password hashes live in the `users` table. Manage later accounts
through `/users` or the `add-user` CLI (§5.5); see [Troubleshooting](#10-troubleshooting).

Login failures are throttled in memory: 5 failures from one client address within 15 minutes
block that address for 15 minutes. The address comes from `X-Forwarded-For`, which the
SvelteKit proxy sets from `getClientAddress()`. If the proxy cannot determine the real client
address, all users share one bucket; configure `ADDRESS_HEADER`/`XFF_DEPTH` for the frontend
(see §4.2). The limiter resets when the API restarts and is not shared between processes.

Cloudflare Turnstile is optional. Without `TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET_KEY` the
login page hides the widget and the API skips verification; setting only one of the two is a
startup error. When enabled, the API calls Cloudflare's siteverify endpoint on every login and
fails closed if it is unreachable. Set `TURNSTILE_EXPECTED_HOSTNAME` in production so a token
minted for another site cannot be replayed against yours.

The vault key file is created automatically on first startup **only when the vault is empty**.
The application writes 32 random bytes with mode `0600` and creates the parent directory with
mode `0700` if needed. If the file is missing while `vault_items` already contains rows, the
API refuses to start — it cannot decrypt existing items without the key. A key file with the
wrong length is also a startup error.

The AI assistant is off unless `AI_ENABLED=true`, and only the owner account can use it:
every `/api/ai*` route runs behind `require_ai_owner` and returns `403` for members. Enabling
it requires `AI_PROVIDERS`, an
ordered JSON array of at most 8 providers. Each entry needs `id`, `label`, `protocol`
(`openai` or `anthropic`), `baseUrl`, `apiKey`, and `model`; `pricing` is optional and only
feeds cost estimates. Providers are tried in array order, falling through when one fails or
reports a balance/quota problem. API keys are read only from the environment: they are never
returned by the API and never reach the browser. Because the list is parsed only when the
feature is enabled, a dark deployment does not need valid provider JSON. Quota days follow
the timezone saved in each account's assistant settings (default `Asia/Jakarta`). When the
API runs under systemd, wrap the JSON in single quotes
(`AI_PROVIDERS='[{"id":...}]'`): systemd strips double quotes from unquoted values, which
would make the JSON invalid.

Agents and reminders need no operator action: agents are prompt presets stored under the owner
account, and due reminders are computed when the owner opens `/ai` or sends a message. There is
no scheduled job, worker, or external notification service, so an inactive owner generates no
AI traffic.
Agent instructions and reminder text are user data sent to the configured provider with the
conversation; provider keys stay server-side.

### 4.2 Frontend

| Variable | Default | Where | Notes |
| --- | --- | --- | --- |
| `API_URL` | `http://127.0.0.1:8090` | `frontend/.env` or process env | Server-side only; target of the `/api/*` proxy and the `/api/chat/events` SSE proxy |
| `PORT` | `3000` | Process env | adapter-node listen port for `node build` |
| `BODY_SIZE_LIMIT` | `512K` | Process env (`web.env`) | Max request body accepted by adapter-node. **Set `12M`** for BagiBill receipt uploads (`/api/billsplit/ocr/image` posts the photo as base64 JSON; the API accepts up to ~12 MB). Left at the default, uploads larger than 512 KB are cut off and appear as a `502`/`413` at the reverse proxy |

Receipt OCR timing: the API waits up to `OCR_TIMEOUT_SECONDS` (default 45) for the vision
provider; the SvelteKit proxy allows 60 s for `/api/billsplit/ocr/image` and `/parse` and
15 s for every other `/api/*` route. Cloudflare drops an origin response that stays silent
for ~100 s. Keep `OCR_TIMEOUT_SECONDS` at or below 60 and pick a vision model that answers
in a few seconds; if the provider is slow, the API returns `502` with the upstream reason
("Gagal membaca struk lewat OCR (...)") and logs `receipt vision OCR failed`.
| `ORIGIN` | — | Process env | Public origin when behind a TLS terminator |
| `ADDRESS_HEADER` | unset | Process env | Header adapter-node trusts for the client IP (`X-Forwarded-For` behind Nginx, `CF-Connecting-IP` behind a Cloudflare Tunnel) |
| `XFF_DEPTH` | `1` when `ADDRESS_HEADER` is set | Process env | How many proxies sit in front; selects the right hop in `X-Forwarded-For` |

`API_URL` is declared as private in `frontend/src/env.ts`; it is never sent to the browser.

The proxy overwrites `X-Forwarded-For` with `getClientAddress()` before calling the API, and
the API throttles logins by that value. Without `ADDRESS_HEADER`, adapter-node uses the socket
address; behind a reverse proxy or tunnel that is the proxy's address, so every user shares a
single rate-limit bucket. Set it to the header your proxy populates. Example behind Nginx:

```dotenv
ADDRESS_HEADER=X-Forwarded-For
XFF_DEPTH=1
```

Behind a Cloudflare Tunnel, use `ADDRESS_HEADER=CF-Connecting-IP`.

Example `frontend/.env`:

```dotenv
API_URL=http://127.0.0.1:8090
# ADDRESS_HEADER=X-Forwarded-For
# XFF_DEPTH=1
```

## 5. Running

### 5.1 Development

| Process | Command | Address |
| --- | --- | --- |
| API | `make api` or `cd backend && cargo run --bin my-notes-api` | `127.0.0.1:8090` |
| Web | `make web` or `cd frontend && npm run dev` | `localhost:5173` |
| Both | `make dev` | — |

### 5.2 Checks

```bash
make check    # cargo check + svelte-check
make test     # cargo test: unit tests + backend/tests/api.rs
make fmt      # cargo fmt
make clippy   # cargo clippy -D warnings
```

`make check` does not run tests. `make test` runs the Rust unit tests and the HTTP
integration tests, which build the real router against a temporary SQLite database and vault
key. There is no frontend test suite.

### 5.3 Production build

```bash
make build
```

This runs `cargo build --release` and `npm run build`. Artifacts:

- API binary: `backend/target/release/my-notes-api`
- Frontend server: `frontend/build`

Run the API from a directory where `DATABASE_URL` resolves correctly:

```bash
cd backend
DATABASE_URL=sqlite:///var/lib/my-notes/my-notes.db \
AUTH_USERNAME=... AUTH_PASSWORD=... \
./target/release/my-notes-api
```

Run the frontend server:

```bash
cd frontend
API_URL=http://127.0.0.1:8090 PORT=3000 node build
```

Recommended production shape:

```text
Internet → TLS terminator / reverse proxy → node build (:3000) → Rust API (:8090) → SQLite
```

Only the TLS terminator should be publicly reachable. Bind the API to `127.0.0.1` and keep
port 8090 off the public interface. Set `COOKIE_SECURE=true` when the public origin is HTTPS.

### 5.4 Health check

```bash
curl -fsS http://127.0.0.1:8090/api/health
# {"status":"ok"}
```

This checks that the API is serving; it does not query SQLite. A `200` does not guarantee the
database is writable.

### 5.5 Account management CLI

`backend/src/bin/add-user.rs` is the break-glass tool: it works when nobody can log in and
uses the same `DATABASE_URL` and `AUTH_*` configuration as the API (the `AUTH_*` values are
still required by config validation, even though they are not used once the owner exists).

```bash
cd backend

# create a normal account (display name defaults to the username)
read -rs PASSWORD && printf '%s\n' "$PASSWORD" | cargo run --bin add-user -- \
  --username alice --display-name "Alice"

# reset a password; also deletes that account's sessions
read -rs PASSWORD && printf '%s\n' "$PASSWORD" | cargo run --bin add-user -- \
  --username alice --reset-password

# promote an account to owner (demotes others, re-enables it, backfills legacy rows)
cargo run --bin add-user -- --username azmi --make-owner
```

Notes:

- The password is the first line of stdin; use `read -rs` so it is not echoed or kept in shell
  history. New and reset passwords must be 12–200 characters.
- The CLI hashes with Argon2id and never prints the password.
- Creating an existing account without `--reset-password`/`--make-owner` exits with an error.
- There is no delete command. Disable an account instead.
- If accounts exist but none has `is_owner = 1`, the API refuses to start; run `--make-owner`
  to recover without losing data.

### 5.6 Chat and AI SSE through a reverse proxy

The browser opens `GET /api/chat/events` and keeps it open. SvelteKit's dedicated proxy route
forwards it without its own timeout, but an intermediate reverse proxy can still break it by
buffering or by closing idle connections. The API sends a keep-alive comment every 20
seconds, so an idle timeout above 20 seconds is enough; 3600 seconds is a safe default.

AI answers stream from `POST /api/ai/conversations/{id}/messages` (and the retry endpoint),
proxied by SvelteKit's `/api/ai/[...path]` route. These streams are short-lived but still
require `proxy_buffering off`; set `proxy_read_timeout` to at least
`AI_REQUEST_TIMEOUT_SECONDS` (60 by default, 300 maximum).

Example Nginx location, placed before the generic `location /`:

```nginx
location = /api/chat/events {
    proxy_pass http://127.0.0.1:3000;
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header Connection "";
    proxy_buffering off;
    proxy_cache off;
    proxy_read_timeout 3600s;
}
```

AI streams use the same rules; one location covers every AI path:

```nginx
location /api/ai/ {
    proxy_pass http://127.0.0.1:3000;
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header Connection "";
    proxy_buffering off;
    proxy_cache off;
    proxy_read_timeout 300s;
}
```

If the frontend is behind Cloudflare, keep the origin response unbuffered as above and do not
put a cache rule on `/api/chat/events` or `/api/ai/`. The API already sends
`Cache-Control: no-cache, no-transform` and `X-Accel-Buffering: no`.

Run one API process: chat presence is in memory, so two API instances would report different
online sets. SSE connections also count against the proxy's connection limits; a small
deployment should size `worker_connections` for one stream per open tab.

## 6. Data directory and permissions

- Default database: `backend/data/my-notes.db` (plus `-wal` and `-shm` while running).
- Default vault key: `backend/data/vault.key` (32 raw bytes, mode `0600`; directory `0700`).
- The application creates the directory and files if missing.
- In production, use an absolute `DATABASE_URL` and `VAULT_KEY_FILE` under a dedicated data
  directory, for example `/var/lib/my-notes/`.
- Restrict permissions to the service user, for example `chmod 700 /var/lib/my-notes` and
  `chmod 600` on the database, WAL files, and key file.
- Do not place the database or key file in a directory served by the frontend or a static
  file server.
- The database is plaintext except for `vault_items.secret_enc`; it also contains account
  metadata, Argon2id password hashes, session tokens, every account's notes and arisan data,
  and all chat messages. Chat has no at-rest encryption. Treat the database as sensitive
  personal data.
- The key file is stored unencrypted on the host and is **shared by all accounts**. Anyone who
  can read both the database and the key can decrypt every account's vault items; host-level
  access control is the boundary.
- Run a single API process. Vault unlock state and chat presence are held in that process's
  memory; multiple replicas would not share unlocks or online state, and would use the same
  key file.

## 7. Backup and restore

### Backup

Prefer SQLite's online backup while the API runs:

```bash
sqlite3 /var/lib/my-notes/my-notes.db \
  ".backup '/var/backups/my-notes/my-notes-$(date +%F).db'"
```

`VACUUM INTO` produces a compact consistent copy:

```bash
sqlite3 /var/lib/my-notes/my-notes.db \
  "VACUUM INTO '/var/backups/my-notes/my-notes-$(date +%F).db'"
```

If you copy files manually, stop the API and copy `.db`, `-wal`, and `-shm` together. A
copy of only the `.db` file while WAL contains uncheckpointed writes can lose data.

**The vault key is not inside the database.** Back up the key file separately and securely:

```bash
install -m 600 /var/lib/my-notes/vault.key \
  "/var/backups/my-notes/vault-$(date +%F).key"
```

A database backup without the matching key preserves the ciphertext but makes it
undecryptable. Keep the key out of the same unencrypted backup bundle when possible; if you
bundle them, encrypt the bundle.

### Restore

1. Stop the API.
2. Replace the database with the backup.
3. Remove stale `-wal`/`-shm` files from the replaced database.
4. Restore the matching vault key file, or point `VAULT_KEY_FILE` at it.
5. Start the API; the schema check runs automatically.

If the key does not match the restored rows, vault decryption fails with `500` and the API
logs the underlying error. Restoring the wrong key does not corrupt data, but no vault item
can be read until the correct key is back.

Test restores periodically, including a vault item read. A backup that has never been
restored is unverified.

### Retention and security

- Keep backups encrypted at rest and off the application host where possible.
- Restrict access; backups contain accounts, password hashes, notes, arisan data, chat
  messages, session tokens, and — if bundled — the key that decrypts every account's vault
  secrets.
- Never commit the database, key file, or backups to version control. `.gitignore` covers
  `/backend/data/vault.key` and the database files.
- Losing the key means losing all vault secrets permanently; there is no recovery path or
  key rotation in v1.

## 8. Logging and monitoring

- Subscriber: `tracing_subscriber` compact format.
- `LOG_LEVEL` sets the default filter; `RUST_LOG` overrides it.
- At `info`, startup/shutdown messages and server errors are logged. Per-request spans are
  `debug`.
- `TraceLayer` logs method, URI, version, latency, and status. It does not log bodies or
  headers.
- `AppError::Internal` logs the underlying error at `ERROR`; the client receives a generic
  message.
- There are no metrics, health dependencies, or audit events.

Useful commands:

```bash
# follow logs (adjust to your process manager)
journalctl -u my-notes-api -f

# show only errors
RUST_LOG=error ./target/release/my-notes-api

# verbose request tracing in development
RUST_LOG=my_notes_api=debug,tower_http=debug cargo run
```

Recommended monitoring:

- HTTP probe on `/api/health`.
- Process liveness and restart policy.
- Disk usage for the data directory and `-wal` file.
- Backup success/failure.

## 9. Security checklist

Before exposing the app:

- [ ] Set a strong `AUTH_PASSWORD` **before the first startup**; it seeds the owner and is
      ignored afterwards. Use a long, unique passphrase.
- [ ] Keep `AUTH_USERNAME`/`AUTH_PASSWORD` out of version control and shell history.
- [ ] Give each owner-created account its own password (minimum 12); do not reuse the owner
      password.
- [ ] Keep the owner account to one trusted person; only the owner can manage accounts and
      use the AI assistant (`/api/ai*` returns `403` for members).
- [ ] Serve over HTTPS; set `COOKIE_SECURE=true`.
- [ ] Bind the API to `127.0.0.1`; do not expose port 8090.
- [ ] Put a reverse proxy or TLS terminator in front of the node server.
- [ ] Set `ADDRESS_HEADER`/`XFF_DEPTH` (or `CF-Connecting-IP`) so login throttling sees real
      client addresses.
- [ ] Optionally enable Turnstile (`TURNSTILE_*`) and pin `TURNSTILE_EXPECTED_HOSTNAME`.
- [ ] Restrict filesystem permissions on the database, WAL files, and `.env`.
- [ ] Encrypt and restrict backups.
- [ ] Keep Rust, Node, and dependencies updated.
- [ ] Review `CORS_ALLOWED_ORIGINS`; remove origins you do not use.
- [ ] Confirm no secrets, database, or key files are committed (`git status`).
- [ ] Keep `VAULT_KEY_FILE` at mode `0600` in a `0700` directory, outside the web root.
- [ ] Keep `AI_PROVIDERS` API keys in `backend/.env` or the process environment only; never
      commit them, expose them to the frontend, or log them. Rotate any key that leaks.
- [ ] Back up the vault key separately from the database and test a restore.
- [ ] Keep the API at a single process so unlock state behaves as documented.
- [ ] Consider lowering `VAULT_UNLOCK_MINUTES` if the device is shared.

Known security limitations (see [Architecture](architecture.md#9-security-posture)):

- Multiple accounts, but no MFA or full account lockout. Login has an in-memory per-IP
  limiter and vault unlock has an in-memory per-account limiter (both 5 failures/15 minutes).
  Both reset when the API restarts.
- Data is isolated per account in the API, but the vault key is shared; the database owner
  (or anyone with DB + key access) can read every account's data.
- No CSRF token; relies on `SameSite=Lax`.
- Notes, arisan, and chat data are unencrypted at rest; only vault secrets are encrypted.
- AI prompts and conversation context are sent to the configured external providers. The app
  never includes vault secrets automatically, but anything a user types in `/ai` leaves the
  server, and provider availability and pricing are outside the app's control.
- Chat presence is in memory and resets on restart; there is no audit trail of who was online.
- Vault metadata (titles, usernames, bank names, holder names, notes) is plaintext.
- The vault key is unencrypted on the host; filesystem access defeats at-rest encryption.
- Vault unlock state is in memory: a restart, logout, lock, or expiry requires the password
  again, and multiple API replicas do not share unlocks.
- Changing `AUTH_*` after seeding has no effect; use the owner UI or CLI to reset passwords,
  which does revoke that account's sessions.
- No audit log.

## 10. Troubleshooting

| Symptom | Likely cause | Action |
| --- | --- | --- |
| API exits at startup with a config error | Missing `AUTH_USERNAME`/`AUTH_PASSWORD`, password < 8 chars, invalid `HTTP_ADDR`, invalid `VAULT_UNLOCK_MINUTES`, empty CORS list, or only one `TURNSTILE_*` key | Fix `backend/.env`; check the error message |
| Login returns `429` with `Retry-After` | 5 failed attempts from this address within 15 minutes | Wait for the block to expire; verify `ADDRESS_HEADER` so one user does not block everyone |
| Login returns "Verifikasi keamanan gagal" | Turnstile token missing, expired, reused, wrong hostname/action, or Cloudflare unreachable (then `500`) | Reload the page, confirm `TURNSTILE_*` keys and `TURNSTILE_EXPECTED_HOSTNAME`, and check outbound access to `challenges.cloudflare.com` |
| Turnstile widget does not render | API unreachable (config fetch failed), script blocked by an extension/adblocker, or wrong site key | Check `/api/auth/config`, allow `challenges.cloudflare.com`, compare site/secret keys |
| API exits with "vault key file is missing; existing vault items cannot be decrypted" | `vault_items` has rows but `VAULT_KEY_FILE` is absent (or points elsewhere) | Restore the key file or fix the path; do not delete vault rows to get around it |
| API exits because the vault key has an unexpected length | Key file is not 32 raw bytes (for example, it was copied as text or truncated) | Restore the original key; if the vault has never held items, delete the file and let startup recreate it |
| Vault returns `403 Password salah.` | Unlock password does not match the logged-in account's password | Re-enter that account's login password; a failure is delayed ~350 ms |
| Vault returns `423` / "Brankas terkunci" | The 15-minute unlock expired, the API restarted, or the session was logged out | Unlock again with the login password |
| Vault item read fails with `500` | Key does not match the rows, or ciphertext is corrupt | Restore the correct key from backup; check API logs |
| Brankas asks for the password after every restart | Expected: unlock state is in memory | Enter the password; raise `VAULT_UNLOCK_MINUTES` if needed |
| Browser shows "Tidak dapat terhubung ke server API." (`502`) | API down, wrong `API_URL`, or proxy timeout | Start the API; verify `API_URL`; check the API port |
| Login succeeds but the next request is `401` | Cookie not stored (wrong origin, `Secure` over HTTP, proxy not forwarding cookies) | Use one origin; set `COOKIE_SECURE` correctly; inspect `Set-Cookie` |
| Redirect loop between `/login` and `/` | `/api/auth/me` returns `401` but the login request fails, or cookie is dropped | Check cookie attributes and proxy headers |
| Logged out after a restart | Session row was deleted, or the database path changed | Verify `DATABASE_URL` is stable and absolute in production |
| Old password still works after changing `AUTH_PASSWORD` | `AUTH_*` only seed the owner; the password lives in the `users` table after first startup | Reset it via `/users` (owner) or `add-user --reset-password`; both revoke the account's sessions |
| Login fails for every account, including owner | Wrong password, disabled account, or no owner row | Reset with `add-user --reset-password`; if accounts exist but none is owner, `--make-owner`; check `disabled_at` |
| A new account gets `403` on `/api/users` | It is not owner/admin; only the `users` permission (owner + admin) may manage accounts | Use the owner/admin account, or promote with `add-user --make-owner` |
| A non-owner gets `403` on `/api/ai*` or is redirected from `/ai` | Intended: the AI assistant is owner-only | Use the owner account |
| Owner account cannot be disabled | Intended: the owner account and self-disable are protected | Use a non-owner account for day-to-day work |
| API exits with "no owner account" | Accounts exist but none has `is_owner = 1` | Run `add-user --username <name> --make-owner` |
| `database is locked` / `500` on writes | Long-running writer or too many concurrent writes | Check for stuck processes; WAL allows one writer |
| Port already in use | Another process on 8090/5173/3000 | Stop it or change the port |
| CORS error when calling the API directly | Origin not in `CORS_ALLOWED_ORIGINS` | Add the origin or use the same-origin proxy |
| Blank page after production build | `ORIGIN`/asset base mismatch, or node server not running | Set `ORIGIN`; check the node logs |
| Theme flashes on load | `app.html` pre-paint script unavailable | Check that the script is present and storage is allowed |
| Duck race silent | Browser blocked audio before a gesture | Click the speaker button or anywhere in the page to unlock |
| Chat shows everyone offline right after an API restart | Presence is in memory and starts empty | Expected; users reconnect when they open `/chat`, or within one reconnect cycle |
| Chat messages arrive only after a reload | SSE proxy buffering or an idle timeout closed the stream; polling fallback is active | Disable buffering and raise the read timeout for `/api/chat/events` (see §5.6); check the browser network tab for a stalled stream |
| `/api/chat/events` returns `502` | API down, wrong `API_URL`, or the upstream refused the connection | Start the API and check `API_URL`; the event stream does not use the generic proxy timeout |
| Chat returns `401` while other pages work | EventSource is not sending the session cookie, or the session expired mid-stream | Use the same-origin frontend; the page closes the stream on an `unauthorized` event and asks for login |
| Chat send returns `400` / `403` / `404` | Empty/oversized body, removed membership (`404`), direct rename/invite/remove (`400`), or deleting a group as a non-creator (`403`) | Refresh the conversation; only the current creator can delete the group |
| Group invite or create returns `400` | Empty/oversized title, no other members, a disabled account, or more than 50 members | Use a 1–80 character title and active accounts; keep the group at 50 members or fewer |
| Group disappears after leaving or removal | Intended: the member loses access immediately | Re-invite from a remaining member if needed; the group and messages remain |
| Stale frontend behavior in dev | Vite module cache | Restart `make dev`; hard-refresh the browser |

### Revoke all sessions

There is no logout-all endpoint. To force re-login for every browser:

```bash
sqlite3 /var/lib/my-notes/my-notes.db "DELETE FROM sessions;"
```

Then restart or just let clients receive `401` on their next request. This is a destructive
operation; back up first and confirm you intend to sign out every device.

## 11. Upgrade procedure

1. Back up the database **and the vault key file**. The group-chat upgrade runs
   `migrate_chat_conversations`, which rebuilds a legacy direct-message table in one
   transaction. It is forward-only; the backup is the rollback.
2. Stop the API and frontend server.
3. Update the code and dependencies.
4. Run checks and tests:
   ```bash
   make install
   make check
   make test
   ```
5. Build:
   ```bash
   make build
   ```
6. Start the API; `ensure_schema`, `migrate_chat_conversations`, and `ensure_identity` run
   automatically and are idempotent. On the first start after upgrading a single-user
   database, the owner is seeded/backfilled and the legacy rows receive its `user_id`; a
   legacy direct-message table is rebuilt into conversations. The vault key is loaded at
   startup and must still match existing rows.
7. Start the node server.
8. Verify `/api/health`, owner login, `/api/users`, notes and arisan for one non-owner
   account, a vault unlock plus item read, and a chat send/receive with the SSE stream.
9. Keep the previous binary, database backup, and key backup until the new version is
   verified.

There is no schema version table or down migration. A failed forward migration requires
restoring the backup. Read [Database](database.md#7-schema-creation-and-migration) before
changing schema code.

## 12. Process supervision

The repository does not include systemd units, Dockerfiles, or process managers. Any
supervisor that restarts on failure works, for example systemd, launchd, `supervisord`, or a
container orchestrator.

Requirements for the supervisor:

- Set all environment variables, or run from a directory containing the intended `.env`.
- Use absolute `DATABASE_URL` and `VAULT_KEY_FILE` paths.
- Give the service user read/write access to the data directory (the key needs read access;
  startup may need to create it when the vault is empty).
- Run one API instance. Vault unlock state and chat presence are process-local and are not
  shared between replicas.
- Restart on non-zero exit.
- Capture stdout/stderr for logs.
- Ensure the node server starts after or independently of the API; it can start first, but
  `/api/*` calls return `502` until the API is up.

## 13. Related documents

- [Architecture](architecture.md) — topology and failure modes.
- [Database](database.md) — schema, migrations, backup details.
- [API reference](api.md) — endpoints and error behavior.
- [Frontend](frontend.md) — build and runtime behavior.
- [Vault feature](features/vault.md) — implemented crypto, key management, and threat model.
- [Chat feature](features/chat.md) — transport, presence, and operational limits.
