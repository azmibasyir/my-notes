# Frontend

| | |
| --- | --- |
| Status | Implemented |
| Audience | Frontend contributors, reviewers |
| Last verified | 2026-12-03 |
| Stack | SvelteKit 3, Svelte 5 runes, Tailwind CSS v4, Vite 8, TypeScript strict |
| Related | [Architecture](architecture.md) · [API reference](api.md) · [Operations](operations.md) |

## 1. Purpose

This document describes the SvelteKit frontend: its routes, rendering model, authentication
guard, API proxy, data-loading patterns, components, the notes and arisan experiences, the
duck-race animation, and the vault UI.

## 2. Stack and configuration

| Concern | Choice |
| --- | --- |
| Framework | SvelteKit `^3.2.0` |
| Components | Svelte `^5.57.3` with runes (`$state`, `$derived`, `$props`; `$effect` only for vault reveal reset) |
| Styling | Tailwind CSS `^4.3.5` via `@tailwindcss/vite` |
| Bundler | Vite `^8.3.8` |
| Adapter | `@sveltejs/adapter-node` `^6.0.6` |
| Language | TypeScript `^6.0.3` with `strict: true` |
| Tests | None; only `svelte-check` |

### Configuration layout

- There is **no `svelte.config.js`**. SvelteKit options live in `frontend/vite.config.ts`:
  compiler runes mode is forced for app files (not `node_modules`), and `adapter()` is used.
- Environment is declared in `frontend/src/env.ts` with `defineEnvVars`:
  - `API_URL` — private, server-only, default `http://127.0.0.1:8090`.
- The proxy reads it from `$app/env/private`:
  `import { API_URL } from '$app/env/private'`.
- `#lib` and `#lib/*` are import aliases declared in `package.json#imports` and mirrored in
  `tsconfig.json#paths`. `src/lib/index.ts` exists only to keep the alias resolvable.

### Scripts

| Script | Command | Purpose |
| --- | --- | --- |
| `dev` | `vite dev --port 5173` | Dev server |
| `build` | `vite build` | Production build into `frontend/build` |
| `preview` | `vite preview` | Preview the build (port 4173 by convention) |
| `prepare` | `svelte-kit sync || echo ''` | Generate types |
| `check` | `svelte-kit sync && svelte-check` | Type/diagnostic check |

## 3. Rendering model

- `src/routes/+layout.ts` sets `ssr = false` and `prerender = false`.
- The app is a client-rendered SPA. The server sends the shell; data is fetched from the
  browser through the same-origin `/api` proxy.
- `src/routes/+layout.svelte` only imports `app.css`, sets the document title/description,
  and renders children.
- There is no `+error.svelte`, no `hooks.server.ts`, and no `+layout.server.ts`.

Consequence: unauthenticated users can briefly see the shell before the guard redirects.
Data remains protected by the API, not by the frontend.

## 4. Route map

| Route | File | Purpose |
| --- | --- | --- |
| `/` | `src/routes/+page.svelte` | Notes workspace |
| `/login` | `src/routes/login/+page.svelte` | Login form |
| `/arisan` | `src/routes/arisan/+page.svelte` | Arisan groups and duck race |
| `/vault` | `src/routes/vault/+page.svelte` | Brankas: credentials and bank accounts |
| `/api/[...path]` | `src/routes/api/[...path]/+server.ts` | Server-side proxy to the Rust API |

### Auth guard

`+layout.ts` runs `load` on navigation (client-side because SSR is off):

1. Calls `fetch('/api/auth/me')`.
2. If on `/login` and the session is valid, redirects to `safeNext(next)` or `/`.
3. If the response is `401`, redirects to `/login?next=<current path+query>`.
4. Otherwise renders the page.

`safeNext` accepts only same-site paths: it requires a leading `/` and rejects `//...`.
Login and note/arisan pages repeat the safe-`next` logic.

The guard only treats **401** as unauthenticated. A network failure or `502` is not a redirect;
individual pages show an error banner instead.

## 5. API proxy

`src/routes/api/[...path]/+server.ts` exports the same handler for `GET`, `POST`, `PUT`,
`PATCH`, `DELETE`, `OPTIONS`, and `HEAD`.

Behavior:

- Builds `API_URL + /api/<path>` and copies the query string.
- Copies request headers except hop-by-hop and fetch-managed headers (`host`,
  `content-length`, `accept-encoding`, `connection`, etc.).
