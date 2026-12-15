# End-to-end tests (Playwright)

| | |
| --- | --- |
| Status | **Implemented** — 2026-12-07 |
| Audience | Contributors, reviewers |
| Related | [Frontend](frontend.md) · [Architecture](architecture.md) · [Operations](operations.md) |

## 1. Scope

Playwright drives the real SvelteKit app against the real Rust API in Chromium. It covers the
flows that unit tests cannot see:

- Unauthenticated access redirects to `/login?next=…`.
- A wrong password shows a generic error and keeps the visitor out.
- A login survives a reload; logout revokes the session and protects `/` again.
- A note is created, autosaved, survives a reload, is edited, and is deleted.
- Search narrows the list and shows the empty state for a miss.
- The AI assistant streams an answer, restores the thread after a reload, and deletes the
  conversation.
- An agent preset is created, starts a tagged conversation, and is archived.
- A due reminder appears in the assistant banner, is acknowledged, and is deleted.

Not covered yet: chat, arisan, vault, and owner account management. Backend-only behavior is
covered by `backend/tests/api.rs` and `backend/tests/ai.rs`.

## 2. Isolation

An E2E run never touches the development servers or the development database:

| Concern | Value |
| --- | --- |
| API port | `8091` |
| Web port | `5174` |
| Database | `frontend/.e2e/e2e.db` |
| Vault key | `frontend/.e2e/vault.key` |
| Seeded owner | `e2e-owner` / `e2e-owner-password` |
| AI | enabled against `e2e/fake-ai-provider.mjs` on port `8093` |

Playwright starts three processes itself (`webServer` in `frontend/playwright.config.ts`) with
`reuseExistingServer: false`: the fake provider, the API, and Vite. The fake provider speaks the
OpenAI streaming protocol and is configured through `AI_PROVIDERS`, so AI tests never need
network access, API keys, or real provider spend. A dev server on 5173/8090 can stay running.
The Vite command
passes `--bypass-lock` because Vite 8 allows only one dev process per project, and binds
`--host 127.0.0.1` so the health check on `127.0.0.1:5174` works.

Tests run serially (`workers: 1`) against one SQLite file. Each test uses its own browser
context, so cookies and sessions do not leak between tests. Note titles include a timestamp
and any created records are deleted at the end of the test.

`frontend/.e2e/`, `test-results/`, and `playwright-report/` are git-ignored. Deleting
`frontend/.e2e/` resets the E2E data; the next run recreates it.

## 3. Running

```bash
make e2e-install   # once: downloads the Chromium build
make test-e2e      # from the repository root
# or, from frontend/:
npm run test:e2e
npm run test:e2e:ui
```

Requirements: Node.js and a built API target. The API web server runs
`cargo run --bin my-notes-api`, so the first run compiles the backend.

On failure Playwright writes a screenshot, video, trace, and `error-context.md` under
`frontend/test-results/`. Open the HTML report with `npx playwright show-report` from
`frontend/`.

## 4. Writing a test

- Files live in `frontend/e2e/*.spec.ts`.
- `helpers.ts` exports `OWNER` and `login(page)`; use them instead of repeating the form.
- Use accessible selectors (`getByRole`, `getByLabel`) and match the visible variant when
  the same action exists in both the mobile header and the desktop sidebar. The header's
  logout icon has `aria-label="Keluar akun"` and is `lg:hidden`; the sidebar button's
  accessible name is `Keluar`.
- Prefix created data with a unique value (for example `E2E catatan <timestamp>`) and clean it
  up in the same test so reruns stay deterministic.
- Wait on visible text or URL (`await expect(...)`), never on fixed sleeps.

Selectors depend on user-visible Indonesian copy. If a label changes, update the spec in the
same change.
