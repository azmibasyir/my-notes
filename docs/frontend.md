# Frontend

| | |
| --- | --- |
| Status | Implemented |
| Audience | Frontend contributors, reviewers |
| Last verified | 2026-12-15 |
| Stack | SvelteKit 3, Svelte 5 runes, Tailwind CSS v4, Vite 8, TypeScript strict |
| Related | [Architecture](architecture.md) · [API reference](api.md) · [Operations](operations.md) |

## 1. Purpose

This document describes the SvelteKit frontend: its routes, rendering model, authentication
guard, API proxy, data-loading patterns, components, the notes and arisan experiences, the
duck-race animation, the vault UI, the direct/group chat page, the AI assistant page, and the
owner-only account-management page.

## 2. Stack and configuration

| Concern | Choice |
| --- | --- |
| Framework | SvelteKit `^3.2.0` |
| Components | Svelte `^5.57.3` with runes (`$state`, `$derived`, `$props`; `$effect` only for vault reveal reset) |
| Styling | Tailwind CSS `^4.3.5` via `@tailwindcss/vite` |
| Bundler | Vite `^8.3.8` |
| Adapter | `@sveltejs/adapter-node` `^6.0.6` |
| Language | TypeScript `^6.0.3` with `strict: true` |
| Tests | Playwright E2E in Chromium; `svelte-check` for types |

### Configuration layout

- There is **no `svelte.config.js`**. SvelteKit options live in `frontend/vite.config.ts`:
  compiler runes mode is forced for app files (not `node_modules`), and `adapter()` is used.
- Environment is declared in `frontend/src/env.ts` with `defineEnvVars`:
  - `API_URL` — private, server-only, default `http://127.0.0.1:8090`.
- Both the generic proxy and the chat SSE proxy read it from `$app/env/private`:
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
| `test:e2e` | `playwright test` | Playwright E2E against an isolated API + Vite |
| `test:e2e:ui` | `playwright test --ui` | Playwright interactive UI mode |
| `test:e2e:install` | `playwright install chromium` | One-time browser download |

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
| `/login` | `src/routes/login/+page.svelte` | Login form with optional Turnstile challenge; single "Lanjut sebagai tamu" entry |
| `/tamu` | `src/routes/tamu/+page.svelte` | Guest hub (anonymous): choose BagiBill or Kocok Arisan |
| `/kocok-arisan` | `src/routes/kocok-arisan/+page.svelte` | Stateless guest draw tool: names → duck race → winner, nothing stored |
| `/arisan` | `src/routes/arisan/+page.svelte` | Arisan groups and duck race (account only) |
| `/vault` | `src/routes/vault/+page.svelte` | Brankas: credentials and bank accounts |
| `/users` | `src/routes/users/+page.svelte` | Owner-only account management |
| `/chat` | `src/routes/chat/+page.svelte` | Direct/group conversations, members, presence, unread and read-by state |
| `/ai` | `src/routes/ai/+page.svelte` | Owner-only AI assistant chat, streaming, settings, quota, due-reminder banner |
| `/ai/agents` | `src/routes/ai/agents/+page.svelte` | Owner-only agent presets: list, create, edit, archive, start chat |
| `/ai/agents/[id]` | `src/routes/ai/agents/[id]/+page.svelte` | Owner-only agent detail, instructions, its reminders, start chat |
| `/ai/reminders` | `src/routes/ai/reminders/+page.svelte` | Owner-only reminders grouped overdue/today/upcoming/finished |
| `/api/[...path]` | `src/routes/api/[...path]/+server.ts` | Server-side proxy to the Rust API |
| `/api/chat/events` | `src/routes/api/chat/events/+server.ts` | Streaming SSE proxy without a timeout |
| `/api/ai/[...path]` | `src/routes/api/ai/[...path]/+server.ts` | AI proxy without a timeout; forwards streaming answers |

### Auth guard

`+layout.ts` runs `load` on navigation (client-side because SSR is off):

1. Calls `fetch('/api/auth/me')` and `fetch('/api/version')` in parallel; a failed version
   fetch is tolerated and produces `version: null`.
