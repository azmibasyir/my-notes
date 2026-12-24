#!/usr/bin/env bash
# Build all services without restarting anything. Run as the `my-notes` user
# (or root; it drops to that user) on the VPS, from /opt/my-notes.
#   bash /opt/my-notes/deploy/build.sh
# Useful to "test" a build before running vps-deploy-from-root.sh.
set -euo pipefail

cd "$(dirname "$0")/.."
echo "== repo: $(git rev-parse --short HEAD) ($(pwd))"

echo "== build Rust API (release)"
(cd backend && CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}" cargo build --release)

# Go invoice service lives in its own repository (default /opt/invoice).
INVOICE_DIR=${INVOICE_DIR:-/opt/invoice}
if [ -f "$INVOICE_DIR/cmd/invoice-api/main.go" ]; then
	echo "== build Go invoice-api ($INVOICE_DIR)"
	(cd "$INVOICE_DIR" && go build -o invoice-api ./cmd/invoice-api)
fi

ARISAN_DIR=${ARISAN_DIR:-/opt/arisan}
if [ -f "$ARISAN_DIR/cmd/arisan-api/main.go" ]; then
	echo "== build Go arisan-api ($ARISAN_DIR)"
	(cd "$ARISAN_DIR" && go build -o arisan-api ./cmd/arisan-api)
fi

KONTRAKAN_DIR=${KONTRAKAN_DIR:-/opt/kontrakan/backend}
if [ -f "$KONTRAKAN_DIR/cmd/kontrakan/main.go" ]; then
	echo "== build Go kontrakan ($KONTRAKAN_DIR)"
	(cd "$KONTRAKAN_DIR" && go build -o kontrakan ./cmd/kontrakan)
fi

echo "== build frontend (npm ci + vite build)"
(cd frontend && npm ci && npm run build)

echo "== build ok — artifacts:"
ls -lh backend/target/release/my-notes-api "$INVOICE_DIR/invoice-api" frontend/build/index.js 2>/dev/null || true
echo "Next: restart + health check with deploy/vps-deploy-from-root.sh"