- Forwards the body for every method except `GET`/`HEAD` using `arrayBuffer()`.
- Uses `redirect: 'manual'` and a 15-second `AbortSignal.timeout`.
- On network failure or timeout, returns
  `502 { "error": "Tidak dapat terhubung ke server API." }`.
- Copies response headers except encoding/length/connection/`set-cookie`, then appends each
  upstream `Set-Cookie` individually (via `getSetCookie()` when available).
- Streams the upstream body back unchanged.

The browser therefore only knows the SvelteKit origin. Cookies are first-party.

## 6. API client

`src/lib/api.ts` wraps `fetch`:

- Prefixes every call with `/api`.
- Sets `content-type: application/json` when a body is present.
- Returns `undefined` for `204`.
- Parses JSON; on non-2xx it uses `body.error` when present, otherwise
  `"Permintaan gagal (<status>)."`.
- Throws `UnauthorizedError` for `401` and `ApiError` (which keeps `status`) for every other
  non-2xx response. `ApiError` matters for the vault, where `403` (wrong unlock password) and
  `423` (locked) are expected states rather than generic failures; plain `Error` remains the
  base class.

Functions:

| Group | Functions |
| --- | --- |
| Notes | `listNotes`, `createNote`, `updateNote`, `deleteNote` |
| Stats | `getStats` |
| Auth | `login`, `logout`, `getSession` |
| Arisan | `listArisan`, `getArisan`, `createArisan`, `deleteArisan`, `saveArisanSettings`, `addArisanParticipant`, `removeArisanParticipant`, `drawArisan`, `resetLatestArisanDraw`, `resetArisanCycle` |
| Vault | `getVaultStatus`, `unlockVault`, `lockVault`, `listVault`, `createVaultItem`, `updateVaultItem`, `deleteVaultItem` |

`getSession` is defined but currently only the layout uses a raw `fetch('/api/auth/me')`.

Types in `src/lib/types.ts` mirror the API: `Note`, `NotePatch`, `Stats`, `SessionUser`,
`ArisanGroup`, `ArisanList`, `ArisanParticipant`, `ArisanDraw`, `ArisanState`,
`ArisanDrawResult`, `ArisanSettingsPatch`, `VaultItem`, `VaultList`, `VaultStatus`,
`VaultItemInput`, `VaultKind`, `NoteColor`, `ViewKey`.

## 7. State patterns

- Component-local runes only; there are no Svelte stores and no global state library.
- Pages own server data and pass callbacks to children (`onOpen`, `onSave`, `onClose`,
  `onDelete`, `onConfirm`, `onCancel`).
- Derived UI (`counts`, `eligible`, `due`, `canDraw`, `pot`, `latestDraw`) uses `$derived` /
  `$derived.by`.
- Loading, error, and empty states are explicit booleans/strings per page.
- Stale-response protection: the notes page increments `loadToken` and ignores responses that
  are no longer current. The arisan page has no equivalent token.
- There are no optimistic updates; the UI refreshes after a successful mutation.
- No URL state: filters, search, selected view, and selected arisan group are in memory
  (except the remembered group ID in localStorage).

### localStorage keys

| Key | Values | Used by |
| --- | --- | --- |
| `my-notes-theme` | `light` / `dark` | `app.html` pre-paint script; theme toggles in notes, arisan, sidebar |
| `my-notes-arisan-group` | group ID | Arisan page selection |
| `my-notes-duck-sound` | `off` / `on` | Duck race sound preference |

Access is wrapped in `try/catch`; private browsing or disabled storage falls back to
in-memory behavior.

## 8. Notes workspace (`/`)

`src/routes/+page.svelte` plus `Sidebar`, `NoteCard`, and `NoteEditor`.

### Layout

- Desktop (`lg` and up): fixed-width sidebar (72 `w-72`) plus a max-width content area.
- Mobile: sticky header with logo, search, arisan link, logout, and theme toggle; horizontal
  view and tag chips; floating action button (FAB) for a new note; full-screen editor.
- Safe-area padding uses `env(safe-area-inset-*)` for notches and home indicators.

### Data flow

- `refresh()` loads notes and stats in parallel via `Promise.all`.
- Filters map to the API:
  - `Semua` → `archived=false`, no pinned filter
  - `Disematkan` → `archived=false`, `pinned=true`
  - `Arsip` → `archived=true`