2. On `/login`: a valid session redirects to `safeNext(next)` or `/`; otherwise returns
   `{ user: null, version }` so the page renders.
3. On any other route, a non-OK `/api/auth/me` response redirects to
   `/login?next=<current path+query>`.
4. Parses `SessionUser`; a non-owner visiting `/users*` or `/ai*` redirects to `/`.
   The guard is a `path → permission` map (`role` + `permissions` on `SessionUser`); a
   guest without a session may open `/tamu` (the guest hub), `/billsplit`, `/kocok-arisan`
   (stateless draw tool), and `/bagi/{token}` only. The login page has a single
   "Lanjut sebagai tamu" entry that leads to `/tamu`; the guest picks BagiBill or Kocok
   Arisan there (see [Guest mode](initiatives/guest-mode.md) and
   [RBAC + Guest](initiatives/rbac-guest.md)).
5. Returns `{ user, version }` to pages: `user` drives the owner-only navigation links and
   `version` feeds the `AppVersionBadge` on the login footer, the sidebar footer, and the
   mobile notes footer.

`safeNext` accepts only same-site paths: it requires a leading `/` and rejects `//...`.
Login and note/arisan pages repeat the safe-`next` logic.

The guard only treats **401** as unauthenticated. A network failure or `502` is not a redirect;
individual pages show an error banner instead. The `/users` and `/ai` guards are conveniences,
not a security boundary: the API also enforces `require_owner` / `require_ai_owner` and
returns `403`.

## 5. API proxy

`src/routes/api/[...path]/+server.ts` exports the same handler for `GET`, `POST`, `PUT`,
`PATCH`, `DELETE`, `OPTIONS`, and `HEAD`.

Behavior:

- Builds `API_URL + /api/<path>` and copies the query string.
- Copies request headers except hop-by-hop and fetch-managed headers (`host`,
  `content-length`, `accept-encoding`, `connection`, etc.).
- Drops client-supplied address headers (`x-forwarded-for`, `x-real-ip`,
  `cf-connecting-ip`, `forwarded`) and sets `x-forwarded-for` from `getClientAddress()`.
  The API uses it to throttle logins per client; without this the header could be spoofed.
  adapter-node resolves the address from `ADDRESS_HEADER`/`XFF_DEPTH` when configured (see
  [Operations](operations.md)).
- Forwards the body for every method except `GET`/`HEAD` using `arrayBuffer()`.
- Uses `redirect: 'manual'` and a 15-second `AbortSignal.timeout`.
- On network failure or timeout, returns
  `502 { "error": "Tidak dapat terhubung ke server API." }`.
- Copies response headers except encoding/length/connection/`set-cookie`, then appends each
  upstream `Set-Cookie` individually (via `getSetCookie()` when available).
- Streams the upstream body back unchanged.

The browser therefore only knows the SvelteKit origin. Cookies are first-party.

### Streaming SSE proxies

`src/routes/api/chat/events/+server.ts` exists because the generic proxy's 15-second timeout
would kill a long-lived stream. It:

- forwards only the cookie and a derived `x-forwarded-for`, and sets
  `accept: text/event-stream`;
- calls the API with no timeout and aborts upstream when the browser request aborts;
- returns non-2xx upstream responses as small text/JSON bodies;
- streams a successful body with `text/event-stream`, `cache-control: no-cache, no-transform`,
  `connection: keep-alive`, and `x-accel-buffering: no`.

SvelteKit picks this route over `/api/[...path]` because it is more specific. A production
proxy in front of the node server must also disable buffering for this path; see
[Operations](operations.md).

