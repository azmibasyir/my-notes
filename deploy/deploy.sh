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

# Go arisan service (repo azmibasyir/arisan, default /opt/arisan).
ARISAN_DIR=${ARISAN_DIR:-/opt/arisan}
ARISAN_INSTALLED=0
if systemctl list-unit-files my-notes-arisan.service >/dev/null 2>&1 && \
	systemctl cat my-notes-arisan.service >/dev/null 2>&1 && \
	[ -f "$ARISAN_DIR/go.mod" ]; then
	ARISAN_INSTALLED=1
	(
		cd "$ARISAN_DIR"
		git pull --ff-only
		go build -o arisan-api ./cmd/arisan-api
	)
fi

# Go kontrakan service (repo azmibasyir/kontrakan, default /opt/kontrakan/backend).
KONTRAKAN_DIR=${KONTRAKAN_DIR:-/opt/kontrakan/backend}
KONTRAKAN_INSTALLED=0
if systemctl list-unit-files my-notes-kontrakan.service >/dev/null 2>&1 && \
	systemctl cat my-notes-kontrakan.service >/dev/null 2>&1 && \
	[ -f "$KONTRAKAN_DIR/go.mod" ]; then
	KONTRAKAN_INSTALLED=1
	(
		cd "$KONTRAKAN_DIR"
		git pull --ff-only
		go build -o kontrakan ./cmd/kontrakan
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
if [ "$ARISAN_INSTALLED" = 1 ]; then
	sudo systemctl restart my-notes-arisan
fi
if [ "$KONTRAKAN_INSTALLED" = 1 ]; then
	sudo systemctl restart my-notes-kontrakan
fi
sudo systemctl restart my-notes-web

for _ in $(seq 1 30); do
	if curl -fsS http://127.0.0.1:8090/api/health >/dev/null 2>&1 && \
		{ [ "$INVOICE_INSTALLED" = 0 ] || curl -fsS http://127.0.0.1:8092/healthz >/dev/null 2>&1; } && \
		{ [ "$ARISAN_INSTALLED" = 0 ] || curl -fsS http://127.0.0.1:8094/healthz >/dev/null 2>&1; } && \
		{ [ "$KONTRAKAN_INSTALLED" = 0 ] || curl -fsS http://127.0.0.1:8093/healthz >/dev/null 2>&1; }; then
		echo "deploy ok"
		exit 0
	fi
	sleep 1
done

echo "health check failed; inspect: journalctl -u my-notes-api -u my-notes-invoice -u my-notes-arisan -u my-notes-kontrakan -n 100" >&2
exit 1
