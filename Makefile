.PHONY: install api web dev build check test fmt clippy clean e2e-install test-e2e

install:
	cd frontend && npm install

api:
	cd backend && cargo run --bin my-notes-api

web:
	cd frontend && npm run dev

# Runs both servers; Ctrl-C stops them together.
dev:
	@trap 'kill 0' EXIT INT TERM; \
	(cd backend && cargo run --bin my-notes-api) & \
	(cd frontend && npm run dev) & \
	wait

build:
	cd backend && cargo build --release
	cd frontend && npm run build

check:
	cd backend && cargo check
	cd frontend && npm run check

test:
	cd backend && cargo test

# Playwright starts its own API (port 8091, .e2e database) and Vite (port 5174).
# Run `make e2e-install` once to download the Chromium build.
e2e-install:
	cd frontend && npm run test:e2e:install

test-e2e:
	cd frontend && npm run test:e2e

fmt:
	cd backend && cargo fmt --all

clippy:
	cd backend && cargo clippy --all-targets -- -D warnings

clean:
	cd backend && cargo clean
	rm -rf frontend/.svelte-kit frontend/build