`src/routes/api/ai/[...path]/+server.ts` covers every AI method. It has the same no-timeout and
abort-propagation behavior, forwards JSON bodies for `POST`/`PATCH`/`DELETE`, and marks
`text/event-stream` responses with the same no-buffer headers. It is more specific than
`/api/[...path]`, so message streams never hit the 15-second deadline. Non-streaming AI
responses (config, conversations, settings) pass through unchanged.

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
| Auth | `getAuthConfig`, `login`, `logout`, `getSession` |
| Users (owner) | `listUsers`, `createUser`, `updateUser`, `resetUserPassword` |
| Arisan | `listArisan`, `getArisan`, `createArisan`, `deleteArisan`, `saveArisanSettings`, `addArisanParticipant`, `removeArisanParticipant`, `drawArisan`, `resetLatestArisanDraw`, `resetArisanCycle` |
| Vault | `getVaultStatus`, `unlockVault`, `lockVault`, `listVault`, `createVaultItem`, `updateVaultItem`, `deleteVaultItem` |
| Chat | `listChatUsers`, `listChatConversations`, `getChatConversation`, `createChatGroup`, `startChatDirect`, `updateChatConversation`, `deleteChatConversation`, `listChatMessages`, `sendChatMessage`, `markChatRead`, `addChatMembers`, `removeChatMember` |
| AI | `getAiConfig`, `getAiSettings`, `updateAiSettings`, `listAiConversations`, `getAiConversation`, `createAiConversation`, `updateAiConversation`, `deleteAiConversation`, `sendAiMessage`, `retryAiMessage` |

`sendAiMessage` and `retryAiMessage` use a `fetch`-based SSE reader (`streamAi`) rather than the
JSON `request` helper. They dispatch `meta`, `delta`, `done`, and `error` events to callbacks,
throw `UnauthorizedError`/`ApiError` for non-2xx responses, and treat an aborted `signal` as a
quiet stop. The UI marks the local pending bubble as failed with `error_code=client_closed`.

`getSession` is defined but currently only the layout uses a raw `fetch('/api/auth/me')`.

Types in `src/lib/types.ts` mirror the API: `Note`, `NotePatch`, `Stats`, `SessionUser`,
`AuthConfig`, `UserSummary`, `CreateUserInput`, `UserPatch`, `ArisanGroup`, `ArisanList`,
`ArisanParticipant`, `ArisanDraw`, `ArisanState`, `ArisanDrawResult`, `ArisanSettingsPatch`,
`VaultItem`, `VaultList`, `VaultStatus`, `VaultItemInput`, `VaultKind`, `NoteColor`,
`ViewKey`, `ChatUser`, `ChatMessage`, `ChatMember`, `DirectPeer`, `ConversationKind`,
`ConversationSummary`, `ConversationDetail`, `ChatReadyEvent`, `ChatPresenceEvent`,
`ChatReadEvent`, `ChatConversationEvent`, `AiProviderInfo`, `AiQuotaInfo`, `AiConfig`,
`AiSettings`, `AiConversation`, `AiMessageStatus`, `AiMessage`, `AiConversationDetail`.

`SessionUser` is `{ id, username, displayName, isOwner, role, permissions, expiresAt }`;
every page can rely on
it because the layout fetch supplies it. `UserSummary` adds account-management fields
(`createdAt`, `lastSeenAt`, `disabledAt`).

## 7. State patterns

- Component-local runes only; there are no Svelte stores and no global state library.
- Pages own server data and pass callbacks to children (`onOpen`, `onSave`, `onClose`,
  `onDelete`, `onConfirm`, `onCancel`).
- Derived UI (`counts`, `eligible`, `due`, `canDraw`, `pot`, `latestDraw`) uses `$derived` /
  `$derived.by`.
- Loading, error, and empty states are explicit booleans/strings per page.
- Stale-response protection: the notes page and the chat message loader increment `loadToken`
  and ignore responses that are no longer current. The arisan page has no equivalent token.
- Almost every mutation waits for the server and refetches. Chat sending is the exception: it
  inserts an optimistic bubble, then reconciles the temporary id with the stored message.
- URL state: chat writes the selected conversation to `?conversation=<id>` with
  `history.replaceState`; `?with=<userId>` remains a compatibility alias that starts a direct
  conversation. The AI page reads the same query key but updates it with
  `goto(..., { replace: true, shallow: true })`, so the layout guard does not rerun. Note
  filters, search, view, and the selected arisan group stay in memory (the group id is
  remembered in localStorage).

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
- Mobile: sticky header with logo, search, arisan/vault/chat links, owner-only AI and
  user-management links, logout, and theme toggle; horizontal view and tag chips; floating
  action button (FAB) for a new note; full-screen editor. The header is crowded on narrow
  screens; see the accessibility gaps.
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
- On mount, `GET /api/auth/config` decides whether to render a Turnstile widget. The site key
  and action come from the API, so enabling Turnstile does not need a frontend rebuild.
