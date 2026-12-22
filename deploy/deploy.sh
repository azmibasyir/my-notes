#!/usr/bin/env bash
# Pull, build, restart, and health-check. Run as the `my-notes` user.
# Requires a sudoers rule for the restart commands; see deploy/README.md.
set -euo pipefail

cd /opt/my-notes

git pull --ff-only

(
	cd backend
	cargo build --release
)

# The Go invoice service lives in its own repository (azmibasyir/invoice),
# cloned separately (default /opt/invoice). Optional: an older VPS may not
# have the unit or the checkout yet.
INVOICE_DIR=${INVOICE_DIR:-/opt/invoice}
INVOICE_INSTALLED=0
if systemctl list-unit-files my-notes-invoice.service >/dev/null 2>&1 && \
	systemctl cat my-notes-invoice.service >/dev/null 2>&1 && \
	[ -f "$INVOICE_DIR/go.mod" ]; then
	INVOICE_INSTALLED=1
	(
		cd "$INVOICE_DIR"
		git pull --ff-only
		go build -o invoice-api ./cmd/invoice-api
	)
fi

(
	cd frontend
	npm ci
	npm run build
)

sudo systemctl restart my-notes-api
if [ "$INVOICE_INSTALLED" = 1 ]; then
	sudo systemctl restart my-notes-invoice
fi
sudo systemctl restart my-notes-web

for _ in $(seq 1 30); do
	if curl -fsS http://127.0.0.1:8090/api/health >/dev/null 2>&1 && \
		{ [ "$INVOICE_INSTALLED" = 0 ] || curl -fsS http://127.0.0.1:8092/healthz >/dev/null 2>&1; }; then
		echo "deploy ok"
		exit 0
	fi
	sleep 1
done

echo "health check failed; inspect: journalctl -u my-notes-api -u my-notes-invoice -n 100" >&2
exit 1
