# Update my-notes di VPS — panduan cepat

Panduan ini untuk **setiap** update kode setelah `git push` ke `main`. Tidak perlu tanya
lagi: ikuti 3 langkah di bawah dari awal sampai selesai.

```
laptop                         GitHub                     VPS (root)
──────                         ──────                     ──────────
git add + commit  ──push──▶  main  ──git pull──▶  build + restart + health check
```

## Ringkas — 3 langkah

### 1. Di laptop (commit + push)

```bash
cd ~/workspace/project/my-notes
git status              # pastikan tidak ada file nyasar (mis. .DS_Store)
git add -A
git commit -m "pesan perubahan"
git push origin main
```

Tunggu CI hijau (opsional tapi disarankan):

```bash
gh run list --limit 1          # atau buka https://github.com/azmibasyir/my-notes/actions
```

### 2. Masuk ke VPS sebagai root

```bash
ssh root@<IP_VPS>
```

### 3. Jalankan update (satu blok, copy-paste)

```bash
# a) backup DB dulu (berkas di /var/backups/my-notes)
bash /opt/my-notes/deploy/backup.sh

# b) pull + build + restart + health check
bash /opt/my-notes/deploy/vps-deploy-from-root.sh
```

Selesai kalau baris terakhirnya `deploy ok` dan tidak ada error.

## Release checklist (repo terpisah: invoice, arisan, kontrakan)

Sejak invoice/arisan/kontrakan dipisah ke repo sendiri, satu kali **persiapan** di VPS
diperlukan agar `deploy.sh` ikut memperbarui semuanya.

### A. Sekali saja di VPS (kalau belum)

```bash
# 1. Clone repo Go terpisah (sebagai user my-notes)
#    /opt milik root → buat direktorinya dulu lalu chast ke my-notes,
#    kalau tidak: "fatal: could not create work tree dir '/opt/invoice': Permission denied".
for r in invoice arisan kontrakan; do
  sudo mkdir -p "/opt/$r"
  sudo chown "my-notes:my-notes" "/opt/$r"
  sudo -iu my-notes git clone "git@github.com:azmibasyir/$r.git" "/opt/$r"
done
# Catatan: deploy key GitHub bersifat PER REPO. Key my-notes yang sudah ada belum
# tentu bisa dipakai untuk invoice/kontrakan (private). Bila clone gagal
# "Permission denied (publickey)": tambahkan deploy key (lihat VPS_CONSOLE_STEPS Phase 5)
# di Settings → Deploy keys tiap repo, atau pakai SSH host alias per repo.
# Repo arisan public → bisa juga via HTTPS: https://github.com/azmibasyir/arisan.git

# 2. Env files (isi secret masing-masing)
#    /etc/my-notes/invoice.env   ← template deploy/invoice.env.example
#    /etc/my-notes/arisan.env    (ARISAN_ADDR=127.0.0.1:8094, ARISAN_DB=/var/lib/my-notes/arisan.db, ARISAN_INTERNAL_SECRET=..., APP_ENV=production)
#    /etc/my-notes/kontrakan.env (KONTRAKAN_ADDR=127.0.0.1:8093, KONTRAKAN_DB=/var/lib/my-notes/kontrakan.db,
#                                 KONTRAKAN_INTERNAL_SECRET=..., INVOICE_API_URL=http://127.0.0.1:8092, INVOICE_INTERNAL_SECRET=..., APP_ENV=production)
#    pastikan web.env punya ARISAN_API_URL/ARISAN_INTERNAL_SECRET, KONTRAKAN_API_URL/KONTRAKAN_INTERNAL_SECRET, INVOICE_API_URL/INVOICE_INTERNAL_SECRET

# 3. Unit systemd (template di deploy/systemd/)
for u in my-notes-invoice my-notes-arisan my-notes-kontrakan; do
  cp /opt/my-notes/deploy/systemd/$u.service /etc/systemd/system/
done
systemctl daemon-reload
systemctl enable --now my-notes-invoice my-notes-arisan my-notes-kontrakan

# 4. Migrasi data arisan lama (sekali, bila DB lama ada)
/opt/arisan/migrate-from-my-notes.sh /var/lib/my-notes/my-notes.db /var/lib/my-notes/arisan.db
```