- `TurnstileWidget` loads `api.js?render=explicit` once, renders with that action (default
  `login`), and reports the token (or `''` on expiry/error). Submit is disabled until a token
  exists.
- The widget uses the **app theme** (`light`/`dark` from `document.documentElement.dark`),
  not Turnstile's default `auto`, which follows the OS preference and would show a dark widget
  on a light page when the OS is in dark mode. A theme change re-renders the widget. Turnstile
  has no transparent mode: its iframe draws its own background; the widget matches the app
  theme instead.
- Submit calls `api.login(username, password, remember, turnstileToken)`, then navigates to a
  safe `next` or `/`.
- Errors render in an alert; the password field is cleared on failure. Tokens are single use,
  so a failed login remounts the widget (keyed by an attempt counter) and clears the token.
  A `429` shows the server's retry message.
- Submitting shows a spinner and disables the button. A failed config fetch disables submit
  and offers "Coba lagi".
- Copy explains that 90-day sessions require "Ingat saya" and that otherwise the session ends
  after 12 hours or when the browser closes.
- The footer shows `AppVersionBadge` (`v<version> · <commit> · <commit date>`) from the
  layout's `/api/version` fetch, so the deployed build is visible before login.

### Account management (`/users`)

`src/routes/users/+page.svelte` is owner-only; non-owners are redirected to `/` and the API
returns `403` for `/api/users*`. The page has the same header pattern as other pages (back to
notes, theme toggle, logout).

- **Create:** username (3–32, normalized to lower case), display name (1–60), and password
  (minimum 12). Success shows a notice and reloads the list; duplicate usernames surface the
  API's `409` message.
- **List:** ordered owner first, then oldest account. Each row shows display name, `@username`,
  an avatar initial, created/last-seen timestamps (`id-ID`), and badges for owner, disabled,
  and the current account.
- **Disable/enable:** a `ConfirmDialog` calls `PATCH /api/users/{id}`. Disabling deletes that
  account's sessions. The owner cannot disable itself or the owner account.
- **Reset password:** a modal asks for a new password (minimum 12). Success revokes all target
  sessions and shows a notice. The form validates length client-side, then shows the server
  error in an alert.
- **AI usage:** an aggregate panel calls `getAiUsageAll()` (owner-only) and shows the last 30
  days: success/failed/aborted counts, token totals, cost per currency, and average latency,
  grouped by provider. It contains no conversation or message content.
- The page is a management screen only; it never displays another account's notes, arisan
  data, or vault items.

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
- Header shows back link, group name, theme toggle, and the shared `LogoutButton`.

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
- The unlock password is the logged-in account's password and is not stored by the page.

## 13. Chat (`/chat`)

The page is a two-pane messenger on `lg` and up: conversation list on the left, thread on the
right. Below `lg` the list and the thread are separate screens, with a back button in the
thread header. The page is client-only because the layout sets `ssr = false`.

### Data loading

- `bootstrap()` calls `listChatUsers()` and `listChatConversations()` together. Users are for
  the new-chat pickers; conversations drive the list. The list has **Grup** and **Langsung**
  sections and is not merged with accounts that have no conversation.
- Selecting a conversation writes `?conversation=<id>` with `history.replaceState`; the query
  string is read on mount, so refresh keeps the thread. The older `?with=<userId>` form calls
  `startChatDirect()` and rewrites the URL. An unknown conversation shows a notice and clears
  the selection.
- `selectConversation()` loads the detail and the newest 50 messages in parallel, guarded by a
  `loadToken`. Opening a direct conversation also unhides it server-side.
- "Muat pesan lama" pages backwards with the `before` cursor and restores the previous scroll
  offset after prepending.
