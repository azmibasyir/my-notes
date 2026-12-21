import { API_URL as CONFIGURED_API_URL } from '$app/env/private';
import { json, type RequestHandler } from '@sveltejs/kit';

const API_URL = CONFIGURED_API_URL.replace(/\/+$/, '');

// Headers the proxy handles itself (or that must not be forwarded verbatim).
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
	// Client address headers are dropped and replaced with a value derived
	// from the socket/adapter, so a browser cannot spoof its rate-limit key.
	'x-forwarded-for',
	'x-real-ip',
	'cf-connecting-ip',
	'forwarded'
]);

const RESPONSE_SKIP = new Set([
	'content-encoding',
	'content-length',
	'transfer-encoding',
	'connection',
	'set-cookie'
]);

/** Headers merges multiple Set-Cookie values, so read them individually. */
function setCookies(headers: Headers): string[] {
	const getSetCookie = (headers as Headers & { getSetCookie?: () => string[] }).getSetCookie;
	if (typeof getSetCookie === 'function') return getSetCookie.call(headers);

	const single = headers.get('set-cookie');
	return single ? [single] : [];
}

const proxy: RequestHandler = async ({ params, request, url, getClientAddress }) => {
	const path = params.path ?? '';
	const target = new URL(`${API_URL}/api/${path}`);
	target.search = url.search;

	const headers = new Headers();
	for (const [key, value] of request.headers) {
		if (!REQUEST_SKIP.has(key.toLowerCase())) headers.set(key, value);
	}

	// The API throttles logins per client address. adapter-node resolves
	// getClientAddress() from ADDRESS_HEADER when set, so behind Nginx or a
	// Cloudflare Tunnel it is the real client, not the proxy.
	let clientAddress = '';
	try {
		clientAddress = getClientAddress();
	} catch {
		// Platform without client address support; the API falls back to a
		// shared bucket.
	}
	if (clientAddress) headers.set('x-forwarded-for', clientAddress);

	const method = request.method.toUpperCase();
	const hasBody = method !== 'GET' && method !== 'HEAD';

	// Receipt OCR/parse can take up to OCR_TIMEOUT_SECONDS (45s default), so
	// those routes get a longer proxy deadline than the 15s API default.
	const isOcrPath =
		path.startsWith('billsplit/ocr/image') || path.startsWith('billsplit/receipt/parse');
	let upstream: Response;
	try {
		upstream = await fetch(target, {
			method,
			headers,
			body: hasBody ? await request.arrayBuffer() : undefined,
			redirect: 'manual',
			signal: AbortSignal.timeout(isOcrPath ? 60_000 : 15_000)
		});
	} catch {
		return json({ error: 'Tidak dapat terhubung ke server API.' }, { status: 502 });
	}

	const responseHeaders = new Headers();
	for (const [key, value] of upstream.headers) {
		if (!RESPONSE_SKIP.has(key.toLowerCase())) responseHeaders.set(key, value);
	}
	for (const cookie of setCookies(upstream.headers)) {
		responseHeaders.append('set-cookie', cookie);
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
