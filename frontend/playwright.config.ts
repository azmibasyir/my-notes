import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';

// Dedicated ports and database so an E2E run never touches the dev servers or
// the real data directory. Both directories are ignored by git.
const frontendDir = fileURLToPath(new URL('.', import.meta.url));
const dataDir = fileURLToPath(new URL('./.e2e', import.meta.url));

const API_PORT = 8091;
const WEB_PORT = 5174;
const FAKE_AI_PORT = Number(process.env.PW_FAKE_AI_PORT) || 8093;
const INVOICE_PORT = 8094;
const INVOICE_SECRET = 'e2e-invoice-internal-secret';
const KONTRAKAN_PORT = Number(process.env.PW_KONTRAKAN_PORT) || 8095;
const KONTRAKAN_SECRET = 'e2e-kontrakan-internal-secret';
// Invoice lives in its own repository (sibling checkout `../invoice`). When it
// is not present (e.g. a CI runner that only checked out my-notes), its
// webServer and E2E spec are skipped instead of failing the run.
const INVOICE_DIR =
	process.env.INVOICE_DIR ?? fileURLToPath(new URL('../../invoice', import.meta.url));
const INVOICE_AVAILABLE = existsSync(INVOICE_DIR);
if (!INVOICE_AVAILABLE) {
	process.env.E2E_INVOICE = '0';
}
// Kontrakan lives in its own repository (sibling checkout `../kontrakan`). When
// it is not present (e.g. on a CI runner that only checked out my-notes), its
// webServer and E2E spec are skipped instead of failing the run.
const KONTRAKAN_DIR =
	process.env.KONTRAKAN_BACKEND_DIR ??
	fileURLToPath(new URL('../../kontrakan/backend', import.meta.url));
const KONTRAKAN_AVAILABLE = existsSync(KONTRAKAN_DIR);
if (!KONTRAKAN_AVAILABLE) {
	process.env.E2E_KONTRAKAN = '0';
}
const apiUrl = `http://127.0.0.1:${API_PORT}`;
const invoiceUrl = `http://127.0.0.1:${INVOICE_PORT}`;
const kontrakanUrl = `http://127.0.0.1:${KONTRAKAN_PORT}`;
const webUrl = `http://127.0.0.1:${WEB_PORT}`;

// The fake provider speaks the OpenAI streaming protocol, so AI E2E runs never
// need network access, API keys, or real provider spend.
const aiProviders = JSON.stringify([
	{
		id: 'fake',
		label: 'Fake Provider',
		protocol: 'openai',
		baseUrl: `http://127.0.0.1:${FAKE_AI_PORT}/v1`,
		apiKey: 'e2e-fake-key',
		model: 'fake-model',
		enabled: true,
		pricing: { inputPerMillion: 1, outputPerMillion: 2, currency: 'USD' }
	}
]);

export default defineConfig({
	testDir: './e2e',
	// The stub API keeps one SQLite database, so shard-free serial runs keep the
	// tests deterministic. Individual specs are still self-contained.
	fullyParallel: false,
	workers: 1,
	forbidOnly: Boolean(process.env.CI),
	retries: process.env.CI ? 2 : 0,
	reporter: [['list'], ['html', { open: 'never' }]],
	use: {
		baseURL: webUrl,
		trace: 'retain-on-failure',
		screenshot: 'only-on-failure',
		video: 'retain-on-failure'
	},
	projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
	webServer: [
		{
			command: 'node e2e/fake-ai-provider.mjs',
			cwd: frontendDir,
			url: `http://127.0.0.1:${FAKE_AI_PORT}/health`,
			reuseExistingServer: false,
			timeout: 30_000,
			env: { FAKE_AI_PORT: String(FAKE_AI_PORT) }
		},
		{
			command: 'cargo run --bin my-notes-api',
			cwd: fileURLToPath(new URL('../backend', import.meta.url)),
			url: `${apiUrl}/api/health`,
			reuseExistingServer: false,
			timeout: 180_000,
			env: {
				HTTP_ADDR: `127.0.0.1:${API_PORT}`,
				DATABASE_URL: `sqlite://${dataDir}/e2e.db`,
				VAULT_KEY_FILE: `${dataDir}/vault.key`,
				AUTH_USERNAME: 'e2e-owner',
				AUTH_PASSWORD: 'e2e-owner-password',
				CORS_ALLOWED_ORIGINS: webUrl,
				LOG_LEVEL: 'warn',
				COOKIE_SECURE: 'false',
				AI_ENABLED: 'true',
				AI_PROVIDERS: aiProviders,
				AI_RPM_PER_USER: '60',
				AI_DAILY_REQUESTS_PER_USER: '100'
			}
		},
		...(INVOICE_AVAILABLE
			? [
					{
						// Go invoice service: separate SQLite file, bound to loopback. Built
						// once before the servers start, then run as a binary so startup is
						// fast and independent of the Go toolchain cache location.
						command: `sh -c 'go build -o ${dataDir}/invoice-api ./cmd/invoice-api && INVOICE_ADDR=127.0.0.1:${INVOICE_PORT} INVOICE_DB=${dataDir}/invoice.db INVOICE_INTERNAL_SECRET=${INVOICE_SECRET} ${dataDir}/invoice-api'`,
						cwd: INVOICE_DIR,
						url: `${invoiceUrl}/healthz`,
						reuseExistingServer: false,
						timeout: 120_000
					}
				]
			: []),
		...(KONTRAKAN_AVAILABLE
			? [
					{
						// Go kontrakan service: own SQLite file; calls the invoice service
						// above for billing (same user id + INVOICE_INTERNAL_SECRET).
						command: `sh -c 'go build -o ${dataDir}/kontrakan ./cmd/kontrakan && KONTRAKAN_ADDR=127.0.0.1:${KONTRAKAN_PORT} KONTRAKAN_DB=${dataDir}/kontrakan.db KONTRAKAN_INTERNAL_SECRET=${KONTRAKAN_SECRET} INVOICE_API_URL=${invoiceUrl} INVOICE_INTERNAL_SECRET=${INVOICE_SECRET} ${dataDir}/kontrakan'`,
						cwd: KONTRAKAN_DIR,
						url: `${kontrakanUrl}/healthz`,
						reuseExistingServer: false,
						timeout: 120_000
					}
				]
			: []),
		{
			// Vite 8 locks one dev process per project; E2E runs beside a dev
			// server on another port, so bypass the lock explicitly.
			command: `npx vite dev --host 127.0.0.1 --port ${WEB_PORT} --strictPort --bypass-lock`,
			cwd: frontendDir,
			url: `${webUrl}/login`,
			reuseExistingServer: false,
			timeout: 120_000,
			env: {
				API_URL: apiUrl,
				INVOICE_API_URL: invoiceUrl,
				INVOICE_INTERNAL_SECRET: INVOICE_SECRET,
				KONTRAKAN_API_URL: kontrakanUrl,
				KONTRAKAN_INTERNAL_SECRET: KONTRAKAN_SECRET
			}
		}
	]
});
