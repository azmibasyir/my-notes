# RBAC + Guest initiative — roles, permissions, and limited anonymous bill split

| | |
| --- | --- |
| Status | **Implemented** (2026-12-21) — phases 1–6 landed |
| Audience | Owner, contributor, reviewer |
| Last updated | 2026-12-21 |
| Related | [Docs index](../README.md) · [Project plan](../plan.md) · [Architecture](../architecture.md) · [Database](../database.md) · [API reference](../api.md) · [Frontend](../frontend.md) · [Decisions](../decisions.md) |
| Implementation home | `backend/` (Rust API, middleware + migrations) · `frontend/` (SvelteKit guard + sidebar + `/users`) |

This document plans **role-based access control (RBAC)** for my-notes plus a **limited
guest mode** that lets an anonymous visitor use BagiBill without an account.

## 1. Summary

- Replace the binary `is_owner` flag with four roles: **`owner`, `admin`, `member`,
  `guest`**, stored in `users.role` and backed by `roles` / `role_permissions` tables.
- Enforce **permission checks in the Rust API** (the single source of truth) through a
  `require_permission("<perm>")` middleware on each route group.
- **Guest** = anonymous visitor with no account. A server-issued opaque cookie token
  identifies the guest device; guest bills live in the normal `billsplit_bills` table
  scoped by `user_id = "guest:<sha256(token)>"`.
- Guests can only use **BagiBill**: create/edit/delete/share bills and open the public
  `/bagi/{token}` page. They are limited to **N bills** (configurable, default 5) and the
  guest identity expires after **M days** (configurable, default 30).
- **AI stays owner-only.** **User management** is available to owner and admin. **Kontrakan**
  is not available to guests. All data stays isolated per account (guests included).

## 2. Context and problem

Today the API has a single privilege bit:

- `users.is_owner` (0/1); `AuthUser { is_owner }`; `require_owner` and `require_ai_owner`
  middleware; owner-only `/api/users*` and `/api/ai*` routers (`backend/src/routes/mod.rs`).
- The frontend hides the `/users` and `/ai` menus and redirects non-owners away
  (`frontend/src/routes/+layout.ts`).
- Every data table already isolates rows by `user_id` (notes, arisan, vault, chat,
  billsplit, invoice, kontrakan), so RBAC only decides **which features** are available,
  not **which rows** are visible.

Two needs are not covered:

1. More than "owner vs member": an **admin** should manage users, an **owner** alone keeps
   AI, and **members** use the regular app.
2. **Anonymous guests** should be able to split a bill (BagiBill) without an account,
   with a hard limit on how much they can store, and without exposing any account data.

## 3. Roles and permissions

| Permission | Covers | owner | admin | member | guest |
| --- | --- | :-: | :-: | :-: | :-: |
| `notes` | `/api/notes*`, `/api/stats` | ✓ | ✓ | ✓ | – |
| `arisan` | `/api/arisan*` | ✓ | ✓ | ✓ | – |
| `vault` | `/api/vault*` | ✓ | ✓ | ✓ | – |
| `chat` | `/api/chat*` | ✓ | ✓ | ✓ | – |
| `billsplit` | `/api/billsplit*` | ✓ | ✓ | ✓ | ✓ (limit N) |
| `invoice` | `/api/invoices*` (proxy → Go) | ✓ | ✓ | ✓ | – |
| `kontrakan` | `/api/kontrakan*` (proxy → Go) | ✓ | ✓ | ✓ | – |
| `users` | `/api/users*` | ✓ | ✓ | – | – |
| `ai` | `/api/ai*` | ✓ | – | – | – |

Rules:

- **Owner is the only role that may manage roles** (assign/change `owner`) and is the only
  role that can use AI.
- **Admin** manages users (create/list/disable/reset password/change role) but may not
  change an `owner` account or promote anyone to `owner`; the last owner cannot be demoted.
- **Guest** may only call billsplit routes and the public share endpoint. Everything else
  returns `401`/`403`.
- Permission checks happen in the API. The frontend guards/menus are cosmetic.

### Data model

```sql
-- roles: fixed names, seeded on migration
CREATE TABLE roles (name TEXT PRIMARY KEY);

CREATE TABLE role_permissions (
    role TEXT NOT NULL REFERENCES roles (name) ON DELETE CASCADE,
    permission TEXT NOT NULL,
    PRIMARY KEY (role, permission)
);

-- users: add the role; is_owner stays as a compatibility column kept in sync
ALTER TABLE users ADD COLUMN role TEXT NOT NULL DEFAULT 'member';
-- Backfill: is_owner = 1 → owner, else member.

-- guests: one row per anonymous visitor (server-issued cookie token, hashed)
CREATE TABLE guests (
    token_hash TEXT PRIMARY KEY,       -- sha256(cookie token), hex
    created_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    expires_at TEXT,                   -- NULL = never expires
    ip_hash TEXT                       -- optional, for abuse limits
);
```