- Search is debounced **250 ms**; the query is trimmed.
- Selecting the active tag again clears it.
- After a refresh, if the active tag no longer exists in stats, it is cleared and the list is
  reloaded.
- Errors show a rose banner with a "Coba lagi" button. A `401` redirects to
  `/login?next=<current>`.
- Loading shows six pulse skeleton cards; empty states vary by query/tag/view.
- Desktop shows the current view title and note count; mobile shows a count under the grid.

### Note editor

`NoteEditor.svelte` is mounted once per opened note. It copies initial values with
`untrack`, then owns a local draft.

| Behavior | Detail |
| --- | --- |
| Autosave | Any edit schedules `persist` after **700 ms** |
| Create vs update | First save calls `onSave`, which POSTs; the returned `id` switches later saves to PATCH |
| Empty draft | A new note with empty title/content/tags is not created |
| Save status | `idle` → `saving` → `saved` (cleared after 1.6 s) or `error` with a message |
| Close | Flushes a dirty draft; if save fails, the close is aborted |
| Keyboard | `Escape` closes; `Cmd/Ctrl+Enter` closes and saves |
| Delete | Two-step: first click shows "Hapus?" for 3 s; second click deletes |
| Pin/archive | Toggle buttons with `aria-pressed`, saved immediately via autosave |
| Color | Six swatches; `default`, `amber`, `rose`, `emerald`, `sky`, `violet` |
| Tags | Enter or comma commits; Backspace removes the last; max 8, max 24 chars; `#` stripped |
| Character count | Bottom-right, Indonesian locale formatting |
| Focus | New notes focus the title only on screens ≥ 640 px to avoid popping mobile keyboards |

The parent's `save()` updates the list silently (`refresh(true)`) after each successful save.

### Note card

- Shows up to 2 title lines, up to 5 content lines, up to 3 tags with a `+N` overflow, and a
  relative timestamp.
- A pin icon appears when pinned.
- The whole card is a button that opens the editor.
- Accent classes come from `src/lib/colors.ts` (`cardStyles`).

## 9. Login (`/login`)

- Fields: username (`autocomplete="username"`), password (`current-password`), and
  "Ingat saya" checked by default.
- Submit calls `api.login`, then navigates to a safe `next` or `/`.
- Errors render in an alert; the password field is cleared on failure.
- Submitting shows a spinner and disables the button.
- Copy explains that 90-day sessions require "Ingat saya" and that otherwise the session ends
  after 12 hours or when the browser closes.

## 10. Arisan (`/arisan`)

`src/routes/arisan/+page.svelte` plus `ConfirmDialog` and `DuckRace`.

### Group management

- On load: list groups, select `selectedId` or the remembered ID from
  `my-notes-arisan-group`, else the first group. The selection is persisted.
- Group chips show name, `winnerCount/participantCount`, countdown, and ✅ when everyone has
  won. Horizontal scroll without a visible scrollbar.
- Create group with a name (max 80); the new group becomes selected.
- Delete group via `ConfirmDialog`; after deletion the first remaining group is selected.
- Every group mutation refreshes both the detail and the group list.

### Detail layout

- Desktop: main column (draw card + participants) and a 22 rem side column (settings + draw
  history). Mobile stacks everything.
- While loading: pulse skeletons. With no groups: an empty state with a duck emoji.
- Header shows back link, group name, theme toggle, and logout.

### Draw card

- Shows the next draw date, a due/countdown pill, cycle number, participant count, winners so
  far, and pot (`amount × participantCount`, formatted as IDR).
- Draw is enabled only when `nextDrawAt <= now`, there are ≥ 2 participants, at least one is
  eligible, and no draw request is in flight.
- `canDraw` is recomputed every second via `nowMs`.
- "Mulai undian" calls `POST /draw`, replaces local state with the response, and opens the
  duck-race overlay with the returned winner.
- When every participant has won, the card shows the cycle-complete message and a
  "Mulai putaran baru" button. That button requires a second click within 4 s.
- Errors render in an alert above the button.

### Participants

- Add with a name input (max 60) and "Tambah".
- List shows an avatar initial, name, won/lost status, 🏆 for winners, and a delete button.
- Delete is two-step: first click shows "Hapus?" for 3 s.
- Empty state explains that participants are needed.

### Settings

Fields: name, amount (step 1000), cadence (`1 minggu sekali`, `2 minggu sekali`,
`1 bulan sekali`), next draw as `datetime-local`, and race duration (5–120, default 30).

