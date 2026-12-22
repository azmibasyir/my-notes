# Arsitektur lengkap my-notes (semua fitur & service)

| | |
| --- | --- |
| Status | Implemented — diperbarui 2026-12-22 |
| Audience | Owner, contributor, operator |
| Related | [Architecture](architecture.md) · [API reference](api.md) · [Operations](operations.md) · [Decisions](decisions.md) |

Dokumen ini menggambarkan **semua service, repo, port, database, dan cara mereka
berhubungan** untuk seluruh fitur di my-notes.

## 1. Gambaran besar

```
                              ┌──────────────────────────────────────────────┐
   Browser ─── HTTPS ───────▶ │ Caddy :443  (TLS, reverse proxy)             │
   (HP/laptop)                └──────────────────────┬───────────────────────┘
                                                     │ 127.0.0.1:3000
                              ┌──────────────────────▼───────────────────────┐
                              │ SvelteKit (adapter-node) :3000   [my-notes]  │
                              │  • SSR off, client-side app                  │
                              │  • /api/* proxy (server-side, same-origin)   │
                              │  • session cookie tidak pernah dibaca JS     │
                              └──┬───────────┬───────────┬───────────┬───────┘
                                 │           │           │           │
                 /api/* (Rust)   │           │           │           │  dedicated proxies
                                 │    /api/invoices,      │           │
                                 │    /api/customers,     │           │
                                 │    /api/issuer-profile │           │
                                 ▼                        ▼           ▼
                    ┌─────────────────────┐   ┌──────────────┐ ┌──────────────┐
                    │ my-notes-api  :8090 │   │ invoice-api  │ │ kontrakan    │
                    │ Rust axum + SQLite  │   │ Go :8092     │ │ Go :8093     │
                    │  auth/session, RBAC │   │ invoice.db   │ │ kontrakan.db │
                    │  notes, chat, vault │   └──────┬───────┘ └──────┬───────┘
                    │  billsplit, OCR, AI │          ▲                │ HTTP internal
                    │  my-notes.db        │          └────────────────┘ (billing → invoice)
                    └─────────────────────┘
                                                      ┌──────────────┐
                        /api/arisan/* ───────────────▶│ arisan-api   │
                                                      │ Go :8094     │
                                                      │ arisan.db    │
                                                      └──────────────┘
```

Semua service Go/Rust **bind ke 127.0.0.1** — hanya SvelteKit yang bisa menjangkaunya.
Browser hanya bicara dengan satu origin (`https://simpul.fyi`).

## 2. Repo

| Repo (GitHub) | Isi | Visibilitas |
| --- | --- | --- |
| `azmibasyir/my-notes` | Rust API (`backend/`), SvelteKit frontend (`frontend/`), semua proxy `/api/*`, deploy, docs | private |
| `azmibasyir/invoice` | Go invoice service (`cmd/invoice-api`, `internal/...`), README, CI | private |
| `azmibasyir/kontrakan` | Go kontrakan service (`backend/cmd/kontrakan`, `backend/internal/...`), README, CI | private |
| `azmibasyir/arisan` | Go arisan service (`cmd/arisan-api`, `internal/...`), README, CI | public |

Di dev, semuanya di-clone **sebagai sibling**:

```
~/workspace/project/
├── my-notes/        # Rust + frontend + proxy
├── invoice/         # Go :8092
├── kontrakan/       # Go :8093
└── arisan/          # Go :8094
```

## 3. Service & port

| Service | Bahasa | Port | Database (SQLite) | Repo |
| --- | --- | --- | --- | --- |
| Web (SvelteKit adapter-node) | TypeScript/Svelte 5 | 3000 (dev Vite 5173) | — | my-notes |
| my-notes-api | Rust (axum, sqlx) | 8090 | `my-notes.db` | my-notes |
| invoice-api | Go (chi) | 8092 | `invoice.db` | invoice |
| kontrakan | Go (chi) | 8093 | `kontrakan.db` | kontrakan |
| arisan-api | Go (chi) | 8094 | `arisan.db` | arisan |
| Caddy (prod) | Caddy | 80/443 | — | my-notes `deploy/` |

Dev (E2E) memakai port terpisah: Rust 8091, Vite 5174, invoice 8094? → lihat
`frontend/playwright.config.ts` (invoice 8094, kontrakan 8095, fake AI 8093) dan
database terpisah di `frontend/.e2e/`.

## 4. Identitas, sesi, dan otorisasi

```
Browser ── cookie my_notes_session (HttpOnly, SameSite=Lax) ──▶ SvelteKit proxy
                                                                  │ GET /api/auth/me
                                                                  ▼
                                                          my-notes-api :8090
                                                                  │ user id (UUID) + role + permissions
                                                                  ▼
                                                   proxy meneruskan ke service tujuan:
                                                   X-User-Id: <uuid>
                                                   X-Internal-Auth: <shared secret>
```

