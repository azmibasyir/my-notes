import { defineEnvVars } from '@sveltejs/kit/env';

// SvelteKit 3's typed env layer. API_URL stays server-side: the browser calls
// the same-origin /api/* proxy, never the Rust API directly.
export const variables = defineEnvVars({
	API_URL: {
		public: false,
		static: false,
		schema: (value) => value ?? 'http://127.0.0.1:8090'
	}
});
