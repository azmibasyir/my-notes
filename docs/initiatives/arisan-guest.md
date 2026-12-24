# Arisan + Guest initiative — anonymous guest access to the Arisan feature

| | |
| --- | --- |
| Status | **Superseded** (2026-12-23) by [Guest mode](guest-mode.md) — anonymous guests get a stateless "Kocok Arisan" tool instead of full Arisan; kept for history |
| Audience | Owner, contributor, reviewer |
| Last updated | 2026-12-23 |
| Related | [Docs index](../README.md) · [Guest mode](guest-mode.md) · [RBAC + Guest initiative](rbac-guest.md) · [Full architecture](../architecture-full.md) · [API reference](../api.md) · [Frontend](../frontend.md) · [Arisan mockup](arisan-guest-mockup.html) |
| Implementation home | `my-notes` (Rust guest auth + SvelteKit guard/proxy + UI) · optional `arisan` Go service (guest quota) |

This document plans letting an **anonymous guest** (no account) use the **Arisan**
feature, the same way guests can already use BagiBill. It does not change the
existing RBAC rules for real roles (`owner`, `admin`, `member`; a `guest` account
stays BagiBill-only unless decided otherwise below).

## 1. Summary

- Reuse the **existing anonymous guest identity** (`guests` table + `my_notes_guest`
  cookie, `user_id = "guest:<sha256(token)>"`) — no new identity mechanism.
- Grant anonymous guests the `arisan` permission through a new configurable gate
  `ARISAN_GUEST_ENABLED` (default `true`), mirroring `BILLSPLIT_GUEST_ENABLED`.
- The Rust `require_arisan` middleware (same pattern as `require_billsplit`) resolves a
  session **or** a guest; the SvelteKit proxy must call it instead of `GET /api/auth/me`
  so guest identity actually reaches the Go arisan service.
- Guest scope is `guest:<hash>` → the Go arisan service needs **no schema change**:
  `arisan_groups.user_id` has no FK and the proxy already sends `X-User-Id`.
- Limits: `ARISAN_GUEST_MAX_GROUPS` (default **2** groups per guest) can be enforced
  in Go (it owns `arisan.db`) or in the SvelteKit proxy; TTL and cookie reuse the
  existing `BILLSPLIT_GUEST_TTL_DAYS` (default 30 days); the existing `guests` purge
  must also delete `arisan` data (see 4.4).
- Frontend: `/arisan` opens to anonymous visitors, login page gets a "Coba arisan sebagai
  tamu" entry, guest gets a banner + quota hint, and the header "logout" becomes
  "Masuk" for guests. Other pages stay login-only.

## 2. Context and problem

Today (verified in the code):

- `backend/src/routes/mod.rs` → `protected` router wraps `/api/auth/me`, notes, vault,
  chat, users, AI with `require_auth`. **Arisan is not in that router**: the SvelteKit
  proxy `frontend/src/routes/api/arisan/[...path]/+server.ts` verifies the session by
  calling `GET /api/auth/me`, checks `permissions.includes('arisan')`, and forwards
  `X-User-Id` + `X-Internal-Auth` to the Go service (port 8094).
- Anonymous guests exist only through `require_billsplit` in
  `backend/src/routes/auth.rs`: no session cookie → reuse/create `my_notes_guest` →
  `AuthUser { id: "guest:<hash>", role: "guest", permissions: ["billsplit"] }`.
  `guests` table: `token_hash, created_at, last_seen_at, expires_at, ip_hash`.
  `rbac::purge_expired_guests` deletes expired guests + their `billsplit_bills` rows.
- `guest` **role** in `role_permissions` is `["billsplit"]` (seeded in `db.rs`), and
  `require_permission("arisan")` rejects it. The RBAC doc's out-of-scope note says
  "guest access to any feature other than BagiBill" is deferred.
- The Go arisan service trusts only `X-Internal-Auth` + `X-User-Id` (1–64 chars), stores
  `user_id TEXT NOT NULL` with no FK, and has **no limit logic** (`internal/http/handler.go`).
- `frontend/src/routes/+layout.ts` redirects every non-`/billsplit` anonymous visitor to
  `/login`; `Sidebar.svelte` gates the Arisan link on `can('arisan')`.

So the change is: give the anonymous guest the `arisan` permission (gate), make the
proxy resolve guest identity (middleware), cap what a guest can create (quota), and
open the UI. No changes to sessions, users, or the RBAC permission matrix.

