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

# Go invoice service: build when its source dir is present (it always is in
# this repo); restart is handled by deploy.sh.
if [ -f backend-go/cmd/invoice-api/main.go ]; then
	echo "== build Go invoice-api"
	(cd backend-go && go build -o invoice-api ./cmd/invoice-api)
fi

echo "== build frontend (npm ci + vite build)"
(cd frontend && npm ci && npm run build)

echo "== build ok — artifacts:"
ls -lh backend/target/release/my-notes-api backend-go/invoice-api frontend/build/index.js 2>/dev/null || true
echo "Next: restart + health check with deploy/vps-deploy-from-root.sh"