- **Identity tetap di Rust** (`my-notes-api`). Tidak ada service lain yang menyimpan
  user/session/password.
- `users` punya kolom `is_owner` + `role`; tabel `roles`/`role_permissions` berisi
  permission per role. `AuthUser` (dalam middleware `require_auth`) membawa `role` +
  `permissions`, divalidasi per group route lewat `require_permission(...)`.
- **Proxy SvelteKit** untuk Go service memverifikasi sesi dulu (`GET /api/auth/me`),
  mengecek permission fitur (`invoice`, `kontrakan`, `arisan`), lalu mengirim
  `X-User-Id` + `X-Internal-Auth` (secret bersama per service).
- Service Go **menolak** request tanpa `X-Internal-Auth` yang benar (401).
- **Guest BagiBill**: tanpa cookie sesi, `require_billsplit` membuat/membaca cookie
  `my_notes_guest`; data guest disimpan dengan `user_id = "guest:<sha256(token)>"`.

### Role & permission

| Permission | owner | admin | member | guest |
| --- | :-: | :-: | :-: | :-: |
| `notes` (notes + stats) | ✓ | ✓ | ✓ | – |
| `arisan` | ✓ | ✓ | ✓ | – |
| `vault` | ✓ | ✓ | ✓ | – |
| `chat` | ✓ | ✓ | ✓ | – |
| `billsplit` | ✓ | ✓ | ✓ | ✓ (maks. N bill) |
| `invoice` (invoice, customer, penerbit) | ✓ | ✓ | ✓ | – |
| `kontrakan` | ✓ | ✓ | ✓ | – |
| `users` (kelola pengguna) | ✓ | ✓ | – | – |
| `ai` | ✓ | – | – | – |

## 5. Fitur → service → database

| Fitur | UI route | Proxy | Service / endpoint | Tabel / DB | Permission |
| --- | --- | --- | --- | --- | --- |
| Login/sesi | `/login` | `/api/auth/*` → Rust | `POST /api/auth/login`, `GET /api/auth/me` | `users`, `sessions` (my-notes.db) | — |
| Kelola pengguna | `/users` | `/api/users*`, `/api/roles` → Rust | `users` | `users`, `roles`, `role_permissions` | `users` |
| Catatan | `/` | `/api/notes*`, `/api/stats` → Rust | `notes`, `stats` | `notes`, `tags`, `note_tags` | `notes` |
| Arisan | `/arisan` | `/api/arisan/*` → **Go arisan** | arisan-api | `arisan.db` | `arisan` |
| Brankas | `/vault` | `/api/vault*` → Rust | `vault` | `vault_items` (+ vault.key) | `vault` |
| Chat | `/chat` | `/api/chat/*` (SSE `/api/chat/events`) → Rust | `chat` | `chat_conversations`, `chat_conversation_members`, `chat_messages` | `chat` |
| BagiBill | `/billsplit`, `/bagi/{token}` | `/api/billsplit/*` → Rust | `billsplit` | `billsplit_bills`, `billsplit_shares`, `billsplit_ocr_prompts`, `guests` | `billsplit` (guest boleh) |
| Invoice | `/invoice*`, `/customers`, `/issuer` | `/api/invoices/*`, `/api/customers/*`, `/api/issuer-profile/*` → **Go invoice** | invoice-api | `invoice.db` | `invoice` |
| Kontrakan | `/kontrakan/*` | `/api/kontrakan/*` → **Go kontrakan** | kontrakan | `kontrakan.db` (+ memanggil invoice) | `kontrakan` |
| Asisten AI | `/ai*` | `/api/ai/*` (SSE) → Rust | `ai`, `ai_agents`, `ai_reminders` | `ai_settings`, `ai_conversations`, `ai_messages`, `ai_agents`, `ai_reminders`, `ai_usage_events` | `ai` (owner) |
| Versi app | footer badge | `/api/version` → Rust | `version` | — | — |

## 6. Alur request Go services

```
1. Browser → SvelteKit  GET /api/invoices
2. SvelteKit proxy:
     a. GET {API_URL}/api/auth/me  (cookie sesi)  → 401 bila tidak valid
     b. cek role/permission (invoice) → 403 bila tidak punya
     c. GET {INVOICE_API_URL}/api/invoices + X-User-Id + X-Internal-Auth
3. invoice-api query invoice.db (WHERE user_id = ?)
4. Respons diteruskan balik (status + body + header)
```

- Proxy **invoices** (`/api/invoices/[...path]`), **customers**
  (`/api/customers/[...path]`), **issuer-profile** (`/api/issuer-profile/[[path]]`).
