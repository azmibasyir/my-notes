# my-notes documentation

Technical documentation for **my-notes**, a self-hosted multi-account notes, arisan, chat, and
encrypted vault app with owner-managed accounts, per-account data, a Rust/axum API, SQLite
persistence, and a SvelteKit + Svelte 5 frontend.

| | |
| --- | --- |
| Status | Current for the code in this repository as of 2026-12-03 |
| Audience | Contributors, operators, reviewers |
| Language | English; user-facing UI copy is Indonesian |
| Source of truth | The code. If documentation and code disagree, trust the code and update the documentation |

## Status legend

| Label | Meaning |
| --- | --- |
| **Implemented** | Matches the code currently in this repository. |
| **Proposed** | Design only. Not implemented; approval state is noted per document. |
| **Known limitation** | Current behavior or gap worth planning around. |

## Documents

| Document | Covers | Status |
| --- | --- | --- |
| [Architecture](architecture.md) | System context, components, runtime topology, request flows, authentication, security posture, limitations | Implemented |
| [Full architecture](architecture-full.md) | All services, repos, ports, DBs, proxies, permissions and how the Rust API + Go services (invoice, kontrakan, arisan) connect | Implemented |
| [API reference](api.md) | Conventions, authentication, error model, every current endpoint, payloads, examples | Implemented |
| [Database](database.md) | SQLite settings, schema, ERD, indexes, relationships, migrations, backup | Implemented |
| [Frontend](frontend.md) | Routes, auth guard, owner-only user management, API proxy, state patterns, components, vault UI, chat UI and SSE, duck race, styling, build (see RBAC + Guest for the proposed role/guest guard) | Implemented |
| [E2E tests](e2e.md) | Playwright setup, isolated ports and database, commands, and how to write a spec | Implemented |
| [Operations](operations.md) | Configuration, run/build, deployment, account CLI, backup, vault key handling, chat SSE proxy requirements, troubleshooting, security checklist | Implemented |
| [Project plan](plan.md) | Current state, roadmap phases, resolved gates, unscheduled backlog | Living plan |
| [Improvements tracker](improvements.md) | Engineering backlog with ids, priorities, acceptance criteria, status workflow, and suggested sequence | Active tracker |
| [Architecture decisions](decisions.md) | ADR-style log of accepted decisions and deferrals | Accepted |
| [Vault feature](features/vault.md) | Implemented encrypted credential and bank-account vault ("Brankas") | Implemented |
| [Chat feature](features/chat.md) | Implemented direct and group chat on unified conversations, SSE delivery, presence, per-member read cursors, and limitations | Implemented |
| [AI assistant feature](features/ai-assistant.md) | Per-account AI assistant: persistent conversations, streaming answers, agent presets, in-app reminders, multi-provider fallback chain, per-provider cost accounting, quota, and security boundaries | Phase 1–3 implemented |
| [Creator profile initiative](initiatives/creator-profile.md) | Public creator profile site: goals, content model, static architecture on Cloudflare Pages, privacy, and delivery phases | In progress |
| [Invoice initiative](initiatives/invoice.md) | Sales invoice feature on a new Go service (`/api/invoices`): goals, data model, status lifecycle, API, SvelteKit routes, phases; [mockup](initiatives/invoice-mockup.html) | Phase 1–3 implemented |
| [Invoice feature](features/invoice.md) | Implemented sales invoice on the Go service: identity boundary, lifecycle, API, UI, operations, limitations | Implemented |
| [Invoice design](features/invoice-design.md) | Invoice ERD, totals math, status transitions, full API contract, sequence diagrams, acceptance tests | Proposed |
| [RBAC + Guest initiative](initiatives/rbac-guest.md) | Roles (owner/admin/member/guest), permission matrix, guest BagiBill with cookie-token identity and configurable bill limit/TTL, phases | Implemented |
| [Arisan + Guest initiative](initiatives/arisan-guest.md) | ~~Anonymous guest access to Arisan~~ — **superseded** by Guest mode (stateless Kocok Arisan); kept for history | Superseded |
| [Logout button mockup](initiatives/logout-button-mockup.html) | Options for a consistent account-logout control (header text button, sidebar account block, avatar menu, icon-only) | Mockup |
| [Guest mode initiative](initiatives/guest-mode.md) | One guest entry on login → guest hub (`/tamu`) → BagiBill / Kocok Arisan (stateless draw tool: names → winner, nothing stored); [mockup](initiatives/guest-mode-mockup.html) | Implemented |
| [Project README](../README.md) | Quick start, feature overview, configuration summary | Implemented |

## Reading paths

**New contributor**

1. [Architecture](architecture.md) — how the pieces fit together.
2. [Database](database.md) — what is persisted.
3. [API reference](api.md) — the contract between frontend and backend.
4. [Frontend](frontend.md) — routes, state, and components.
5. [E2E tests](e2e.md) — how to run and extend the Playwright suite.
6. [Decisions](decisions.md) — why the system looks like this.

**Operator**

1. [Operations](operations.md) — configuration, deployment, backup, troubleshooting.
2. [Architecture](architecture.md) — runtime topology and failure modes.
3. [Database](database.md) — persistence and backup details.

**Feature work**

1. [Architecture](architecture.md) and [API reference](api.md).
2. [Decisions](decisions.md) — constraints already accepted.
3. [Project plan](plan.md) — current phase and remaining gaps.
4. [Improvements tracker](improvements.md) — the working backlog with acceptance criteria.
4. [Vault feature](features/vault.md) — crypto, unlock flow, and vault limits.
5. [Chat feature](features/chat.md) — direct and group chat, SSE events, per-account
   isolation, and owner-only account creation.

## Maintenance rules

- Update [API reference](api.md) whenever a route, request field, response shape, or status
  code changes. Keep the endpoint summary in the root README in sync.
- Update [Database](database.md) and [Architecture](architecture.md) when the schema or
  persistence strategy changes.
- Update [Operations](operations.md) and the root README when configuration, ports, or
  deployment steps change.
- Record architecturally significant decisions in [Decisions](decisions.md) using the ADR
  format. Do not rewrite accepted ADRs; supersede them with a new one.
- Update [Plan](plan.md) when the current phase, priorities, or decision gates change. The
  plan describes intent; architecture and API docs describe what exists.
- Do not document a feature as implemented until the code ships. Use **Proposed** until then.
- Never put passwords, tokens, `.env` contents, customer data, or real secrets in these
  documents. Use placeholders such as `<password>`.
- Keep relative links working and Mermaid diagrams syntactically valid.

## Related material

- [Project README](../README.md) — quick start and feature overview.
- [Duck sample gallery](../duck-sample/README.md) — visual reference for the duck-race sprites;
  its SVGs are not imported by the application.
