# Guest mode initiative — login → guest hub → BagiBill / Kocok Arisan

| | |
| --- | --- |
| Status | **Implemented** (2026-12-23) — `/tamu` hub + `/kocok-arisan` stateless draw tool, login single guest entry |
| Audience | Owner, contributor, reviewer |
| Last updated | 2026-12-23 |
| Related | [Docs index](../README.md) · [RBAC + Guest initiative](rbac-guest.md) · [Arisan + Guest (superseded)](arisan-guest.md) · [Mockup](guest-mode-mockup.html) |
| Supersedes | [arisan-guest.md](arisan-guest.md) — the plan to give anonymous guests the full Arisan feature. Replaced by a stateless "Kocok Arisan" tool (no data stored). |

## 1. Summary

- **Arisan for guests is replaced by a stateless draw tool**: "Kocok Arisan" — the guest
  types participant names and draws a winner. Nothing is persisted, no group/participant/
  winner history, no quota, no TTL, no purge. The full Arisan remains login-only.
- **The login page keeps a single guest action** — "Lanjut sebagai tamu" — and no longer
  asks the guest to pick a feature. Picking happens **after** entering guest mode.
- **New guest hub page** (`/tamu`, working name): two big feature cards — BagiBill and
  Kocok Arisan — plus a header "Masuk" to leave guest mode.
- The anonymous guest identity stays exactly as it is (BagiBill's `my_notes_guest`
  cookie + `guests` table, `user_id = "guest:<sha256>"`, TTL 30 days). No new schema,
  no RBAC change, no Go arisan-service change.
- One existing test changes: `rbac.spec.ts` "guest can open BagiBill…" expects the
  login page's "Lanjut sebagai tamu" to land on `/billsplit`. With the hub, it lands
  on `/tamu` and the guest then clicks **BagiBill**.

## 2. Why this shape

**Why not the full Arisan for guests (the previous plan).** Arisan is persistent state:
groups, participants, winners per cycle, a reset history. Guests live in a cookie for 30
days and are purged; giving them persistent state meant quota enforcement in another
service, a 70-char scope vs. the Go service's 64-char `X-User-Id` cap, a cross-service
purge endpoint, and a proxy context endpoint — all for a tool whose useful part is just
the random draw. The draw is the part that needs no storage.

**Why the feature picker is not on the login page.**

| Login page picker (rejected) | Guest hub after entering (chosen) |
| --- | --- |
| Login is for every role; a guest feature menu turns it into a launcher | Login stays one job: sign in or leave — one guest button |
| Guest must choose before seeing what exists | Cards show what each feature is + limits + "no data stored" |
| Two extra links crowd the card; mobile gets a wall of options | One decision per screen; cards are large tap targets |
| Returning BagiBill guests have to read an Arisan option | Hub remembers nothing, but both cards are one tap |
| Hard to add a third guest tool later | Hub is the natural place for it |

The hub is a **role-neutral page**: an account that somehow opens `/tamu` just sees a
shortcut to the two features plus "Masuk ke akun" — no special handling.

## 3. Flows

```
/login  ── "Lanjut sebagai tamu" ──▶  /tamu (guest hub)
                                          │
                         ┌────────────────┴─────────────────┐
                         ▼                                  ▼
                    /billsplit                     /kocok-arisan
                  (existing, guest)        (new, stateless: names → draw)
                         │                                  │
                 "Kembali" → /tamu                  "Kembali" → /tamu
```

- "Masuk" in the hub/kocok headers → `/login?next=…` (same destination after login).
- Direct visits: an anonymous visitor opening `/billsplit` stays as today (no detour
  through the hub); an anonymous visitor opening `/kocok-arisan` gets the stateless tool
  (or via the hub — see D1). Every other route still redirects to `/login`.
- A logged-in user who opens `/tamu` sees the same two cards (no "tamu" banner) plus a
  link to their notes.
- After login, the hub link should not be the main path; the sidebar already has the
  real features. No sidebar entry for `/tamu` (it is a guest entry point, not a feature).

## 4. Pages and components

### 4.1 `/login` (edit)

- Keep the form, "Ingat saya", Turnstile, and version badge untouched.
- Replace the guest box's single link with **one** button/link "Lanjut sebagai tamu"
  → `/tamu`. Short helper line under it: "Tanpa akun: coba BagiBill atau kocok arisan.
  Data tamu tersimpan di perangkat ini." (copy can be trimmed).
