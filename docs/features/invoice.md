# Invoice (sales invoice) — Go service

| | |
| --- | --- |
| Status | **Implemented** — phases 1–4 (2026-12-20); optional items (per-account numbering, customers table) deferred |
| Audience | Owner, contributors, reviewers |
| Related | [Invoice initiative](../initiatives/invoice.md) · [Invoice design](invoice-design.md) · [API reference](../api.md) · [Operations](../operations.md) |

## 1. Summary

A separate Go service (repo `azmibasyir/invoice`, module `my-notes-invoice`, chi + SQLite) owns sales
invoices. It has its own database (`invoice.db`), its own port (`127.0.0.1:8092`), and no
access to the Rust notes database. The my-notes frontend reaches it through a dedicated
SvelteKit proxy under `/api/invoices/*`; the Rust API stays the single source of identity.

- Invoice = header (customer snapshot, dates, tax codes, notes) + line items + payments.
- Status: `Draft`, `Unpaid`, `PartiallyPaid`, `Paid`, `Overdue` (derived on read),
  `Cancelled`.
- All money is integer rupiah; totals are computed server-side on create/update.
- Numbering: `INV-YYYY-000001`, one global counter per year (`invoice_counters`), assigned
  atomically on finalize.

## 2. Trust boundary and identity

```
Browser ──(session cookie)──▶ SvelteKit /api/invoices/* proxy (:5173)
                                   │  GET /api/auth/me  ──▶ Rust API (:8090)
                                   │  X-User-Id: <uuid> + X-Internal-Auth: <secret>
                                   ▼
                              invoice-api Go (:8092) ──▶ invoice.db
```

- The Go service binds `127.0.0.1` only and requires `X-Internal-Auth == INVOICE_INTERNAL_SECRET`
  (constant-time compare) **and** a non-empty `X-User-Id` (the Rust session user's UUID; the
  `invoices.user_id` column is `TEXT`).
- The proxy verifies the session with `GET /api/auth/me` and forwards the user id; the browser
  session cookie and the app's session token never reach the Go service.
- Every query is filtered by `user_id`; cross-account ids return `404` (`NOT_FOUND`).
- `APP_ENV=production` refuses to start while `INVOICE_INTERNAL_SECRET` is unset or still the
  dev default (`dev-insecure-internal-secret`).

## 3. Lifecycle

```
Draft ──finalize──▶ Unpaid ──payment < due──▶ PartiallyPaid ──payment == due──▶ Paid
  │                   │                              │
  │                   ├── due_date < today ──────────┴──▶ Overdue (derived on read)
  ├──cancel────▶ Cancelled ◀──cancel (no payments)──┤
  ▲                   │
  └──revert-to-draft──┘  (only Unpaid/Overdue with paid_total = 0; clears the number)
```

Guards enforced by the service (all `409 INVALID_TRANSITION` or `409 INVOICE_NOT_DRAFT`,
with specific messages):

| Operation | Allowed when |
| --- | --- |
| Update / delete | `Draft` only |
| Finalize | `Draft` only, idempotent via `Idempotency-Key` |
| Revert to draft | `Unpaid` or `Overdue` and `paid_total = 0` |
| Cancel | `Draft`, `Unpaid` or `Overdue` and `paid_total = 0` |
| Payment | `Unpaid` / `PartiallyPaid` (an `Overdue` invoice is normalized first), `0 < amount ≤ amount_due` |
| Pay a `Paid`/`Cancelled`/`Draft` invoice | rejected `409` |

`Overdue` is derived: `status ∈ {Unpaid, PartiallyPaid} ∧ due_date < today`. The stored status
is refreshed when an overdue invoice is paid; `GET /api/invoices?status=Overdue` and `stats`
compute it from the date so it is never stale.

## 4. API

Base path `/api/invoices` (through the SvelteKit proxy). Errors are
`{"error":{"code":"...","message":"..."}}`.

