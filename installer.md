# Installer — Sumopod VPS deployment

| | |
| --- | --- |
| Status | Step-by-step installer for a single Sumopod VPS |
| Validation | Based on Sumopod docs and this repository's operations docs; live end-to-end run pending |
| Audience | Operators deploying my-notes to the public internet |
| Last reviewed | 2026-12-03 |
| Related | [Operations](docs/operations.md) · [Architecture](docs/architecture.md) · [Database](docs/database.md) |

This guide installs **my-notes** on an Ubuntu 24.04 VPS from Sumopod. It uses two systemd
services and Nginx with a Let's Encrypt certificate:

```text
Internet
  │
  ▼
Nginx :443 (TLS) ──► SvelteKit node server :3000
                          │
                          └──► Rust API :8090 ──► SQLite + vault.key
```

The API and the Node server listen on localhost only. Nginx is the only public entry point.

> Sumopod also offers Docker-image app deployment. This guide uses a VPS because my-notes
> needs a persistent SQLite database and a vault key file that must survive redeploys. A VPS
> is the simplest supported shape for this app.

## 1. Before you start

| Item | Notes |
| --- | --- |
| Sumopod account | With enough balance for the first month |
| VPS plan | 2 vCPU / 2 GB RAM / 40 GB SSD, Jakarta region |
| OS | Ubuntu Server 24.04 LTS |
| Domain | For example `notes.example.com`; DNS managed wherever the domain is registered |
| Repository access | A read-only GitHub deploy key for `azmibasyir/my-notes` |
| Password manager | Store the VPS root password and the application password |
| SSH client | Built into macOS and Linux |

Do not put real passwords, tokens, or `.env` contents in this repository, in chat, or in shell
history. The commands below use placeholders such as `<strong-password>`. The example domain
is `notes.example.com`; replace it with your own domain everywhere it appears.

## 2. Create the VPS

In the Sumopod dashboard:

1. Open **VPS** → **Create**.
2. Enter a name, for example `my-notes-jkt` (minimum 3 characters).
3. Set the **Root Password**. It must be 12–30 characters and use at least three of:
   lowercase, uppercase, digits, symbols. Save it in your password manager; Sumopod does not
   store or display it later.
4. Choose a provider: **Tencent**, **Cloudeka by Lintasarta**, or **Alibaba Cloud**.
5. Choose the **Jakarta** region.
6. Choose **Ubuntu Server 24.04 LTS**.
7. Choose the 2 vCPU / 2 GB / 40 GB plan.
8. Review the summary and click **Create VPS**.
9. Wait for the status to become `active`.

Open the VPS **Access** tab and note:

- **Public IP**
- **Private IP**
- **Username** — for Tencent Ubuntu images this is usually `ubuntu`, not `root`. Check the
  tab rather than assuming.

Sumopod's default firewall includes an **Allow All Request** rule. Replace it in this step.

## 3. First SSH login and firewall

From your Mac:

```bash
ssh <ssh-user>@<vps-public-ip>
```

Enter the root password you set during creation. If the host key changed after a reinstall:

```bash
ssh-keygen -R <vps-public-ip>
```

In the Sumopod dashboard, open the VPS → **Firewall** tab. Add these rules first, then remove
the default allow-all rule:

| Application type | Protocol | Port | Source | Purpose |
| --- | --- | --- | --- | --- |
| SSH | TCP | `22` | Your public IP | Administration |
| HTTP | TCP | `80` | `0.0.0.0/0` | Let's Encrypt and HTTP redirect |
| HTTPS | TCP | `443` | `0.0.0.0/0` | Public application |

Do **not** open ports `3000` or `8090`. If you later use Cloudflare Tunnel, allow SSH only.

Also enable the OS firewall:

```bash
sudo apt update && sudo apt upgrade -y
sudo apt install -y ufw

sudo ufw allow OpenSSH
sudo ufw allow 80/tcp
sudo ufw allow 443/tcp
sudo ufw enable
sudo ufw status verbose
```

