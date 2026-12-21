import { API_URL, KONTRAKAN_API_URL, KONTRAKAN_INTERNAL_SECRET } from '$app/env/private';
import { json, type RequestHandler } from '@sveltejs/kit';

const RUST_URL = API_URL.replace(/\/+$/, '');
const KONTRAKAN_URL = KONTRAKAN_API_URL.replace(/\/+$/, '');

// Headers that describe the browser→SvelteKit hop and must not be forwarded.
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
 * Proxy for the Go kontrakan service (`kontrakan/backend`, /api/*).
 *
 * Identity stays with the Rust API: verify the session cookie with
 * `GET /api/auth/me`, then forward the session user id (UUID) as `X-User-Id`
 * plus `X-Internal-Auth`. The Go service is loopback-only and trusts nothing else.
 */
const proxy: RequestHandler = async ({ params, request, url }) => {
	const cookie = request.headers.get('cookie') ?? '';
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
	const user = (await me.json()) as { id?: string };
	if (!user.id || user.id.length > 64) {
		return json(
			{ error: { code: 'UNAUTHORIZED', message: 'Sesi tidak valid.' } },
			{ status: 401 }
		);
	}

	const path = params.path ?? '';
	const target = new URL(`${KONTRAKAN_URL}/api/${path}`);
	target.search = url.search;

	const headers = new Headers();
	for (const [key, value] of request.headers) {
		if (!REQUEST_SKIP.has(key.toLowerCase())) headers.set(key, value);
	}
	headers.set('x-user-id', user.id);
	if (KONTRAKAN_INTERNAL_SECRET) headers.set('x-internal-auth', KONTRAKAN_INTERNAL_SECRET);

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
			{ error: { code: 'UNAVAILABLE', message: 'Layanan kontrakan tidak dapat dihubungi.' } },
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