| Method | Path | Purpose |
| --- | --- | --- |
| GET | `/api/invoices?status=&q=&customer=&date_from=&date_to=&due_from=&due_to=&min_amount=&max_amount=&sort=&order=&limit=&offset=` | List (filter + sort + pagination; `sort` ∈ `id,number,customer_name,invoice_date,due_date,grand_total,status,paid_total`) |
| POST | `/api/invoices` | Create draft `{customer_*, invoice_date, due_date, tax_code, pph_code, notes, items[]}` |
| GET | `/api/invoices/{id}` | Detail with items, payments, totals, `amount_due`, `amount_received` |
| PUT | `/api/invoices/{id}` | Update draft (items replaced) |
| DELETE | `/api/invoices/{id}` | Delete draft only (`204`) |
| POST | `/api/invoices/{id}/finalize` | Assign number, Draft → Unpaid (idempotent, `Idempotency-Key`) |
| POST | `/api/invoices/{id}/revert-to-draft` | Unpaid without payments → Draft, number cleared |
| POST | `/api/invoices/{id}/cancel` | Cancel with optional `{reason}` |
| GET | `/api/invoices/{id}/payments` | List payments |
| POST | `/api/invoices/{id}/payments` | Record payment `{amount, paid_at, method, note}` (idempotent) |
| GET | `/api/invoices/stats` | Counts per status (`Overdue` from date) |
| GET | `/api/invoices/taxes` | PPN/PPh dropdown catalogue (`percent` in basis points) |

Error codes: `VALIDATION_ERROR` (400), `UNAUTHORIZED` (401), `NOT_FOUND` (404),
`INVOICE_NOT_DRAFT` (409), `INVALID_TRANSITION` (409), `IDEMPOTENCY_KEY_CONFLICT` (409),
`PAYMENT_EXCEEDS_TOTAL` (422), `PAYLOAD_TOO_LARGE` (413), `INTERNAL` (500).

Limits: request body ≤ 1 MiB, ≤ 100 items, name ≤ 200 chars, quantity ≤ 1,000,000,
unit price ≤ 1,000,000,000, grand total ≤ 100,000,000,000.

## 5. Frontend

| Route | Screen |
| --- | --- |
| `/invoice` | List: search + status filter, stat chips, advanced filters (customer, dates, amounts), sort, pagination |
| `/invoice/new`, `/invoice/[id]/edit` | Form: customer, dates, PPN/PPh dropdowns, line items, live totals panel; Save draft / Save & finalize |
| `/invoice/[id]` | Detail: status badge, items, totals, payments; actions Edit / Finalize / Catat Pembayaran / Kembalikan ke Draft / Batalkan / Hapus Draft |
| `/invoice/[id]/preview` | A4 print sheet (browser print) |

Nav entry "Invoice" in the my-notes sidebar. The frontend also has a dedicated shell
(`InvoiceAppShell`) with the same theme/session as the rest of my-notes.

## 6. Operations

- Env (my-notes frontend / `web.env`): `INVOICE_API_URL` (default `http://127.0.0.1:8092`),
  `INVOICE_INTERNAL_SECRET`.
- Env (Go service): `INVOICE_ADDR` (default `127.0.0.1:8092`), `INVOICE_DB`
  (default `data/invoice.db`), `INVOICE_INTERNAL_SECRET`, `APP_ENV=production` in prod.
- Run: `make invoice` (from `my-notes/`, uses the sibling checkout `../invoice`) or `cd ../invoice && go run ./cmd/invoice-api`.
  `make dev` starts Rust + invoice + kontrakan + web together.
- systemd unit: `deploy/systemd/my-notes-invoice.service`; env file `/etc/my-notes/invoice.env`
  (see `deploy/invoice.env.example`).
- **Backup**: `invoice.db` is a separate SQLite file and must be backed up in addition to
  `my-notes.db` (`deploy/backup.sh` covers both when the invoice service is deployed).
- Tests: `make test` (Go unit + handler tests), `make test-e2e` (Playwright; the invoice
  service runs on port 8094 with its own `.e2e/invoice.db`).
- Health: `curl -fsS http://127.0.0.1:8092/healthz` → `{"status":"ok"}`.

## 7. Known limitations

- Global (not per-account) invoice number sequence; customer data is a text snapshot (no
  customers table).
- No payment gateway, no PDF generator (browser print only), no email delivery.
- `Overdue` is not persisted as the authoritative status; list/stats derive it from the date.
