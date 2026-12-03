# my-notes documentation

Technical documentation for **my-notes**, a single-user personal notes, arisan, and encrypted
vault app with a Rust/axum API, SQLite persistence, and a SvelteKit + Svelte 5 frontend.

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
| **Proposed** | Design only. Not implemented and not approved for implementation. |
| **Known limitation** | Current behavior or gap worth planning around. |

## Documents

| Document | Covers | Status |
| --- | --- | --- |
| [Architecture](architecture.md) | System context, components, runtime topology, request flows, authentication, security posture, limitations | Implemented |
| [API reference](api.md) | Conventions, authentication, error model, every current endpoint, payloads, examples | Implemented |
| [Database](database.md) | SQLite settings, schema, ERD, indexes, relationships, migrations, backup | Implemented |
| [Frontend](frontend.md) | Routes, auth guard, API proxy, state patterns, components, vault UI, duck race, styling, build | Implemented |
| [Operations](operations.md) | Configuration, run/build, deployment, backup, vault key handling, troubleshooting, security checklist | Implemented |
| [Project plan](plan.md) | Current state, roadmap phases, resolved gates, unscheduled backlog | Living plan |
| [Architecture decisions](decisions.md) | ADR-style log of accepted decisions and deferrals | Accepted |
| [Vault feature](features/vault.md) | Implemented encrypted credential and bank-account vault ("Brankas") | Implemented |
| [Project README](../README.md) | Quick start, feature overview, configuration summary | Implemented |

## Reading paths

**New contributor**

1. [Architecture](architecture.md) — how the pieces fit together.
2. [Database](database.md) — what is persisted.
3. [API reference](api.md) — the contract between frontend and backend.
4. [Frontend](frontend.md) — routes, state, and components.
5. [Decisions](decisions.md) — why the system looks like this.

**Operator**

1. [Sumopod installer](../installer.md) — VPS setup, systemd, TLS, and backups.
2. [Operations](operations.md) — configuration, deployment, backup, troubleshooting.
3. [Architecture](architecture.md) — runtime topology and failure modes.
4. [Database](database.md) — persistence and backup details.

**Feature work**

1. [Architecture](architecture.md) and [API reference](api.md).
2. [Decisions](decisions.md) — constraints already accepted.
3. [Project plan](plan.md) — current phase and remaining gaps.
4. [Vault feature](features/vault.md) — crypto, unlock flow, and vault limits.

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
- [Sumopod installer](../installer.md) — step-by-step VPS deployment with systemd, Nginx, TLS, and backups.
- [Duck sample gallery](../duck-sample/README.md) — visual reference for the duck-race sprites;
  its SVGs are not imported by the application.