Allow SSH before enabling UFW, otherwise you can lock yourself out.

If SSH stops working after a firewall change, use the Sumopod **Web Console** to restore the
SSH rule.

### Recommended: switch to SSH keys

From your Mac, copy your public key to the VPS:

```bash
ssh-copy-id <ssh-user>@<vps-public-ip>
```

Open a second terminal and confirm key-based login works before disabling passwords:

```bash
ssh <ssh-user>@<vps-public-ip>
```

Then edit `/etc/ssh/sshd_config` on the VPS and set:

```text
PasswordAuthentication no
PermitRootLogin no
```

Keep the current SSH session open, validate the configuration, and reload SSH:

```bash
sudo sshd -t
sudo systemctl reload ssh
```

Only disable root login if `<ssh-user>` is a non-root user with `sudo` access. If the provider's
default login user is `root`, skip `PermitRootLogin no` or create a sudo user first.

## 4. Base packages and swap

```bash
sudo apt install -y \
  build-essential pkg-config git curl ca-certificates \
  sqlite3 nginx certbot python3-certbot-nginx

# 2 GB swap helps the release build fit on a 2 GB VPS.
sudo fallocate -l 2G /swapfile
sudo chmod 600 /swapfile
sudo mkswap /swapfile
sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab

free -h
```

Install Rust and Node.js 22:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"

curl -fsSL https://deb.nodesource.com/setup_22.x | sudo -E bash -
sudo apt install -y nodejs

rustc --version   # must be 1.85 or newer (edition 2024)
cargo --version
node --version    # 20 or newer; 22 LTS recommended
npm --version
```

## 5. Clone the private repository

Create a read-only deploy key on the VPS:

```bash
ssh-keygen -t ed25519 -C "sumopod-my-notes" \
  -f ~/.ssh/my-notes_deploy -N ""

cat ~/.ssh/my-notes_deploy.pub
```

On GitHub, open the repository → **Settings** → **Deploy keys** → **Add deploy key**:

- Title: `sumopod-my-notes`
- Key: paste the public key
- **Allow write access:** leave unchecked (read-only is enough)

Configure SSH for this server:

```bash
cat >> ~/.ssh/config <<'EOF'
Host github.com
  HostName github.com
  User git
  IdentityFile ~/.ssh/my-notes_deploy
  IdentitiesOnly yes
EOF

chmod 600 ~/.ssh/config
ssh -T git@github.com
```

GitHub should answer with a successful authentication message for the repository deploy key.

Clone the repository:

```bash
sudo mkdir -p /opt/my-notes
sudo chown "$USER":"$USER" /opt/my-notes
git clone git@github.com:azmibasyir/my-notes.git /opt/my-notes
```

## 6. Build the application

```bash
cd /opt/my-notes
make install

# Limit compiler parallelism so the 2 GB VPS does not run out of memory.
CARGO_BUILD_JOBS=1 make build
```

Artifacts:

- API binary: `/opt/my-notes/backend/target/release/my-notes-api`
- Frontend server: `/opt/my-notes/frontend/build`

Check them:

```bash
ls -lh /opt/my-notes/backend/target/release/my-notes-api
ls -ld /opt/my-notes/frontend/build
```

## 7. Create the service account and data directory

Run the application as a dedicated system user, not as the SSH user:

```bash
sudo useradd --system --user-group \
  --home /var/lib/my-notes \
  --shell /usr/sbin/nologin \
  my-notes

sudo install -d -m 700 -o my-notes -g my-notes /var/lib/my-notes
sudo install -d -m 700 /etc/my-notes
```

The code stays in `/opt/my-notes` and is owned by the deployment user. The service user only
needs to read it and write `/var/lib/my-notes`.

## 8. Configure environment variables

Create the API environment file with an editor so the password does not end up in shell
history:

```bash
sudo touch /etc/my-notes/api.env
sudo chmod 600 /etc/my-notes/api.env
sudoedit /etc/my-notes/api.env
```

Contents:

```dotenv
HTTP_ADDR=127.0.0.1:8090
DATABASE_URL=sqlite:///var/lib/my-notes/my-notes.db
VAULT_KEY_FILE=/var/lib/my-notes/vault.key

