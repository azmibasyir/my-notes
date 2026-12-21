# Engineering improvements tracker

| | |
| --- | --- |
| Status | **Active tracker** — proposed improvements, not a commitment; update the status column as work lands |
| Audience | Owner, contributors |
| Last updated | 2026-12-10 |
| Related | [Docs index](README.md) · [Project plan](plan.md) · [E2E tests](e2e.md) · [Operations](operations.md) · [Architecture](architecture.md) · [Decisions](decisions.md) |

This document tracks **engineering and product improvements** that are not yet scheduled in
[Project plan §4](plan.md#4-roadmap). It exists so each idea has an id, a concrete acceptance
criterion, and a status that survives across sessions.

The [project plan](plan.md) describes roadmap phases and intent. This file is the working
backlog: pick an item, move it to **In progress**, and close it only when code, tests, and docs
agree.

## 1. How to use this tracker

### Status workflow

| Status | Meaning |
| --- | --- |
| **Todo** | Agreed as useful; not started. |
| **In progress** | Someone is actively working on it. Add the branch or PR in the notes. |
| **Blocked** | Waiting on a decision or dependency; record what is blocking it. |
| **Done** | Merged, tested, and documented. Add a row to the [progress log](#5-progress-log). |
| **Dropped** | Decided against; record why so it is not re-proposed. |

### Definition of done

An item is **Done** only when all of the following hold:

1. Code is merged on a branch that is not `main`, with a scoped commit message.
2. The relevant checks pass: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
   `cargo test`, `npm run check`, and `npm run build`; plus `npm run test:e2e` when the item
   touches a covered flow.
3. New behavior has a test at the lowest useful level (unit, HTTP integration, or Playwright).
4. Affected documents are updated: [API](api.md), [Database](database.md),
   [Frontend](frontend.md), [Operations](operations.md), [Plan](plan.md), and the root README.
5. No secret, token, real credential, or production data appears in code, tests, fixtures,
   logs, or docs.
6. The status row below is updated and a progress-log entry is added.

### Priority and effort

| Label | Meaning |
| --- | --- |
| **P1** | Do next: closes a security gap or protects existing quality. |
| **P2** | High value, medium effort; schedule after P1. |
| **P3** | Useful but can wait; revisit when related work touches it. |
| **S / M / L** | Rough effort: days / about a week / multi-week and needs a design note. |

## 2. Tracker

| ID | Improvement | Area | Priority | Effort | Status |
| --- | --- | --- | --- | --- | --- |
| [IMP-001](#imp-001--continuous-integration) | Continuous integration | Quality | P1 | S | In progress |
| [IMP-002](#imp-002--e2e-coverage-for-chat-arisan-vault-and-users) | E2E for chat, arisan, vault, users | Quality | P1 | M | Todo |
| [IMP-003](#imp-003--throttle-vault-unlock-attempts) | Throttle vault unlock attempts | Security | P1 | S | Done |
| [IMP-004](#imp-004--global-error-page-and-modal-accessibility) | Global error page + modal a11y | UX | P2 | S | Todo |
| [IMP-005](#imp-005--split-large-frontend-pages-and-shared-primitives) | Split large frontend pages | Maintainability | P2 | M | Todo |
| [IMP-006](#imp-006--per-account-export-and-import) | Per-account export/import | Product | P2 | M | Todo |
| [IMP-007](#imp-007--pagination-in-the-ui) | Pagination in the UI | Product | P2 | M | Todo |
| [IMP-008](#imp-008--observability-and-real-health-check) | Observability + real health check | Operations | P2 | S | Todo |
| [IMP-009](#imp-009--verified-backup-and-restore-drill) | Verified backup + restore drill | Operations | P2 | S | Todo |
| [IMP-010](#imp-010--ai-live-reminders-and-sanitized-markdown) | AI live reminders + markdown | Product | P3 | L | Todo |
| [IMP-011](#imp-011--encryption-at-rest-for-notes-and-chat) | Encryption at rest (notes/chat) | Security | P3 | L | Blocked |
| [IMP-012](#imp-012--repository-hygiene-and-secret-guard) | Repo hygiene + secret guard | Security | P1 | S | Todo |
| [IMP-013](#imp-013--rbac-roles-and-limited-anonymous-guest) | RBAC roles + limited anonymous guest | Security / Product | P1 | M | In progress |

## 3. Item details

### IMP-001 — Continuous integration

**Problem.** There is no `.github/` directory. `make test`, `clippy`, `svelte-check`, and
Playwright all exist and pass locally, but nothing runs them on push. A regression can sit in
`main` until someone remembers to run the suite.

**Proposal.**

- Add `.github/workflows/ci.yml` with two jobs:
  - **Backend**: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`,
    `cargo test`. Cache `~/.cargo` and `backend/target`.
  - **Frontend**: `npm ci`, `npm run check`, `npm run build`, `npm run test:e2e` with
    `npx playwright install --with-deps chromium`. Cache npm.
- Trigger on `push` to `main` and on `pull_request`.
- The Playwright suite already uses an isolated API, database, and fake AI provider; no
  secrets are required. See [E2E tests](e2e.md).
- Consider a `make ci` target that runs the same commands locally.

**Acceptance criteria.**

- [x] Workflow added for push to `main` and pull requests: backend format, clippy, and tests;
      frontend check, build, and Playwright.
- [ ] First green run on GitHub.
- [ ] A deliberately broken commit fails CI (verify once, then revert).
- [ ] Total runtime stays under ~15 minutes on a clean cache.
- [x] README documents the CI jobs and how to reproduce them locally.

**Files.** `.github/workflows/ci.yml`, `Makefile`, root `README.md`.

---

### IMP-002 — E2E coverage for chat, arisan, vault, and users

**Problem.** Playwright covers auth, notes, the AI assistant, agents, and reminders. Chat
(SSE, unread, read-by), arisan (setup, draw, reset), vault (unlock/lock, reveal, isolation), and
owner account management have no E2E spec. These are the most stateful and security-sensitive
flows.

**Proposal.** Add `frontend/e2e/chat.spec.ts`, `arisan.spec.ts`, `vault.spec.ts`, and
`users.spec.ts` using the existing helpers in `frontend/e2e/helpers.ts`.

- Chat: two accounts, send, receive over SSE, unread badge, mark read, group create and rename.
- Arisan: create group, add participants, force a due draw (seeded data), skip animation, verify
  the winner persists, reset the latest draw.
- Vault: unlock with the account password, create/reveal/copy a credential, lock, verify `423`
  behavior on reload.
- Users: owner creates an account, non-owner gets denied, reset password revokes the session.

**Acceptance criteria.**

- [ ] Each spec is deterministic and uses only `e2e-*` accounts and the isolated database.
- [ ] `make test-e2e` runs all specs green from a clean checkout after `make e2e-install`.
- [ ] [E2E tests](e2e.md) lists the new specs and any new helpers.
- [ ] No test leaves the dev database or real data touched.

**Files.** `frontend/e2e/*.spec.ts`, `frontend/e2e/helpers.ts`, `docs/e2e.md`.

---

### IMP-003 — Throttle vault unlock attempts

**Problem.** `POST /api/vault/unlock` (`backend/src/routes/vault.rs:118`) verifies the
account password but has no failed-attempt throttle. Login is throttled per IP by
`login_limit.rs`; vault unlock sits behind a valid session, so a stolen session can brute-force
the password without limit. This is also a weakness if the same password guards other accounts.

**Proposal.**

- Add a per-`user_id` failed-unlock limiter, mirroring the `LoginLimiter` pattern:
  5 failures within 15 minutes blocks further unlocks for 15 minutes, returning `429` with
  `Retry-After`.
- Reset the counter on a successful unlock and on password reset.
- Keep the limiter in memory (consistent with the single-process constraint) and document it.
- Never log the attempted password or the hash.

**Acceptance criteria.**

- [x] Failed unlocks are counted per account; the fifth attempt returns `429` with
      `Retry-After`.
- [x] A successful unlock or a password reset clears the counter.
- [x] HTTP integration tests in `backend/tests/api.rs` cover the block, per-account isolation,
      clear-on-success, and clear-on-reset.
- [x] [API reference](api.md), [Operations](operations.md), [Architecture](architecture.md),
      [Vault feature](features/vault.md), and the root README document the behavior.

**Files.** `backend/src/routes/vault.rs`, `backend/src/login_limit.rs` (generalize or add a
sibling), `backend/tests/api.rs`, `docs/api.md`, `docs/operations.md`.

**Security note.** Keep the limiter keyed by account, not only IP: the attacker already holds a
session and can rotate IPs.

---

### IMP-004 — Global error page and modal accessibility

**Problem.** There is no `frontend/src/routes/+error.svelte`. Route and proxy failures render
SvelteKit's default error page, outside the app shell. Modals also lack focus trapping, scroll
lock, and Escape handling (already listed as a known gap in the plan).

**Proposal.**

- Add `+error.svelte` with the app shell, an Indonesian message, a retry link, and a
  "back to notes" action. Handle `404`, `401` (redirect to login), and generic `5xx`.
- Add a shared `Modal` component with focus trap, initial focus, Escape to close, and body scroll
  lock; migrate the existing dialogs (vault, chat, arisan, users, AI settings).
- Respect `prefers-reduced-motion` for modal transitions.

**Acceptance criteria.**

- [ ] A forced 404 and a forced 500 render the app-styled error page.
- [ ] Keyboard-only users can open, navigate, and close every modal.
- [ ] `svelte-check` reports 0 errors and 0 warnings.
- [ ] [Frontend](frontend.md) documents the error page and the shared modal.

**Files.** `frontend/src/routes/+error.svelte`, `frontend/src/lib/components/Modal.svelte`,
existing `+page.svelte` files with dialogs, `docs/frontend.md`.

---

### IMP-005 — Split large frontend pages and shared primitives

**Problem.** Several route files are large enough to be hard to review and to merge:
`frontend/src/routes/ai/+page.svelte` (~1,658 lines), `chat/+page.svelte` (~1,340),
`arisan/+page.svelte` (~1,082), `frontend/src/lib/api.ts` (~658). There is no shared primitive
layer, so buttons, inputs, and toasts are reimplemented per page.

**Proposal.**

- Extract presentational components and move logic into `$lib` modules, without changing
  behavior:
  - `/ai`: `ConversationList`, `MessageList`, `Composer`, `SettingsModal`, `ReminderBanner`.
  - `/chat`: `ConversationList`, `Thread`, `MessageBubble`, `MemberPanel`, `NewChatModal`.
  - `/arisan`: `GroupSelector`, `ParticipantList`, `PoolCanvas`, `ResultDialog`.
- Add a small `$lib/components/ui/` layer: `Button`, `Input`, `Select`, `Toast`, `Modal`.
- Split `api.ts` by domain (`api/notes.ts`, `api/chat.ts`, `api/ai.ts`, …) behind one barrel
  export so imports stay stable.
- Establish a soft guideline (for example, route files under ~500 lines) in
  [Frontend](frontend.md).

**Acceptance criteria.**

- [ ] No user-visible behavior changes; E2E and manual smoke pass.
- [ ] `npm run check` and `npm run build` pass.
- [ ] Each extracted component has one responsibility and typed props.
- [ ] [Frontend](frontend.md) lists the new component and `$lib` structure.

**Files.** `frontend/src/routes/{ai,chat,arisan}/**`, `frontend/src/lib/components/**`,
`frontend/src/lib/api.ts`, `docs/frontend.md`.

---

### IMP-006 — Per-account export and import

**Problem.** There is no way to get data out of the app. For a self-hosted personal app, export
is both a user feature and a safety net before schema changes.

**Proposal.**

- Add an export endpoint or CLI that produces a versioned JSON archive per account:
  notes (with tags, colors, pin/archive state), arisan groups with participants and draw
  history, and vault **metadata**. Vault secrets are included only when the vault is unlocked
  and the user explicitly opts in, and are written client-side or to a file the user chooses —
  never to logs.
- Add note import (JSON) with idempotent behavior: preserve ids when absent from the target,
  skip duplicates, and report a summary.
- Include an `exportedAt`, `formatVersion`, and `appVersion` header.

**Acceptance criteria.**

- [ ] Export produces a valid JSON archive that round-trips notes and arisan into an empty
      database.
- [ ] Export without vault secrets never contains ciphertext or plaintext secrets.
- [ ] Export with secrets requires an unlocked vault and an explicit confirmation.
- [ ] Import validates the archive and fails atomically on malformed input.
- [ ] HTTP integration tests cover export, import, and malformed archives.
- [ ] [API](api.md), [Database](database.md), and the root README document the format.

**Files.** `backend/src/routes/` (new export/import routes), `backend/tests/api.rs`,
frontend settings UI, docs.

---

### IMP-007 — Pagination in the UI

**Problem.** The backend supports `before`/`after` for chat and AI messages, but the UI loads
the latest page and never fetches older messages. The notes list has no pagination at all.

**Proposal.**

- Notes: add cursor pagination (`before` by `updated_at, id` or an opaque cursor) to
  `GET /api/notes`, and infinite scroll or "load more" in the notes grid. Keep search and
  filters working across pages.
- Chat and AI: page older messages when the user scrolls to the top, preserving scroll
  position.
- Keep page size configurable and bounded server-side.

**Acceptance criteria.**

- [ ] Notes list loads in pages without duplicates or gaps when items are edited between loads.
- [ ] Older chat/AI messages load on scroll and the viewport does not jump.
- [ ] Search and filters still return complete results (or clearly scoped results).
- [ ] Integration tests cover the cursor edges: empty page, last page, invalid cursor.
- [ ] [API](api.md) and [Frontend](frontend.md) document the pagination contract.

**Files.** `backend/src/routes/notes.rs`, `backend/src/chat.rs`, `backend/src/routes/ai.rs`,
frontend list and thread components, docs.

---

### IMP-008 — Observability and real health check

**Problem.** `/api/health` returns `200` without checking dependencies, and logs lack a request
id to correlate a user report with a server event. With several deploy scripts and systemd
units, there is no quick way to prove the API is actually usable.

**Proposal.**

- Add a request id per inbound request (accept `X-Request-Id` or generate one), echo it in the
  response, and include it in every log line for that request.
- Add an optional JSON log format controlled by an env variable; keep the default human-readable.
- Make `/api/health` run `SELECT 1` and report component status (`db: ok`), with a short
  timeout; keep it public but free of sensitive detail.
- Optionally add a `/api/health/ready` variant for load balancers.

**Acceptance criteria.**

- [ ] Every request log line carries the request id, method, path, status, and latency.
- [ ] `/api/health` returns `503` when the database is unavailable.
- [ ] Logs never contain cookies, passwords, tokens, or message content.
- [ ] [Operations](operations.md) documents log format, request id, and health semantics.

**Files.** `backend/src/main.rs`, `backend/src/routes/mod.rs` (or a middleware module),
`backend/src/routes/health.rs`, `docs/operations.md`, `docs/api.md`.

---

### IMP-009 — Verified backup and restore drill

**Problem.** `deploy/backup.sh` exists, but there is no scheduled run, no verification that the
archive is usable, and no recorded restore drill. Losing `vault.key` makes vault contents
unrecoverable.

**Proposal.**

- Document and script a cron/systemd timer for the backup, with retention.
- Add a checksum and a periodic restore into a scratch directory, verifying schema and row
  counts.
- Make the key backup a separate, explicit step with its own storage location; document that
  database + key together reconstruct the vault.
- Record a dated restore drill in [Operations](operations.md).

**Acceptance criteria.**

- [ ] Backup runs unattended and prunes old archives.
- [ ] A restore drill into a scratch database succeeds and is documented with a date.
- [ ] The drill covers both "with key" and "without key" outcomes.
- [ ] [Operations](operations.md) and `deploy/README.md` are updated.

**Files.** `deploy/backup.sh`, `deploy/systemd/`, `docs/operations.md`, `deploy/README.md`.

---

### IMP-010 — AI live reminders and sanitized markdown

**Problem.** Reminders are T1 (computed when the user opens the app or sends a message), and AI
answers render as plaintext. Both are intentional v1 choices, but they are the most visible
follow-ups in [AI assistant §8.3 and §13](features/ai-assistant.md#83-delivery-tiers).

**Proposal.**

- **T2 reminders:** an in-process scheduler that emits a due event over the existing SSE hub
  pattern, so an open app shows the banner within ~30 seconds without a provider call.
- **Markdown:** render assistant answers with a sanitizer (`marked` + `DOMPurify` or equivalent)
  and add XSS tests for links, images, and embedded HTML.
- Keep both behind the existing `AI_ENABLED` switch and per-user quota.

**Acceptance criteria.**

- [ ] A due reminder reaches an open client over SSE without a manual refresh.
- [ ] No provider call is triggered by the scheduler.
- [ ] Malicious markdown fixtures render inert; tests cover script tags, `javascript:` URLs, and
      event-handler attributes.
- [ ] [AI assistant](features/ai-assistant.md) and [API](api.md) are updated.

**Files.** `backend/src/ai/` (scheduler), `backend/src/routes/ai_reminders.rs`,
`frontend/src/routes/ai/`, `frontend/src/lib/ai-format.ts`, docs.

---

### IMP-011 — Encryption at rest for notes and chat

**Problem.** Notes, arisan, and chat are plaintext in SQLite; only vault secrets are encrypted.
This is acceptable for a private single-server deployment but not if the disk or backup is
shared.

**Status.** **Blocked** — needs a decision, not just code. Options include SQLCipher, an
application-level envelope encryption with a key file, or a documented "accept the risk"
decision. Each has real migration and recovery implications.

**Proposal.** Write an ADR first (in [Decisions](decisions.md)) covering: threat model, key
custody, migration path, search implications (ciphertext breaks `LIKE`), backup/restore, and
performance. Only implement after the ADR is accepted.

**Acceptance criteria.**

- [ ] An accepted ADR records the decision and its trade-offs.
- [ ] If implemented: migration is idempotent, reversible, and tested on a copy of real-shaped
      data.
- [ ] Search behavior is defined (client-side or a search index).
- [ ] Key loss behavior is documented and tested.

**Files.** `docs/decisions.md`, then `backend/src/db.rs`, `backend/src/vault.rs`-style key
handling, docs.

---

### IMP-012 — Repository hygiene and secret guard

**Problem.** Local deployment notes such as `deploy/VPS_CONSOLE_STEPS.md`,
`deploy/caddysemestinya.md`, and `deploy/vps-*.sh` are untracked but not ignored. They may
contain server addresses or credentials and could be added by accident.

**Proposal.**

- Decide which deploy files are meant to be committed (the reusable scripts) and which are
  personal notes; add the personal ones to `.gitignore`.
- Scan all candidate files for IP addresses, tokens, and keys before committing; keep
  placeholders in examples.
- Optionally add a lightweight pre-commit check or a CI grep for obvious secret patterns.
- Remove stray editor/OS files (`.DS_Store` is already ignored; confirm none are tracked).

**Acceptance criteria.**

- [ ] `git status` after a fresh clone shows no personal deploy notes as untracked.
- [ ] A grep over tracked files finds no real IP, token, key, or password.
- [ ] The reusable deploy scripts remain documented and runnable.

**Files.** `.gitignore`, `deploy/README.md`, `deploy/*.sh`.

---

### IMP-013 — RBAC roles and limited anonymous guest

**Problem.** Authorization is a single `is_owner` bit: only the owner can manage users, and
anonymous visitors cannot try BagiBill at all. The owner wants roles (`owner`, `admin`,
`member`, `guest`), delegable user management, and a bounded anonymous guest for BagiBill.

**Proposal.** Implement [RBAC + Guest initiative](initiatives/rbac-guest.md):

- `roles` + `role_permissions` tables, `users.role` (backfilled from `is_owner`).
- `require_permission(perm)` middleware in the Rust API (owner always passes); AI stays
  owner-only, user management = owner + admin, kontrakan not for guests.
- Guest = no session cookie on BagiBill routes: opaque `my_notes_guest` cookie token, only
  its SHA-256 stored in `guests`, bills scoped as `guest:<hash>`; configurable
  `BILLSPLIT_GUEST_MAX_BILLS` (default 5) and `BILLSPLIT_GUEST_TTL_DAYS` (default 30).
- Frontend: `role` + `permissions` on `SessionUser`, path→permission guard, permission-based
  sidebar, role select in `/users`, "Lanjut sebagai tamu" on the login page.

**Acceptance criteria.**

- [ ] Migration + role seeding is idempotent and leaves existing accounts/data intact.
- [ ] Each role sees only its permitted routes (`403` otherwise); owner/admin rules hold
      (admin cannot modify owner; last owner cannot be demoted/disabled).
- [ ] Guest can create/edit/delete/share up to the configured bill limit, is refused beyond
      it with a clear message, and cannot reach any other feature.
- [ ] Rust unit/integration tests and Playwright E2E cover the matrix and guest flow.
- [ ] API, database, frontend, operations, architecture, and README docs updated.

**Files.** `backend/src/routes/auth.rs`, `backend/src/routes/mod.rs`, `backend/src/routes/users.rs`,
`backend/src/routes/billsplit.rs`, `backend/src/db.rs`, `backend/src/config.rs`,
`frontend/src/routes/+layout.ts`, `frontend/src/lib/components/Sidebar.svelte`,
`frontend/src/routes/users/+page.svelte`, `frontend/src/routes/login/+page.svelte`, plus tests.

## 4. Suggested sequence

| Milestone | Items | Why |
| --- | --- | --- |
| **M1 — Guardrails** | IMP-001, IMP-003, IMP-012 | Locks in existing quality, closes a real security gap, prevents accidental secret commits. |
| **M2 — Coverage and UX** | IMP-002, IMP-004 | Protects stateful flows before refactoring; fixes the most visible UX gap. |
| **M3 — Structure and data control** | IMP-005, IMP-007, IMP-006 | Makes the large pages maintainable and gives users a way out with their data. |
| **M4 — Operations** | IMP-008, IMP-009 | Makes deployments observable and recoverable. |
| **M5 — Product depth** | IMP-010 | Enhances AI once the foundation is stable. |
| **Decision gate** | IMP-011 | Needs an ADR before any implementation. |

## 5. Progress log

Add a row when an item changes status or a notable decision is made. Newest first.

| Date | Item | Change | By |
| --- | --- | --- | --- |
| 2026-12-10 | IMP-001 | Added `.github/workflows/ci.yml` (backend fmt/clippy/test; frontend check/build/Playwright) and a README CI section. Awaiting the first green run on GitHub. | Azmi |
| 2026-12-10 | IMP-003 | Added a per-account vault unlock throttle (5 failures/15 min → `429` + `Retry-After`), cleared on success or owner password reset. New HTTP tests and docs updated. | Azmi |
| 2026-12-10 | — | Tracker created from the improvement review. | Azmi |
