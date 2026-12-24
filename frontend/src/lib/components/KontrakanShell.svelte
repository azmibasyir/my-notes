<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import AppFooter from '#lib/components/AppFooter.svelte';
	import HeaderControls from '#lib/components/HeaderControls.svelte';
	import LogoutButton from '#lib/components/LogoutButton.svelte';
	import { t } from '#lib/i18n.svelte';
	import type { Snippet } from 'svelte';
	import type { SessionUser } from '#lib/types';

	async function logout() {
		try {
			await api.logout();
		} catch {
			// The session may already be gone; the login page is still the right place.
		}
		await goto('/login', { replaceState: true });
	}

	let { children, title = 'Kontrakan' }: { children: Snippet; title?: string } = $props();

	const user = $derived(page.data.user as SessionUser | null);
	const path = $derived(page.url.pathname);

	const tabs = $derived([
		{ href: '/kontrakan', label: t('kontrakanDashboard') },
		{ href: '/kontrakan/rooms', label: t('kontrakanRooms') },
		{ href: '/kontrakan/tenants', label: t('kontrakanTenants') },
		{ href: '/kontrakan/contracts', label: t('kontrakanContracts') },
		{ href: '/kontrakan/expenses', label: t('kontrakanExpenses') },
		{ href: '/kontrakan/reports', label: t('kontrakanReports') }
	]);
</script>

<div class="min-h-dvh bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
	<header class="border-b border-slate-200/70 bg-white/70 backdrop-blur-xl dark:border-slate-800 dark:bg-slate-950/60">
		<div class="mx-auto flex w-full max-w-6xl flex-wrap items-center gap-3 px-4 py-3">
			<a href="/" class="text-sm text-slate-500 hover:text-slate-900 dark:text-slate-400 dark:hover:text-slate-100">← Catatan</a>
			<h1 class="text-base font-bold tracking-tight">{title}</h1>
			<nav class="ml-auto flex flex-wrap items-center gap-1" aria-label="Menu kontrakan">
				{#each tabs as tab (tab.href)}
					<a
						href={tab.href}
						class="rounded-lg px-2.5 py-1.5 text-sm font-medium transition {path === tab.href
							? 'bg-indigo-50 text-indigo-700 dark:bg-indigo-500/10 dark:text-indigo-300'
							: 'text-slate-600 hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100'}"
					>
						{tab.label}
					</a>
				{/each}
			</nav>
			<HeaderControls onLogout={logout} />
		</div>
	</header>
	<main class="mx-auto w-full max-w-6xl p-4 sm:p-6">
		{@render children()}
		<AppFooter version={(page.data.version as import('#lib/types').AppVersion | null) ?? null} />
	</main>
</div>