`billsplit_bills` keeps its `user_id TEXT NOT NULL` column but **drops the
`REFERENCES users(id) ON DELETE CASCADE`** for guest rows: guests are not rows in `users`.
Guest bills use `user_id = 'guest:<token_hash>'`; user bills keep the UUID. Every existing
query (`WHERE user_id = ?`) keeps working through a small helper that returns the owner
scope for the authenticated user or guest.

Alternative considered: a dedicated `owner_kind` + `owner_id` pair on every table. Rejected
for minimum change; the `"guest:<hash>"` prefix is easy to distinguish and to purge.

## 4. Guest mode

### Identity

- A request without a valid session cookie is a **guest** only on routes that allow guests
  (billsplit). On all other routes it stays `401`, as today.
- On the first guest billsplit request, the API creates a random 32-byte token
  (base64url), stores only its SHA-256 hash in `guests`, and sets the cookie
  `my_notes_guest=<token>; Path=/; HttpOnly; SameSite=Lax; Max-Age=<GUEST_TTL_DAYS>*86400`
  (plus `Secure` when `COOKIE_SECURE=true`).
- Subsequent guest requests resolve the cookie → `guests` row → guest scope. An expired
  or unknown token is treated as a new guest.
- The cookie is the key only; **the data is stored in SQLite**, not in the cookie.

### Scope and limits

- Guest scope = `guest:<sha256(token)>`. Guests never see, edit, or delete other guests'
  or accounts' bills (existing `user_id` filters already guarantee this).
- **Bill count limit**: configurable, default 5.
  - Enforced on `POST /api/billsplit/bills` (create): count existing bills for the guest
    scope; if `>= limit` return `403` with a clear message, e.g. "Tamu maksimal 5 bill.
    Masuk untuk menyimpan lebih banyak."
  - Editing, deleting, and share-link creation on a guest's own bill are allowed and do
    not count as new bills.
  - `0` means no limit (disabled); `BILLSPLIT_GUEST_ENABLED=false` disables guest mode.
- **Expiry**: `GUEST_TTL_DAYS` (default 30, `0` = never). Expired guests and their bills
  are purged by a cleanup (on startup + periodically, or lazily on access).
- **Rate limit**: guest bill creation reuses the per-IP limiter pattern to prevent spam.

### Configuration (backend `.env`)

| Variable | Default | Meaning |
| --- | --- | --- |
| `BILLSPLIT_GUEST_ENABLED` | `true` | Enable anonymous guest BagiBill |
| `BILLSPLIT_GUEST_MAX_BILLS` | `5` | Max bills per guest (`0` = unlimited) |
| `BILLSPLIT_GUEST_TTL_DAYS` | `30` | Guest cookie/data lifetime (`0` = never) |

### Endpoints

Existing endpoints unchanged in shape. Guest-relevant behavior:

- `GET /api/billsplit/bills` — guest: list own bills (most recent first).
- `POST /api/billsplit/bills` — guest: create; subject to the bill limit.
- `PATCH/DELETE /api/billsplit/bills/{id}` — guest: only own bills.
- `POST /api/billsplit/bills/{id}/share` — guest: allowed
  (public share link `/bagi/{token}` stays unchanged).
- `GET /api/billsplit/share/{token}` — public, no cookie needed (unchanged).
- Everything else (notes, arisan, vault, chat, invoice, kontrakan, ai, users) — `401`
  without a session; `403` when a session lacks the permission.
- `GET /api/auth/me` — adds `role` and `permissions`; for a guest returns
  `{ role: "guest", permissions: ["billsplit"], ... }` with `id` = guest scope (or a
  dedicated guest block).

### Frontend

- `SessionUser` gains `role` and `permissions`.
- `+layout.ts`: map path → permission
  (`/billsplit` → `billsplit`, `/invoice` → `invoice`, `/kontrakan` → `kontrakan`,
  `/vault` → `vault`, `/arisan` → `arisan`, `/chat` → `chat`, `/ai` → `ai`,
  `/users` → `users`, `/` notes → `notes`). Guests without a session are redirected to
  `/login` for everything except `/billsplit` and the public `/bagi/{token}`.
