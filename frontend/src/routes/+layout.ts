import { redirect } from '@sveltejs/kit';
import type { AppVersion, SessionUser } from '#lib/types';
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

async function fetchVersion(fetchFn: typeof fetch): Promise<AppVersion | null> {
	try {
		const response = await fetchFn('/api/version');
		if (!response.ok) return null;
		const data = (await response.json()) as Partial<AppVersion>;
		if (typeof data.version !== 'string') return null;
		return {
			version: data.version,
			commit: typeof data.commit === 'string' ? data.commit : 'unknown',
			commitDate: typeof data.commitDate === 'string' ? data.commitDate : null
		};
	} catch {
		return null;
	}
}

// Client-side guard. The API enforces the same rule, so this only decides
// which screen to show, never whether data is exposed.
export const load: LayoutLoad = async ({ url, fetch }) => {
	const isLoginPage = url.pathname === '/login';
	// Guest view of a shared bill split: public page, no login required.
	const isPublicShare = url.pathname.startsWith('/bagi/');
	const [response, version] = await Promise.all([fetch('/api/auth/me'), fetchVersion(fetch)]);

	if (isLoginPage) {
		if (response.ok) redirect(307, safeNext(url.searchParams.get('next')));
		return { user: null, version };
	}

	if (isPublicShare) {
		return { user: response.ok ? ((await response.json()) as SessionUser) : null, version };
	}

	if (!response.ok) {
		const next = safeNext(url.pathname + url.search);
		redirect(307, `/login?next=${encodeURIComponent(next)}`);
	}

	const user = (await response.json()) as SessionUser;

	// Account management and the AI assistant are owner-only; a non-owner sees
	// the normal app.
	if (!user.isOwner && (url.pathname === '/users' || url.pathname.startsWith('/users/'))) {
		redirect(307, '/');
	}
	if (!user.isOwner && (url.pathname === '/ai' || url.pathname.startsWith('/ai/'))) {
		redirect(307, '/');
	}

	return { user, version };
};
