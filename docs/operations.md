# Operations

| | |
| --- | --- |
| Status | Implemented |
| Audience | Operators, self-hosters, maintainers |
| Last verified | 2026-12-03 |
| Related | [Architecture](architecture.md) · [Database](database.md) · [API reference](api.md) |

## 1. Purpose

This document covers running, configuring, deploying, backing up, and troubleshooting
my-notes. It assumes a single-user, self-hosted installation. The vault stores encrypted
secrets in the database with a local key file; see [features/vault.md](features/vault.md) for
the design.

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

# create backend/.env from the example, then set credentials
cp backend/.env.example backend/.env
# edit backend/.env: AUTH_USERNAME, AUTH_PASSWORD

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
| `AUTH_USERNAME` | none | **Yes** | Non-empty after trimming |
| `AUTH_PASSWORD` | none | **Yes** | At least 8 characters; not trimmed |
| `SESSION_DAYS` | `90` | No | Integer 1–90; remembered sessions |
| `SESSION_SHORT_HOURS` | `12` | No | Integer 1–720; sessions without "remember" |
| `COOKIE_SECURE` | `false` | No | Truthy: `true`, `1`, `yes`, `on`; adds `Secure` to cookies |
| `VAULT_KEY_FILE` | `data/vault.key` | No | Path to the 32-byte vault key; relative paths resolve from the process working directory |
| `VAULT_UNLOCK_MINUTES` | `15` | No | Integer 1–60; how long an unlock lasts per session |
| `RUST_LOG` | unset | No | If set, overrides `LOG_LEVEL` |

