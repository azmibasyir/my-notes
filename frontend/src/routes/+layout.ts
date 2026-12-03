import { redirect } from '@sveltejs/kit';
import type { LayoutLoad } from './$types';

// Notes are loaded from the browser against the Rust API, so there is nothing
// useful to server-render.
export const ssr = false;
export const prerender = false;

/** Only allow same-site paths as post-login destinations. */
function safeNext(raw: string | null): string {
	if (!raw || !raw.startsWith('/') || raw.startsWith('//')) return '/';
	return raw;
}

// Client-side guard. The API enforces the same rule, so this only decides
// which screen to show, never whether data is exposed.
export const load: LayoutLoad = async ({ url, fetch }) => {
	const isLoginPage = url.pathname === '/login';
	const response = await fetch('/api/auth/me');

	if (isLoginPage) {
		if (response.ok) redirect(307, safeNext(url.searchParams.get('next')));
		return {};
	}

	if (response.status === 401) {
		const next = safeNext(url.pathname + url.search);
		redirect(307, `/login?next=${encodeURIComponent(next)}`);
	}

	return {};
};
