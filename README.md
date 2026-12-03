# My Notes

Aplikasi catatan pribadi dengan **backend Rust (axum + SQLite)** dan **frontend SvelteKit + Tailwind CSS**. Desainnya mobile-first: satu kolom dengan editor layar penuh di ponsel, dan dua panel (sidebar + grid catatan) di desktop. Tersedia juga **Brankas** terenkripsi untuk menyimpan akun/sandi dan nomor rekening.

## Fitur

- **Login single-user** dengan sesi cookie `HttpOnly` yang bisa bertahan sampai 90 hari.
- **Arisan multi-grup**: buat beberapa undian arisan sekaligus, kelola peserta dan jadwal mingguan/dua-mingguan/bulanan per grup, lalu undi pemenang dengan animasi **duck race**.
- **Brankas terenkripsi**: simpan username/password dan nomor rekening, salin dengan satu klik, buka dengan password login selama 15 menit. Rahasia dienkripsi XChaCha20-Poly1305 dengan key file terpisah; metadata tetap terlihat tanpa membuka brankas.
- CRUD catatan dengan **autosave** (debounce 700 ms) — tanpa tombol simpan.
- Pencarian judul/isi, filter **Semua / Disematkan / Arsip**, dan filter label.
- Label per catatan (maks. 8) dengan daftar label di sidebar.
- Aksen warna kartu, sematkan catatan, arsipkan, hapus dengan konfirmasi dua langkah.
- Mode terang/gelap (mengikuti preferensi sistem, bisa diganti dan disimpan).
- Responsif: FAB + editor full-screen di mobile, sidebar + grid di desktop. Mendukung safe-area iPhone.

## Struktur

```
my-notes/
├── backend/                  # Rust API (axum, sqlx, SQLite)
│   ├── src/
│   │   ├── main.rs           # bootstrap server
│   │   ├── config.rs         # env + validasi
│   │   ├── db.rs             # pool SQLite + skema
│   │   ├── error.rs          # AppError -> JSON response
│   │   ├── models.rs         # Note, validasi input, tags
│   │   ├── vault.rs          # enkripsi + key file + unlock state
│   │   └── routes/           # auth, notes, arisan, vault, stats, health
│   └── data/                 # my-notes.db + vault.key (dibuat otomatis; jangan di-commit)
└── frontend/                 # SvelteKit (Svelte 5 runes) + Tailwind v4
    └── src/
        ├── lib/components/   # Sidebar, NoteCard, NoteEditor, Vault*, CopyButton
        ├── lib/api.ts        # client fetch ke /api
        └── routes/           # login, arisan, vault, +page.svelte, proxy /api/* ke Rust
```

Frontend tidak memanggil Rust API langsung dari browser: request ke `/api/*` diproksikan server-side oleh SvelteKit (`src/routes/api/[...path]/+server.ts`) menggunakan `API_URL`.

## Dokumentasi

Dokumentasi teknis lengkap ada di [`docs/`](docs/README.md):

- [Arsitektur](docs/architecture.md) — konteks sistem, komponen, alur request, auth, dan keamanan.
- [API](docs/api.md) — konvensi, semua endpoint, payload, dan error.
- [Database](docs/database.md) — skema, relasi, migrasi, dan backup.
- [Frontend](docs/frontend.md) — route, auth guard, proxy, komponen, Brankas, dan duck race.
- [Operasional](docs/operations.md) — konfigurasi, build, deploy, backup, key Brankas, dan troubleshooting.
- [Rencana proyek](docs/plan.md) — kondisi saat ini, status fase, dan backlog.
- [Keputusan arsitektur](docs/decisions.md) — ADR yang sudah diterima dan deferral.
- [Fitur Brankas](docs/features/vault.md) — desain terimplementasi: enkripsi, key file, unlock, dan batasannya.
- [Panduan instalasi Sumopod](installer.md) — setup VPS, systemd, Nginx, TLS, Cloudflare Tunnel, dan backup.

## Menjalankan

Prasyarat: Rust >= 1.85 dan Node.js >= 20.

```bash
# 1. install dependency frontend
make install

# 2. jalankan API (http://127.0.0.1:8090) + web (http://localhost:5173)
make dev
```

Buka <http://localhost:5173>.

Perintah lain:

```bash
make api      # hanya backend
make web      # hanya frontend
make check    # cargo check + svelte-check
make build    # release build backend + build frontend
```

### Konfigurasi

`backend/.env` (contoh ada di `.env.example`):

