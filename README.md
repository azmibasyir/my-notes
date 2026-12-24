# My Notes

Aplikasi catatan pribadi multi-akun dengan **backend Rust (axum + SQLite)** dan **frontend SvelteKit + Tailwind CSS**. Desainnya mobile-first: satu kolom dengan editor layar penuh di ponsel, dan dua panel (sidebar + grid catatan) di desktop. Tersedia juga **Brankas** terenkripsi untuk menyimpan akun/sandi dan nomor rekening, **Chat** langsung dan **grup** dengan status online, serta **Asisten AI** opsional dengan jawaban streaming. Setiap akun hanya melihat catatan, arisan, brankas, dan percakapan tempat ia menjadi anggota; akun baru dibuat oleh owner.

## Fitur

- **Multi-akun** dengan login cookie `HttpOnly` yang bisa bertahan sampai 90 hari, password di-hash Argon2id, dan halaman **Kelola pengguna** untuk owner **dan admin** (buat akun, ubah role, nonaktifkan, reset password). Role: `owner`, `admin`, `member`, `guest` dengan permission per fitur — lihat [RBAC + Guest initiative](docs/initiatives/rbac-guest.md).
- **Mode tamu**: dari `/login` klik **Lanjut sebagai tamu** → hub `/tamu` → pilih **BagiBill** atau **Kocok Arisan**. BagiBill tanpa akun memakai cookie token tamu (data di SQLite, dibatasi `BILLSPLIT_GUEST_MAX_BILLS` default 5 bill, kedaluwarsa `BILLSPLIT_GUEST_TTL_DAYS` default 30 hari, bisa dimatikan `BILLSPLIT_GUEST_ENABLED=false`). **Kocok Arisan** adalah alat undi stateless di `/kocok-arisan`: tulis 2–50 nama, kocok, pemenang muncul — tidak ada data yang disimpan. Fitur lain (catatan, invoice, brankas, chat, AI, arisan ber-akun) tetap butuh login. Lihat [Guest mode initiative](docs/initiatives/guest-mode.md) dan [RBAC + Guest initiative](docs/initiatives/rbac-guest.md).
- **Data terpisah per akun**: catatan, arisan, dan item brankas hanya terlihat oleh pemiliknya; akses ke id milik akun lain menghasilkan `404`.
- **BagiBill (bagi struk)**: catat struk restoran jadi bill — item, peserta, service/pajak, biaya lain, dan total struk — lalu bagikan per item (satu atau beberapa peserta = dibagi rata). **Total selalu dihitung dari item + service + pajak + biaya lain** (mode eksklusif) atau jumlah harga item bila harga sudah termasuk service/pajak (mode inklusif); total struk yang tertulis di foto hanya jadi pembanding, jadi item yang kurang/lebih langsung mengubah total. Backend menghitung share per orang di Rust dan memastikan jumlah share = total; sisa pembulatan jatuh ke peserta penanda "yang bayar". Tersedia di `/billsplit` (mobile-first), per akun.
- **Arisan multi-grup**: buat beberapa undian arisan sekaligus, kelola peserta dan jadwal mingguan/dua-mingguan/bulanan per grup, lalu undi pemenang dengan animasi **duck race**.
- **Brankas terenkripsi per akun**: simpan username/password dan nomor rekening, salin dengan satu klik, buka dengan password akun selama 15 menit. Rahasia dienkripsi XChaCha20-Poly1305 dengan key file terpisah yang dipakai bersama semua akun (isolasi item lewat `user_id`); metadata tetap terlihat tanpa membuka brankas.
- **Chat langsung dan grup**: buat grup dengan judul dan pilih anggota, kirim pesan real-time lewat SSE, lihat status online/offline, jumlah pesan belum dibaca, dan detail siapa saja yang sudah membaca. Semua anggota bisa rename, mengundang, dan mengeluarkan anggota lain; hanya pembuat grup yang bisa menghapusnya, dan kepemilikan berpindah otomatis jika pembuat keluar. Chat langsung bisa disembunyikan untuk diri sendiri. Pesan dan judul grup disimpan di SQLite (plaintext) dan tetap bisa dibaca setelah offline; tanpa enkripsi end-to-end.
- **Asisten AI** (opsional, `AI_ENABLED`, **khusus owner**): percakapan tersimpan untuk owner dengan jawaban streaming, stop/retry, rename, dan hapus; **agen preset** yang menandai percakapan; **pengingat dalam aplikasi** dengan banner, badge sidebar, dan pengulangan harian/mingguan/bulanan; pengaturan nama asisten, instruksi, dan zona waktu; kuota request/token harian, perkiraan biaya per provider, dan panel pemakaian agregat khusus owner. Rantai provider berurutan mendukung protokol OpenAI dan Anthropic, dan API key hanya dibaca server. Akun non-owner mendapat `403` dari semua endpoint `/api/ai*`, tidak melihat menu Asisten AI, dan diarahkan ke halaman utama bila membuka `/ai`. Rahasia Brankas tidak pernah dikirim ke provider.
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
│   │   ├── db.rs             # pool SQLite + skema + migrasi identitas/chat
│   │   ├── error.rs          # AppError -> JSON response
│   │   ├── identity.rs       # validasi username/display name/password
│   │   ├── models.rs         # Note, validasi input, tags
│   │   ├── password.rs      # hash/verifikasi Argon2id
│   │   ├── vault.rs          # enkripsi + key file + unlock state
│   │   ├── chat.rs           # percakapan, read cursor, presence, dan event SSE
│   │   ├── ai/               # provider chain, streaming, conversation, usage, quota
│   │   ├── bin/add-user.rs   # CLI buat akun / reset password / jadikan owner
│   │   └── routes/           # auth, users, notes, arisan, vault, chat, ai, stats, health
│   └── data/                 # my-notes.db + vault.key (dibuat otomatis; jangan di-commit)
└── frontend/                 # SvelteKit (Svelte 5 runes) + Tailwind v4
    └── src/
        ├── lib/components/   # Sidebar, NoteCard, NoteEditor, Vault*, Chat*, CopyButton
        ├── lib/api.ts        # client fetch ke /api
        └── routes/           # login, arisan, vault, chat, ai, users, +page.svelte, proxy /api/*
