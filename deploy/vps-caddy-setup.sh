#!/usr/bin/env bash
# Configure Caddy for my-notes. Run as root on the VPS.
#   bash vps-caddy-setup.sh            # :80 only, for testing by IP
#   bash vps-caddy-setup.sh <domain>   # HTTPS with automatic certificate
set -euo pipefail

CONFIG=/etc/caddy/Caddyfile

if [ "$(id -u)" -ne 0 ]; then
	echo "run this as root" >&2
	exit 1
fi

cp "$CONFIG" "$CONFIG.bak.$(date +%Y%m%d%H%M%S)"

if [ $# -eq 0 ]; then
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
else
	DOMAIN=$1
	cat > "$CONFIG" <<EOF
$DOMAIN {
	encode zstd gzip

	header {
		Strict-Transport-Security "max-age=31536000"
		X-Content-Type-Options "nosniff"
		Referrer-Policy "strict-origin-when-cross-origin"
	}

	reverse_proxy 127.0.0.1:3000 {
		flush_interval -1
	}
}
EOF
fi

caddy validate --config "$CONFIG"
systemctl enable --now caddy
systemctl restart caddy
systemctl status caddy --no-pager

curl -fsS -o /dev/null -w 'frontend: %{http_code}\n' http://127.0.0.1:3000/