- No mention of the two features as separate links (that is the hub's job).

### 4.2 `/tamu` — guest hub (new)

| Element | Detail |
| --- | --- |
| Header | back arrow → `/login`, title "Mode tamu", subtitle "Pilih fitur yang mau dipakai", right "Masuk" button |
| Toast | amber guest banner: "Kamu masuk sebagai **tamu**. Data tersimpan di perangkat ini (30 hari). **Masuk** untuk menghapus batasan." |
| Card 1 | **BagiBill** — icon gradient sky→indigo, description, chips "Maks. 5 bill", "Tanpa akun", foot "Buka BagiBill →", whole card is one `<a href="/billsplit">` |
| Card 2 | **Kocok Arisan** — icon gradient amber→orange, description, chips "2–50 nama", "Tanpa simpan data", foot "Buka Kocok Arisan →", whole card is one `<a href="/kocok-arisan">` |
| Footer | small text: other features need login + "Masuk ke akun" link |
| Layout | 2-col grid ≥760px, 1-col below; cards min-height ~44px tap targets; matches app CSS tokens (`bg-slate-50`, rounded-3xl, dark mode) |

Quota numbers on the BagiBill chip: use the existing `BILLSPLIT_GUEST_MAX_BILLS`
(default 5). Bailing out of that is a product choice — the chip is only copy. Keep it in
sync with the config if changed (D4).

### 4.3 `/kocok-arisan` — stateless draw tool (new)

| Element | Detail |
| --- | --- |
| Header | back arrow → `/tamu`, title "Kocok Arisan", subtitle "Tentukan siapa yang dapat — tanpa perlu akun", right "Masuk" |
| Banner | amber guest banner: "Kamu masuk sebagai **tamu** — nama peserta tidak disimpan. **Masuk** untuk mengelola arisan lengkap (peserta, jadwal, riwayat)." |
| Input | `<textarea>` one name per line (also split on commas); placeholder with example; client-side parse into chips |
| Chips | parsed names as chips with a colored avatar initial; duplicate names (case-insensitive) ignored with a small "N nama duplikat diabaikan" counter |
| Counter | "**3** peserta · minimal 2, maksimal 50" |
| Validation | <2 names → draw disabled; >50 → error "Maksimal 50 peserta. Kurangi namanya dulu." |
| Actions | primary **Kocok sekarang 🦆**; secondary **Kosongkan** |
| Race | reuse the existing `DuckRace` component (or the arisan page's race markup) with the names as participants; duration ~2 s; all lanes stop, winner lane highlighted |
| Winner | large 🏆 + winner name + copy "Belum ada yang disimpan — kocok lagi kapan saja." Buttons: **Kocok lagi** (same names, no retype), **Ubah nama** (back to the input) |
| Footer | "Tidak ada data yang tersimpan di server. … masuk ke akun" |

State is in the component only: `names: string[]`, `race: { winnerId } | null`. No API
call, no `localStorage`.

### 4.4 Header "Masuk" in guest surfaces

Every guest surface (hub, kocok, and BagiBill when guest) shows **Masuk** instead of
"Keluar akun". Target: `/login?next=<current path>`. On BagiBill the header currently
only has a back arrow and no logout — add the Masuk link there for consistency (optional,
see D2).

## 5. Backend and proxy changes

**None required for the draw tool** once we pick the implementation (D3):

- **Option A (recommended): pure client-side.** `crypto.getRandomValues` → uniform index
  over the names array (`Math.floor(rand / 2^32 * n)` with rejection sampling to avoid
  modulo bias) and the animation runs locally. No endpoint, no schema, no auth change.
  Honest: the UI never claims a server draw.
- **Option B: stateless endpoint** `POST /api/arisan/draw-preview` accepting
  `{ names: string[] }` (2–50 names, ≤ 60 chars each) → `{ winner: string }`. no
  storage; auth optional (or `require_billsplit`-style guest allowed). Useful if the
  result should be server-authoritative or logged (it isn't stored). Adds a route + test
  but no DB.

No changes to `guests` table, `role_permissions`, the Go arisan service, or
`X-User-Id`.

## 6. Frontend guard and routing

`frontend/src/routes/+layout.ts`:

- Anonymous allowed paths: `/billsplit`, `/tamu`, `/kocok-arisan` (in addition to
  `/bagi/*`). Everything else stays redirect-to-login.
- `/tamu` is behind the same "no session" branch as `/billsplit`: `return { user: null,
  version }` → the page renders the guest hub.
- `ROUTE_PERMISSIONS` is untouched (no new permission).
- The hub is not in the notes sidebar. If a logged-in user opens `/tamu`, it renders
  (account variant without the guest toast).

## 7. Edge cases

| Case | Behavior |
| --- | --- |
| Guest opens `/kocok-arisan` directly (without hub) | Allowed (D1); back arrow goes to `/tamu` |
| Guest opens `/arisan` | Redirect `/login?next=%2Farisan` (unchanged) |
| Guest opens `/` or any account feature | Redirect `/login?next=…` (unchanged) |
| `BILLSPLIT_GUEST_ENABLED=false` | BagiBill card in hub shows disabled/“butuh login” state (D4) or is hidden; `require_billsplit` already returns 401 |
| Duplicate names / case | Ignored case-insensitively, counter shown |
| 51+ names | Error under input, draw disabled |
| Empty or 1 name | Draw disabled (no error text, counter explains "minimal 2") |
| Reload after a draw | Everything resets (nothing stored) — matches copy |
| Long names | Trim, cap 60 chars per name (same as arisan participant name) |
| Screen reader | Textarea has a label; chips are plain text; winner is an `aria-live="polite"` region |

## 8. Testing

- **Playwright** (`frontend/e2e/guest-mode.spec.ts` new; update `rbac.spec.ts`):
  1. `/login` → "Lanjut sebagai tamu" → `/tamu` → cards BagiBill and Kocok Arisan visible;
     no feature picker on `/login` itself.
  2. Hub → BagiBill → `/billsplit` as guest (existing behavior, heading + guest banner).
  3. Hub → Kocok Arisan → type 3 names → "Kocok sekarang" → winner visible among the 3
     names; "Kocok lagi" works; "Ubah nama" returns to the input.
  4. Duplicate/1-name/51-name validation.
  5. Anonymous `/arisan` still redirects to `/login`.
  6. `rbac.spec.ts` guest test: after "Lanjut sebagai tamu" expect `/tamu`, then click
     BagiBill and expect `/billsplit`.
- **Component logic** (if a `.svelte.ts` helper is extracted for parsing/normalizing
  names): unit test with `node --test` or Vitest if present — check the repo before
  adding a test runner.
- No Rust/Go tests are needed unless D3=B (then one handler test for the preview
  endpoint: 400 <2, 400 >50, 200 with a winner from the list).

## 9. Phases

1. **`/login` cleanup** — one guest button; helper line; adjust e2e expectation.
2. **`/tamu` hub** — layout, cards, guest toast, header; layout guard entries.
3. **`/kocok-arisan`** — input/chips/validation, race reuse, winner state, headers.
4. **Guest headers** — "Masuk" link on hub/kocok (+ BagiBill guest, if D2 yes).
5. **Tests** — new spec + rbac spec update.
6. **Docs** — `docs/README.md` index, `docs/frontend.md` routes table, root `README.md`
   "Tamu BagiBill" line (now "tamu: BagiBill + Kocok Arisan"), `rbac-guest.md` cross-link,
   mark `arisan-guest.md` as superseded.

## 10. Decisions to confirm (defaults used in the mockup)

| # | Question | Default | Alternative |
| --- | --- | --- | --- |
| D1 | Direct `/kocok-arisan` for anonymous visitors allowed (no hub detour)? | **Yes** — hub is the entry, not a gate | Require the hub (redirect `/kocok-arisan` → `/tamu` when guest) |
| D2 | Add the "Masuk" link to the BagiBill guest header too? | **Yes** (one consistent guest surface) | Leave BagiBill as-is |
| D3 | Draw implementation | **A: pure client-side** (no API) | B: `POST /api/arisan/draw-preview` |
| D4 | If `BILLSPLIT_GUEST_ENABLED=false`, hub's BagiBill card | **Disabled state** with "Butuh login" chip | Hide the card |
| D5 | Hub route name | `/tamu` | `/mulai`, `/guest` |

## 11. Out of scope

- Full Arisan (groups/participants/history) for anonymous guests — the superseded plan;
  revisit only if stored-arisan-for-guests becomes a product goal.
- Saving the draw or a history of winners.
- Guest data claim/merge after login.
- Guest access to any other feature.
- Renaming the `my_notes_guest` cookie or changing its TTL.

## 12. Files touched (summary)

| Area | File |
| --- | --- |
| Layout guard | `frontend/src/routes/+layout.ts` |
| Login | `frontend/src/routes/login/+page.svelte` |
| Hub (new) | `frontend/src/routes/tamu/+page.svelte` |
| Kocok (new) | `frontend/src/routes/kocok-arisan/+page.svelte` (+ small `#lib/kocok.ts` for parse/draw if shared/tested) |
| BagiBill header (D2) | `frontend/src/routes/billsplit/+page.svelte` |
| Tests | `frontend/e2e/guest-mode.spec.ts` (new), `frontend/e2e/rbac.spec.ts` (guest expectation) |
| Docs | `docs/README.md`, `docs/frontend.md`, `README.md`, `docs/initiatives/rbac-guest.md`, `docs/initiatives/arisan-guest.md` (superseded note) |
