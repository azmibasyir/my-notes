# VPS console deployment checklist

Step-by-step checklist for a **first deployment from a provider web console**
(Sumopod or similar browser/VNC console). Commands assume you are logged in as
`root`. If your image logs you in as a sudo user instead, prefix system commands
with `sudo`.

The long-form explanation lives in [README.md](README.md). This file is the
linear path: run a block, check the expected result, continue.

> Status: this checklist has **not** been executed end-to-end on a fresh VPS.
> Stop at the checkpoints and compare the output before moving on.

## Values to fill in

```text
VPS_IP        = <public IPv4 from the provider dashboard>
DOMAIN        = notes.example.com        # or "-" if testing by IP only
OWNER_USER    = azmi
OWNER_PASS    = <12+ character password, never commit it>
GIT_REPO      = git@github.com:<owner>/<repo>.git
```

## Phase 0 — In the provider dashboard (no console yet)

- [ ] Note the public IP, OS image, region, and root password.
- [ ] Confirm the provider firewall/security group allows **22, 80, 443**.
- [ ] Confirm the plan has at least **2 vCPU / 2 GB RAM / 20 GB disk**.
- [ ] Open the web console and log in as `root`.

**Prerequisite on your laptop (do this first):** the current code must be
committed and pushed to GitHub. The group-chat work is local-only until then, and
a VPS clone would deploy an older version.

```bash
git status
git add -A
git commit -m "feat(chat): unified conversations with group chat"
git push
```

Do not continue until `git status` is clean and `git log origin/main -1` matches
your local commit.

## Phase 1 — Inventory the machine

Run in the console:

```bash
whoami
cat /etc/os-release
uname -m
nproc
free -h
df -h /
ip -4 addr show scope global
```

Checkpoint:

- `whoami` → `root`.
- OS → Ubuntu 22.04/24.04 or Debian 12. **If it is AlmaLinux/Rocky, stop**;
  package commands differ.
- `uname -m` → `x86_64` (note it if `aarch64`; builds still work natively).
- RAM → 2 GB or more. Disk → 20 GB or more free.

## Phase 2 — Base packages, updates, firewall

```bash
apt update && apt upgrade -y
apt install -y build-essential pkg-config curl git sqlite3 ca-certificates gnupg ufw tmux
timedatectl set-timezone Asia/Jakarta
```

Firewall (allow SSH **before** enabling):

```bash
ufw allow OpenSSH
ufw allow 80,443/tcp
ufw enable
ufw status
```

Checkpoint: `ufw status` shows `22/tcp`, `80/tcp`, `443/tcp` allowed.

The provider console stays available as a fallback if SSH is misconfigured.

## Phase 3 — Deploy user and swap

```bash
adduser --disabled-password --gecos "" my-notes
usermod -aG sudo my-notes
```

Swap on a 2 GB machine (skip if 4 GB or more):

```bash
fallocate -l 2G /swapfile
chmod 600 /swapfile
mkswap /swapfile
swapon /swapfile
echo '/swapfile none swap sw 0 0' >> /etc/fstab
free -h
```

Checkpoint: `Swap:` is about `2.0Gi`.

## Phase 4 — Node.js, Rust, Caddy

Node.js 22:

```bash
curl -fsSL https://deb.nodesource.com/setup_22.x | bash -
apt install -y nodejs
node -v
```

Rust as the deploy user (build only; the service runs the compiled binary):

```bash
su - my-notes
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
source "$HOME/.cargo/env"
cargo --version
exit
```

Go 1.23+ (build only; for the separate invoice service repo `azmibasyir/invoice`):

```bash
curl -fsSL https://go.dev/dl/go1.23.4.linux-amd64.tar.gz -o /tmp/go.tgz
rm -rf /usr/local/go && tar -C /usr/local -xzf /tmp/go.tgz
echo 'export PATH=$PATH:/usr/local/go/bin' | tee /etc/profile.d/go.sh
/usr/local/go/bin/go version
```

Caddy from the official repository:

```bash
apt install -y debian-keyring debian-archive-keyring apt-transport-https
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' \
  | gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' \
  | tee /etc/apt/sources.list.d/caddy-stable.list
apt update && apt install -y caddy
caddy version
```

Checkpoint: `node -v` → v22.x, `cargo --version` works for `my-notes`,
`caddy version` prints a version.

## Phase 5 — GitHub deploy key and clone

Still as root:

```bash
su - my-notes
ssh-keygen -t ed25519 -C "my-notes-vps" -f ~/.ssh/github_my_notes -N ""
cat ~/.ssh/github_my_notes.pub
```

Copy the printed public key (use the console clipboard if available), then in
GitHub: repository → **Settings → Deploy keys → Add deploy key**, read-only.