## 3. Decisions to confirm (defaults chosen so execution is not blocked)

| # | Question | Default in this plan | Alternative |
| --- | --- | --- | --- |
| D1 | Should a **guest account** (role `guest` in `/users`) also get Arisan, or only anonymous visitors? | **Only anonymous visitors.** `guest` role stays `["billsplit"]`; the seeded matrix is unchanged. | Add `arisan` to the `guest` role in `db.rs` (one-line seed change) — makes a logged-in guest-role account use Arisan too. |
| D2 | Guest group limit | `ARISAN_GUEST_MAX_GROUPS=2` (`0` = unlimited) | `1` if you want it tighter. |
| D3 | Guest TTL | Reuse `BILLSPLIT_GUEST_TTL_DAYS` (30) as the shared guest TTL; add `GUEST_TTL_DAYS` later only if needed | New `ARISAN_GUEST_TTL_DAYS` var. |
| D4 | Can a guest keep their arisan data after login (claim/merge)? | **No** — out of scope, same as BagiBill. Data is purged with the guest. | Future initiative. |
| D5 | Should existing `my_notes_guest` cookie work immediately for arisan (no new cookie)? | **Yes** — one guest identity for both BagiBill and Arisan. | Separate cookie (rejected: doubles identity code). |

## 4. Permissions and auth

### 4.1 Permission gate

Add `arisan_guest_enabled: bool` to `Config` (`ARISAN_GUEST_ENABLED`, default `true`;
`ARISAN_GUEST_MAX_GROUPS`, default `2`; validate `>= 0`). New middleware
`auth::require_arisan` — copy of `require_billsplit` but for the `arisan`
permission:

- Valid session + `role_has_permission(role, perms, "arisan")` → pass.
- Valid session without `arisan` → `403`.
- No session: if `!config.arisan.guest_enabled` → `401`; otherwise resolve/create the
  guest cookie (same token reuse/alive check as `require_billsplit`), insert
  `AuthUser { id: guest_scope(hash), role: "guest", permissions: ["arisan"] }`, run the
  handler, and append `Set-Cookie: my_notes_guest=…` like
  `with_guest_cookie`.
- Extract the shared guest-resolution block from `require_billsplit` into a helper
  (e.g. `resolve_guest(state, headers) -> (token, hash, reused)`) so both middlewares
  reuse it and the cookie reuse logic exists once.

### 4.2 Expose the guest's identity to the SvelteKit proxy

The arisan proxy currently can't see a guest (it calls `/api/auth/me`, which requires a
session). Two options:

- **Option A (recommended, smaller):** add `GET /api/auth/arisan-context` (or extend a
  tiny gateway route) that runs `require_arisan` and returns
  `{ id, role, permissions, guest: { maxGroups, groupCount, ttlDays } }`. The proxy
  calls it instead of `/api/auth/me` for `/api/arisan/*`, then checks the returned
  permissions like today. The route also returns the guest quota numbers so the UI can
  show "1/2 arisan terpakai".
- **Option B:** have the Go handler call the Rust API — rejected: the Go service is
  loopback-trusted-only and stays identity-agnostic.

With Option A the proxy needs only two edits in
`frontend/src/routes/api/arisan/[...path]/+server.ts`: swap `GET /api/auth/me` for the
new context endpoint, and read `permissions` from the same response. Also keep the
`x-user-id` / `x-internal-auth` headers as they are. Callers that hit `/api/arisan/*`
directly (curl) are gated by the same proxy check; Rust keeps owning authentication.

### 4.3 Data scope

Guest scope = `"guest:<sha256(token)>"` = `"guest:"` + 64 hex = **70 chars**. The Go
`internalAuth` caps `X-User-Id` at **64** characters (`len(uid) > 64 → 401`), so the
guest scope would be rejected. **This must be handled** — options:

- (a) Send a shorter guest user id: `guest:` + first 32 hex of the hash (still unique,
  `6+32 = 38` chars). Not recommended: changes the scope used elsewhere.
- (b) Raise the Go limit to 128 chars (`len(uid) > 128`). **Recommended** — one-line
  change in `arisan/internal/http/handler.go`; the scope stays identical to BagiBill.
- (c) Keep 64 by using a base64url (43 chars) encoding of the token hash; bigger
  change, not needed.

