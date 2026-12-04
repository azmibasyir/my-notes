#!/usr/bin/env bash
# Pull, build, restart, and health-check. Run as the `my-notes` user.
# Requires a sudoers rule for the two restart commands; see deploy/README.md.
set -euo pipefail

cd /opt/my-notes

git pull --ff-only

(
	cd backend
	cargo build --release
)

(
	cd frontend
	npm ci
	npm run build
)

sudo systemctl restart my-notes-api
sudo systemctl restart my-notes-web

for _ in $(seq 1 30); do
	if curl -fsS http://127.0.0.1:8090/api/health >/dev/null 2>&1; then
		echo "deploy ok"
		exit 0
	fi
	sleep 1
done

echo "health check failed; inspect: journalctl -u my-notes-api -n 100" >&2
exit 1