AUTH_USERNAME=<username>
AUTH_PASSWORD=<strong-password>

SESSION_DAYS=90
SESSION_SHORT_HOURS=12

# Set to true after HTTPS is working.
COOKIE_SECURE=false
CORS_ALLOWED_ORIGINS=https://notes.example.com

LOG_LEVEL=info
```

Create the frontend environment file:

```bash
sudo tee /etc/my-notes/web.env >/dev/null <<'EOF'
API_URL=http://127.0.0.1:8090
HOST=127.0.0.1
PORT=3000
ORIGIN=https://notes.example.com
NODE_ENV=production
EOF

sudo chmod 600 /etc/my-notes/web.env
```

Notes:

- `AUTH_PASSWORD` must be at least 8 characters; use 16 or more.
- If the password contains spaces, `#`, or quotes, wrap the value in double quotes in the
  environment file.
- `AUTH_PASSWORD` is also the password used to unlock the vault ("Brankas").
- In production, rely on the systemd environment files. Do not create `backend/.env` or
  `frontend/.env` on the server.
- `DATABASE_URL` uses three slashes before the absolute path:
  `sqlite:///var/lib/my-notes/my-notes.db`.
- Leave `COOKIE_SECURE=false` only while testing over plain HTTP. Set it to `true` before
  exposing the domain over HTTPS.

## 9. Create systemd services

API service:

```bash
sudo tee /etc/systemd/system/my-notes-api.service >/dev/null <<'EOF'
[Unit]
Description=my-notes API
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=my-notes
Group=my-notes
WorkingDirectory=/opt/my-notes/backend
EnvironmentFile=/etc/my-notes/api.env
ExecStart=/opt/my-notes/backend/target/release/my-notes-api
Restart=on-failure
RestartSec=3

NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/var/lib/my-notes
UMask=0077

[Install]
WantedBy=multi-user.target
EOF
```

Frontend service:

```bash
sudo tee /etc/systemd/system/my-notes-web.service >/dev/null <<'EOF'
[Unit]
Description=my-notes web
After=network-online.target my-notes-api.service
Wants=network-online.target
Requires=my-notes-api.service

[Service]
Type=simple
User=my-notes
Group=my-notes
WorkingDirectory=/opt/my-notes/frontend
EnvironmentFile=/etc/my-notes/web.env
ExecStart=/usr/bin/node build
Restart=on-failure
RestartSec=3

NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true

[Install]
WantedBy=multi-user.target
EOF
```

Start and enable both services:

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now my-notes-api my-notes-web
sudo systemctl status my-notes-api my-notes-web --no-pager
```

Local checks:

```bash
curl -fsS http://127.0.0.1:8090/api/health
# {"status":"ok"}

