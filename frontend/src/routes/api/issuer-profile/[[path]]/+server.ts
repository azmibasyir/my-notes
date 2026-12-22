import { API_URL, INVOICE_API_URL, INVOICE_INTERNAL_SECRET } from '$app/env/private';
import { json, type RequestHandler } from '@sveltejs/kit';

const RUST_URL = API_URL.replace(/\/+$/, '');
const INVOICE_URL = INVOICE_API_URL.replace(/\/+$/, '');

// Request headers that describe the browser→SvelteKit hop and must not be
// forwarded verbatim to the invoice service.
const REQUEST_SKIP = new Set([
	'connection',
	'keep-alive',
	'proxy-authenticate',
	'proxy-authorization',
	'te',
	'trailer',
	'transfer-encoding',
	'upgrade',
	'host',
	'content-length',
	'accept-encoding',
	'x-forwarded-for',
	'x-real-ip',
	'cf-connecting-ip',
	'forwarded',
	'cookie',
	'x-internal-auth',
	'x-user-id'
]);

const RESPONSE_SKIP = new Set(['content-encoding', 'content-length', 'transfer-encoding', 'connection']);

/**
 * Proxy for the Go invoice service issuer profile (separate repo azmibasyir/invoice, /api/issuer-profile).
 *
 * The Rust API remains the single source of identity: the session cookie is
 * verified with `GET /api/auth/me`, then the session user id (UUID) is forwarded
 * as `X-User-Id` together with the shared `X-Internal-Auth` secret. The Go
 * service is bound to loopback and trusts nothing else.
 */
const proxy: RequestHandler = async ({ params, request, url }) => {
	const cookie = request.headers.get('cookie') ?? '';
	// Use the global fetch here: SvelteKit's server `fetch` resolves relative
	// URLs against the incoming page request, which goes through the generic
	// `/api/*` proxy and back to Rust anyway — call Rust directly instead.
	let me: Response;
	try {
		me = await globalThis.fetch(`${RUST_URL}/api/auth/me`, {
			headers: cookie ? { cookie } : undefined,
			signal: AbortSignal.timeout(10_000)
		});
	} catch {
		return json(
			{ error: { code: 'UNAVAILABLE', message: 'Tidak dapat memeriksa sesi.' } },
			{ status: 502 }
		);
	}
	if (me.status === 401 || me.status === 403) {
		return json(
			{ error: { code: 'UNAUTHORIZED', message: 'Sesi tidak valid. Silakan masuk kembali.' } },
			{ status: 401 }
		);
	}
	if (!me.ok) {
		return json(
			{ error: { code: 'INTERNAL', message: 'Tidak dapat memeriksa sesi.' } },
			{ status: 502 }
		);
	}
	// Rust SessionUser.id is a UUID string; the invoice service stores it as an
	// opaque owner id, so forward it unchanged.
	const user = (await me.json()) as { id?: string };
	if (!user.id || user.id.length > 64) {
		return json(
			{ error: { code: 'UNAUTHORIZED', message: 'Sesi tidak valid.' } },
			{ status: 401 }
		);
	}

	const path = params.path ?? '';
	const target = new URL(`${INVOICE_URL}/api/issuer-profile${path ? `/${path}` : ''}`);
	target.search = url.search;

	const headers = new Headers();
	for (const [key, value] of request.headers) {
		if (!REQUEST_SKIP.has(key.toLowerCase())) headers.set(key, value);
	}
	headers.set('x-user-id', user.id);
	if (INVOICE_INTERNAL_SECRET) headers.set('x-internal-auth', INVOICE_INTERNAL_SECRET);
	// The Go service never receives the browser session cookie.
	// Idempotency-Key and Content-Type pass through untouched above.

	const method = request.method.toUpperCase();
	const hasBody = method !== 'GET' && method !== 'HEAD';

	let upstream: Response;
	try {
		upstream = await globalThis.fetch(target, {
			method,
			headers,
			body: hasBody ? await request.arrayBuffer() : undefined,
			redirect: 'manual',
			signal: AbortSignal.timeout(15_000)
		});
	} catch {
		return json(
			{ error: { code: 'UNAVAILABLE', message: 'Layanan invoice tidak dapat dihubungi.' } },
			{ status: 502 }
		);
	}

	const responseHeaders = new Headers();
	for (const [key, value] of upstream.headers) {
		if (!RESPONSE_SKIP.has(key.toLowerCase())) responseHeaders.set(key, value);
	}
	return new Response(upstream.body, {
		status: upstream.status,
		statusText: upstream.statusText,
		headers: responseHeaders
	});
};

export const GET = proxy;
export const POST = proxy;
export const PUT = proxy;
export const PATCH = proxy;
export const DELETE = proxy;
export const OPTIONS = proxy;
export const HEAD = proxy;