`AUTH_USERNAME` and `AUTH_PASSWORD` are compared directly at login. They are **not** stored in
the database. Changing them does not invalidate existing sessions; see
[Troubleshooting](#10-troubleshooting).

The vault key file is created automatically on first startup **only when the vault is empty**.
The application writes 32 random bytes with mode `0600` and creates the parent directory with
mode `0700` if needed. If the file is missing while `vault_items` already contains rows, the
API refuses to start — it cannot decrypt existing items without the key. A key file with the
wrong length is also a startup error.

### 4.2 Frontend

| Variable | Default | Where | Notes |
| --- | --- | --- | --- |
| `API_URL` | `http://127.0.0.1:8090` | `frontend/.env` or process env | Server-side only; target of the `/api/*` proxy |
| `PORT` | `3000` | Process env | adapter-node listen port for `node build` |
| `ORIGIN` | — | Process env | Public origin when behind a TLS terminator |

`API_URL` is declared as private in `frontend/src/env.ts`; it is never sent to the browser.

Example `frontend/.env`:

```dotenv
API_URL=http://127.0.0.1:8090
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
make fmt      # cargo fmt
make clippy   # cargo clippy -D warnings
```

`make check` does not run tests. There is no frontend test suite.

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

For a complete Sumopod VPS walkthrough — systemd units, Nginx, TLS, Cloudflare Tunnel, and
backups — see [the Sumopod installer](../installer.md).

### 5.4 Health check

```bash
curl -fsS http://127.0.0.1:8090/api/health
# {"status":"ok"}
```

This checks that the API is serving; it does not query SQLite. A `200` does not guarantee the
database is writable.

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
- The database is plaintext except for `vault_items.secret_enc`. Treat it as sensitive
  personal data.
- The key file is stored unencrypted on the host. Anyone who can read both the database and
  the key can decrypt vault items; host-level access control is the boundary.
- Run a single API process. Unlock state is held in that process's memory; multiple replicas
  would not share unlocks and would use the same key file.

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
- Restrict access; backups contain notes, arisan data, session tokens, and — if bundled —
  the key that decrypts vault secrets.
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

- [ ] Change `AUTH_PASSWORD` from the example; use a long, unique passphrase.
- [ ] Keep `AUTH_USERNAME`/`AUTH_PASSWORD` out of version control and shell history.
- [ ] Serve over HTTPS; set `COOKIE_SECURE=true`.
- [ ] Bind the API to `127.0.0.1`; do not expose port 8090.
- [ ] Put a reverse proxy or TLS terminator in front of the node server.
- [ ] Restrict filesystem permissions on the database, WAL files, and `.env`.
- [ ] Encrypt and restrict backups.
- [ ] Keep Rust, Node, and dependencies updated.
- [ ] Review `CORS_ALLOWED_ORIGINS`; remove origins you do not use.
- [ ] Confirm no secrets, database, or key files are committed (`git status`).
- [ ] Keep `VAULT_KEY_FILE` at mode `0600` in a `0700` directory, outside the web root.
- [ ] Back up the vault key separately from the database and test a restore.
- [ ] Keep the API at a single process so unlock state behaves as documented.
- [ ] Consider lowering `VAULT_UNLOCK_MINUTES` if the device is shared.

Known security limitations (see [Architecture](architecture.md#9-security-posture)):

- Single user; no roles, MFA, rate limiting, or account lockout.
- No CSRF token; relies on `SameSite=Lax`.
- Notes and arisan data are unencrypted at rest; only vault secrets are encrypted.
- Vault metadata (titles, usernames, bank names, holder names, notes) is plaintext.
- The vault key is unencrypted on the host; filesystem access defeats at-rest encryption.
- Vault unlock state is in memory: a restart, logout, lock, or expiry requires the password
  again, and multiple API replicas do not share unlocks.
- Changing credentials does not revoke existing sessions.
- No audit log.

## 10. Troubleshooting

| Symptom | Likely cause | Action |
| --- | --- | --- |
| API exits at startup with a config error | Missing `AUTH_USERNAME`/`AUTH_PASSWORD`, password < 8 chars, invalid `HTTP_ADDR`, invalid `VAULT_UNLOCK_MINUTES`, or empty CORS list | Fix `backend/.env`; check the error message |
| API exits with "vault key file is missing; existing vault items cannot be decrypted" | `vault_items` has rows but `VAULT_KEY_FILE` is absent (or points elsewhere) | Restore the key file or fix the path; do not delete vault rows to get around it |
| API exits because the vault key has an unexpected length | Key file is not 32 raw bytes (for example, it was copied as text or truncated) | Restore the original key; if the vault has never held items, delete the file and let startup recreate it |
| Vault returns `403 Password salah.` | Unlock password does not match `AUTH_PASSWORD` | Re-enter the login password; a failure is delayed ~350 ms |
| Vault returns `423` / "Brankas terkunci" | The 15-minute unlock expired, the API restarted, or the session was logged out | Unlock again with the login password |
| Vault item read fails with `500` | Key does not match the rows, or ciphertext is corrupt | Restore the correct key from backup; check API logs |
| Brankas asks for the password after every restart | Expected: unlock state is in memory | Enter the password; raise `VAULT_UNLOCK_MINUTES` if needed |
| Browser shows "Tidak dapat terhubung ke server API." (`502`) | API down, wrong `API_URL`, or proxy timeout | Start the API; verify `API_URL`; check the API port |
| Login succeeds but the next request is `401` | Cookie not stored (wrong origin, `Secure` over HTTP, proxy not forwarding cookies) | Use one origin; set `COOKIE_SECURE` correctly; inspect `Set-Cookie` |
| Redirect loop between `/login` and `/` | `/api/auth/me` returns `401` but the login request fails, or cookie is dropped | Check cookie attributes and proxy headers |
| Logged out after a restart | Session row was deleted, or the database path changed | Verify `DATABASE_URL` is stable and absolute in production |
| Old password still works after changing `AUTH_PASSWORD` | Existing sessions are not invalidated | Delete rows from `sessions`, or log out; see below |
| `database is locked` / `500` on writes | Long-running writer or too many concurrent writes | Check for stuck processes; WAL allows one writer |
| Port already in use | Another process on 8090/5173/3000 | Stop it or change the port |
| CORS error when calling the API directly | Origin not in `CORS_ALLOWED_ORIGINS` | Add the origin or use the same-origin proxy |
| Blank page after production build | `ORIGIN`/asset base mismatch, or node server not running | Set `ORIGIN`; check the node logs |
| Theme flashes on load | `app.html` pre-paint script unavailable | Check that the script is present and storage is allowed |
| Duck race silent | Browser blocked audio before a gesture | Click the speaker button or anywhere in the page to unlock |
| Stale frontend behavior in dev | Vite module cache | Restart `make dev`; hard-refresh the browser |

### Revoke all sessions

There is no logout-all endpoint. To force re-login for every browser:

```bash
sqlite3 /var/lib/my-notes/my-notes.db "DELETE FROM sessions;"
```

Then restart or just let clients receive `401` on their next request. This is a destructive
operation; back up first and confirm you intend to sign out every device.

## 11. Upgrade procedure

1. Back up the database **and the vault key file**.
2. Stop the API and frontend server.
3. Update the code and dependencies.
4. Run checks:
   ```bash
   make install
   make check
   ```
5. Build:
   ```bash
   make build
   ```
6. Start the API; `ensure_schema` and `migrate_arisan_groups` run automatically and are
   idempotent. The vault key is loaded at startup and must still match existing rows.
7. Start the node server.
8. Verify `/api/health`, login, notes, arisan, and a vault unlock plus item read.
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
- Run one API instance. Vault unlock state is process-local and is not shared between
  replicas.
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
