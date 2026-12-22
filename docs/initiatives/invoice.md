# Invoice initiative — Go invoice service + Sales Invoice UI

| | |
| --- | --- |
| Status | **Phases 1–4 implemented** (2026-12-20) — optional items (per-account numbering, customers table) deferred |
| Audience | Owner, contributor, reviewer |
| Last updated | 2026-12-19 |
| Related | [Docs index](../README.md) · [Project plan](../plan.md) · [Architecture](../architecture.md) · [Invoice design](../features/invoice-design.md) · [Mockup](invoice-mockup.html) |
| Implementation home | Go service, now in its own repository `azmibasyir/invoice` (was `backend-go/`); Rust API unchanged |

This document plans the **Invoice** feature for my-notes: a standalone **Go** backend
service that manages sales invoices, plus a new SvelteKit route that lists and edits them.
The UI design follows Paper's sales-invoice screens
(`workspace/paper/paperangularapp/src/app/invoicer/invoice`) — list with columns and
status filters, a document-form editor with line items and a totals panel, a read-only
detail view, and a printable preview.

## 1. Summary

Add a self-contained invoice module:

- **Backend**: a new Go service (`net/http` or `chi`, SQLite via `modernc.org/sqlite`)
  exposing `/api/invoices` on its own port (**8092**). It owns its own SQLite file
  (`data/invoice.db` in the invoice repo) and never touches the Rust notes database.
- **Frontend**: SvelteKit routes `/invoice`, `/invoice/new`, `/invoice/[id]`,
  `/invoice/[id]/preview`, served by the existing SvelteKit proxy.
- **Data**: invoice header + line items + payments (for partial-pay status), with totals
  computed server-side in integer rupiah.

The feature is deliberately **separate from notes/arisan/chat**: it is a new service and a
new table set. Existing Rust endpoints are not modified.

## 2. Context and problem

The project currently has no billing/invoice capability. The owner wants to issue simple
sales invoices (customer, items, tax, discount, due date), track payment status and
payments received, and print a clean invoice — with the same information density and
status model Paper's sales invoice screen uses.

Paper's sales invoice (reference) uses: invoice number, invoice/due dates, customer,
line items (name, qty, price, discount, tax), statuses (`Draft`, `Unpaid`, `PartiallyPaid`,
`Paid`, `Overdue`, `Cancelled`), and totals (subtotal, discount, tax, grand total, amount
due). We adopt this vocabulary in simplified form.

## 3. Goals

1. Create, edit, and delete **draft** invoices with line items, tax, discount, and notes.
2. Finalize an invoice: allocate a sequential **invoice number** (`INV-YYYY-000001`) and
   lock the document so edits require reverting to draft.
3. Track payment: partial and full payments, with automatic status
   (`Unpaid` → `PartiallyPaid` → `Paid`), and **Overdue** by date.
4. Show a list with status filter, search, and totals; a detail view; and a printable
   preview.
5. Keep the money math correct: integer rupiah everywhere, totals computed by the server
   and never trusted from the client.
6. Be safe by default: per-account scoped data, no cross-account access (matching
   my-notes isolation rules), validated input.
7. Ship as a **new Go service** — independent deploy, independent tests, no Rust changes.

## 4. Non-goals

- No payment gateway, bank transfer verification, or cash reconciliation.
- No recurring invoices, quotes, purchase orders, credit/debit notes (v1).
- No multi-currency (IDR only), no e-Faktur/tax-invoice submission, no e-signature.
- No PDF generation in the service (print via browser), no email sending (later phase).
- No multi-tenant organisations, no client portal.
- Not a replacement for Paper; only the sales-invoice slice, simplified.

## 5. Assumptions and open questions

**Assumptions**

- One invoice belongs to one my-notes account (owner) and one customer (name + optional
  email/phone/address stored as snapshot text, not FK to a customers table in v1).
- The service is exposed only on localhost (`127.0.0.1:8092`); SvelteKit proxies `/api/*`
  to it. Auth between proxy and service uses the existing session cookie forwarded as an
  internal header (`X-User-Id`) validated by a shared secret — see §7.