Client-side checks mirror the API: amount ≥ 0, valid date, integer duration 5–120. On success
it shows "Pengaturan tersimpan." for 2.5 s and refreshes the group list. The form is populated
from the selected group via `applySettings`; ISO timestamps are converted to local
`datetime-local` values and back with `toISOString()`.

### Draw history

- Newest first, showing winner, date, and cycle.
- Only the latest draw of the current cycle has a "Reset" button.
- Reset opens a `ConfirmDialog`; confirming calls `POST .../draws/latest/reset`, which deletes
  the draw, returns the winner to the pool, and restores the schedule.

### Timer and time zones

- `nowMs` updates every second; all countdowns use `countdownLabel` against it.
- Dates are displayed with `Intl` in `id-ID`.
- The server enforces due checks; the client countdown is presentation only.

## 11. Duck race

`src/lib/components/DuckRace.svelte` renders a full-screen overlay; `DuckSprite.svelte`
draws each duck; `src/lib/duck-sound.ts` synthesizes the soundscape.

### Winner and timing

- The winner is already chosen and persisted by the server.
- `durationSeconds` comes from the group, clamped to 5–120, default 30.
- Countdown starts at 3; an interval ticks every **800 ms**; when it reaches 0, `GO!` shows
  and the race starts after **650 ms**.
- Racing uses `requestAnimationFrame`. The winner's finish time is exactly `totalMs`; other
  ducks finish at `totalMs × (1.02–1.06)`, so the pack stays close and the winner always
  crosses first.
- Other lanes get 2–3 random sprint windows plus a closing kick to create lead changes; the
  narrow finish spread lets those surges actually take rank 1 instead of leaving the same
  duck ahead for the whole race.
- Live standings, ranks, the current leader, and the gap percentage are derived from progress.
- Overtakes set a ticker message (`"<A> menyalip <B>!"`) for 2 s, with a quack and occasional
  crowd cheer (throttled to one every 2.6 s).
- "Lewati" cancels timers, sets the winner to 1 and others to ≥ 0.92, and jumps to the
  finished phase.

### Visuals

- Pool scene: green-teal water with caustics, shimmer, ripples, lily pads, koi, bubbles,
  grass banks, lane dividers, a finish wall, wake and splash effects.
- Eight body/accent color pairs, seven accessories (`goggles`, `cap`, `sunglasses`, `flower`,
  `bowtie`, `crown`, `bandana`), and four drawing variants (`rubber`, `cartoon`, `flat`,
  `glossy`), assigned by participant index.
- Podium and confetti on finish; `formatRupiah` shows the pot.
- Confetti, bubbles, and other decorative elements are generated with `Math.random()` on mount.

### Audio

`DuckRaceAudio` uses the Web Audio API:

- Countdown beeps, race start, crowd cheers with applause/whistles, water ambience, panned
  quacks, and a finish fanfare/air horn.
- Most sounds are synthesized; duck quacks sample `static/audio/duck-quack.mp3`
  ("Duck" by magiaz, Pixabay) at fixed offsets.
- Audio contexts start suspended until a user gesture; `unlock()` is attempted on mount and on
  the first pointer down. If blocked, the speaker button pulses and can be clicked to unlock.
- The mute preference is stored under `my-notes-duck-sound`.

### Accessibility and reduced motion

- `prefers-reduced-motion: reduce` short-circuits the animation: the overlay immediately shows
  the winner (progress 1 vs 0.9) and plays the finish sound. CSS also suppresses several
  animations.
- The winner is announced with an `aria-live="polite"` line.
- Controls have `aria-label`s; the timer is labeled "Sisa waktu".
- The overlay is not a focus-trapped dialog; there is no Escape-to-close handler.

## 12. Brankas (`/vault`)

`src/routes/vault/+page.svelte` plus `VaultUnlock`, `VaultItemCard`, `VaultItemModal`,
`CopyButton`, and the shared `ConfirmDialog`.

### Locked gate and unlock

- On mount the page calls `GET /api/vault/status`. While the request is in flight it shows a
  pulse skeleton; if status is unavailable it shows an error banner with "Coba lagi".
- When locked, `VaultUnlock` renders a centered card explaining that the login password is
  required. It focuses the password input, clears the field before submitting, disables the
  button while busy, and shows the API error (for example `Password salah.`) in an alert.
