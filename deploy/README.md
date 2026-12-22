# Deploying my-notes on a VPS

Runbook for a single small VPS (target layout: Ubuntu 24.04, 2 vCPU, 2–4 GB RAM)
with Caddy as the public reverse proxy. Debian 12 should work with the same
commands. This runbook has not been executed end-to-end on a fresh VPS yet; treat
each step as a checklist and verify as you go.

For a first deployment from a provider web console, use the linear
[VPS console checklist](VPS_CONSOLE_STEPS.md) instead.

```
Internet → Caddy :443 → node build :3000 (SvelteKit) → Rust API :8090 → SQLite (my-notes.db)
                                                    └→ Go invoice-api :8092 → SQLite (invoice.db)
```

The API and the frontend must run as **one instance each**. Chat presence and
vault unlock state live in process memory, and SQLite expects a single writer.

## 0. Before you start

- [ ] The GitHub repository contains the code you want to deploy. The group-chat
      work must be committed and pushed first; cloning an older commit deploys
      routes the new frontend does not use.
- [ ] You have the VPS public IP, SSH access, and (optionally) a domain.
- [ ] You have decided the owner username and a strong `AUTH_PASSWORD`.
- [ ] You have a random `INVOICE_INTERNAL_SECRET` (shared by `invoice.env` and `web.env`)
      if you deploy the invoice service (`deploy/systemd/my-notes-invoice.service`).
- [ ] Turnstile keys are ready if you want the login challenge in production.

Replace every `notes.example.com`, `azmi`, and password placeholder below.

## 1. First login and hardening

From your laptop:

```bash
ssh root@<VPS_IP>
```

On the server:

```bash
adduser --disabled-password --gecos "" my-notes
usermod -aG sudo my-notes

# Reuse your SSH key for the deploy user (skip if you will add one later).
mkdir -p /home/my-notes/.ssh
cp /root/.ssh/authorized_keys /home/my-notes/.ssh/authorized_keys
chown -R my-notes:my-notes /home/my-notes/.ssh
chmod 700 /home/my-notes/.ssh
chmod 600 /home/my-notes/.ssh/authorized_keys
```

Test the new login **in a second terminal** before closing the root session:

```bash
ssh my-notes@<VPS_IP>
```

Then harden SSH. Only do this after key login works:

```bash
sudo sed -i 's/^#\?PermitRootLogin .*/PermitRootLogin no/' /etc/ssh/sshd_config
sudo sed -i 's/^#\?PasswordAuthentication .*/PasswordAuthentication no/' /etc/ssh/sshd_config
sudo systemctl restart ssh
```

Firewall (allow SSH first, then enable):

```bash
sudo apt update && sudo apt install -y ufw
sudo ufw allow OpenSSH
sudo ufw allow 80,443/tcp
sudo ufw enable
sudo ufw status
```

If the provider has its own firewall/security group, open `22`, `80`, `443`
there as well.

## 2. Swap (needed on a 2 GB VPS)

`cargo build --release` can peak above 1 GB. On a 2 GB machine add swap before
building:

```bash
sudo fallocate -l 2G /swapfile
sudo chmod 600 /swapfile
sudo mkswap /swapfile
sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab
free -h
```

## 3. Install runtimes

```bash
sudo apt update && sudo apt upgrade -y
sudo apt install -y build-essential pkg-config curl git sqlite3 ca-certificates gnupg
sudo timedatectl set-timezone Asia/Jakarta
```

Node.js 22 (adapter-node runtime and build):

```bash
curl -fsSL https://deb.nodesource.com/setup_22.x | sudo -E bash -
sudo apt install -y nodejs
node -v
```

Rust (build only; the service runs the compiled binary):

```bash
sudo -iu my-notes
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
source "$HOME/.cargo/env"
cargo --version
exit
```

Go 1.23+ (build only; for the separate invoice service repo `azmibasyir/invoice`):

```bash
curl -fsSL https://go.dev/dl/go1.23.4.linux-amd64.tar.gz -o /tmp/go.tgz
sudo rm -rf /usr/local/go && sudo tar -C /usr/local -xzf /tmp/go.tgz
echo 'export PATH=$PATH:/usr/local/go/bin' | sudo tee /etc/profile.d/go.sh
/usr/local/go/bin/go version
```

Caddy from the official repository:

```bash
sudo apt install -y debian-keyring debian-archive-keyring apt-transport-https
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' \
  | sudo gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' \
  | sudo tee /etc/apt/sources.list.d/caddy-stable.list
sudo apt update && sudo apt install -y caddy
```