- After a reconnect or `resync`, `catchUp()` pages forward with the `after` cursor, up to
  10 pages of 50, until it receives a short page or no rows.

### Live events

`connectEvents()` opens `new EventSource('/api/chat/events')`. The page handles:

| Event | Effect |
| --- | --- |
| `ready` | Replaces the online set and last-seen map; refetches the list/detail; triggers `catchUp()` |
| `presence` | Adds/removes an account, updates last seen, and updates the open detail's member rows |
| `message` | Merges the message into the open thread, updates the list preview and unread count, queues a read receipt |
| `read` | Updates the matching member's cursor in the open detail; read-by recomputes |
| `conversation_upsert` | Refetches the list; if it is the open conversation, refetches detail |
| `conversation_removed` | Removes it locally; if open, clears the selection with a notice |
| `resync` | Refetches the open detail and the conversation list after a lagged broadcast |
| `unauthorized` | Closes the stream and redirects to login |

The stream reconnects on its own. When it is not connected, a 15-second polling interval
refreshes conversations and the open thread; it stops once SSE is live again. Focus and
visibility changes also trigger a refresh, which covers a laptop waking from sleep.

### Sending and read state

- Sending is optimistic: a temporary message with a client-side id appears immediately, then
  the `201` response replaces it. If the request fails the bubble is removed and the draft is
  restored. Duplicate live echoes are merged/deduped by id.
- Enter sends; Shift+Enter inserts a newline. The composer enforces the 4000-character limit
  and shows a counter near it.
- Read receipts are debounced by 400 ms. They are sent only for the open conversation and only
  when the page is visible, using the newest non-local message id as the cursor. The list
  unread count is zeroed locally after the request.
- Own messages show `Terkirim` until at least one other member's cursor covers them, then
  `Dibaca` in a direct conversation or `Dibaca N` in a group. Clicking the label expands the
  reader display names.
- Plaintext chat is called out in the UI: messages are stored unencrypted at rest, unlike the
  vault.

### Groups and members

- The header `+` opens `ChatNewChatModal`. **Grup** mode requires a title and at least one
  member; **Langsung** mode picks exactly one account. Both surfaces search by display name
  or username.
- The group header shows `N anggota · M online`; the **Anggota** button opens
  `ChatMembersPanel`. The panel lists members with online state and a **Pembuat** badge and
  offers rename, invite, remove (any member), leave, and creator-only delete, each destructive
  action behind `ConfirmDialog`.
- The page passes async callbacks to the panel; each returns a boolean so the panel can stay
  open on failure while the page supplies the error string and busy state.
- A direct conversation offers **Hapus dari daftar** with a confirmation explaining that the
  other participant keeps the history and the chat returns on a new message.

### Presence

- The conversation list shows a green dot for online direct peers and for groups with at least
  one online member. The group header repeats the online count in text; the direct header
  repeats `Online` or the relative last-seen text, so the dot is not the only signal.
- Presence is per API process and has no persistence; a restart shows everyone offline until
  they reconnect. A brief offline/online flicker is possible when a tab reconnects before the
  old stream's disconnect is processed.

## 14. AI assistant (`/ai`)

The assistant is **owner-only**. The layout guard redirects non-owners from `/ai*` to `/`, the
sidebar and mobile header hide the AI link, and the API returns `403` for `/api/ai*`.

The page mirrors the chat layout: a conversation list on the left and a thread on the right on
`lg` and up; below `lg` they are separate screens with a back button. It is client-only like the
rest of the app.

### Loading and feature gate

- `bootstrap()` calls `getAiConfig()`, then (only when enabled) `listAiConversations()`,
  `getAiSettings()`, and `getAiNotifications()` in parallel. A `?conversation=<id>` query opens
  that thread; the URL is kept in sync with a shallow `goto`.
- `AI_ENABLED=false` renders a dedicated disabled card; no AI request besides `/api/ai/config`
  is made.
- A boot failure shows a rose banner with "Coba lagi".

### Conversations