| Variable | Default | Keterangan |
| --- | --- | --- |
| `HTTP_ADDR` | `127.0.0.1:8090` | Alamat bind API |
| `DATABASE_URL` | `sqlite://data/my-notes.db` | File SQLite, dibuat otomatis |
| `CORS_ALLOWED_ORIGINS` | `http://localhost:5173,...` | Origin yang diizinkan |
| `LOG_LEVEL` | `info` | `debug`, `info`, `warn`, `error` |
| `AUTH_USERNAME` | — (wajib) | Username login single-user |
| `AUTH_PASSWORD` | — (wajib, min. 8 karakter) | Password login; ganti sebelum dipakai |
| `SESSION_DAYS` | `90` | Umur sesi "Ingat saya" (1–90 hari) |
| `SESSION_SHORT_HOURS` | `12` | Umur sesi tanpa "Ingat saya" (1–720 jam) |
| `COOKIE_SECURE` | `false` | Set `true` bila dilayani lewat HTTPS |
| `VAULT_KEY_FILE` | `data/vault.key` | Key 32 byte untuk Brankas; dibuat otomatis saat vault kosong |
| `VAULT_UNLOCK_MINUTES` | `15` | Lama brankas terbuka per sesi (1–60 menit) |

`frontend/.env`:

| Variable | Default | Keterangan |
| --- | --- | --- |
| `API_URL` | `http://127.0.0.1:8090` | Target proxy `/api/*` (server-side) |

Untuk build produksi frontend (adapter-node): `cd frontend && npm run build && node build`.

### Login

Aplikasi ini single-user. Kredensial dibaca dari `AUTH_USERNAME` / `AUTH_PASSWORD` di `backend/.env`; tidak disimpan di database.

- Centang **"Ingat saya"** → cookie persisten dengan `Max-Age`, sesi berlaku `SESSION_DAYS` (default 90, maksimum 90).
- Tanpa centang → cookie sesi (hilang saat browser ditutup) dan kedaluwarsa setelah `SESSION_SHORT_HOURS` (default 12 jam).
- Token sesi disimpan di tabel `sessions`; logout menghapus barisnya. Cookie bersifat `HttpOnly` + `SameSite=Lax`.
- Ganti `AUTH_PASSWORD` di `backend/.env` sebelum dipakai sungguhan. Untuk deployment HTTPS, set `COOKIE_SECURE=true`.

### Arisan

Bisa membuat **lebih dari satu grup arisan** lewat menu **Arisan**; grup terakhir yang dipilih diingat di perangkat.

- Buat grup baru, pindah antar grup lewat deretan chip, dan hapus grup lewat dialog konfirmasi (peserta + riwayatnya ikut terhapus).
- Tambah/hapus peserta per grup (maks. 50, nama unik di dalam grup, maks. 60 karakter). Nama yang sama boleh dipakai di grup berbeda.
- Atur nama arisan, nominal setoran (opsional), jadwal (`weekly` / `biweekly` / `monthly`), tanggal undian berikutnya, dan durasi animasi duck race (5–120 detik, default 30 detik) per grup.
- Undian dipilih acak di server, lalu divisualisasikan dengan animasi duck race di kolam ikan: air hijau-teal dengan riak dan pantulan cahaya, bantalan rumput dengan rumpun yang menjuntai di tepi air, daun teratai, ikan koi, dan pembatas lintasan berupa riak air. Bebek tampil dengan warna, aksesori (kacamata renang, topi, kacamata hitam, bunga, dasi kupu-kupu, mahkota, bandana), dan **gaya gambar** berbeda-beda (bebek karet klasik, kartun outline, flat modern, glossy 3D) yang dirotasi per peserta sehingga tiap bebek tampil unik; wake dan cipratan air, posisi serta peringkat live, komentar salip-menyalip, sisa waktu, dan podium pemenang. Pemenang langsung tersimpan. Tombol **Lewati** mempercepat animasi ke hasil akhir.
- Balapan punya efek suara: beep hitung mundur, sorak penonton dengan tepuk tangan dan siulan (disintesis), suara air, bebek "kweek-kweek" yang bersahutan mengikuti lintasannya, sorakan kecil saat ada yang menyalip, dan fanfare plus air horn saat finis. Suara bebek memakai rekaman `static/audio/duck-quack.mp3` ("Duck" oleh magiaz, Pixabay); bagian lain disintesis tanpa file. Suara bisa dimatikan lewat tombol speaker di header (pilihan diingat di perangkat); browser yang memblokir audio sebelum interaksi akan memintanya lewat klik pertama.
- Undian hanya bisa dimulai saat jadwal sudah jatuh tempo; tidak ada proses background yang mengundi otomatis.
- Pemenang tidak ikut diundi lagi pada putaran yang sama. Setelah semua peserta menang, **Mulai putaran baru** mereset status menang (riwayat tetap disimpan).
- **Reset undian terakhir** membatalkan undian terbaru di putaran ini: baris riwayat dihapus, pemenang kembali ikut undian, dan jadwal sebelum undian dipulihkan agar bisa diundi ulang.
- Jadwal berikutnya dihitung dari tanggal terjadwal; periode yang terlewat dilewati sehingga undian berikutnya selalu di masa depan.
- Database dari versi arisan satu-grup dimigrasikan otomatis: pengaturan lama menjadi grup pertama, peserta dan riwayatnya tetap utuh.