### B. Setiap release

```bash
# 1. Di laptop: commit + push SEMUA repo yang berubah
#    (my-notes, invoice, arisan, kontrakan — masing-masing git status/push)

# 2. Di VPS (root): backup + deploy (deploy.sh kini pull & build invoice, arisan, kontrakan)
bash /opt/my-notes/deploy/backup.sh
sudo -iu my-notes git -C /opt/my-notes fetch origin && sudo -iu my-notes git -C /opt/my-notes reset --hard origin/main
sudo bash /opt/my-notes/deploy/vps-deploy-from-root.sh
```

`deploy.sh` melakukan:
- `git pull` my-notes, `cargo build --release`
- invoice (jika unit + `/opt/invoice` ada), arisan (`/opt/arisan`), kontrakan (`/opt/kontrakan/backend`):
  `git pull --ff-only` + `go build`
- `npm ci` + `npm run build` (frontend)
- restart semua service yang ada + health check 8090/8092/8093/8094

Verifikasi:

```bash
curl -fsS http://127.0.0.1:8090/api/health
curl -fsS http://127.0.0.1:8092/healthz
curl -fsS http://127.0.0.1:8094/healthz
curl -fsS http://127.0.0.1:8093/healthz   # bila kontrakan terpasang
systemctl status my-notes-api my-notes-web my-notes-invoice my-notes-arisan my-notes-kontrakan --no-pager
```

## Apa yang dilakukan skrip

`/opt/my-notes/deploy/vps-deploy-from-root.sh` (root):

1. cek user `my-notes`, `/etc/my-notes/api.env`, `/etc/my-notes/web.env`, `/var/lib/my-notes`;
2. memperbarui `/etc/sudoers.d/my-notes-deploy` (izin restart service);
3. menjalankan `/opt/my-notes/deploy/deploy.sh` sebagai user `my-notes`:
   - `git pull --ff-only`
   - `cargo build --release` (Rust API)
   - `git pull` + `go build` invoice-api di `/opt/invoice` **kalau** unit `my-notes-invoice` terpasang
   - `npm ci` + `npm run build` (SvelteKit)
   - restart `my-notes-api`, `my-notes-invoice` (jika ada), `my-notes-web`
   - health check `http://127.0.0.1:8090/api/health` (+ `8092/healthz` bila invoice ada)
4. menampilkan status service + health check.

Migrasi database berjalan **otomatis** saat `my-notes-api` start (idempotent) — tidak ada
langkah manual.

## Verifikasi setelah update

```bash
# API hidup?
curl -fsS http://127.0.0.1:8090/api/health

# frontend (SvelteKit build) served?
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:3000/

# status service
systemctl status my-notes-api my-notes-web --no-pager
systemctl status my-notes-invoice --no-pager 2>/dev/null || true

# commit yang sedang berjalan harus sama dengan `git log --oneline -1` di laptop
curl -fsS http://127.0.0.1:8090/api/version
```

Di browser: buka `https://simpul.fyi/login` (atau domainmu) → refresh → **hard reload**
(Ctrl/Cmd+Shift+R) → login → badge versi di footer harus menunjukkan commit terbaru.

## Kalau ada error

```bash
journalctl -u my-notes-api -n 100 --no-pager
journalctl -u my-notes-web -n 100 --no-pager
```

| Gejala | Penyebab umum | Solusi |
|---|---|---|
| `git pull` gagal (`diverged` / `not possible to fast-forward`) | ada commit lokal di VPS | `cd /opt/my-notes && git fetch origin && git reset --hard origin/main` lalu ulangi langkah 3 |
| `Permission denied (publickey)` saat pull | deploy key di VPS salah / tidak punya akses | cek `~my-notes/.ssh/config`; key harus terdaftar sebagai deploy key repo (read-only cukup) |
| Build Rust mati (`signal: 9`) | OOM di VPS 2 GB | `cd /opt/my-notes/backend && CARGO_BUILD_JOBS=1 cargo build --release`, atau tambah swap |
| `API exits with AUTH_USERNAME is required` | `/etc/my-notes/api.env` salah/kosong | perbaiki env, `systemctl restart my-notes-api` |
| Halaman masih versi lama | build lama / browser cache | `sudo systemctl restart my-notes-web`, hard reload |
| Service gagal start setelah update | cek log | `journalctl -u my-notes-api -n 100 --no-pager` |