- Proxy **kontrakan** (`/api/kontrakan/[...path]`): kontrakan kemudian memanggil
  invoice-api secara internal (billing → draft invoice + finalize) memakai
  `INVOICE_API_URL` + `INVOICE_INTERNAL_SECRET`.
- Proxy **arisan** (`/api/arisan/[...path]`).
- Timeout proxy default 15 dtk; OCR (`/api/billsplit/ocr/image`, `/receipt/parse`) 60 dtk.

## 7. Database per service

| DB | Service | Lokasi dev | Lokasi VPS | Backup |
| --- | --- | --- | --- | --- |
| `my-notes.db` | Rust API | `backend/data/my-notes.db` | `/var/lib/my-notes/my-notes.db` | `deploy/backup.sh` |
| `invoice.db` | invoice Go | `../invoice/data/invoice.db` | `/var/lib/my-notes/invoice.db` | `deploy/backup.sh` |
| `kontrakan.db` | kontrakan Go | `../kontrakan/backend/data/kontrakan.db` | (kontrakan unit) | terpisah |
| `arisan.db` | arisan Go | `../arisan/data/arisan.db` | (arisan unit) | terpisah |

Semua SQLite (WAL), satu writer per DB, migrasi idempoten saat startup.

## 8. Env & secret

| Service | File env (VPS) | Variabel kunci |
| --- | --- | --- |
| my-notes-api | `/etc/my-notes/api.env` | `DATABASE_URL`, `AUTH_*`, `COOKIE_SECURE`, `VAULT_KEY_FILE`, `OCR_*`, `BILLSPLIT_GUEST_*`, `AI_*` |
| Web (SvelteKit) | `/etc/my-notes/web.env` | `API_URL`, `INVOICE_API_URL`+`INVOICE_INTERNAL_SECRET`, `KONTRAKAN_API_URL`+`KONTRAKAN_INTERNAL_SECRET`, `ARISAN_API_URL`+`ARISAN_INTERNAL_SECRET`, `ORIGIN`, `BODY_SIZE_LIMIT=12M` |
| invoice-api | `/etc/my-notes/invoice.env` | `INVOICE_ADDR`, `INVOICE_DB`, `INVOICE_INTERNAL_SECRET`, `APP_ENV` |
| kontrakan | env kontrakan | `KONTRAKAN_ADDR/DB/SECRET`, `INVOICE_API_URL`, `INVOICE_INTERNAL_SECRET` |
| arisan-api | env arisan | `ARISAN_ADDR/DB/SECRET`, `APP_ENV` |

Di dev: `.env` masing-masing repo (`my-notes/backend/.env`, `my-notes/frontend/.env`, …).

## 9. Deploy VPS

```
/opt/my-notes        (repo my-notes)
/opt/invoice         (repo invoice)
/opt/kontrakan       (repo kontrakan, opsional)
/opt/arisan          (repo arisan, opsional)
/var/lib/my-notes/   my-notes.db, invoice.db, vault.key
/etc/my-notes/       api.env, web.env, invoice.env, (kontrakan/arisan env)
```

systemd unit yang tersedia di `my-notes/deploy/systemd/`: `my-notes-api`, `my-notes-invoice`,
`my-notes-web`. Unit kontrakan & arisan dibuat manual saat deploy repo masing-masing
(lihat README repo `kontrakan` / `arisan`; unit arisan di README `arisan`).

`deploy/vps-deploy-from-root.sh` → `deploy.sh`: pull my-notes, build Rust, pull+build
invoice (dari `/opt/invoice` bila unit ada), build frontend, restart `my-notes-api`,
`my-notes-invoice`, `my-notes-web`, health check 8090 + 8092.

## 10. Ringkas: siapa berbicara dengan siapa

- **Browser** → hanya **SvelteKit** (satu origin, cookie sesi).
- **SvelteKit** → Rust API (auth/me, notes, chat, vault, billsplit, AI, users, roles).
- **SvelteKit** → invoice-api, kontrakan, arisan-api untuk proxy fitur masing-masing
  (setelah verifikasi sesi + permission).
- **kontrakan** → invoice-api (HTTP internal) untuk membuat invoice tagihan.
- **Rust API** → provider AI/OCR (OpenAI-compatible) untuk /api/ai* dan /api/billsplit/ocr/image.
- **Semua service Go** hanya bind loopback & wajib `X-Internal-Auth`.

## 11. Menjalankan lokal

```bash
# clone semua repo sebagai sibling
git clone <my-notes> && git clone <invoice> && git clone <kontrakan> && git clone <arisan>

cd my-notes
make install          # npm install
make dev              # Rust 8090 + invoice 8092 + kontrakan 8093 + arisan 8094 + Vite 5173
```

Atau satu per satu: `make api`, `make invoice`, `make kontrakan`, `make arisan`, `make web`.
Test: `make test` (Rust + Go semua repo) dan `make test-e2e` (Playwright).
