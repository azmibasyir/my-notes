.PHONY: install api invoice web dev build check test fmt clippy clean e2e-install test-e2e

install:
	cd frontend && npm install

api:
	cd backend && cargo run --bin my-notes-api

# Go invoice service (127.0.0.1:8092, data/invoice.db). The web app proxies
# /api/invoices/* to it using INVOICE_API_URL + INVOICE_INTERNAL_SECRET.
invoice:
	cd backend-go && go run ./cmd/invoice-api

# Go kontrakan service (127.0.0.1:8093) lives in its own repository:
#   git clone git@github.com:azmibasyir/kontrakan.git ../kontrakan
# The web app proxies /api/kontrakan/* using KONTRAKAN_API_URL + KONTRAKAN_INTERNAL_SECRET;
# it calls the invoice service at INVOICE_API_URL for billing.
kontrakan:
	cd ../kontrakan/backend && go run ./cmd/kontrakan

web:
	cd frontend && npm run dev

# Runs all four servers; Ctrl-C stops them together.
dev:
	@trap 'kill 0' EXIT INT TERM; \
	(cd backend && cargo run --bin my-notes-api) & \
	(cd backend-go && go run ./cmd/invoice-api) & \
	(cd ../kontrakan/backend && go run ./cmd/kontrakan) & \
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
	cd backend-go && go test ./...
	cd ../kontrakan/backend && go test ./...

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
