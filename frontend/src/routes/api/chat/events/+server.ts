import { API_URL as CONFIGURED_API_URL } from '$app/env/private';
import { json, type RequestHandler } from '@sveltejs/kit';

const API_URL = CONFIGURED_API_URL.replace(/\/+$/, '');

/**
 * Dedicated proxy for the chat SSE stream.
 *
 * The generic `/api/[...path]` proxy buffers JSON and gives every upstream
 * request a 15 second deadline, which would kill a long-lived stream. This
 * route forwards the body untouched and aborts upstream when the browser
 * disconnects.
 */
export const GET: RequestHandler = async ({ request, getClientAddress, fetch }) => {
	const headers = new Headers({ accept: 'text/event-stream' });
	const cookie = request.headers.get('cookie');
	if (cookie) headers.set('cookie', cookie);

	let clientAddress = '';
	try {
		clientAddress = getClientAddress();
	} catch {
		// Platform without client address support; the API falls back to a
		// shared bucket.
	}
	if (clientAddress) headers.set('x-forwarded-for', clientAddress);

	const controller = new AbortController();
	const abort = () => controller.abort();
	request.signal.addEventListener('abort', abort, { once: true });

	let upstream: Response;
	try {
		upstream = await fetch(`${API_URL}/api/chat/events`, {
			method: 'GET',
			headers,
			signal: controller.signal
		});
	} catch {
		request.signal.removeEventListener('abort', abort);
		return json({ error: 'Tidak dapat terhubung ke server API.' }, { status: 502 });
	}

	// Errors and auth failures are small JSON bodies; hand them back as-is.
	if (!upstream.ok || !upstream.body) {
		request.signal.removeEventListener('abort', abort);
		const body = await upstream.text();
		return new Response(body, {
			status: upstream.status,
			headers: { 'content-type': upstream.headers.get('content-type') ?? 'application/json' }
		});
	}

	return new Response(upstream.body, {
		status: 200,
		headers: {
			'content-type': 'text/event-stream; charset=utf-8',
			'cache-control': 'no-cache, no-transform',
			connection: 'keep-alive',
			'x-accel-buffering': 'no'
		}
	});
};