Decision: **(b) raise to 128**. Also verify the Go `user_id` column/text usage has no
length constraint (it's SQLite `TEXT`, no limit).

### 4.4 Guest purge

`rbac::purge_expired_guests` currently deletes `billsplit_bills`. Arisan rows live in a
**different database** (`arisan.db`), so the Rust API cannot delete them directly.
Options:

- **A (recommended):** a small internal admin endpoint in the Go arisan service,
  `DELETE /internal/guests/{scope}` (guarded by the same `X-Internal-Auth` secret),
  called by the Rust purge for each expired guest scope. The purge loop then calls it
  best-effort.
- **B:** an arisan-side cleanup: the Go service can't know the cookie hash without the
  Rust API, so it would need its own expiry table — rejected (duplicate identity).
- **C:** leave orphaned guest arisan rows (not deleted) — rejected (privacy).

Decision: **A**, falling back to C's "delete guest row anyway" if the Go call fails, and
logging a warning.

## 5. Go arisan service changes (`../arisan`)

- Raise `X-User-Id` max length 64 → 128 in `internal/http/handler.go` (`internalAuth`).
- Add quota enforcement on `POST /api/arisan` (create group):
  - New config env (Arisman):
    - `ARISAN_GUEST_MAX_GROUPS` (default `2`, `0` = unlimited)
    - enabled flag is enforced in Rust (`ARISAN_GUEST_ENABLED`); the Go service doesn't
      need to know about "enabled", only the limit. (Optional: also accept
      `ARISAN_GUEST_MAX_GROUPS=0` to disable the cap.)
  - In `create`: if `strings.HasPrefix(uid, "guest:")` and `limit > 0`, count the user's
    groups via the store (`SELECT COUNT(*) FROM arisan_groups WHERE user_id = ?`) and
    return `403` `{"error":{"code":"FORBIDDEN","message":"Tamu maksimal {limit} arisan. Masuk untuk memakai lebih banyak."}}`.
  - Same check for the internal endpoint route below.
- New internal cleanup route: `DELETE /internal/guests/{scope}` guarded by
  `X-Internal-Auth`, running `DELETE FROM arisan_draws / arisan_participants /
  arisan_groups WHERE user_id = ?` (participants/draws are keyed by group_id; delete
  children first inside a tx).
- Tests: `handler_test.go` add cases for the 403 at N+1, the purge endpoint, and the
  length-128 header.

## 6. Rust API changes (`backend/`)

- `config.rs`: `ArisanConfig { guest_enabled: bool, guest_max_groups: i64 }` from
  `ARISAN_GUEST_ENABLED` (default `true`) and `ARISAN_GUEST_MAX_GROUPS` (default `2`,
  validate `>= 0`). Reuse `billsplit.guest_ttl_days` for TTL (document).
- `routes/auth.rs`: `require_arisan` middleware (see 4.1); extract `resolve_guest`.
- New route `GET /api/auth/arisan-context` (or `/api/arisan/context` if you prefer it
  under the arisan proxy path; recommended: `/api/auth/arisan-context` so the proxy
  fetches it directly from Rust) behind `require_arisan`, returning
  `{ id, role, permissions, guest: null | { maxGroups, groupCount, ttlDays } }`.
  The guest `groupCount` needs a count — **the Rust API can't read arisan.db**. So
  `groupCount` must come from the Go service or not be returned:
  - simplest: return `{ maxGroups, ttlDays }` without count, and have the arisan page
    compute the count from `GET /api/arisan` (that list is already fetched by the
    page!). Recommended.
- `routes/mod.rs`: mount `/api/auth/arisan-context` on a router with
  `middleware::from_fn_with_state(state.clone(), auth::require_arisan)`.
- `rbac::purge_expired_guests`: after deleting bills / guest row, call the Go
  `DELETE /internal/guests/{scope}` (needs `ARISAN_API_URL` in api.env, or a new
  `ARISAN_INTERNAL_URL`; api.env currently has no arisan var — add it) — best-effort,
  log on failure.
- `.env.example` + `docs/operations.md` config table.
- Unit tests: guest resolution (cookie reuse, expiry rotation), `require_arisan`
  decisions (session ok / session no-perm 403 / guest off 401 / guest on passes),
  config defaults/validation.
- Integration tests: anonymous `GET /api/auth/arisan-context` creates a guest cookie
  and returns `permissions: ["arisan"]`; `POST /api/arisan` through the proxy still
  works for a guest (needs the Go service in CI or a stub).

## 7. SvelteKit frontend changes (`frontend/`)

- `routes/+layout.ts`:
  - anonymous → `/arisan` is now allowed like `/billsplit`:
    `if (url.pathname === '/billsplit' || url.pathname === '/arisan') return { user: null, version };`
  - keep everything else login-only.
- `routes/login/+page.svelte`: second guest entry card or a second link next to
  "Lanjut sebagai tamu": **"Coba arisan sebagai tamu"** → `/arisan`. (Mockup shows it.)
- `routes/arisan/+page.svelte`:
  - `isGuest = $derived(!page.data.user)` (same as billsplit).
  - Header: when guest, the "Keluar akun" button becomes **"Masuk"** (`a href=/login?next=%2Farisan`).
    The back arrow href for a guest → `/login` (or hide).
  - Guest banner under the header when guest: "Kamu masuk sebagai **tamu** — arisan tersimpan di
    perangkat ini dan jumlahnya dibatasi. Masuk untuk menyimpan lebih banyak." (same
    style as the BagiBill amber banner).
  - Quota hint: "2/2 arisan terpakai" computed from the groups list + `maxGroups`
    from `/api/auth/arisan-context`; when at limit, disable/disable-with-message the
    "Buat arisan" submit with "Tamu maksimal 2 arisan. Masuk untuk memakai lebih
    banyak."
  - Reset cycle / draw / settings remain allowed for the guest (own data only).
