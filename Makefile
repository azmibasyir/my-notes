.PHONY: install api invoice kontrakan arisan web dev build check test fmt clippy clean e2e-install test-e2e

install:
	cd frontend && npm install

api:
	cd backend && cargo run --bin my-notes-api

# Go invoice service (127.0.0.1:8092, data/invoice.db) lives in its own repository:
#   git clone git@github.com:azmibasyir/invoice.git ../invoice
# The web app proxies /api/invoices/*, /api/customers/*, /api/issuer-profile/*
# to it using INVOICE_API_URL + INVOICE_INTERNAL_SECRET.
invoice:
	cd ../invoice && go run ./cmd/invoice-api

# Go kontrakan service (127.0.0.1:8093) lives in its own repository:
#   git clone git@github.com:azmibasyir/kontrakan.git ../kontrakan
# The web app proxies /api/kontrakan/* using KONTRAKAN_API_URL + KONTRAKAN_INTERNAL_SECRET;
# it calls the invoice service at INVOICE_API_URL for billing.
kontrakan:
	cd ../kontrakan/backend && go run ./cmd/kontrakan

# Go arisan service (127.0.0.1:8094) lives in its own repository
# (azmibasyir/arisan). The web app proxies /api/arisan/* using
# ARISAN_API_URL + ARISAN_INTERNAL_SECRET.
arisan:
	cd ../arisan && go run ./cmd/arisan-api

web:
	cd frontend && npm run dev

# Runs all five servers; Ctrl-C stops them together.
dev:
	@trap 'kill 0' EXIT INT TERM; \
	(cd backend && cargo run --bin my-notes-api) & \
	(cd ../invoice && go run ./cmd/invoice-api) & \
	(cd ../kontrakan/backend && go run ./cmd/kontrakan) & \
	(cd ../arisan && go run ./cmd/arisan-api) & \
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
	cd ../invoice && go test ./...
	cd ../kontrakan/backend && go test ./...
	cd ../arisan && go test ./...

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