## 4. GitHub deploy key and clone

The repository is private, so authenticate with a read-only deploy key.

```bash
sudo -iu my-notes
ssh-keygen -t ed25519 -C "my-notes-vps" -f ~/.ssh/github_my_notes -N ""
cat ~/.ssh/github_my_notes.pub
```

Add that public key in GitHub → repository → **Settings → Deploy keys → Add
deploy key** (leave write access disabled). Then:

```bash
cat >> ~/.ssh/config <<'EOF'
Host github.com
  IdentityFile ~/.ssh/github_my_notes
  IdentitiesOnly yes
EOF
chmod 600 ~/.ssh/config

ssh -T git@github.com   # expect a success message, exit code 1 is normal
sudo mkdir -p /opt/my-notes
sudo chown my-notes:my-notes /opt/my-notes
git clone git@github.com:<owner>/<repo>.git /opt/my-notes
exit
```

## 5. Data directory and environment files

```bash
sudo mkdir -p /var/lib/my-notes /etc/my-notes
sudo chown my-notes:my-notes /var/lib/my-notes
sudo chmod 700 /var/lib/my-notes

sudo cp /opt/my-notes/deploy/api.env.example /etc/my-notes/api.env
sudo cp /opt/my-notes/deploy/web.env.example /etc/my-notes/web.env
sudo cp /opt/my-notes/deploy/invoice.env.example /etc/my-notes/invoice.env
sudo nano /etc/my-notes/api.env   # domain, AUTH_PASSWORD, Turnstile if used
sudo nano /etc/my-notes/web.env   # API_URL, PORT, ORIGIN
sudo nano /etc/my-notes/invoice.env  # INVOICE_INTERNAL_SECRET, APP_ENV=production

sudo chown root:my-notes /etc/my-notes/api.env /etc/my-notes/web.env /etc/my-notes/invoice.env
sudo chmod 640 /etc/my-notes/api.env /etc/my-notes/web.env /etc/my-notes/invoice.env
```

Rules that matter:

- `DATABASE_URL` and `VAULT_KEY_FILE` are absolute paths under
  `/var/lib/my-notes`.
- `COOKIE_SECURE=true` only when the public origin is HTTPS.
- `AUTH_USERNAME` / `AUTH_PASSWORD` seed the first owner **once**. Changing them
  after the first start does not change any login; reset passwords through the
  `/users` page or the `add-user` CLI.
- `AUTH_PASSWORD` must be at least 8 characters (12+ recommended).
- `ORIGIN` must exactly match the public URL, without a trailing slash.
- `INVOICE_INTERNAL_SECRET` in `web.env` and `invoice.env` must be the same
  random value; the invoice service refuses to start with `APP_ENV=production`
  while it is the dev default.

## 6. Build

```bash
sudo -iu my-notes
cd /opt/my-notes/backend
cargo build --release

cd /opt/invoice
go build -o invoice-api ./cmd/invoice-api

cd /opt/my-notes/frontend
npm ci
npm run build
exit
```

On a 2 GB VPS, serialize the Rust build to lower peak memory:

```bash
cd /opt/my-notes/backend
CARGO_BUILD_JOBS=1 cargo build --release
```

Artifacts:

- API: `/opt/my-notes/backend/target/release/my-notes-api`
- Frontend: `/opt/my-notes/frontend/build` (served with `node build`)

## 7. systemd services

```bash
sudo cp /opt/my-notes/deploy/systemd/my-notes-api.service /etc/systemd/system/
sudo cp /opt/my-notes/deploy/systemd/my-notes-web.service /etc/systemd/system/
sudo cp /opt/my-notes/deploy/systemd/my-notes-invoice.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now my-notes-api my-notes-invoice my-notes-web
sudo systemctl status my-notes-api my-notes-invoice my-notes-web --no-pager
```

The API creates the SQLite database and (while the vault is empty) the vault key
on first start. Check:

```bash
curl -fsS http://127.0.0.1:8090/api/health
curl -fsS http://127.0.0.1:8092/healthz
curl -fsS http://127.0.0.1:8090/api/auth/config
sudo ls -l /var/lib/my-notes
```

Allow the deploy script to restart services without a password:

