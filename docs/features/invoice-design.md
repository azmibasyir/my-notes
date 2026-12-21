# Invoice feature — design

| | |
| --- | --- |
| Status | **Proposed** — design only, not implemented |
| Audience | Owner, contributor, reviewer |
| Last updated | 2026-12-19 |
| Related | [Initiative](../initiatives/invoice.md) · [Invoice mockup](../initiatives/invoice-mockup.html) · [Docs index](../README.md) |
| Service | New Go service `backend-go/` (`invoice-api`), SQLite `backend-go/data/invoice.db` |
| Port | `127.0.0.1:8092` (behind SvelteKit proxy `/api/invoices*`) |

## 1. Data model

### 1.1 ERD

```mermaid
erDiagram
    INVOICES ||--o{ INVOICE_ITEMS : "baris"
    INVOICES ||--o{ INVOICE_PAYMENTS : "pembayaran"
    INVOICES ||--|| INVOICE_COUNTERS : "(numbering by year)"

    INVOICES {
        INTEGER id PK
        INTEGER user_id "owner account"
        TEXT number UK "INV-2026-000001, null saat Draft"
        TEXT status "Draft|Unpaid|PartiallyPaid|Paid|Overdue|Cancelled"
        TEXT customer_name
        TEXT customer_email
        TEXT customer_phone
        TEXT customer_address
        TEXT invoice_date "ISO date"
        TEXT due_date "ISO date"
        INTEGER subtotal "rupiah"
        INTEGER discount_total
        INTEGER tax_total
        INTEGER grand_total
        INTEGER paid_total
        TEXT tax_code "PPN_11 default; lihat tabel tariff pajak"
        INTEGER tax_percent "tarif PPN x100 (1100 = 11%)"
        TEXT pph_code "opsional; NONE|PPH23_2|PPH23_4|..."
        INTEGER pph_percent "tarif PPh x100 (200 = 2%)"
        TEXT currency "IDR"
        TEXT notes
        TEXT cancel_reason
        TIMESTAMP created_at
        TIMESTAMP updated_at
    }

    INVOICE_ITEMS {
        INTEGER id PK
        INTEGER invoice_id FK
        INTEGER position
        TEXT name
        TEXT description
        INTEGER quantity
        INTEGER unit_price
        INTEGER discount "per line, total"
        INTEGER line_total "after discount, before tax"
        INTEGER tax_amount
        INTEGER tax_exclusive "0/1"
    }

    INVOICE_PAYMENTS {
        INTEGER id PK
        INTEGER invoice_id FK
        INTEGER amount
        TEXT paid_at
        TEXT method "TRANSFER|CASH|OTHER"
        TEXT note
        TEXT idempotency_key UK
    }

    INVOICE_COUNTERS {
        TEXT year PK
        INTEGER last_number
    }
```

Semua uang `INTEGER` rupiah. `invoices.paid_total` = `SUM(invoice_payments.amount)`.
`amount_due` = `grand_total - paid_total` (dihitung, tidak disimpan).

### 1.1.1 Daftar pajak invoice Indonesia (untuk dropdown)

Tarif disimpan per invoice sebagai **kode + persen ×100** (integer, mis. `1100` = 11.00%) supaya
tidak ada float. Daftar ini default dari server (`GET /api/invoices/taxes`) dan bisa ditambah
custom tax (mengikuti Paper `tax-settings`).

**PPN — Pajak Pertambahan Nilai (menambah total, dipungut penjual):**

| Kode | Label | Tarif | Dasar / catatan |
|---|---|---|---|
| `NONE` | Tanpa pajak | 0% | penjual non-PKP atau tidak dikenai |
| `PPN_10` | PPN 10% | 10% | tarif historis sebelum 1 Apr 2022 |
| `PPN_11` | PPN 11% | 11% | **default**; efektif sejak 1 Jan 2025 = PPN 12% × DPP nilai lain 11/12 untuk BKP/JKP non-mewah |
| `PPN_12` | PPN 12% | 12% | barang/jasa tergolong mewah (kena PPnBM) |
| `PPN_0_TAXED` | PPN 0% (dibebaskan) | 0% | ekspor / dibebaskan dengan faktur kode tertentu |