- The list shows title, last-message preview, a relative timestamp, and an agent chip when the
  conversation belongs to an agent. A conversation is created lazily on the first send, titled
  with the first ~80 characters of that message, so the list never fills with empty threads.
  Conversations started from `/ai/agents` are created already tagged with their agent.
- **New conversation** clears the selection and opens an empty composer. Sending there creates
  the conversation and then streams into it.
- Rename is inline in the thread header (`PATCH` with the title, max 120 chars). Delete uses
  `ConfirmDialog`, removes the row, and returns to the list when the open conversation is
  deleted.
- Opening a conversation loads its detail, including the last 50 messages. Older messages are
  not exposed in the UI yet even though the API supports a `before` cursor.

### Sending and streaming

- Sending is optimistic: the user bubble and an empty pending assistant bubble appear
  immediately. The composer is not disabled while streaming; the send button is replaced by a
  stop button.
- `sendAiMessage` dispatches `meta` (real message ids, provider, model), `delta` (append text),
  `done` (replace the pending bubble with the stored message and token counts), and `error`
  (mark the bubble failed). Auto-scroll happens only while the user is near the bottom.
- **Stop** aborts the fetch; the proxy aborts the upstream request, and the API marks the
  message `failed` with `error_code=client_closed`. The local bubble shows the same state.
- **Retry** is offered on the last failed assistant bubble. It calls the retry endpoint, which
  appends a new assistant message, and streams into a fresh local bubble. Earlier failed
  bubbles stay visible for context.
- HTTP failures before the stream (429 quota, 409 pending, 503 disabled, 400 validation) remove
  the optimistic bubbles and restore the draft; network failures after `meta` mark the pending
  bubble failed. `401` redirects to `/login?next=…`.
- After each stream the page refreshes `/api/ai/config` (quota), due notifications, and the
  conversation list (preview/order).
- Provider error codes are mapped to Indonesian messages; the raw provider body is never
  rendered.

### Message rendering

- Plaintext with `whitespace-pre-wrap`; no markdown renderer in v1.
- Assistant bubbles show the assistant name and `provider / model`; complete messages show the
  total token count. User bubbles show the send time.
- Pending bubbles show three pulsing dots (or the partial text plus a caret); failed bubbles
  show the mapped error and, when last, the retry button.
- The empty state shows the assistant name, three suggestion chips, and a plaintext/privacy
  warning ("jangan kirim kata sandi atau isi brankas").

### Agents

- `/ai/agents` lists active presets from `listAiAgents()`. The modal creates or edits name
  (≤ 40), description (≤ 200), instructions (≤ 8,000), and the enabled flag.
- "Mulai chat" calls `createAiConversation('', agentId)` and navigates to
  `/ai?conversation=<id>`, so the first message streams into an agent-tagged conversation.
- "Arsipkan" uses `ConfirmDialog`; the API soft-deletes and detaches conversations/reminders.
- `/ai/agents/[id]` shows the instructions, the agent's active reminders (first five), and
  links to `/ai/reminders?agent=<id>`. Disabled agents cannot start a new chat.

### Reminders

- `/ai` shows a "Pengingat jatuh tempo" banner above the thread for the first two results from
  `getAiNotifications()`. "Baca" calls `ackAiReminder` and removes the row immediately.
- `/ai/reminders` loads reminders and agents, supports an `?agent=<id>` filter, and groups rows
  into lewat waktu / hari ini / berikutnya / selesai. The group is recomputed every 30 seconds.
- The create/edit modal uses a `datetime-local` input; `ai-format.ts` converts between local
  time and the UTC RFC 3339 value the API stores. Recurrence is once/daily/weekly/monthly and
  the agent can only be chosen at creation.
- Actions: acknowledge when due, mark done, edit, and delete (via `ConfirmDialog`). An
  acknowledged one-off reminder moves to the finished group with a "Dibaca" badge while its
  API status stays `active`; an acknowledged recurring reminder advances to its next due date.
- The notes sidebar fetches `getAiNotifications()` once on mount and shows a count badge on the
  Asisten AI link; failures are swallowed so AI being off never breaks the notes shell.

### Settings and quota