```bash
echo 'my-notes ALL=(root) NOPASSWD: /usr/bin/systemctl restart my-notes-api, /usr/bin/systemctl restart my-notes-web' \
  | sudo tee /etc/sudoers.d/my-notes-deploy
sudo chmod 440 /etc/sudoers.d/my-notes-deploy
sudo visudo -cf /etc/sudoers.d/my-notes-deploy
```

## 8. Caddy, DNS, and Cloudflare

```bash
sudo cp /opt/my-notes/deploy/Caddyfile /etc/caddy/Caddyfile
sudo nano /etc/caddy/Caddyfile        # replace notes.example.com
sudo caddy validate --config /etc/caddy/Caddyfile
sudo systemctl reload caddy
```

DNS:

1. Create an `A` record `notes.example.com → <VPS_IP>` with the Cloudflare proxy
   **off** (grey cloud) until Caddy has issued the certificate.
2. Watch issuance: `sudo journalctl -u caddy -f`.
3. Then enable the proxy (orange cloud) and set **SSL/TLS → Full (strict)**.
4. Turn **Rocket Loader off** for this zone (it can break Svelte hydration).
5. Add a cache rule to bypass cache for `/api/*`. Cloudflare does not cache JSON
   by default, but the chat stream must never be cached.

Cloudflare is optional. Caddy alone provides TLS; the proxy adds DDoS filtering
and hides the origin IP. If you enable it, keep the origin reachable only from
Cloudflare ranges or use a Tunnel.

No domain yet (testing only):

```caddyfile
:80 {
	reverse_proxy 127.0.0.1:3000 {
		flush_interval -1
	}
}
```

Also set `COOKIE_SECURE=false`, `ORIGIN=http://<VPS_IP>`, and
`CORS_ALLOWED_ORIGINS=http://<VPS_IP>`. Do not use this for real data.

## 9. Verify

```bash
curl -fsS http://127.0.0.1:8090/api/health
curl -fsS -o /dev/null -w '%{http_code}\n' http://127.0.0.1:3000/
curl -fsS https://notes.example.com/api/health
```

In two browsers with two accounts:

1. Log in; create a note, an arisan group, and a vault item.
2. Open the vault and confirm the password gate works.
3. Direct chat: send messages both ways, verify presence and read state.
4. Group chat: create a group, rename it, invite/remove a member, verify unread
   badges and per-member read-by.
5. `sudo systemctl restart my-notes-api my-notes-web`; confirm sessions and data
   survive, and the chat reconnects (SSE catch-up, then polling fallback).
6. Check `journalctl -u my-notes-api -u my-notes-web -n 100` for errors.

## 10. Backups

```bash
sudo install -m 755 /opt/my-notes/deploy/backup.sh /usr/local/bin/my-notes-backup
echo '17 3 * * * root /usr/local/bin/my-notes-backup' | sudo tee /etc/cron.d/my-notes-backup
sudo chmod 644 /etc/cron.d/my-notes-backup

sudo /usr/local/bin/my-notes-backup
sudo ls -lh /var/backups/my-notes
```

- Backups go to `/var/backups/my-notes` and are pruned after 14 days.
- Copy them off the VPS (rclone, S3/B2, or pull them to your PC).
- Back up `vault.key` **separately** and offline. The script deliberately does
  not include it; without the key, vault secrets cannot be restored.
- Test a restore before relying on it.

## 11. Updates

Quick checklist for each update: [UPDATE_VPS.md](UPDATE_VPS.md).

```bash
sudo -iu my-notes
/opt/my-notes/deploy/deploy.sh
exit
```

The script pulls with `--ff-only`, rebuilds both sides, restarts the services,
and health-checks the API. Expect a few seconds of downtime during restarts.
Deploy backend and frontend together; the chat routes changed together.

If `git pull` fails because the deploy key is read-only, that is expected —
builds happen on the server, pushes happen from your laptop.

### First-time invoice service setup on an existing VPS

A VPS deployed before the Go invoice service existed only has
`my-notes-api` + `my-notes-web`. Run this **once** as root before the next
`vps-deploy-from-root.sh` (deploy.sh otherwise skips the invoice service):