Back in the console:

```bash
cat >> ~/.ssh/config <<'EOF'
Host github.com
  IdentityFile ~/.ssh/github_my_notes
  IdentitiesOnly yes
EOF
chmod 600 ~/.ssh/config

ssh -T git@github.com
```

GitHub prints a success message; exit code `1` is normal for deploy keys.

Clone:

```bash
mkdir -p /opt/my-notes
git clone <GIT_REPO> /opt/my-notes
cd /opt/my-notes
git log --oneline -1
exit
```

Checkpoint: the commit shown is the one you just pushed, not an older one.

## Phase 6 — Data directory and environment

```bash
mkdir -p /var/lib/my-notes /etc/my-notes
chown my-notes:my-notes /var/lib/my-notes
chmod 700 /var/lib/my-notes

cp /opt/my-notes/deploy/api.env.example /etc/my-notes/api.env
cp /opt/my-notes/deploy/web.env.example /etc/my-notes/web.env
cp /opt/my-notes/deploy/invoice.env.example /etc/my-notes/invoice.env

nano /etc/my-notes/api.env
nano /etc/my-notes/web.env
nano /etc/my-notes/invoice.env

chown root:my-notes /etc/my-notes/api.env /etc/my-notes/web.env /etc/my-notes/invoice.env
chmod 640 /etc/my-notes/api.env /etc/my-notes/web.env /etc/my-notes/invoice.env
```

Fill in `api.env`:

| Variable | Value |
| --- | --- |
| `AUTH_USERNAME` | `OWNER_USER` |
| `AUTH_PASSWORD` | `OWNER_PASS` |
| `DATABASE_URL` | `sqlite:///var/lib/my-notes/my-notes.db` |
| `VAULT_KEY_FILE` | `/var/lib/my-notes/vault.key` |
| `CORS_ALLOWED_ORIGINS` | `https://DOMAIN` |
| `COOKIE_SECURE` | `true` with HTTPS; `false` only for an IP test |
| `TURNSTILE_*` | leave empty to disable, or set both keys |

Fill in `web.env`:

| Variable | Value |
| --- | --- |
| `API_URL` | `http://127.0.0.1:8090` |
| `PORT` | `3000` |
| `ORIGIN` | `https://DOMAIN` (no trailing slash) |
| `INVOICE_API_URL` | `http://127.0.0.1:8092` |
| `INVOICE_INTERNAL_SECRET` | same random secret as `invoice.env` |

Fill in `invoice.env`:

| Variable | Value |
| --- | --- |
| `INVOICE_ADDR` | `127.0.0.1:8092` |
| `INVOICE_DB` | `/var/lib/my-notes/invoice.db` |
| `INVOICE_INTERNAL_SECRET` | random secret, same as `web.env` |
| `APP_ENV` | `production` |

No-domain test only: `http://VPS_IP` for `CORS_ALLOWED_ORIGINS` and `ORIGIN`,
and `COOKIE_SECURE=false`. Switch to HTTPS before storing real data.

Checkpoint:

```bash
ls -l /etc/my-notes /var/lib/my-notes
```

`api.env` / `web.env` are `640 root:my-notes`; the data directory is `700`.

## Phase 7 — Build (inside tmux)

The web console can disconnect during a long build. Use tmux so it survives.

```bash
su - my-notes
tmux new -s build
cd /opt/my-notes/backend
CARGO_BUILD_JOBS=1 cargo build --release
```

Use `CARGO_BUILD_JOBS=1` on 2 GB RAM; omit it on 4 GB.

```bash
cd /opt/invoice
go build -o invoice-api ./cmd/invoice-api

cd /opt/my-notes/frontend
npm ci
npm run build
```

Detach with `Ctrl-b`, then `d`. Reattach later with `tmux attach -t build`.
When finished, `exit` inside tmux.

Checkpoint:

```bash
ls -lh /opt/my-notes/backend/target/release/my-notes-api
ls -ld /opt/my-notes/frontend/build
```

Both exist. If the build was killed (`signal: 9`), check swap and retry with
`CARGO_BUILD_JOBS=1`.

## Phase 8 — Start the services

As root:

```bash
cp /opt/my-notes/deploy/systemd/my-notes-api.service /etc/systemd/system/
cp /opt/my-notes/deploy/systemd/my-notes-web.service /etc/systemd/system/
cp /opt/my-notes/deploy/systemd/my-notes-invoice.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now my-notes-api my-notes-invoice my-notes-web
systemctl status my-notes-api my-notes-invoice my-notes-web --no-pager
```

Checkpoint:

```bash
curl -fsS http://127.0.0.1:8090/api/health
curl -fsS http://127.0.0.1:8092/healthz
curl -fsS http://127.0.0.1:8090/api/auth/config
curl -fsS -o /dev/null -w '%{http_code}\n' http://127.0.0.1:3000/
ls -l /var/lib/my-notes
```

The health endpoint returns JSON, the frontend returns `200`, and the data
directory now contains `my-notes.db` and `vault.key`.

Allow the deploy user to restart services later:

```bash
echo 'my-notes ALL=(root) NOPASSWD: /usr/bin/systemctl restart my-notes-api, /usr/bin/systemctl restart my-notes-invoice, /usr/bin/systemctl restart my-notes-web' \
  > /etc/sudoers.d/my-notes-deploy
chmod 440 /etc/sudoers.d/my-notes-deploy
visudo -cf /etc/sudoers.d/my-notes-deploy
```

## Phase 9 — Caddy

```bash
cp /opt/my-notes/deploy/Caddyfile /etc/caddy/Caddyfile
nano /etc/caddy/Caddyfile          # replace notes.example.com
caddy validate --config /etc/caddy/Caddyfile
systemctl reload caddy
```

No domain yet: replace the site block with:

```caddyfile
:80 {
	reverse_proxy 127.0.0.1:3000 {
		flush_interval -1
	}
}
```

Checkpoint: `caddy validate` says the config is valid; `systemctl status caddy`
is active.

## Phase 10 — DNS and Cloudflare (from your laptop, not the console)

1. Create `A  DOMAIN → VPS_IP` with the Cloudflare proxy **off** (grey cloud).
2. Watch certificate issuance in the console:

```bash
journalctl -u caddy -f
```

3. Once the certificate is issued, open `https://DOMAIN` and confirm the app
   loads.
4. Then enable the proxy (orange cloud) and set **SSL/TLS → Full (strict)**.
5. Turn **Rocket Loader off** for the zone.
6. Add a cache rule to bypass cache for `/api/*`.

If the certificate does not issue, set the proxy back to grey and check DNS and
port 80 reachability.

## Phase 11 — Verify from the console and a browser

Console:

```bash
curl -fsS http://127.0.0.1:8090/api/health
curl -fsS https://DOMAIN/api/health
systemctl status my-notes-api my-notes-web caddy --no-pager
journalctl -u my-notes-api -u my-notes-web -n 100 --no-pager
```

Browser (two accounts, two browsers or one private window):

- [ ] Log in with `OWNER_USER` / `OWNER_PASS`.
- [ ] Create a note, an arisan group, and a vault item.
- [ ] Unlock the vault; confirm copy/reveal works.
- [ ] Direct chat: send both ways, verify presence and read state.
- [ ] Group chat: create, rename, invite, remove, leave; verify unread badges
      and read-by names.
- [ ] Restart both services from the console, then confirm sessions and data
      survive and chat reconnects.

## Phase 12 — Backups

```bash
install -m 755 /opt/my-notes/deploy/backup.sh /usr/local/bin/my-notes-backup
echo '17 3 * * * root /usr/local/bin/my-notes-backup' > /etc/cron.d/my-notes-backup
chmod 644 /etc/cron.d/my-notes-backup

/usr/local/bin/my-notes-backup
ls -lh /var/backups/my-notes
```

Copy `vault.key` off the VPS separately (password manager or encrypted disk).
Without it, vault secrets cannot be restored.

## Phase 13 — Finish SSH hardening (only after key login works)

From your laptop:

```bash
ssh-keygen -t ed25519 -C "laptop"          # if you do not have a key
ssh-copy-id my-notes@VPS_IP
ssh my-notes@VPS_IP                         # confirm key login works
```

Only then, in the console:

```bash
sed -i 's/^#\?PermitRootLogin .*/PermitRootLogin no/' /etc/ssh/sshd_config
sed -i 's/^#\?PasswordAuthentication .*/PasswordAuthentication no/' /etc/ssh/sshd_config
systemctl restart ssh
```

Keep the web console open until a fresh SSH login succeeds.

## Stop conditions

Stop and report instead of improvising when:

- The OS is not Ubuntu/Debian.
- `free -h` shows less than 2 GB and you cannot add swap.
- Disk free is under 20 GB.
- `git clone` asks for a password (deploy key not configured).
- The build is killed by the OOM killer.
- Caddy cannot obtain a certificate after DNS is confirmed.
- `/api/health` fails after starting the services.

## What to report back

Paste the output of:

```bash
cat /etc/os-release
uname -m
nproc
free -h
df -h /
systemctl status my-notes-api my-notes-web caddy --no-pager
journalctl -u my-notes-api -n 50 --no-pager
```

Also mention which phase failed and the exact command. Do not paste passwords,
Turnstile secrets, the vault key, or `.env` contents.