- A successful unlock (`POST /api/vault/unlock`) returns `expiresAt`; the page sets the
  countdown and loads the item list.
- The unlock window is fixed (15 minutes by default, `VAULT_UNLOCK_MINUTES`) and refreshes on
  each unlock. It lives in backend memory keyed by session token, so a page reload during the
  window finds the vault still unlocked; a restart, logout, lock, or expiry relocks it.

### Unlocked view

- Header shows the item count, a green countdown pill (hidden below `sm`), a "Kunci" button,
  theme toggle, and logout.
- A 1-second interval updates the countdown. When `expiresAt` passes — or the tab becomes
  visible after expiring — the page locks locally and shows "Waktu buka brankas habis.
  Masukkan password lagi." The client timer is presentation only; the server rejects requests
  after expiry with `423`.
- "Kunci" calls `POST /api/vault/lock` (204) and resets local state regardless of the response.
- Tabs `Semua`, `Akun & sandi`, and `Rekening` show counts and use `aria-pressed`.
- Search filters the already-loaded list **locally** (case-insensitive, no debounce) over
  title, username, bank name, and holder name. It does not query notes, and there is no
  pagination: all items are fetched once after unlock.
- Empty, loading, and error states are explicit; errors offer "Coba lagi".
- A `401` redirects to `/login?next=/vault`; a `423` from any vault call relocks the page.

### Item cards

- Credential cards show title, username, and password; account cards show title, bank, account
  number, and holder name.
- Passwords are masked with 8–16 bullets; account numbers show only the last four digits.
  Each card has its own reveal toggle, reset whenever the item ID changes.
- `CopyButton` copies username, password, account number, and holder name. It uses
  `navigator.clipboard`, falls back to a hidden textarea plus `execCommand`, and announces
  success/failure via `aria-live`.
- Notes render below the fields. Edit and delete icon buttons have item-specific `aria-label`s.

### Add and edit

`VaultItemModal` mounts per opened item and copies its values once with `untrack`.

| Behavior | Detail |
| --- | --- |
| Kind | Tabs `Akun & sandi` / `Rekening`; the fields switch with the kind |
| Required | Title; username is optional; bank name and holder name are required for accounts |
| Secret | Required when creating; blank on edit keeps the stored ciphertext |
| Kind change | Changing kind on an existing item requires re-entering the secret |
| Limits | Title ≤ 120, username ≤ 200, secret ≤ 500, bank ≤ 80, holder ≤ 120, notes ≤ 2,000 |
| Close | Backdrop, close button, Escape, or Batal; blocked while saving |
| Errors | Local validation first, then the server message in an alert |

The parent refetches the list after a successful create/update. Delete uses `ConfirmDialog`
with the item title and a permanent-deletion warning.

### Security-related UI behavior

- Secrets are held only in memory; they are never written to localStorage, the URL, or the
  document title.
- Vault responses carry `Cache-Control: no-store` from the backend, and the page sets
  `noindex` metadata.
- The unlock password is the login password and is not stored by the page.

## 13. Component catalog

| Component | Responsibility | Notable props/behavior |
| --- | --- | --- |
| `Sidebar.svelte` | Desktop navigation | View counts, tag list with counts, new note, arisan and vault links, theme toggle, logout; hidden below `lg` |
| `NoteCard.svelte` | Note summary card | Color accent, pin indicator, 3 tags + overflow, relative time, opens on click |
| `NoteEditor.svelte` | Full-screen/modal editor | Autosave, tags, color, pin/archive, two-step delete, shortcuts |
| `ConfirmDialog.svelte` | Reusable confirmation | Backdrop, `role="dialog"`, `aria-modal`, focus on cancel, Escape, busy/error states |
| `DuckRace.svelte` | Race overlay | Countdown, rAF animation, live standings, sound, skip, reduced motion |
| `DuckSprite.svelte` | SVG duck | Color, accessory, variant; used per lane and podium |
| `duck-sound.ts` | Web Audio soundscape | `unlock`, mute, tick/start/cheer/quack/finish, dispose |
| `VaultUnlock.svelte` | Locked gate | Password form, autofocus, busy/error states |
| `VaultItemCard.svelte` | Vault item summary | Mask/reveal, copy username/password/number/holder, edit/delete |
| `VaultItemModal.svelte` | Add/edit vault item | Kind tabs, validation, blank-secret-on-edit, Escape/backdrop close |
| `CopyButton.svelte` | Clipboard helper | `navigator.clipboard` with fallback, success/failure label, compact variant |