```bash
# 1. Go toolchain (build only)
curl -fsSL https://go.dev/dl/go1.23.4.linux-amd64.tar.gz -o /tmp/go.tgz
rm -rf /usr/local/go && tar -C /usr/local -xzf /tmp/go.tgz
echo 'export PATH=$PATH:/usr/local/go/bin' > /etc/profile.d/go.sh
/usr/local/go/bin/go version

# 2. Env file: same random secret as web.env (INVOICE_INTERNAL_SECRET)
cp /opt/my-notes/deploy/invoice.env.example /etc/my-notes/invoice.env
nano /etc/my-notes/invoice.env        # INVOICE_INTERNAL_SECRET, APP_ENV=production
chown root:my-notes /etc/my-notes/invoice.env
chmod 640 /etc/my-notes/invoice.env
nano /etc/my-notes/web.env            # set the same INVOICE_INTERNAL_SECRET + INVOICE_API_URL

# 3. systemd unit
cp /opt/my-notes/deploy/systemd/my-notes-invoice.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable my-notes-invoice

# 4. Build the binary as the deploy user (once; deploy.sh rebuilds it later)
sudo -iu my-notes bash -c 'cd /opt/invoice && go build -o invoice-api ./cmd/invoice-api'

# 5. Deploy as usual (also updates the sudoers rule with my-notes-invoice)
bash /opt/my-notes/deploy/vps-deploy-from-root.sh
```

**Kontrakan** (`/kontrakan/*`) lives in a separate repository
(`azmibasyir/kontrakan`). It is optional: when it is not deployed the rest of
the app works and `/kontrakan` shows an error. To deploy it, clone
`https://github.com/azmibasyir/kontrakan` to `/opt/kontrakan`, build
`backend/cmd/kontrakan`, run it as its own systemd unit on `127.0.0.1:8093`,
and set `KONTRAKAN_API_URL` + `KONTRAKAN_INTERNAL_SECRET` in `/etc/my-notes/web.env`
(secret must match the kontrakan service's `KONTRAKAN_INTERNAL_SECRET`).

**Arisan** (`/arisan/*`) also lives in a separate repository
(`azmibasyir/arisan`). It is optional: when it is not deployed the rest of the
app works and `/arisan` shows an error. To deploy it, clone
`https://github.com/azmibasyir/arisan` to `/opt/arisan`, build
`cmd/arisan-api`, run it as its own systemd unit on `127.0.0.1:8094`
(`ARISAN_ADDR`, `ARISAN_DB=/var/lib/my-notes/arisan.db`,
`ARISAN_INTERNAL_SECRET`), and set `ARISAN_API_URL` + `ARISAN_INTERNAL_SECRET`
in `/etc/my-notes/web.env` (secret must match the arisan service's
`ARISAN_INTERNAL_SECRET`). Migrate existing data with
`/opt/arisan/migrate-from-my-notes.sh /var/lib/my-notes/my-notes.db /var/lib/my-notes/arisan.db`.

## 12. Troubleshooting

| Symptom | Likely cause | Fix |
| --- | --- | --- |
| Browser shows "Tidak dapat terhubung ke server API." | API down or wrong `API_URL` | `systemctl status my-notes-api`, check `journalctl` |
| Login succeeds but immediately logs out | `COOKIE_SECURE=true` on HTTP, or `ORIGIN` mismatch | Match the scheme/host exactly |
| `502` on `/api/chat/events` only | API down, or proxy buffering | Check Caddy `flush_interval -1` and Cloudflare cache bypass |
| Caddy cannot get a certificate | DNS not propagated, or proxy on too early | Use grey cloud until issuance succeeds |
| Build killed (`signal: 9`) | OOM on 2 GB | Add swap, `CARGO_BUILD_JOBS=1`, or build elsewhere |
| API exits with "AUTH_USERNAME is required" | Missing/wrong env file | Fix `/etc/my-notes/api.env`, restart |
| Vault unlock returns `500` | Wrong or unreadable `vault.key` | Check path/ownership; restore the correct key |
| `database is locked` | A second API instance or external writer | Run exactly one API process |
| Permission denied on the DB | Directory not owned by `my-notes` | `chown -R my-notes:my-notes /var/lib/my-notes` |

## 13. Security checklist

- [ ] SSH key-only login, root login disabled.
- [ ] Firewall allows only `22`, `80`, `443`.
- [ ] API bound to `127.0.0.1:8090`; never exposed publicly.
- [ ] `COOKIE_SECURE=true` and HTTPS working.
- [ ] Unique owner password; each account has its own password (12+).
- [ ] `/etc/my-notes/*.env` is `640 root:my-notes`; never committed.
- [ ] `/var/lib/my-notes` is `700 my-notes:my-notes`.
- [ ] Offline backup of `vault.key` exists.
- [ ] Cloudflare (if used): Full (strict), Rocket Loader off, `/api/*` bypass.
- [ ] `unattended-upgrades` enabled for OS security patches.
