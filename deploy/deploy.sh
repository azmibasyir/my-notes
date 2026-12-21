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

(
	cd backend-go
	go build -o invoice-api ./cmd/invoice-api
)

(
	cd frontend
	npm ci
	npm run build
)

sudo systemctl restart my-notes-api
sudo systemctl restart my-notes-invoice
sudo systemctl restart my-notes-web

for _ in $(seq 1 30); do
	if curl -fsS http://127.0.0.1:8090/api/health >/dev/null 2>&1 && \
		curl -fsS http://127.0.0.1:8092/healthz >/dev/null 2>&1; then
		echo "deploy ok"
		exit 0
	fi
	sleep 1
done

echo "health check failed; inspect: journalctl -u my-notes-api -u my-notes-invoice -n 100" >&2
exit 1