There are no shared `Button`, `Input`, `Toast`, or `Modal` primitives. Buttons and inputs are
styled inline with Tailwind classes; `ConfirmDialog` is the only shared dialog.

## 14. Styling and theming

- Tailwind v4 with `@import 'tailwindcss'` in `src/app.css`; no `tailwind.config.js`.
- Dark mode is class-based: `@custom-variant dark (&:where(.dark, .dark *))`.
- `app.html` applies the saved theme before paint to avoid a flash; it falls back to
  `prefers-color-scheme`.
- Theme toggles live in the notes header, sidebar, and arisan header. Each page reads the
  initial class in `onMount` and writes `my-notes-theme`.
- Font: Inter first, then system UI fallbacks.
- `::selection` and `:focus-visible` are styled globally.
- `no-scrollbar` is a custom `@utility` for horizontal chip rows.
- Icons are inline SVGs; emoji are used for ducks, trophies, and the empty state.
- Safe-area insets are applied to headers, buttons, and editor footers.
- The main breakpoint is `lg` (1024 px); note cards use `sm` and `xl` columns.

All user-facing copy is Indonesian.

## 15. Accessibility summary

Present:

- Semantic buttons, labels/`aria-label` on icon-only controls, `aria-pressed` for toggles,
  `aria-current` for the active sidebar view.
- `role="dialog"`/`aria-modal` on `ConfirmDialog`, focus moved to Cancel, Escape to cancel
  when not busy. `VaultItemModal` also uses `role="dialog"`/`aria-modal`, labels itself with
  its title, and closes on Escape unless saving.
- `aria-live="polite"` for save status, the race winner, and copy feedback.
- Reveal and tab buttons use `aria-pressed`; the vault countdown pill has a descriptive
  `title`; item actions use titles in their `aria-label`s.
- Visible focus ring (`:focus-visible`).
- Reduced-motion handling for the race and several CSS animations.

Gaps:

- No focus trap or focus restoration in the note editor, race overlay, or vault modal.
- No scroll lock behind overlays.
- The race overlay has no Escape-to-close.
- Error messages are sometimes plain `<p>` without `role="alert"`.
- The mobile header packs search, arisan, logout, and theme icons; on narrow screens this can
  crowd.
- Reduced-motion coverage is partial (the race short-circuits, but other transitions remain).

## 16. Build and deployment

Development:

```bash
make install          # npm install
make dev              # API + Vite on 5173
```

Production build:

```bash
cd frontend
npm run build         # outputs build/
node build            # adapter-node server; PORT defaults to 3000
```

- Set `API_URL` for the node server so the proxy reaches the Rust API.
- Set `ORIGIN` when served behind a TLS terminator if adapter-node needs the public origin.
- Serve the node server behind TLS; the browser's session cookie must be Secure in production.
- `npm run check` runs `svelte-check`; there is no unit, integration, or E2E test suite.

## 17. Known gaps and quirks

- No shared design-system primitives, toasts, or skeletons beyond inline markup.
- Theme and logout logic is duplicated across pages.
- The layout guard redirects only on `401`; other failures render an error banner.
- No URL state, so filters and selected group are lost on reload (group ID is remembered).
- No optimistic updates; every mutation waits for the server and refetches.
- Note autosave can have an in-flight save when the editor closes; `close()` flushes only when
  `dirty` is true.
- The arisan page lacks a request token, so rapid group switching can theoretically apply an
  older detail response.
- No pagination or virtualization; all notes render at once.
- `duck-sample/` is a reference gallery and is not bundled or imported.
- `getSession` and `accentStyles` are currently unused.
- No i18n framework; Indonesian strings are inline.
- No PWA manifest or service worker.
- No error boundary route (`+error.svelte`).
- The vault list endpoint returns every decrypted secret in one response; there is no
  per-item reveal endpoint and no pagination.
- Vault search runs locally over the fetched items, so the API's `q` parameter is unused by
  the page.
- The vault countdown is a client display; only the backend expiry is authoritative.
- There is no clipboard auto-clear, key rotation, or export/import UI.

## 18. Related documents

- [Architecture](architecture.md) — system context and data flow.
- [API reference](api.md) — endpoint contracts used by `api.ts`.
- [Operations](operations.md) — build, deploy, and environment setup.
- [Vault feature](features/vault.md) — implemented design, crypto, and threat model.