## Rollback ke commit sebelumnya

```bash
cd /opt/my-notes
git log --oneline -5
git reset --hard <commit-sebelumnya>          # mis. b644430
bash /opt/my-notes/deploy/vps-deploy-from-root.sh
```

Migrasi DB tidak ikut di-rollback (tabel/kolom baru tetap ada dan aman untuk kode lama).
Kalau butuh data bersih, pulihkan DB dari `/var/backups/my-notes` (backup dibuat di langkah
3a) lalu restart service.

## Repo invoice (terpisah)

Backend invoice ada di repo sendiri `azmibasyir/invoice`, di-clone di `/opt/invoice`
(dimiliki user `my-notes`). Update repo ini **otomatis** dilakukan `deploy.sh`
(`git pull --ff-only` + `go build -o invoice-api`) selama unit `my-notes-invoice`
terpasang.

Kalau belum ada di VPS (sekali saja):

```bash
sudo mkdir -p /opt/invoice
sudo chown my-notes:my-notes /opt/invoice
sudo -iu my-notes git clone git@github.com:azmibasyir/invoice.git /opt/invoice
```

(`/opt` milik root; tanpa `mkdir` + `chown` clone gagal dengan
*"could not create work tree dir '/opt/invoice': Permission denied"*.)

Unit `my-notes-invoice` memakai `WorkingDirectory=/opt/invoice` dan
`ExecStart=/opt/invoice/invoice-api` — salin ulang unit dari
`/opt/my-notes/deploy/systemd/my-notes-invoice.service` lalu `systemctl daemon-reload`
setelah update ini.

## Env / konfigurasi

- Produksi: **`/etc/my-notes/api.env`** (API), `/etc/my-notes/web.env` (frontend),
  `/etc/my-notes/invoice.env` (invoice Go). Template: `deploy/api.env.example`,
  `deploy/web.env.example`, `deploy/invoice.env.example`.
- Edit env → **restart service terkait** (`sudo systemctl restart my-notes-api` /
  `my-notes-web` / `my-notes-invoice`). `git pull` tidak mengubah file di `/etc/my-notes`.
- Variabel baru yang ditambahkan update terakhir (opsional, ada default):
  `BILLSPLIT_GUEST_ENABLED=true`, `BILLSPLIT_GUEST_MAX_BILLS=5`, `BILLSPLIT_GUEST_TTL_DAYS=30`.
- **Upload foto struk (OCR)**: pastikan `/etc/my-notes/web.env` berisi
  `BODY_SIZE_LIMIT=12M`. Tanpa itu adapter-node menolak body > 512 KB (default) dan upload
  foto besar gagal dengan `502`/`413` dari Cloudflare/Caddy. Setelah mengubah env:
  `sudo systemctl restart my-notes-web`.

## Update layanan kontrakan (repo terpisah)

Layanan kontrakan (`azmibasyir/kontrakan`) di-deploy terpisah; lihat README repo tersebut.
Di my-notes cukup pastikan `/etc/my-notes/web.env` berisi `KONTRAKAN_API_URL` dan
`KONTRAKAN_INTERNAL_SECRET` yang sama dengan service kontrakan.

## Daftar perintah cepat (cheat sheet)

```bash
# update
bash /opt/my-notes/deploy/backup.sh && bash /opt/my-notes/deploy/vps-deploy-from-root.sh

# status
systemctl status my-notes-api my-notes-web --no-pager
curl -fsS http://127.0.0.1:8090/api/health
curl -fsS http://127.0.0.1:8090/api/version

# log
journalctl -u my-notes-api -f

# restart manual
sudo systemctl restart my-notes-api my-notes-web
```