- Tax is chosen from a server-provided **dropdown of Indonesian tax types** (PPN 11%
  default, PPN 12%, PPN 10%, PPN 0% dibebaskan, Tanpa pajak), plus an optional separate
  **PPh withholding dropdown** (PPh 23 2%/4%, PPh 4(2) 0,5%/10%/1,75%/2,65%/4%). Stored as
  code + percent x100. Full catalogue in [invoice-design.md](../features/invoice-design.md#1111-daftar-pajak-invoice-indonesia-untuk-dropdown).

**Open questions (resolve before phase 1)**

| # | Question | Why it matters | Suggested default |
| --- | --- | --- | --- |
| Q1 | Is invoice access owner-only, or per-account like notes? | Isolation and data model | Per-account (`user_id`), same as notes |
| Q2 | Should the invoice number be global or per-account sequence? | Collision vs. privacy | Global sequence, displayed per account |
| Q3 | Tax: fixed 11% PPN, editable per invoice, or per item? | Totals math | **Resolved**: dropdown of Indonesian tax types (PPN list) + optional PPh dropdown per invoice; default PPN 11% |
| Q4 | Rounding: per line or per total? | Consistency | Round per line, nearest rupiah (half up) |
| Q5 | Where do customers live? | Master data | Embed as text snapshot in v1; customers table in phase 3 |
| Q6 | Go router: stdlib vs chi/gin? | Dependencies | `chi` (small, familiar middleware); SQLite `modernc.org/sqlite` |
| Q7 | Should preview be a Svelte route or HTML template in Go? | Where HTML lives | Svelte route `/invoice/[id]/preview` (reuses app shell) |

## 6. Proposed solution

### 6.1 Topology

```mermaid
flowchart LR
    Browser -->|HTTPS, session cookie| Web["SvelteKit web (Svelte 5)<br/>routes /invoice*"]
    Web -->|server-side proxy /api/*| Rust["my-notes API (Rust/axum)<br/>:8090"]
    Web -->|server-side proxy /api/invoices*| Go["invoice service (Go)<br/>:8092"]
    Rust --> RustDB[(my-notes.db)]
    Go --> GoDB[(invoice.db)]
```

- The SvelteKit proxy routes `/api/invoices` to the Go service and everything else to Rust.
  Add one route file `src/routes/api/invoices/[...path]/+server.ts` next to the existing
  general proxy, mirroring the chat/AI dedicated proxies (they stream; this one is plain
  JSON).
- The Go service is bound to `127.0.0.1`. It trusts an `X-User-Id` header **only** when
  `X-Internal-Auth` equals `INVOICE_INTERNAL_SECRET`; the SvelteKit proxy sets both after
  reading the existing session in the Rust API (`GET /api/auth/me`). This keeps the auth
  check in one place (Rust) and gives the Go service a simple, testable identity contract.

### 6.2 Go service layout

```
backend-go/
├── go.mod                       # module my-notes-invoice, Go 1.23+
├── cmd/invoice-api/main.go      # bootstrap: config, db, router, graceful shutdown
├── internal/config/config.go    # env: INVOICE_ADDR, INVOICE_DB, INVOICE_INTERNAL_SECRET
├── internal/model/*.go          # Invoice, InvoiceItem, Payment, status enum
├── internal/store/*.go          # SQLite: migrations, repository
├── internal/service/*.go        # totals, status transitions, numbering, payments
├── internal/http/               # router, middleware (internal auth), handlers
├── internal/service/*_test.go   # unit tests (money math, transitions)
├── internal/http/*_test.go      # httptest handler tests
└── data/                        # invoice.db (gitignored)
```

Mirrors the layering already used in the e-wallet Go service in this workspace: handler →
service → store, sentinel errors mapped to HTTP codes, SQLite in WAL with a `UNIQUE`
constraint as the last guard.

### 6.3 Data model (summary — full in [invoice-design.md](../features/invoice-design.md))

```
invoices            (id, user_id, number UNIQUE, customer_*, invoice_date, due_date,
                     status, currency, tax_code, tax_percent, pph_code, pph_percent,
                     subtotal, discount_total, tax_total, grand_total, paid_total,
                     notes, created_at, updated_at)
invoice_items       (id, invoice_id FK, position, name, description, quantity, unit_price,
                     discount, tax_exclusive, line_total)
invoice_payments    (id, invoice_id FK, amount, paid_at, method, note)
invoice_counters    (year, last_number)          -- atomic numbering
```

All money columns are `INTEGER` rupiah. Totals are computed in the service and stored on
the invoice (`subtotal`, `discount_total`, `tax_total`, `grand_total`) so the list is fast
and the printed document stable.

### 6.4 Status model

```
Draft ──finalize──▶ Unpaid ──partial payment──▶ PartiallyPaid ──full──▶ Paid
                       │                                   │
                       └────────── due_date passed ────────┴──▶ Overdue (derived/refresh)
Draft / Unpaid / PartiallyPaid ──cancel──▶ Cancelled
Unpaid ──payments ──▶ Overpaid (optional, allowed only when explicit)
```

- `Overdue` is derived: `status != Paid && due_date < today`. The API computes it on read
  so it is never stale.
- Editing is allowed only in `Draft`. To change a finalized invoice, the user "reverts to
  draft" (which clears the number only if no payments exist — see design doc).
- A payment is rejected if `amount <= 0` or would take `paid > grand_total`.

### 6.5 API surface

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/invoices?status=&q=&limit=&offset=` | list (filters: status, search customer/number) |
| POST | `/api/invoices` | create draft |
| GET | `/api/invoices/{id}` | detail with items + payments + computed totals |
| PUT | `/api/invoices/{id}` | update draft (header + items replace) |
| DELETE | `/api/invoices/{id}` | delete draft only |
| POST | `/api/invoices/{id}/finalize` | assign number, move to Unpaid |
| POST | `/api/invoices/{id}/cancel` | cancel (with reason) |
| POST | `/api/invoices/{id}/payments` | record payment |
| GET | `/api/invoices/{id}/payments` | list payments |
| GET | `/api/invoices/stats` | counts by status for the list header |
| GET | `/api/invoices/taxes` | dropdown catalogue: PPN & PPh types (code, label, rate x100) |

`POST finalize` and `POST payments` carry `Idempotency-Key` (same rule as the e-wallet:
replay returns identical response, mismatch → 409). Full request/response in
[invoice-design.md](../features/invoice-design.md).

### 6.6 Frontend routes

| Route | Screen |
|---|---|
| `/invoice` | Sales invoice list: header ("Sales Invoice"), search, **status filter dropdown in the Status column header** (Paper `auColumnFilter` pattern — no status tabs), table columns (No, Customer, Date, Due, Status, Total, Paid, Amount due), empty state |
| `/invoice/new` | Create form: customer block, invoice/due date, line-item table (add/remove), **tax dropdown (PPN) + PPh dropdown**, discount, notes, totals panel, Save draft / Finalize |
| `/invoice/[id]` | Detail: read-only document, status badge, actions (Pay, Finalize, Cancel, Edit, Print), payments table |
| `/invoice/[id]/preview` | Print-friendly sheet (A4), browser print |
| `/invoice/[id]/edit` | same form as new, prefilled, only for Draft |

New nav item "Invoice" in the sidebar; icon `Receipt`; visible to all accounts (per-account
data), no feature flag in v1 (gate behind `INVOICE_ENABLED` if you want a soft launch).

### 6.7 Visual mockup

See [invoice-mockup.html](invoice-mockup.html) — a standalone, dependency-free HTML mockup
(light/dark, responsive) showing the list, the create form with totals, and the detail
view.

## 7. Security and privacy

- Per-account isolation: every query is filtered by `user_id` from the trusted internal
  header; cross-account id → `404`, matching the notes rule.
- The Go service never accepts `X-User-Id` from the internet: it binds `127.0.0.1` and
  requires `X-Internal-Auth == INVOICE_INTERNAL_SECRET` (constant-time compare). The
  SvelteKit proxy is the only caller.
- Customer fields are stored as plaintext in SQLite; the vault/Brankas is not involved.
- Input limits: name ≤ 200 chars, ≤ 100 line items, quantity ≤ 1,000,000, price ≤
  1,000,000,000, invoice totals ≤ 100,000,000,000 — rejected with `VALIDATION_ERROR`.
- Money math is server-authoritative; the client's displayed totals are recomputed in the
  service on save and on read, so a tampered client can't change the amount due.
- Tests include a cross-account access test and a totals-math table test.

## 8. Delivery phases

### Phase 1 — Go service foundation ✅ implemented (2026-12-19)
- [x] `backend-go` module, config (`INVOICE_ADDR`, `INVOICE_DB`, `INVOICE_INTERNAL_SECRET`), SQLite migration (tables + counters), health endpoint.
- [x] Internal-auth middleware (`X-Internal-Auth` + `X-User-Id`), handler tests.
- [x] Invoice create/update draft + list + detail + delete draft + stats + taxes catalogue, handler tests.
- [x] Totals calculation as a pure function with table tests (discount, tax, rounding) + overdue derivation test.

Run: `cd ../invoice && go run ./cmd/invoice-api` (default `127.0.0.1:8092`, DB `data/invoice.db`).
Tests: `cd ../invoice && go test ./...`.

### Phase 2 — Lifecycle & payments ✅ implemented (2026-12-20)
- [x] Finalize with atomic numbering (`invoice_counters` in same tx), cancel; also revert-to-draft and per-status `overdue` list filter.
- [x] Payments + status transitions (Unpaid/PartiallyPaid/Paid/Overdue), idempotency (`Idempotency-Key`, same key + same kind replays, different kind → 409).
- [x] List filters (`status`, `q`), pagination, stats endpoint (Overdue computed from date).
- Note: `X-User-Id` is the Rust session user id, which is a **UUID string**; the Go schema stores `user_id TEXT` (changed from `INTEGER` so the proxy can forward the session identity unchanged).

Run: `cd ../invoice && go test ./...`.

### Phase 3 — SvelteKit UI ✅ implemented (2026-12-20)
- [x] Proxy route `/api/invoices/[...path]/+server.ts` (verifies the Rust session via `GET /api/auth/me`, forwards `X-User-Id` + `X-Internal-Auth`; env `INVOICE_API_URL`, `INVOICE_INTERNAL_SECRET`), API client in `lib/api.ts`.
- [x] `/invoice` list (search, status filter + stat chips, pagination), `/invoice/new` + `/[id]/edit` form, `/[id]` detail (finalize, pay, cancel, revert-to-draft, edit for draft), `/[id]/preview` print sheet.
- [x] Sidebar nav entry in the notes app + dedicated invoice shell; empty/loading/error states, responsive.
- [x] Playwright E2E (`frontend/e2e/invoice.spec.ts`, Go service on port 8094 in `playwright.config.ts`): create → finalize → pay partially → pay fully → Paid; draft-only guard; cancel.

### Phase 4 — Hardening ✅ implemented (2026-12-20)
- [x] Delete draft guard, revert-to-draft rule, overpaid guard (specific `INVALID_TRANSITION` / `PAYMENT_EXCEEDS_TOTAL` messages + handler tests); UI "Hapus Draft" with confirmation (E2E).
- [x] Error model consistency (`{error:{code,message}}`), request limits (1 MiB body → `PAYLOAD_TOO_LARGE` 413, server read/write/idle timeouts).
- [x] Docs: [features/invoice.md](../features/invoice.md), `docs/api.md` invoice section, `docs/README.md` index; operations: env, systemd unit, backup note for `invoice.db`.
- [ ] Optional (deferred): per-account invoice number uniqueness, customers table.

## 9. Testing strategy

- **Unit** (Go): totals math (qty × price, line discount, tax inclusive/exclusive,
  rounding, overall discount), status transitions, numbering concurrency.
- **Handler** (httptest): create → finalize → pay → Paid; draft-only edit/delete; cancel;
  idempotent finalize/payment; cross-account 404; validation errors.
- **E2E** (Playwright): UI flow create → finalize → pay; list filter; preview print page.

## 10. Risks and decisions

- **Two services, one product**: the Go service is new; keep it small and isolated, no
  shared database.
- **Auth trust boundary**: the internal secret must be required in production; default
  dev secret clearly marked, and the service refuses to start with `APP_ENV=production`
  if it's unset (same pattern as the e-wallet).
- **Rounding ambiguity**: resolved by Q4 default; recorded in the design doc.
- **Overdue semantics**: derived on read, stored value refreshed for list sorting.
- **No PDF**: print stylesheet only in v1.
- **SQLite**: single-writer; fine for one household.

## 11. Related documents

- [Invoice design](../features/invoice-design.md) — data model, API, sequence diagram
- [Invoice UI mockup](invoice-mockup.html) — interactive HTML mockup
- [Architecture](../architecture.md)
- [Project plan](../plan.md)