- The settings modal edits assistant name (1–40), custom instructions (≤ 4,000), and an IANA
  timezone (suggested with a datalist). It also lists the active provider chain read-only.
- The sidebar footer shows remaining daily requests as a thin progress bar plus remaining
  tokens, and the first provider label/model. When `requestsRemaining` reaches 0 the composer
  is disabled with a quota message; the API still enforces the limit.
- A disabled or unavailable AI page never affects notes, chat, arisan, or the vault.

## 15. Component catalog

| Component | Responsibility | Notable props/behavior |
| --- | --- | --- |
| `Sidebar.svelte` | Desktop navigation | View counts, tag list with counts, new note, arisan, vault, chat and AI links (with a due-reminder badge), owner-only "Kelola pengguna" link, theme toggle, logout, version badge in the footer; hidden below `lg` |
| `AppVersionBadge.svelte` | Build metadata label | Renders `v<version> · <commit> · <commit date>` with a full tooltip; hidden if `/api/version` is unavailable |
| `NoteCard.svelte` | Note summary card | Color accent, pin indicator, 3 tags + overflow, relative time, opens on click |
| `NoteEditor.svelte` | Full-screen/modal editor | Autosave, tags, color, pin/archive, two-step delete, shortcuts |
| `ConfirmDialog.svelte` | Reusable confirmation | Backdrop, `role="dialog"`, `aria-modal`, focus on cancel, Escape, busy/error states |
| `DuckRace.svelte` | Race overlay | Countdown, rAF animation, live standings, sound, skip, reduced motion |
| `DuckSprite.svelte` | SVG duck | Color, accessory, variant; used per lane and podium |
| `duck-sound.ts` | Web Audio soundscape | `unlock`, mute, tick/start/cheer/quack/finish, dispose |
| `VaultUnlock.svelte` | Locked gate | Password form, autofocus, busy/error states |
| `VaultItemCard.svelte` | Vault item summary | Mask/reveal, copy username/password/number/holder, edit/delete |
| `VaultItemModal.svelte` | Add/edit vault item | Kind tabs, validation, blank-secret-on-edit, Escape/backdrop close |
| `ChatNewChatModal.svelte` | Create group or start direct chat | Group/direct tabs, searchable checklist/radio picker, validation, busy/error |
| `ChatMembersPanel.svelte` | Group member management | Member list with online/Pembuat badges, rename, invite, remove, leave, creator delete, confirmations |
| `CopyButton.svelte` | Clipboard helper | `navigator.clipboard` with fallback, success/failure label, compact variant |

There are no shared `Button`, `Input`, `Toast`, or `Modal` primitives. Buttons and inputs are
styled inline with Tailwind classes; `ConfirmDialog` is the only shared dialog.

## 16. Styling and theming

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

All user-facing copy has an Indonesian and an English dictionary in `lib/i18n.svelte.ts`
(`t(key)` / `tf(key, vars)`), covering the app chrome and the main feature pages
(login, notes, invoice list/detail/print/form, customers, issuer, invoice deleted, arisan,
kocok-arisan, tamu, chat, vault, billsplit, users; some headings in kontrakan and AI
remain Indonesian). Dates/currency use `localeTag()` from the same module. `LanguageSwitch`
(ID / EN) lives on the login footer and the notes sidebar footer; the choice persists in
`my-notes-locale` and sets `<html lang>`. Default locale is Indonesian (independent of the
browser language) until the user picks English.

## 17. Accessibility summary

Present:

- Semantic buttons, labels/`aria-label` on icon-only controls, `aria-pressed` for toggles,
  `aria-current` for the active sidebar view.
- `role="dialog"`/`aria-modal` on `ConfirmDialog`, focus moved to Cancel, Escape to cancel
  when not busy. `VaultItemModal` also uses `role="dialog"`/`aria-modal`, labels itself with
  its title, and closes on Escape unless saving.
- `aria-live="polite"` for save status, the race winner, copy feedback, and the chat
  message list (`role="log"`).
- Reveal and tab buttons use `aria-pressed`; the vault countdown pill has a descriptive
  `title`; item actions use titles in their `aria-label`s.