- `routes/api/arisan/[...path]/+server.ts`: fetch `GET {RUST_URL}/api/auth/arisan-context`
  instead of `/api/auth/me`; same 401/403 handling; `permissions` check unchanged.
  Note: this route currently returns 401 when the session check fails, so a guest
  (no session) would be rejected before reaching the context endpoint — the new
  endpoint must be **public** on the Rust side (its own `require_arisan` middleware
  resolves session-or-guest and returns 200 for both), and the proxy must accept its
  200 response instead of treating "no session" as 401.
- `lib/api.ts` + `lib/types.ts`: `getArisanContext()` → `{ id, role, permissions, guest?: { maxGroups, ttlDays } }`.
- `Sidebar.svelte`: no change for accounts (they already get Arisan from permissions);
  the anonymous guest never sees the notes sidebar (no layout there) — verify the
  arisan page doesn't render the sidebar for guests (it doesn't; `/arisan` is its own
  layout with a back arrow).
- `lib/components` — optional: a reusable `GuestBanner.svelte` used by both BagiBill
  and Arisan (nice-to-have, not required).

## 8. Migration and compatibility

- No schema migration in `my-notes.db` (reuses `guests`).
- No schema migration in `arisan.db` (`user_id` has no FK; `TEXT`).
- Existing sessions and users are unaffected; the owner/admin/member permissions are
  untouched.
- The `guest` role in `role_permissions` stays `["billsplit"]` unless D1 is answered
  "yes" — then seed adds `arisan`.
- Existing `my_notes_guest` cookies keep working; a BagiBill guest becomes an Arisan
  guest with the same identity (and same TTL), and vice versa.
- Feature is **reversible**: `ARISAN_GUEST_ENABLED=false` returns `401` for anonymous
  visitors and the UI redirects to `/login` as before.

## 9. Security considerations

- Guests never see other guests' or accounts' arisan data (`WHERE user_id = ?` stays).
- The guest can only reach `/api/arisan/*` via the proxy with the internal secret;
  direct Go calls are 401. Rust authentication remains the source of truth.
- Guest creation is unauthenticated: add a simple per-IP rate limit for
  `POST /api/arisan` (reuse the billsplit per-IP limiter pattern) to prevent spam
  group creation, or rely on the group cap (cap alone is per guest token; a spammer can
  mint tokens). Recommend a per-IP create limiter like login/billsplit.
- Cookie is `HttpOnly; SameSite=Lax` (+ `Secure` when `COOKIE_SECURE=true`), same as
  BagiBill.
- Purge deletes data when the guest expires; orphaned rows (Go down at purge time) keep
  no cookie reference after the Rust row is gone → add a periodic "guest scopes not in
  guests table" sweep only if you care (defer, note it).

## 10. Testing

- Rust unit: `require_arisan` matrix (guest off → 401; guest on → 200 + cookie; session
  no `arisan` → 403); guest token reuse; config parsing/validation; purge calls the Go
  cleanup (mock URL).