```

Frontend tidak memanggil Rust API langsung dari browser: request ke `/api/*` diproksikan server-side oleh SvelteKit (`src/routes/api/[...path]/+server.ts`) menggunakan `API_URL`. Stream chat memakai route khusus `src/routes/api/chat/events/+server.ts` karena proxy umum punya timeout 15 detik dan menahan body JSON, dan stream AI memakai `src/routes/api/ai/[...path]/+server.ts` yang meneruskan SSE tanpa buffering.

## Dokumentasi

Dokumentasi teknis lengkap ada di [`docs/`](docs/README.md):

- [Arsitektur](docs/architecture.md) — konteks sistem, komponen, alur request, auth, dan keamanan.
- [API](docs/api.md) — konvensi, semua endpoint, payload, dan error.
- [Database](docs/database.md) — skema, relasi, migrasi, dan backup.
- [Frontend](docs/frontend.md) — route, auth guard, proxy, komponen, Brankas, Chat, dan duck race.
- [Operasional](docs/operations.md) — konfigurasi, build, deploy, backup, key Brankas, SSE di reverse proxy, dan troubleshooting.
- [Rencana proyek](docs/plan.md) — kondisi saat ini, status fase, dan backlog.
- [Tracker improvement](docs/improvements.md) — backlog engineering dengan id, prioritas, kriteria selesai, dan status.
- [Keputusan arsitektur](docs/decisions.md) — ADR yang sudah diterima dan deferral.
- [Fitur Brankas](docs/features/vault.md) — desain terimplementasi: enkripsi, key file, unlock, dan batasannya.
- [Fitur Chat](docs/features/chat.md) — desain terimplementasi: percakapan langsung + grup, SSE, read cursor, dan batasannya.
- [Fitur Asisten AI](docs/features/ai-assistant.md) — desain terimplementasi: provider chain, streaming, agen, pengingat, kuota, keamanan, dan fase berikutnya.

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
make api      # hanya backend Rust
make invoice  # hanya invoice service Go (127.0.0.1:8092) dari repo azmibasyir/invoice
# Invoice backend punya repo sendiri: azmibasyir/invoice. Clone sebagai sibling:
#   git clone git@github.com:azmibasyir/invoice.git ../invoice
# Kontrakan (modul /kontrakan) memiliki repo sendiri: azmibasyir/kontrakan.
# Clone sebagai sibling: git clone git@github.com:azmibasyir/kontrakan.git ../kontrakan
make kontrakan # hanya kontrakan service Go (127.0.0.1:8093, repo terpisah)
make arisan   # hanya arisan service Go (127.0.0.1:8094, repo azmibasyir/arisan)
make web      # hanya frontend
make check    # cargo check + svelte-check
make test     # Rust + Go unit/integration tests
make test-e2e # Playwright E2E (Rust 8091 + Go invoice 8094 + Vite 5174, database terpisah)
make build    # release build backend + build frontend
```

### CI

`.github/workflows/ci.yml` berjalan di setiap push ke `main` dan setiap pull request:

- **Backend** — `cargo fmt --check`, `cargo clippy --all-targets -D warnings`, `cargo test`.
- **Frontend** — `npm ci`, `npm run check`, `npm run build`, lalu Playwright (`npm run test:e2e`)
  dengan fake AI provider, tanpa API key atau biaya provider.

Semua langkah bisa diulang lokal dengan `make check`, `make test`, dan `make test-e2e`.

### Re-deploy di VPS (update)

Setelah perubahan di-commit dan di-push ke `main`, masuk ke VPS lewat SSH atau web
console sebagai **root**, lalu jalankan:

```bash
# 1. backup database sebelum mengganti versi
bash /opt/my-notes/deploy/backup.sh
ls -lh /var/backups/my-notes | tail -3

# 2. tarik kode, build backend + frontend, restart service, health check
bash /opt/my-notes/deploy/vps-deploy-from-root.sh
```

Alternatif manual sebagai user `my-notes` (pastikan `/opt/my-notes` sudah dimiliki user
tersebut):

```bash
sudo -iu my-notes
cd /opt/my-notes
CARGO_BUILD_JOBS=1 /opt/my-notes/deploy/deploy.sh
```

Catatan:

- `deploy.sh` menjalankan `git pull --ff-only`, `cargo build --release`, `npm ci`,
  `npm run build`, restart `my-notes-api` dan `my-notes-web`, lalu mengecek
  `http://127.0.0.1:8090/api/health`. Butuh sudoers untuk dua perintah restart tersebut
  (dibuat otomatis oleh `vps-deploy-from-root.sh`).
- Jangan jalankan `deploy.sh` langsung sebagai `root`; pakai `vps-deploy-from-root.sh`.
- Kalau `sqlite3` belum terpasang, install dulu: `apt update && apt install -y sqlite3`.
- Untuk build lama lewat web console, jalankan di dalam `tmux` agar tidak terputus.
- Setelah deploy, buka `/login` atau halaman catatan dan cocokkan badge versi
  (`v0.2.1 · <commit>`) dengan commit terakhir di GitHub. Endpoint `GET /api/version`
  mengembalikan versi, commit, dan tanggal commit yang sedang berjalan.

Verifikasi cepat:

```bash
curl -fsS http://127.0.0.1:8090/api/health
curl -fsS http://127.0.0.1:8092/healthz
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:3000/
systemctl status my-notes-api my-notes-invoice my-notes-web --no-pager
journalctl -u my-notes-api -u my-notes-invoice -u my-notes-web -n 50 --no-pager
```

### Update terbaru (RBAC + guest + OCR) — apa yang berubah di VPS

Update ini membawa migrasi database otomatis (aman dijalankan saat `deploy.sh`):
`roles`/`role_permissions`/`guests`, kolom `users.role` (backfill dari `is_owner`), dan
`billsplit_bills` dibangun ulang tanpa FK `users` untuk baris tamu. Tidak perlu langkah manual.

```bash
# di VPS sebagai root
bash /opt/my-notes/deploy/backup.sh
bash /opt/my-notes/deploy/vps-deploy-from-root.sh
```

Opsional di `/etc/my-notes/api.env` (lihat `deploy/api.env.example`):

```ini
BILLSPLIT_GUEST_ENABLED=true     # false = matikan mode tamu
BILLSPLIT_GUEST_MAX_BILLS=5      # 0 = tanpa batas
BILLSPLIT_GUEST_TTL_DAYS=30      # 0 = tidak kedaluwarsa
```

Verifikasi setelah update:

```bash
curl -fsS http://127.0.0.1:8090/api/health
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8090/api/roles   # 401 tanpa cookie = normal
journalctl -u my-notes-api -n 60 --no-pager | grep -i "rebuilt billsplit\|rbac"
# buka https://simpul.fyi/login → tombol "Lanjut sebagai tamu" → hub /tamu → BagiBill
```

**Rollback**: kalau perlu kembali ke commit sebelumnya, di `/opt/my-notes` jalankan
`git checkout <commit-lama>` (atau `git reset --hard <commit-lama>`), lalu
`bash /opt/my-notes/deploy/vps-deploy-from-root.sh`. Migrasi DB tidak di-rollback otomatis:
kolom/tabel baru tetap ada (aman, tidak mengganggu kode lama); pulihkan DB dari backup di
`/var/backups/my-notes` bila perlu data bersih.

Panduan update cepat (commit → push → VPS, verifikasi, rollback): [`deploy/UPDATE_VPS.md`](deploy/UPDATE_VPS.md). Panduan lengkap ada di [`deploy/README.md`](deploy/README.md) dan
[`deploy/VPS_CONSOLE_STEPS.md`](deploy/VPS_CONSOLE_STEPS.md).

Layanan **kontrakan** (`/kontrakan/*`) ada di repo terpisah
[`azmibasyir/kontrakan`](https://github.com/azmibasyir/kontrakan) — bukan bagian dari
repo ini. Di VPS, clone di samping repo ini (`/opt/kontrakan`), build `kontrakan-api`,
pasang env `KONTRAKAN_INTERNAL_SECRET` di `web.env` dan service kontrakan. Jika belum
dijalankan, halaman `/kontrakan` akan error tetapi bagian lain aplikasi tetap normal.

### Konfigurasi

> **OCR struk (BagiBill)** dikonfigurasi terpisah dari AI: set `OCR_ENABLED=true`, `OCR_PROTOCOL=openai`, `OCR_BASE_URL`, `OCR_API_KEY`, `OCR_MODEL` — lihat `backend/.env.example` / `deploy/api.env.example`.


`backend/.env` (contoh ada di `.env.example`):

| Variable | Default | Keterangan |
| --- | --- | --- |
| `HTTP_ADDR` | `127.0.0.1:8090` | Alamat bind API |
| `DATABASE_URL` | `sqlite://data/my-notes.db` | File SQLite, dibuat otomatis |
| `CORS_ALLOWED_ORIGINS` | `http://localhost:5173,...` | Origin yang diizinkan |
| `LOG_LEVEL` | `info` | `debug`, `info`, `warn`, `error` |
| `AUTH_USERNAME` | — (wajib) | Username owner awal; hanya dipakai saat tabel `users` masih kosong |
| `AUTH_PASSWORD` | — (wajib, min. 8 karakter) | Password owner awal; setelah di-seed, akun dikelola lewat `/users` atau CLI `add-user` |
| `SESSION_DAYS` | `90` | Umur sesi "Ingat saya" (1–90 hari) |
| `SESSION_SHORT_HOURS` | `12` | Umur sesi tanpa "Ingat saya" (1–720 jam) |
| `COOKIE_SECURE` | `false` | Set `true` bila dilayani lewat HTTPS |
| `VAULT_KEY_FILE` | `data/vault.key` | Key 32 byte untuk Brankas (dipakai semua akun); dibuat otomatis saat vault kosong |
| `VAULT_UNLOCK_MINUTES` | `15` | Lama brankas terbuka per sesi (1–60 menit) |
| `TURNSTILE_SITE_KEY` / `TURNSTILE_SECRET_KEY` | kosong | Opsional; aktifkan widget Cloudflare Turnstile di halaman login. Set keduanya atau kosongkan keduanya |
| `TURNSTILE_EXPECTED_HOSTNAME` | kosong | Opsional; hostname yang harus cocok dengan token |
| `TURNSTILE_ACTION` | `login` | Action yang dicek pada token Turnstile |
| `AI_ENABLED` | `false` | Menyalakan asisten AI; bila `false`, `/ai` menampilkan status nonaktif |
| `AI_PROVIDERS` | kosong | JSON array provider berurutan (protokol `openai`/`anthropic`); API key hanya dibaca server dan tidak pernah dikembalikan API |
| `AI_RPM_PER_USER` | `10` | Batas request AI per menit per akun |
| `AI_DAILY_REQUESTS_PER_USER` | `100` | Batas request AI per hari per akun, dihitung dengan zona waktu pengguna |
| `AI_DAILY_TOKENS_PER_USER` | `100000` | Batas token AI per hari per akun |

`frontend/.env`:

| Variable | Default | Keterangan |
| --- | --- | --- |
| `API_URL` | `http://127.0.0.1:8090` | Target proxy `/api/*` dan stream `/api/chat/events` (server-side) |
| `ADDRESS_HEADER` / `XFF_DEPTH` | kosong / `1` | Opsional; header IP klien asli di balik Nginx atau Cloudflare Tunnel, dipakai untuk throttling login |

Untuk build produksi frontend (adapter-node): `cd frontend && npm run build && node build`.

### Login

Aplikasi ini multi-akun. `AUTH_USERNAME` / `AUTH_PASSWORD` di `backend/.env` hanya dipakai untuk membuat **owner pertama** saat database masih kosong; setelah itu akun dan hash Argon2id disimpan di tabel `users`. Tidak ada pendaftaran publik: owner membuat akun lewat halaman **Kelola pengguna** (`/users`) atau CLI `add-user` (lihat [Operasional](docs/operations.md#55-account-management-cli)).

- Centang **"Ingat saya"** → cookie persisten dengan `Max-Age`, sesi berlaku `SESSION_DAYS` (default 90, maksimum 90).
- Tanpa centang → cookie sesi (hilang saat browser ditutup) dan kedaluwarsa setelah `SESSION_SHORT_HOURS` (default 12 jam).
- Token sesi disimpan di tabel `sessions` bersama `user_id`; logout menghapus barisnya. Cookie bersifat `HttpOnly` + `SameSite=Lax`.
- Login dibatasi per alamat IP: 5 percobaan gagal dalam 15 menit memblokir alamat itu selama 15 menit (`429` + `Retry-After`). Login yang berhasil mereset hitungan.
- Cloudflare Turnstile bisa diaktifkan opsional lewat `TURNSTILE_*`; widget muncul otomatis di halaman login dan token diverifikasi di server.
- Ganti `AUTH_PASSWORD` sebelum start pertama. Setelah owner ter-seed, mengganti nilai env tidak mengubah login; reset password lewat `/users` (owner) atau `add-user --reset-password`. Untuk deployment HTTPS, set `COOKIE_SECURE=true`.

### Kelola pengguna

Halaman `/users` hanya bisa dibuka owner. Owner dapat membuat akun (username 3–32, password minimal 12), menonaktifkan/mengaktifkan akun, dan mereset password. Menonaktifkan atau mereset password mengeluarkan semua sesi akun tersebut. Akun non-owner mendapat `403` dari `/api/users*` dan `/api/ai*`, tidak melihat menu Asisten AI, dan data catatan/arisan/brankas antar akun terisolasi.

> **Role:** `owner` (semua), `admin` (semua fitur + kelola pengguna, tanpa AI, tidak bisa mengubah akun owner), `member` (fitur biasa), `guest` (hanya BagiBill lewat cookie tamu; tamu anonim juga bisa Kocok Arisan stateless). Detail di [RBAC + Guest initiative](docs/initiatives/rbac-guest.md) dan [Guest mode initiative](docs/initiatives/guest-mode.md).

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
- Percobaan unlock dibatasi **per akun**: 5 kali gagal dalam 15 menit memblokir unlock akun itu selama 15 menit (`429` + `Retry-After`). Unlock yang berhasil atau reset password oleh owner menghapus hitungan; limiter ada di memori dan reset saat API restart.
- Brankas terkunci lagi saat tombol **Kunci** ditekan, logout, sesi berakhir, waktu habis, atau API restart.
- Rahasia dienkripsi **XChaCha20-Poly1305** dengan key 32 byte di `backend/data/vault.key` (mode `0600`). Database saja tidak cukup untuk membuka isi brankas.
- **Cadangkan key file secara terpisah.** Tanpa key yang cocok, isi brankas tidak bisa dipulihkan; belum ada key rotation.
- Judul, username, nama bank, atas nama, dan catatan tetap plaintext agar daftar bisa tampil tanpa membuka brankas.
- Jalankan **satu proses API**; status unlock disimpan di memori proses.

### Chat

Menu **Chat** berisi percakapan **langsung** dan **grup**. Setiap akun aktif bisa memulai chat langsung atau membuat grup; chat ke diri sendiri tidak diizinkan.

- Buat grup lewat tombol **+**: isi judul, pilih anggota (maksimal 50 anggota termasuk pembuat), lalu mulai chat. Semua anggota bisa mengganti nama, mengundang, dan mengeluarkan anggota lain. Hanya pembuat grup yang bisa menghapus grup; jika pembuat keluar atau dikeluarkan, kepemilikan pindah ke anggota terlama.
- Anggota baru bisa membaca riwayat, tetapi riwayat lama tidak dihitung sebagai belum dibaca. Setiap anggota punya cursor baca sendiri; pesan sendiri menampilkan `Terkirim`, `Dibaca`, atau `Dibaca N` dan daftar nama pembaca.
- Chat langsung bisa dihapus dari daftar **untuk diri sendiri**; peserta lain tetap menyimpan riwayat, dan chat muncul lagi saat ada pesan baru. Grup yang dihapus pembuat akan hilang untuk semua anggota.
- Pesan dikirim lewat `POST /api/chat/conversations/{id}/messages` dan diterima real-time lewat `GET /api/chat/events` (SSE). Bila stream terputus, halaman memakai polling 15 detik sampai tersambung lagi.
- Status online/offline dihitung dari koneksi SSE yang aktif dan disimpan di memori API. Restart API membuat semua akun tampil offline sampai mereka membuka Chat lagi.
- Kirim dengan Enter, baris baru dengan Shift+Enter. Pesan maksimal 4000 karakter, di-trim, dan langsung tampil (optimistic) sebelum server mengonfirmasi; judul grup maksimal 80 karakter.
- Pesan dan judul grup disimpan **plaintext** di SQLite; berbeda dari Brankas, chat belum dienkripsi end-to-end. Riwayat tetap ada setelah offline, tetapi pesan individual belum bisa diedit/dihapus dan belum ada retensi otomatis.
- Presence bersifat per proses: jalankan satu instance API. Di balik reverse proxy, matikan buffering dan naikkan read timeout untuk `/api/chat/events` (lihat [Operasional](docs/operations.md#56-chat-sse-through-a-reverse-proxy)).

## API

| Method | Path | Keterangan |
| --- | --- | --- |
| `GET` | `/api/health` | Health check (publik) |
| `GET` | `/api/version` | Versi build, commit, dan tanggal commit (publik) |
| `GET` | `/api/auth/config` | Konfigurasi publik login (`turnstileEnabled`, `turnstileSiteKey`) |
| `POST` | `/api/auth/login` | Login `{username,password,remember,turnstileToken?}`; set cookie sesi |
| `POST` | `/api/auth/logout` | Hapus sesi + cookie |
| `GET` | `/api/auth/me` | Info sesi aktif (perlu login) |
| `GET` | `/api/notes?q=&tag=&archived=&pinned=` | Daftar catatan (default hanya yang tidak diarsipkan) |
| `POST` | `/api/notes` | Buat catatan |
| `GET` | `/api/notes/{id}` | Detail catatan |
| `PATCH` | `/api/notes/{id}` | Ubah sebagian field |
| `DELETE` | `/api/notes/{id}` | Hapus catatan |
| `GET` | `/api/billsplit/bills` | Daftar bill bagi-bagi milik akun (terbaru dulu) |
| `POST` | `/api/billsplit/bills` | Buat bill `{merchant,note,items[],participants[],fees,taxIncluded}`; respons menyertakan `split` |
| `GET` | `/api/billsplit/bills/{id}` | Detail bill + `split` hasil hitungan server |
| `PATCH` | `/api/billsplit/bills/{id}` | Ganti isi bill (payload sama dengan POST) |
| `DELETE` | `/api/billsplit/bills/{id}` | Hapus bill |
| `POST` | `/api/billsplit/bills/{id}/share` | Buat/ambil token link tamu (publik `/bagi/{token}`) |
| `GET` | `/api/billsplit/share/{token}` | **Publik**: detail bill + split untuk tamu (tanpa login) |
| `POST` | `/api/billsplit/receipt/parse` | Parse baris OCR struk `{lines, useAi}` → `{merchant, items, servicePct, taxPct, reportedTotal}` |
| `GET` | `/api/billsplit/ocr/status` | Status OCR provider terpisah (`OCR_*`) → `{enabled, model}` |
| `POST` | `/api/billsplit/ocr/image` | OCR foto struk (base64) via provider OCR terpisah → hasil parse |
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
| `GET` | `/api/chat/users` | Daftar akun aktif + status online |
| `GET` | `/api/chat/conversations` | Daftar percakapan langsung + grup, pesan terakhir, dan jumlah belum dibaca |
| `POST` | `/api/chat/conversations` | Buat grup `{title, memberIds}` (maks. 50 anggota) |
| `POST` | `/api/chat/conversations/direct` | Mulai/buka chat langsung `{userId}` (get-or-create, membatalkan sembunyian) |
| `GET` | `/api/chat/conversations/{id}` | Detail percakapan: anggota, status online, dan cursor baca |
| `PATCH` | `/api/chat/conversations/{id}` | Ganti judul grup `{title}` (semua anggota) |
| `DELETE` | `/api/chat/conversations/{id}` | Langsung: sembunyikan untuk pemanggil; grup: hapus (pembuat saja) |
| `GET` | `/api/chat/conversations/{id}/messages?before=&after=&limit=` | Riwayat pesan (default 50, maks. 100) |
| `POST` | `/api/chat/conversations/{id}/messages` | Kirim pesan `{body}` (maks. 4000 karakter) |
| `POST` | `/api/chat/conversations/{id}/read` | Majukan cursor baca `{upToMessageId}` (monotonik) |
| `POST` | `/api/chat/conversations/{id}/members` | Undang anggota `{userIds}` (grup, semua anggota) |
| `DELETE` | `/api/chat/conversations/{id}/members/{userId}` | Keluar (diri sendiri) atau keluarkan anggota lain (grup) |
| `GET` | `/api/chat/events` | Stream SSE: `ready`, `presence`, `message`, `read`, `conversation_upsert`, `conversation_removed`, `resync`, `unauthorized` |

Semua endpoint `/api/notes*`, `/api/stats`, `/api/arisan*`, `/api/vault*`, `/api/users*`, dan `/api/chat*` membutuhkan cookie sesi yang valid; tanpa itu API membalas `401`. Endpoint vault juga membalas `403` untuk password unlock salah, `423` saat brankas terkunci, dan `429` (dengan `Retry-After`) saat percobaan unlock dibatasi, serta mengirim `Cache-Control: no-store`. Endpoint chat mengirim `no-store`, kecuali `/api/chat/events` yang memakai `no-cache, no-transform`.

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