- Chat conversation rows use `aria-current`, the composer is labeled, and online state is
  conveyed as text (online count / "terakhir dilihat ...") in the thread header, not only by
  color. The new-chat and member dialogs use `role="dialog"` and Escape handling.
- The AI thread is a `role="log"` region; the composer and icon buttons are labeled, failed
  answers use an alert region, and the settings modal is a `role="dialog"` with Escape-close.
- Visible focus ring (`:focus-visible`).
- Reduced-motion handling for the race and several CSS animations.

Gaps:

- No focus trap or focus restoration in the note editor, race overlay, or vault modal.
- No scroll lock behind overlays.
- The race overlay has no Escape-to-close.
- Error messages are sometimes plain `<p>` without `role="alert"`.
- The mobile header packs search plus arisan, vault, chat, AI, logout, and theme icons; on
  narrow screens this can crowd or overflow.
- Reduced-motion coverage is partial (the race short-circuits, but other transitions remain).

## 18. Build and deployment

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
- `npm run check` runs `svelte-check`. `make test-e2e` runs the Playwright suite against a
  dedicated API (port 8091), Vite (port 5174), and a fake AI provider (port 8093) with its own
  database under `frontend/.e2e/`; see [E2E tests](e2e.md). There are no frontend unit tests.
  Backend HTTP tests live in `backend/tests/api.rs`.

## 19. Known gaps and quirks

- No shared design-system primitives, toasts, or skeletons beyond inline markup.
- Theme and logout logic is still duplicated across pages for the theme toggle; logout now
  uses the shared `LogoutButton` (`components/LogoutButton.svelte`) on every account page.
- Shared `LogoutButton` (icon + label, rose accent, `t('logout')`) placed on: notes sidebar
  footer and mobile menu, `/arisan`, `/vault`, `/users`, chat list header, AI sidebar,
  invoice shell sidebar footer, and the kontrakan shell header. Guests see "Masuk" instead.
- Tiny i18n helper (`lib/i18n.svelte.ts`, `$state` locale, persisted in
  `my-notes-locale`): `t(key)` with an Indonesian dictionary and an English dictionary for
  shared chrome (logout, login, guest entry, theme, menu labels). `LanguageSwitch`
  (ID / EN segmented control) sits on the login page footer, the notes sidebar footer, and
  is wired to `<html lang>`. Default locale is Indonesian; the rest of the app copy is still
  hardcoded Indonesian (see the language section).
- Accounts can only be created, disabled, or reset by the owner; there is no self-service
  profile, password change, or account deletion UI.
- The layout guard redirects only on `401`; other failures render an error banner.
- Note filters and the selected arisan group are not URL state, so they are lost on reload
  (the group ID is remembered). Chat is the exception and keeps `?conversation=`; `?with=`
  remains a compatibility alias.
- Chat is the only optimistic mutation; every other mutation waits for the server and
  refetches.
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
- Chat has no typing indicator, sound, desktop notification, message deletion, or retention
  control; messages and group titles stay plaintext in the database. Groups can be deleted by
  their creator, but individual messages cannot.
- Chat presence is per API process, so a second API instance would show different online sets.
- The multi-browser group-chat acceptance run is not recorded; verified behavior comes from
  the API/SSE integration tests, the legacy-migration test, `svelte-check`, and the build.
- Playwright covers auth, notes, and the AI assistant (stream, reload, delete). Chat, arisan,
  vault, and account management still have no E2E spec.
- The AI page has no older-message pagination (the API supports it), no conversation search, no
  markdown rendering, and no local dismissal for the first-run privacy notice. A retry appends
  a new bubble instead of replacing the failed one.
- The AI settings modal has no focus trap; the page relies on `Escape` and backdrop clicks.

## 20. Related documents

- [Architecture](architecture.md) — system context and data flow.
- [API reference](api.md) — endpoint contracts used by `api.ts`.
- [Operations](operations.md) — build, deploy, and environment setup.
- [Vault feature](features/vault.md) — implemented design, crypto, and threat model.
- [Chat feature](features/chat.md) — implemented design, events, and limitations.
