import { defineEnvVars } from '@sveltejs/kit/env';

// SvelteKit 3's typed env layer. API_URL stays server-side: the browser calls
// the same-origin /api/* proxy, never the Rust API directly.
export const variables = defineEnvVars({
	API_URL: {
		public: false,
		static: false,
		schema: (value) => value ?? 'http://127.0.0.1:8090'
	},
	// Go invoice service (backend-go). The proxy derives X-User-Id from the
	// Rust session and signs it with INVOICE_INTERNAL_SECRET.
	INVOICE_API_URL: {
		public: false,
		static: false,
		schema: (value) => (value ?? 'http://127.0.0.1:8092').replace(/\/+$/, '')
	},
	INVOICE_INTERNAL_SECRET: {
		public: false,
		static: false,
		schema: (value) => value ?? ''
	},
	// Go kontrakan service (kontrakan/backend). Same trust model as invoices:
	// the proxy verifies the Rust session and forwards X-User-Id + X-Internal-Auth.
	KONTRAKAN_API_URL: {
		public: false,
		static: false,
		schema: (value) => (value ?? 'http://127.0.0.1:8093').replace(/\/+$/, '')
	},
	KONTRAKAN_INTERNAL_SECRET: {
		public: false,
		static: false,
		schema: (value) => value ?? ''
	}
});
