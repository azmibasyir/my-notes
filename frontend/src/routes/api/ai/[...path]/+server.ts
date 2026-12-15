import { API_URL as CONFIGURED_API_URL } from '$app/env/private';
import { json, type RequestHandler } from '@sveltejs/kit';

const API_URL = CONFIGURED_API_URL.replace(/\/+$/, '');

// Hop-by-hop headers are managed by the proxy, and client address headers are
// replaced below so a browser cannot spoof its own rate-limit key.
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
	'forwarded'
]);

const RESPONSE_SKIP = new Set([
	'content-encoding',
	'content-length',
	'transfer-encoding',
	'connection'
]);

/**
 * Dedicated proxy for the AI endpoints.
 *
 * Message POSTs answer with an SSE stream that can outlive the generic
 * proxy's 15 second deadline, so nothing here is time-limited. The upstream
 * request is aborted when the browser goes away, which also cancels the
 * provider call in the API.
 */
const proxy: RequestHandler = async ({ params, request, url, getClientAddress, fetch }) => {
	const path = params.path ?? '';
	const target = new URL(`${API_URL}/api/ai/${path}`);
	target.search = url.search;

	const headers = new Headers();
	for (const [key, value] of request.headers) {
		if (!REQUEST_SKIP.has(key.toLowerCase())) headers.set(key, value);
	}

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

	const controller = new AbortController();
	const abort = () => controller.abort();
	request.signal.addEventListener('abort', abort, { once: true });

	let upstream: Response;
	try {
		upstream = await fetch(target, {
			method,
			headers,
			body: hasBody ? await request.arrayBuffer() : undefined,
			redirect: 'manual',
			signal: controller.signal
		});
	} catch {
		request.signal.removeEventListener('abort', abort);
		return json({ error: 'Tidak dapat terhubung ke server API.' }, { status: 502 });
	}

	const responseHeaders = new Headers();
	for (const [key, value] of upstream.headers) {
		if (!RESPONSE_SKIP.has(key.toLowerCase())) responseHeaders.set(key, value);
	}

	const contentType = upstream.headers.get('content-type') ?? '';
	if (contentType.startsWith('text/event-stream')) {
		responseHeaders.set('content-type', 'text/event-stream; charset=utf-8');
		responseHeaders.set('cache-control', 'no-cache, no-transform');
		responseHeaders.set('connection', 'keep-alive');
		responseHeaders.set('x-accel-buffering', 'no');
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