- Rust integration: `GET /api/auth/arisan-context` anonymous → guest payload; `POST
  /api/arisan` with the guest header path (proxy) — requires the Go service or a stub.
- Go (`arisan/internal/http/handler_test.go`): guest create limit N+1 → 403,
  `DELETE /internal/guests/{scope}` purges groups+children, `X-User-Id` 128 accepted.
- Playwright (`frontend/e2e/rbac.spec.ts` update + new spec):
  - Anonymous `/arisan` renders as guest (banner, "Masuk" header, create group works,
    data persists across reload by cookie).
  - Second anonymous context (fresh storage) does not see the first guest's group.
  - Guest cannot open `/` (redirected to login); guest cannot use `/invoice`,
    `/vault`, etc.
  - `ARISAN_GUEST_ENABLED=false` (separate config run) → `/arisan` redirects to
    `/login?next=%2Farisan`.
  - Existing test "guest can open BagiBill … other pages still need a session" currently
    asserts `/arisan` → `/login`; **must be updated** to drop the `/arisan` line.
- CI: e2e config already starts an arisan service? Verify `playwright.config.ts` webServer
  includes the arisan API on its test port (it starts invoice/kontrakan/fake-ai; add
  arisan if missing for the new spec).

## 11. Phases

1. **Config + middleware scaffold** — `ArisanConfig` env vars; extract `resolve_guest`;
   add `require_arisan`; `GET /api/auth/arisan-context`; proxy switch; tests.
2. **Go arisan** — raise `X-User-Id` limit to 128; guest group cap + 403 message;
   internal purge endpoint; Go tests.
3. **Purge hook** — Rust `purge_expired_guests` calls `DELETE /internal/guests/{scope}`;
   add `ARISAN_API_URL` to api.env; docs.
4. **Frontend** — layout guard, login entry, arisan page guest state/banner/quota/header,
   API client/type; mockup review already done.
5. **Docs** — update `docs/initiatives/rbac-guest.md` (permission matrix + guest scope
   section), `docs/api.md`, `docs/architecture-full.md`, `docs/frontend.md`,
   `docs/operations.md` (env), root `README.md`; add this initiative to `docs/README.md`.
6. **Tests + CI** — Rust/Go/Playwright; verify `make` targets.

## 12. Out of scope / deferred

- Claiming guest arisan data after login (merge into an account).
- Guest access to any other feature (notes, invoice, kontrakan, vault, chat, AI).
- Per-user custom permissions.
- Guest roles beyond the `/users` role matrix (a `guest`-role account) unless D1 says
  otherwise.
- Real-time/shared arisan among multiple guests (each guest owns their own groups).

## 13. Open questions for the owner

1. D1: Should the `guest` **role** (account created in `/users` with role Guest) also
   get Arisan, or only anonymous visitors? (Default: anonymous only.)
2. D2: Guest group cap — 2 (default), 1, or unlimited?
3. D4: Do you want claim/merge after login later, or leave data to expire with the
   guest?
4. Anything that should differ from the mockup in section 7 (banner text, quota
   wording, login entry placement)?

## 14. Files touched (summary)

| Area | File |
| --- | --- |
| Rust config | `backend/src/config.rs`, `backend/.env.example` |
| Rust auth | `backend/src/routes/auth.rs` (`require_arisan`, `resolve_guest`, `arisan_context`), `backend/src/routes/mod.rs` |
| Rust RBAC | `backend/src/rbac.rs` (purge hook) |
| Go handler | `../arisan/internal/http/handler.go` (+ `internal/config/config.go`, `internal/store/arisan.go` count/purge) |
| Proxy | `frontend/src/routes/api/arisan/[...path]/+server.ts` |
| Guard | `frontend/src/routes/+layout.ts` |
| Login | `frontend/src/routes/login/+page.svelte` |
| Arisan UI | `frontend/src/routes/arisan/+page.svelte` |
| API client | `frontend/src/lib/api.ts`, `frontend/src/lib/types.ts` |
| Docs | `docs/initiatives/arisan-guest.md`, `docs/initiatives/rbac-guest.md`, `docs/api.md`, `docs/architecture-full.md`, `docs/frontend.md`, `docs/operations.md`, `docs/README.md`, `README.md` |
| Tests | `backend/tests/*`, `../arisan/internal/http/handler_test.go`, `frontend/e2e/rbac.spec.ts`, new `frontend/e2e/arisan-guest.spec.ts` |