### Brankas

Menu **Brankas** menyimpan dua jenis item: **Akun & sandi** (judul, username opsional, password) dan **Rekening** (judul, nama bank, nomor rekening, atas nama). Setiap nilai bisa disalin; password dan nomor rekening disamarkan sampai ditampilkan.

- Brankas terkunci secara default. Buka dengan **password login** (`AUTH_PASSWORD`), bukan password terpisah. Unlock berlaku `VAULT_UNLOCK_MINUTES` (default 15 menit) per sesi dan diperbarui setiap kali unlock ulang.
- Brankas terkunci lagi saat tombol **Kunci** ditekan, logout, sesi berakhir, waktu habis, atau API restart.
- Rahasia dienkripsi **XChaCha20-Poly1305** dengan key 32 byte di `backend/data/vault.key` (mode `0600`). Database saja tidak cukup untuk membuka isi brankas.
- **Cadangkan key file secara terpisah.** Tanpa key yang cocok, isi brankas tidak bisa dipulihkan; belum ada key rotation.
- Judul, username, nama bank, atas nama, dan catatan tetap plaintext agar daftar bisa tampil tanpa membuka brankas.
- Jalankan **satu proses API**; status unlock disimpan di memori proses.

## API

| Method | Path | Keterangan |
| --- | --- | --- |
| `GET` | `/api/health` | Health check (publik) |
| `POST` | `/api/auth/login` | Login `{username,password,remember}`; set cookie sesi |
| `POST` | `/api/auth/logout` | Hapus sesi + cookie |
| `GET` | `/api/auth/me` | Info sesi aktif (perlu login) |
| `GET` | `/api/notes?q=&tag=&archived=&pinned=` | Daftar catatan (default hanya yang tidak diarsipkan) |
| `POST` | `/api/notes` | Buat catatan |
| `GET` | `/api/notes/{id}` | Detail catatan |
| `PATCH` | `/api/notes/{id}` | Ubah sebagian field |
| `DELETE` | `/api/notes/{id}` | Hapus catatan |
| `GET` | `/api/stats` | Jumlah catatan + label |
| `GET` | `/api/arisan` | Daftar grup arisan + jumlah peserta/pemenang |
| `POST` | `/api/arisan` | Buat grup arisan `{name}` |
| `GET` | `/api/arisan/{id}` | Detail grup: pengaturan, peserta, dan riwayat |
| `DELETE` | `/api/arisan/{id}` | Hapus grup beserta peserta dan riwayatnya |
| `PUT` | `/api/arisan/{id}/settings` | Simpan nama, nominal, jadwal, tanggal undian, dan durasi animasi |
| `POST` | `/api/arisan/{id}/participants` | Tambah peserta |
| `DELETE` | `/api/arisan/{id}/participants/{participant_id}` | Hapus peserta |
| `POST` | `/api/arisan/{id}/draw` | Undi pemenang (hanya saat jatuh tempo) |
| `POST` | `/api/arisan/{id}/draws/latest/reset` | Batalkan undian terakhir di putaran ini |
| `POST` | `/api/arisan/{id}/reset` | Mulai putaran baru (reset status menang) |
| `GET` | `/api/vault/status` | Status kunci brankas + waktu kedaluwarsa |
| `POST` | `/api/vault/unlock` | Buka brankas dengan password login |
| `POST` | `/api/vault/lock` | Kunci brankas sekarang |
| `GET` | `/api/vault?kind=&q=` | Daftar item (rahasia didekripsi saat terbuka) |
| `POST` | `/api/vault` | Buat item kredensial/rekening |
| `PATCH` | `/api/vault/{id}` | Ubah item; `secret` kosong/absen mempertahankan yang lama |
| `DELETE` | `/api/vault/{id}` | Hapus item |

Semua endpoint `/api/notes*`, `/api/stats`, `/api/arisan*`, dan `/api/vault*` membutuhkan cookie sesi yang valid; tanpa itu API membalas `401`. Endpoint vault juga membalas `403` untuk password unlock salah dan `423` saat brankas terkunci, serta mengirim `Cache-Control: no-store`.

Contoh:

```bash
curl -s http://127.0.0.1:8090/api/notes \
  -H 'content-type: application/json' \
  -d '{"title":"Belanja","content":"Kopi, susu","tags":["rumah"],"color":"amber"}'
```

Bentuk catatan:

```json
{
  "id": "4f0c…",
  "title": "Belanja",
  "content": "Kopi, susu",
  "color": "amber",
  "pinned": false,
  "archived": false,
  "tags": ["rumah"],
  "createdAt": "2026-12-03T07:00:00.000Z",
  "updatedAt": "2026-12-03T07:00:00.000Z"
}
```