**PPh — Pajak Penghasilan (dipotong pembeli, mengurangi jumlah diterima; tidak menambah grand total):**

| Kode | Label | Tarif | Dasar / catatan |
|---|---|---|---|
| `PPh23_2` | PPh Pasal 23 jasa/sewa | 2% | jumlah bruto, tidak termasuk PPN |
| `PPh23_4` | PPh Pasal 23 (tanpa NPWP) | 4% | 2% + 100% |
| `PPh4_0_5` | PPh Pasal 4(2) UMKM | 0,5% | PP 23/2018 → PP 55/2022 |
| `PPh4_10` | PPh Pasal 4(2) sewa tanah/bangunan | 10% | jumlah bruto |
| `PPh4_1_75` | PPh 4(2) jasa konstruksi (kecil) | 1,75% | kualifikasi kecil / orang perseorangan |
| `PPh4_2_65` | PPh 4(2) jasa konstruksi | 2,65% | kualifikasi menengah/besar, terintegrasi/terencana |
| `PPh4_4` | PPh 4(2) jasa konstruksi (tanpa kualifikasi) | 4% | tanpa SBU/sertifikat kompetensi |

> Sumber: [DJP — siaran pers PPN 2025 (PMK 131/2024)](https://www.pajak.go.id/id/siaran-pers/ppn-2025-kebijakan-baru-beban-pajak-tetap-ringan-untuk-masyarakat),
> [Kemenkeu — PMK 131/2024](https://www.jdih.kemenkeu.go.id/dok/pmk-131-tahun-2024/summary),
> [Kemenkeu — PMK 231/2019 sewa tanah/bangunan](https://jdih.kemenkeu.go.id/fullText/2019/231~PMK.03~2019Per.pdf),
> [PP 9/2022 jasa konstruksi (1,75% / 2,65% / 4%)](https://fiskal.kemenkeu.go.id:443/files/ter/file/1767167538_buku_2_-_ter_2024_-_rincian_hasil_estimasi.pdf),
> [PPh 23 jasa 2%/4% (PMK 141/2015)](https://www.online-pajak.com/pajak/pph-jasa/).

Kaidah UI:
- Dropdown **Jenis Pajak** (PPN) di form invoice: Tanpa Pajak, PPN 10%, PPN 11% (default),
  PPN 12%, PPN 0% dibebaskan.
- Dropdown **PPh (potongan, opsional)** terpisah: Tanpa PPh, dan daftar PPh di atas.
- Totals: `Subtotal → Diskon → PPN → Grand Total → (PPh) → Jumlah Diterima`.
  `Grand Total` dipakai untuk status pembayaran; `Jumlah Diterima = Grand Total − PPh`.
- Hanya satu PPN per invoice (bukan multi-tax) di v1; multi-tax = fase lanjutan.


### 1.2 Invarian

1. `quantity > 0`, `unit_price >= 0`, `discount >= 0`.
2. `discount_total <= subtotal`; `grand_total = subtotal - discount_total + tax_total`.
3. `SUM(payments.amount) <= grand_total` (kecuali status `Overpaid` eksplisit).
4. `number` hanya terisi untuk status selain `Draft`; unik.
5. `user_id` selalu dari header internal yang terverifikasi, tidak pernah dari body.
6. `Overdue` dihitung saat read: `status ∉ {Paid, Cancelled, Draft} && due_date < today`.

### 1.3 Status enum

| Nilai | Arti |
|---|---|
| `Draft` | belum difinalisasi; bisa edit/hapus; belum punya nomor |
| `Unpaid` | sudah final, belum ada pembayaran |
| `PartiallyPaid` | ada pembayaran, sisa > 0 |
| `Paid` | `paid_total == grand_total` |
| `Overdue` | dihitung saat read; disimpan untuk sorting |
| `Cancelled` | dibatalkan (dari Draft/Unpaid/PartiallyPaid dengan syarat) |

Transisi:

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Unpaid : finalize (assign number)
    Unpaid --> PartiallyPaid : payment < remaining
    PartiallyPaid --> Paid : payment == remaining
    Unpaid --> Paid : payment == grand_total
    Unpaid --> Overdue : due date passed (derived)
    PartiallyPaid --> Overdue : due date passed (derived)
    Draft --> Cancelled : cancel
    Unpaid --> Cancelled : cancel (no payment yet)
    PartiallyPaid --> Cancelled : cancel (payments exist? -> policy)
    Paid --> [*]
    Cancelled --> [*]
```

> Policy: `Cancelled` dari `PartiallyPaid` ditolak di v1 (ada uang masuk); dokumentasikan.

### 1.4 SQL (draft)

```sql
CREATE TABLE IF NOT EXISTS invoices (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  user_id          INTEGER NOT NULL,
  number           TEXT UNIQUE,
  status           TEXT NOT NULL DEFAULT 'Draft',
  customer_name    TEXT NOT NULL,
  customer_email   TEXT NOT NULL DEFAULT '',
  customer_phone   TEXT NOT NULL DEFAULT '',
  customer_address TEXT NOT NULL DEFAULT '',
  invoice_date     TEXT NOT NULL,
  due_date         TEXT NOT NULL,
  subtotal         INTEGER NOT NULL DEFAULT 0,
  discount_total   INTEGER NOT NULL DEFAULT 0,
  tax_total        INTEGER NOT NULL DEFAULT 0,
  grand_total      INTEGER NOT NULL DEFAULT 0,
  paid_total       INTEGER NOT NULL DEFAULT 0,
  tax_percent      INTEGER NOT NULL DEFAULT 11,
  currency         TEXT NOT NULL DEFAULT 'IDR',
  notes            TEXT NOT NULL DEFAULT '',
  cancel_reason    TEXT NOT NULL DEFAULT '',
  created_at       TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
  updated_at       TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
  CHECK (status IN ('Draft','Unpaid','PartiallyPaid','Paid','Overdue','Cancelled')),
  CHECK (grand_total >= 0)
);

CREATE TABLE IF NOT EXISTS invoice_items (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  invoice_id    INTEGER NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
  position      INTEGER NOT NULL,
  name          TEXT NOT NULL,
  description   TEXT NOT NULL DEFAULT '',
  quantity      INTEGER NOT NULL CHECK (quantity > 0),
  unit_price    INTEGER NOT NULL CHECK (unit_price >= 0),
  discount      INTEGER NOT NULL DEFAULT 0 CHECK (discount >= 0),
  line_total    INTEGER NOT NULL DEFAULT 0,
  tax_amount    INTEGER NOT NULL DEFAULT 0,
  tax_exclusive INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS invoice_payments (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  invoice_id    INTEGER NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
  amount        INTEGER NOT NULL CHECK (amount > 0),
  paid_at       TEXT NOT NULL,
  method        TEXT NOT NULL DEFAULT 'TRANSFER',
  note          TEXT NOT NULL DEFAULT '',
  idempotency_key TEXT UNIQUE
);

CREATE TABLE IF NOT EXISTS invoice_counters (
  year        TEXT PRIMARY KEY,
  last_number INTEGER NOT NULL DEFAULT 0
);
```

### 1.5 Totals math (server-authoritative, pure function)

```
line_base       = quantity * unit_price
line_after_disc = line_base - discount            (discount per line, total)
line_tax        = round_half_up(line_after_disc * tax_percent / 100)   if tax_exclusive else 0
line_total      = line_after_disc
subtotal        = SUM(line_after_disc)
tax_total       = SUM(line_tax) + (tax_inclusive ? round_half_up(subtotal * tax_percent/100) : 0)
discount_total  = invoice-level discount            (v1: 0, per-line only)
grand_total     = subtotal - discount_total + tax_total
```

- Rupiah dibulatkan per baris (half up) — lihat Q4.
- `tax_percent` interval 0..100.

## 2. API contract

Base: `/api/invoices` (dipanggil lewat SvelteKit proxy). Error konsisten:

```json
{ "error": { "code": "VALIDATION_ERROR", "message": "..." } }
```

### 2.1 List
`GET /api/invoices?status=Unpaid&q=budi&limit=50&offset=0`

```json
{
  "items": [
    { "id": 12, "number": "INV-2026-000012", "customer_name": "Budi",
      "invoice_date": "2026-12-19", "due_date": "2027-01-18",
      "status": "Unpaid", "grand_total": 111000, "paid_total": 0, "amount_due": 111000 }
  ],
  "total": 1
}
```

### 2.2 Create draft
`POST /api/invoices`

```json
{
  "customer_name": "Budi", "customer_email": "budi@x.id",
  "customer_phone": "0812", "customer_address": "Jakarta",
  "invoice_date": "2026-12-19", "due_date": "2027-01-18",
  "tax_percent": 11,
  "notes": "Terima kasih",
  "items": [
    { "name": "Kopi", "description": "arabika 1kg", "quantity": 2,
      "unit_price": 50000, "discount": 10000, "tax_exclusive": 1 }
  ]
}
```
→ `201` `{ "invoice": { ...full detail... } }`

### 2.3 Detail
`GET /api/invoices/{id}` → `{ "invoice": { header, items[], payments[], totals } }`

### 2.4 Update draft
`PUT /api/invoices/{id}` — body sama dengan create; hanya untuk `Draft`, selain itu
`409 INVOICE_NOT_DRAFT`.

### 2.5 Delete draft
`DELETE /api/invoices/{id}` — hanya `Draft`; `204`. Selain itu `409 INVOICE_NOT_DRAFT`.

### 2.6 Finalize
`POST /api/invoices/{id}/finalize` (+ `Idempotency-Key`)
→ `200 { "invoice": {...}, "replayed": false }`
- Assign `number` = `INV-{year}-{seq:06d}` via `invoice_counters` dalam transaksi yang sama.
- Status → `Unpaid`. Replay key sama → response identik.

### 2.7 Cancel
`POST /api/invoices/{id}/cancel` body `{ "reason": "..." }`
→ `200 { "invoice": {...} }`. Ditolak jika sudah ada pembayaran (`409`).

### 2.8 Payments
`POST /api/invoices/{id}/payments` (+ `Idempotency-Key`)

```json
{ "amount": 50000, "paid_at": "2026-12-19", "method": "TRANSFER", "note": "dp" }
```
→ `201 { "invoice": {...}, "payment": {...} }`
- `amount <= 0` → 400; melebihi sisa → `422 PAYMENT_EXCEEDS_TOTAL`.
- Status dihitung ulang: `Unpaid`/`PartiallyPaid`/`Paid`.

`GET /api/invoices/{id}/payments` → `{ "items": [...], "total": n }`

### 2.9 Stats
`GET /api/invoices/stats` → `{ "Draft": 2, "Unpaid": 3, "PartiallyPaid": 1, "Paid": 8, "Overdue": 1 }`

### 2.10 Daftar pajak (dropdown)
`GET /api/invoices/taxes` → daftar §1.1.1 sebagai JSON:
```json
{
  "ppn": [
    { "code": "NONE", "label": "Tanpa Pajak", "percent": 0 },
    { "code": "PPN_11", "label": "PPN 11%", "percent": 1100 },
    { "code": "PPN_12", "label": "PPN 12%", "percent": 1200 }
  ],
  "pph": [
    { "code": "PPh23_2", "label": "PPh Pasal 23 - 2%", "percent": 200 }
  ]
}
```
`percent` dalam basis poin (x100). Custom tax dari pengaturan user (fase lanjutan) di-merge
ke daftar ini.

### 2.10 Kode error

| Kode | HTTP | Kapan |
|---|---|---|
| `VALIDATION_ERROR` | 400 | input tidak valid / batas dilampaui |
| `UNAUTHORIZED` | 401 | internal auth gagal |
| `NOT_FOUND` | 404 | invoice tidak ada / bukan milik user |
| `INVOICE_NOT_DRAFT` | 409 | edit/hapus/finalize di status salah |
| `INVALID_TRANSITION` | 409 | transisi status tidak diizinkan |
| `IDEMPOTENCY_KEY_CONFLICT` | 409 | key sama, payload beda |
| `PAYMENT_EXCEEDS_TOTAL` | 422 | jumlah bayar > sisa |
| `INTERNAL` | 500 | error tak terduga |

## 3. Sequence diagrams

### 3.1 Create draft + finalize

```mermaid
sequenceDiagram
    autonumber
    actor U as User
    participant UI as SvelteKit /invoice/new
    participant P as Proxy /api/invoices
    participant R as Rust API
    participant G as Go invoice-api
    participant DB as invoice.db

    U->>UI: isi form + item
    UI->>P: POST /api/invoices
    P->>R: GET /api/auth/me (session cookie)
    R-->>P: user_id
    P->>G: POST /api/invoices<br/>X-User-Id, X-Internal-Auth
    G->>G: validasi + hitung totals
    G->>DB: INSERT invoices (Draft) + items
    G-->>P: 201 invoice
    P-->>UI: 201
    U->>UI: klik Finalize
    UI->>P: POST /api/invoices/{id}/finalize<br/>Idempotency-Key
    P->>G: forward + key
    G->>DB: BEGIN
    G->>DB: UPDATE invoice_counters SET last_number += 1
    G->>DB: UPDATE invoices SET number=?, status='Unpaid'
    G->>DB: INSERT idempotency record
    G->>DB: COMMIT
    G-->>P: 200 invoice
```

### 3.2 Payment

```mermaid
sequenceDiagram
    autonumber
    actor U as User
    participant UI as SvelteKit /invoice/[id]
    participant G as Go invoice-api
    participant DB as invoice.db

    U->>UI: isi jumlah bayar
    UI->>G: POST /api/invoices/{id}/payments + Idempotency-Key
    G->>G: cek key (replay?)
    G->>DB: BEGIN
    G->>DB: SELECT invoice (owner check)
    alt amount > grand_total - paid_total
        G-->>UI: 422 PAYMENT_EXCEEDS_TOTAL
    else valid
        G->>DB: INSERT payment (amount, key)
        G->>DB: UPDATE invoices SET paid_total=?, status=?
        G->>DB: COMMIT
        G-->>UI: 201 {invoice, payment}
    end
```

## 4. Layout notes (frontend)

- List header: title "Sales Invoice", primary button "Buat Invoice", search box, and a
  **status filter dropdown in the Status column header** — following Paper's
  `auColumnFilter` (`my-sales-invoice.component.html`): each column header has a small
  filter control under the label (invoice number search, client search, status select).
  No status tabs. Status options: Semua, Draft, Unpaid, Partially Paid, Paid, Overdue,
  Cancelled. A "Reset filter status" link clears it; count `N invoice` shown beside search.
- Status filter maps to `GET /api/invoices?status=<code>`; search maps to `?q=`.
- Table: No, Customer, Tanggal, Jatuh Tempo, Status (badge), Total, Dibayar, Sisa, aksi row
  (lihat/edit). Mobile: card list.
- Form: two columns on desktop — left (customer, dates, items table, notes), right sticky
  totals card (subtotal, diskon, PPN, grand total, PPh, jumlah diterima, status hint).
  Tax is chosen from a **dropdown** (Indonesian tax catalogue, §1.1.1), not a free number.
  Line-item rows add/remove.
- Detail: document card with company header placeholder, customer block, items table, totals,
  payments list, action bar (Finalize/Edit/Cancel/Pay/Print). Status badge colors follow
  my-notes theme variables.
- Preview: `/invoice/[id]/preview` A4 print sheet with `@media print`.

## 5. Test plan (acceptance)

1. Create draft with 2 items, tax 11%, one line discount → totals correct (table test).
2. Finalize assigns `INV-2026-000001`, status Unpaid; second finalize with same key replays;
   different payload → 409.
3. Payment partial → PartiallyPaid; full → Paid; overpay → 422.
4. Draft edit/delete allowed; finalized edit → 409.
5. Overdue appears when `due_date` < today and status unpaid.
6. Cross-account `GET /api/invoices/{id}` → 404.
7. Invoice number concurrency: 10 parallel finalizes → 10 distinct numbers.
