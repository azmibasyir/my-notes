#!/usr/bin/env bash
# Run as root: check deploy prerequisites, then run deploy.sh as `my-notes`.
# The only file this creates is /etc/sudoers.d/my-notes-deploy when missing.
set -euo pipefail

REPO_USER=my-notes
REPO_DIR=/opt/my-notes
SUDOERS=/etc/sudoers.d/my-notes-deploy

if [ "$(id -u)" -ne 0 ]; then
	echo "run this as root" >&2
	exit 1
fi

if ! id -u "$REPO_USER" >/dev/null 2>&1; then
	echo "user $REPO_USER is missing; run vps-git-setup.sh key first" >&2
	exit 1
fi

for path in "$REPO_DIR/.git" "$REPO_DIR/deploy/deploy.sh" /etc/my-notes/api.env /etc/my-notes/web.env /var/lib/my-notes; do
	if [ ! -e "$path" ]; then
		echo "missing: $path (finish Phase 5/6 first)" >&2
		exit 1
	fi
done

# VPS yang dibuat sebelum layanan invoice ada belum punya env & unit systemd-nya.
# Deploy tetap jalan (deploy.sh melewati invoice bila unit-nya belum terpasang).
if [ ! -e /etc/my-notes/invoice.env ]; then
	echo "warning: /etc/my-notes/invoice.env belum ada; layanan invoice dilewati." >&2
	echo "  cp $REPO_DIR/deploy/invoice.env.example /etc/my-notes/invoice.env, isi secret-nya" >&2
fi

OWNER=$(stat -c '%U' "$REPO_DIR")
if [ "$OWNER" != "$REPO_USER" ]; then
	echo "$REPO_DIR is owned by $OWNER" >&2
	echo "fix with: chown -R $REPO_USER:$REPO_USER $REPO_DIR" >&2
	exit 1
fi

SUDOERS_LINE='my-notes ALL=(root) NOPASSWD: /usr/bin/systemctl restart my-notes-api, /usr/bin/systemctl restart my-notes-invoice, /usr/bin/systemctl restart my-notes-arisan, /usr/bin/systemctl restart my-notes-kontrakan, /usr/bin/systemctl restart my-notes-web'
if [ ! -f "$SUDOERS" ] || ! grep -qF 'systemctl restart my-notes-arisan' "$SUDOERS"; then
	# Missing file, or an existing VPS that predates the arisan/kontrakan services.
	printf '%s\n' "$SUDOERS_LINE" > "$SUDOERS"
	chmod 440 "$SUDOERS"
fi
visudo -cf "$SUDOERS"

# rustup's PATH is not guaranteed in the shell deploy.sh runs under.
ENV_ARGS=(
	CARGO_BUILD_JOBS=1
	PATH=/home/my-notes/.cargo/bin:/usr/local/go/bin:/usr/local/bin:/usr/bin:/bin
)

# Make sure adapter-node accepts receipt photo uploads. The default body limit
# is 512K, which cuts off base64 photos and surfaces as a Cloudflare 502.
WEB_ENV=/etc/my-notes/web.env
if ! grep -q '^BODY_SIZE_LIMIT=' "$WEB_ENV" 2>/dev/null; then
	echo "BODY_SIZE_LIMIT=12M" >> "$WEB_ENV"
	chown root:"$REPO_USER" "$WEB_ENV"
	chmod 640 "$WEB_ENV"
	echo "added BODY_SIZE_LIMIT=12M to $WEB_ENV"
fi

sudo -iu "$REPO_USER" env "${ENV_ARGS[@]}" bash "$REPO_DIR/deploy/deploy.sh"

systemctl status my-notes-api my-notes-web --no-pager -l
curl -fsS http://127.0.0.1:8090/api/health
if systemctl cat my-notes-invoice.service >/dev/null 2>&1; then
	systemctl status my-notes-invoice --no-pager -l
	curl -fsS http://127.0.0.1:8092/healthz
fi
if systemctl cat my-notes-arisan.service >/dev/null 2>&1; then
	systemctl status my-notes-arisan --no-pager -l
	curl -fsS http://127.0.0.1:8094/healthz
fi
if systemctl cat my-notes-kontrakan.service >/dev/null 2>&1; then
	systemctl status my-notes-kontrakan --no-pager -l
	curl -fsS http://127.0.0.1:8093/healthz
fi