curl -I http://127.0.0.1:3000
```

## 10. Configure DNS, Nginx, and TLS

Create a DNS record for the domain:

```text
notes.example.com.  A  <vps-public-ip>
```

Use **DNS only** (grey cloud) at first, so Let's Encrypt can validate the domain directly.
You can enable the Cloudflare proxy after the certificate is issued, or use the Cloudflare
Tunnel option in section 12.

Configure Nginx:

```bash
sudo tee /etc/nginx/sites-available/my-notes >/dev/null <<'EOF'
server {
    listen 80;
    listen [::]:80;
    server_name notes.example.com;

    location / {
        proxy_pass http://127.0.0.1:3000;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }
}
EOF

sudo ln -sf /etc/nginx/sites-available/my-notes /etc/nginx/sites-enabled/my-notes
sudo rm -f /etc/nginx/sites-enabled/default
sudo nginx -t
sudo systemctl reload nginx
```

Issue the certificate:

```bash
sudo certbot --nginx -d notes.example.com --redirect
```

After HTTPS works, edit `/etc/my-notes/api.env` and set:

```dotenv
COOKIE_SECURE=true
CORS_ALLOWED_ORIGINS=https://notes.example.com
```

Confirm `/etc/my-notes/web.env` contains:

```dotenv
ORIGIN=https://notes.example.com
```

Restart the services:

```bash
sudo systemctl restart my-notes-api my-notes-web
```

Open:

```text
https://notes.example.com
```

Log in with `AUTH_USERNAME` and `AUTH_PASSWORD`.

## 11. Verify the installation

```bash
# Services
sudo systemctl status my-notes-api my-notes-web --no-pager

# API health through localhost
curl -fsS http://127.0.0.1:8090/api/health

# Public HTTPS endpoint
curl -I https://notes.example.com

# Data directory and key
sudo ls -l /var/lib/my-notes
```

Expected:

- Both services are `active (running)`.
- `/api/health` returns `{"status":"ok"}`.
- HTTPS returns `200` or a redirect to the login page.
- `/var/lib/my-notes` is mode `700`.
- `my-notes.db`, `my-notes.db-wal`, `my-notes.db-shm`, and `vault.key` are readable only by
  the `my-notes` user.
- The vault key is created on first startup only while the vault is empty. Back it up after
  the first login.

Useful logs:

```bash
sudo journalctl -u my-notes-api -n 100 --no-pager
sudo journalctl -u my-notes-web -n 100 --no-pager
sudo journalctl -u nginx -n 50 --no-pager
```

## 12. Optional: Cloudflare Tunnel instead of Nginx

Use this when you do not want to expose ports 80/443 or manage certificates on the VPS.
Cloudflare terminates TLS and reaches the Node server through an outbound tunnel. The domain's
DNS must be managed by Cloudflare for this option.

Install `cloudflared`:

```bash
curl -L \
  https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64.deb \
  -o /tmp/cloudflared.deb
sudo dpkg -i /tmp/cloudflared.deb
cloudflared --version
```

Authenticate and create the tunnel. `tunnel login` prints a URL; open it on your Mac and
authorize the domain. If the hostname already has an A record, remove it first so
`tunnel route dns` can create the CNAME:

```bash
cloudflared tunnel login
cloudflared tunnel create my-notes
cloudflared tunnel route dns my-notes notes.example.com
```

`tunnel create` prints a tunnel ID and writes credentials to `~/.cloudflared/<tunnel-id>.json`.

Create `/etc/cloudflared/config.yml`:

```bash
sudo install -d -m 700 /etc/cloudflared
sudo cp ~/.cloudflared/<tunnel-id>.json /etc/cloudflared/
```

```yaml
tunnel: <tunnel-id>
credentials-file: /etc/cloudflared/<tunnel-id>.json

ingress:
  - hostname: notes.example.com
    service: http://127.0.0.1:3000
  - service: http_status:404
```

Install and start the service:

```bash
# /etc/cloudflared/config.yml is the default config path for the service.
sudo cloudflared service install
sudo systemctl enable --now cloudflared
sudo systemctl status cloudflared --no-pager
```

With the tunnel active:

- You do not need Nginx or Certbot for this site.
- Close ports 80/443 in the Sumopod firewall; keep SSH restricted to your IP.
- Set `ORIGIN=https://notes.example.com` and `COOKIE_SECURE=true` in the environment files.
- Optionally add a Cloudflare Access policy in front of the hostname for an extra login layer.

## 13. Backups

Sumopod does not manage backups for you. Back up the SQLite database and the vault key
separately from the VPS.

```bash
sudo install -d -m 700 /var/backups/my-notes

sudo tee /usr/local/bin/backup-my-notes >/dev/null <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

ts=$(date +%F-%H%M)

# SQLite online backup; safe while the API is running.
sqlite3 /var/lib/my-notes/my-notes.db \
  ".backup '/var/backups/my-notes/my-notes-$ts.db'"

cp /var/lib/my-notes/vault.key \
  "/var/backups/my-notes/vault-$ts.key"

find /var/backups/my-notes -type f -mtime +14 -delete
EOF

sudo chmod 700 /usr/local/bin/backup-my-notes
```

Schedule it:

```bash
sudo crontab -e
```

```cron
0 3 * * * /usr/local/bin/backup-my-notes
```

Copy backups off the VPS with an encrypted tool such as `restic` or `rclone`. A backup that
exists only on the same VPS is not a backup.

**The vault key is required.** If the database is restored without the matching
`vault.key`, encrypted vault items cannot be recovered.

## 14. Update the application

```bash
cd /opt/my-notes
git pull --ff-only
make install
CARGO_BUILD_JOBS=1 make build
sudo systemctl restart my-notes-api my-notes-web
```

After an update, check:

```bash
sudo systemctl status my-notes-api my-notes-web --no-pager
curl -fsS https://notes.example.com/api/health
```

Run only one API process. Vault unlock state is kept in that process's memory, so multiple
API replicas would not share unlocks.

## 15. Troubleshooting

| Symptom | Check |
| --- | --- |
| SSH `Permission denied` | Use the username from the VPS **Access** tab; Tencent Ubuntu usually uses `ubuntu`. Reset the root password from the dashboard if needed. |
| SSH host key changed | `ssh-keygen -R <vps-public-ip>` and reconnect. |
| `502 Bad Gateway` from Nginx | `sudo systemctl status my-notes-web`; confirm `PORT=3000` and `sudo ss -ltnp \| grep 3000`. |
| Login succeeds but redirects back to `/login` | `COOKIE_SECURE` must match the scheme. Use `false` only for plain HTTP testing; `true` for HTTPS. Also check `ORIGIN`. |
| API exits at startup | Check `journalctl -u my-notes-api`. A missing `vault.key` with existing vault rows is a startup failure; restore the key. Check ownership of `/var/lib/my-notes`. |
| Build killed or OOM | Confirm swap is active (`free -h`) and build with `CARGO_BUILD_JOBS=1`. |
| Locked out by firewall | Use the Sumopod **Web Console**, then re-add the SSH rule from your IP. |
| `address already in use` | `sudo ss -ltnp \| grep -E '3000\|8090'` and stop the conflicting process. |
| Certbot cannot validate | The A record must point to the VPS, port 80 must be open, and Cloudflare proxy should be off during initial issuance. |
| Vault rejects the password | The unlock password is `AUTH_PASSWORD` at the time of unlock. The vault key file must still be the one created for that database. |

## 16. Cost and operational notes

Approximate monthly cost (verify current prices in the Sumopod dashboard):

| Component | Approximate cost |
| --- | --- |
| VPS 2 vCPU / 2 GB / 40 GB, Jakarta | Rp36,000–60,000/month |
| Domain `.com` | Around Rp150,000/year |
| Cloudflare DNS | Free |
| Offsite backup | Optional, provider-dependent |

Operational notes:

- For this VPS deployment, Sumopod does not manage the operating system, SQLite database, or
  backups. You own OS patching, monitoring, backups, and incident response.
- Tencent plans have a monthly egress quota; the app is light, but monitor usage. A VPS may be
  shut down when the quota is exhausted and resets the following month.
- Sumopod does not store the root password. Keep it in a password manager.
- Do not expose `8090` or `3000` publicly. Only Nginx or Cloudflare Tunnel should be reachable.
- The vault key is stored unencrypted on the host. Host access control is the security
  boundary; anyone who can read both the database and the key can decrypt vault items.
- This setup runs a single VPS and a single API process. There is no high availability.

## References

- [Sumopod — Buying a VPS](https://docs.sumopod.com/guides/vps/buy)
- [Sumopod — Accessing VPS via SSH](https://docs.sumopod.com/guides/vps/ssh)
- [Sumopod — Managing Firewall Rules](https://docs.sumopod.com/guides/vps/manage-firewall)
- [Sumopod — Buying a VPS NAT](https://docs.sumopod.com/guides/vps/vps-nat/buy-vps-nat)
- [Operations](docs/operations.md) — runtime configuration, backup, and troubleshooting
- [Architecture](docs/architecture.md) — components and request flow