- Login page: a **"Lanjut sebagai tamu"** button that opens `/billsplit` as a guest.
- Sidebar: render entries by permission; guests see only BagiBill.
- BagiBill list: show guest quota ("3/5 bill terpakai") and a "Masuk untuk lebih banyak"
  call to action when near the limit.

## 5. Backend changes

- `AuthUser` adds `role: String` and `permissions: Vec<String>`; `require_auth` loads them
  with one join/query per request (roles/permissions are tiny and cacheable).
- New middleware `require_permission(perm: &'static str)`: owner always passes; others
  need the permission; missing → `403`. Applied per route group in `routes/mod.rs`:
  notes/stats → `notes`, arisan → `arisan`, vault → `vault`, chat → `chat`,
  billsplit → `billsplit`, users → `users` (admin+owner), ai → `ai` (owner only).
- `require_owner` / `require_ai_owner` are replaced (or kept as thin wrappers) by the
  permission middleware: users → `users`, ai → `ai`.
- Guest-aware auth: `require_auth` / a new `require_guest_or_auth` resolves the session
  cookie, else the guest cookie (creating one on billsplit when guest mode is on). The
  guest gets `AuthUser { id: "guest:<hash>", role: "guest", permissions: ["billsplit"] }`.
- Users API: `role` in list/create/update; only owner may set `role = owner`; last owner
  cannot be demoted/disabled; admin cannot modify owner accounts.
- `GET /api/roles` (owner/admin): list roles + permissions for the `/users` UI.
- Proxy for Go services (`/api/invoices`, `/api/kontrakan`): today they call
  `/api/auth/me` and return `401` if not authenticated. They must also check the caller's
  `permissions` for `invoice` / `kontrakan` — guests get `403`. (No Go service changes
  are required for guests since guests never reach them.)

## 6. Frontend changes

- `types.ts`: `SessionUser { role, permissions }`, `UserSummary { role }`, `Role`.
- `+layout.ts` and `Sidebar.svelte`: permission-based guards and menus.
- `/users`: role select per user (owner/admin only), role + permission summary.
- Login page guest entry.
- BagiBill quota messaging.

## 7. Migration and compatibility

- Idempotent migration: create `roles`, `role_permissions`, `guests`, add `users.role`
  and backfill (`is_owner=1` → `owner`, else `member`). Seed the four roles and their
  permissions.
- `is_owner` remains in the schema and in `SessionUser` (computed as `role == "owner"`)
  so existing clients keep working.
- All accounts keep their data: account rows are untouched; RBAC only changes which
  feature endpoints they can call.
- `billsplit_bills.user_id` loses the FK constraint. On user deletion, bills are deleted
  explicitly (already the behavior via cascade — move the delete into the handler/trigger).
- Guest rows are purged after `GUEST_TTL_DAYS`; user bills are never touched by the purge.

## 8. Testing

- Rust unit tests: permission matrix (each role × permission), guest token creation and
  hash-only storage, guest bill limit (create N+1 → 403), guest TTL expiry, admin/user
  role rules (admin cannot touch owner; last owner cannot be demoted).
- Rust integration tests: guest create/list/share without cookie; guest blocked from
  notes; admin can list/create users and cannot change owner.
- Playwright E2E: guest opens `/billsplit` without login, creates 5 bills, the 6th is
  refused with the quota message, share link works; member sees no `/users` and `/ai`;
  admin sees `/users`; owner sees `/ai`; permissions reflected in the sidebar.

## 9. Phases

1. **Migration + roles/permissions tables + backfill** (no behavior change yet).
2. **AuthUser permissions + `require_permission` middleware** on all routes; owner/admin/
   member behavior verified; users API role management.
3. **Guest auth + guest cookie + billsplit limit/TTL + env config**.
4. **Frontend**: SessionUser, layout guard, sidebar, `/users` role UI, login "masuk sebagai tamu",
   quota message.
5. **Docs**: update API reference, database, architecture, frontend, operations, README.
6. **Tests** (Rust + Playwright) and CI.

## 10. Out of scope / deferred

- Guest access to any feature other than BagiBill (notes, invoice, kontrakan, etc.).
  **Arisan for anonymous guests is planned separately** in
  [arisan-guest.md](arisan-guest.md) (proposed).
- Claiming/merging guest bills into a user account after login.
- Per-user custom permissions (roles are fixed; permissions per role are data-driven).
- Guest notifications, analytics, or IP-level banning beyond the rate limiter.
- Changing the Go invoice/kontrakan services (they remain session-authenticated; the
  SvelteKit proxy enforces `invoice` / `kontrakan` permissions before calling them).
