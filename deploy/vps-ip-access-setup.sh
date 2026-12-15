#!/usr/bin/env bash
# Run as root on the VPS: finish HTTP-by-IP setup so my-notes is reachable.
# Only non-secret env keys are rewritten; AUTH_PASSWORD and Turnstile are untouched.
#   bash vps-ip-access-setup.sh <VPS_IP>
set -euo pipefail

CONFIG=/etc/caddy/Caddyfile
API_ENV=/etc/my-notes/api.env
WEB_ENV=/etc/my-notes/web.env
REPO_USER=my-notes
IP=${1:-}

if [ "$(id -u)" -ne 0 ]; then
	echo "run this as root" >&2
	exit 1
fi

if ! id -u "$REPO_USER" >/dev/null 2>&1; then
	echo "user $REPO_USER is missing" >&2
	exit 1
fi

if ! printf '%s' "$IP" | grep -Eq '^[0-9]{1,3}(\.[0-9]{1,3}){3}$'; then
	echo "usage: $0 <VPS_IP>" >&2
	exit 2
fi

for path in "$API_ENV" "$WEB_ENV" /opt/my-notes; do
	if [ ! -e "$path" ]; then
		echo "missing: $path (finish Phase 5/6 first)" >&2
		exit 1
	fi
done

set_env() {
	local file=$1 key=$2 value=$3
	if grep -q "^$key=" "$file"; then
		sed -i -E "s|^$key=.*|$key=$value|" "$file"
	else
		printf '%s=%s\n' "$key" "$value" >> "$file"
	fi
}

# Caddy: HTTP-only site proxying to the frontend.
cp "$CONFIG" "$CONFIG.bak.$(date +%Y%m%d%H%M%S)"
cat > "$CONFIG" <<'EOF'
:80 {
	encode zstd gzip

	header {
		X-Content-Type-Options "nosniff"
		Referrer-Policy "strict-origin-when-cross-origin"
	}

	reverse_proxy 127.0.0.1:3000 {
		flush_interval -1
	}
}
EOF
caddy validate --config "$CONFIG"
systemctl enable --now caddy
systemctl restart caddy

# Public origin must match the URL typed in the browser.
set_env "$API_ENV" CORS_ALLOWED_ORIGINS "http://$IP"
set_env "$API_ENV" COOKIE_SECURE false
set_env "$WEB_ENV" ORIGIN "http://$IP"
chown "root:$REPO_USER" "$API_ENV" "$WEB_ENV"
chmod 640 "$API_ENV" "$WEB_ENV"

systemctl restart my-notes-api my-notes-web

for _ in $(seq 1 30); do
	if curl -fsS http://127.0.0.1:8090/api/health >/dev/null 2>&1; then
		break
	fi
	sleep 1
done
curl -fsS http://127.0.0.1:8090/api/health >/dev/null

curl -fsS -o /dev/null -w 'frontend: %{http_code}\n' http://127.0.0.1:3000/
sudo -iu "$REPO_USER" git -C /opt/my-notes log --oneline -1
systemctl status caddy my-notes-api my-notes-web --no-pager
