<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import AppFooter from '#lib/components/AppFooter.svelte';
	import HeaderControls from '#lib/components/HeaderControls.svelte';
	import LogoutButton from '#lib/components/LogoutButton.svelte';
	import { t } from '#lib/i18n.svelte';
	import type { AppVersion, SessionUser } from '#lib/types';
	import type { Snippet } from 'svelte';

	let { children }: { children: Snippet } = $props();

	let theme = $state<'light' | 'dark'>('light');

	const user = $derived(page.data.user as SessionUser | null);
	const version = $derived((page.data.version as AppVersion | null) ?? null);

	const nav = $derived([
		{ href: '/', label: t('navNotes'), active: false },
		{ href: '/arisan', label: t('navArisan'), active: false },
		{ href: '/vault', label: t('navVault'), active: false },
		{ href: '/chat', label: t('navChat'), active: false },
		{ href: '/ai', label: t('navAi'), active: false, ownerOnly: true },
		{ href: '/invoice', label: t('navInvoice'), active: true },
		{ href: '/invoice/deleted', label: t('navDeleted'), active: false, sub: true },
		{ href: '/customers', label: t('navCustomers'), active: false },
		{ href: '/issuer', label: t('navIssuer'), active: false },
		{ href: '/users', label: t('navUsers'), active: false, ownerOnly: true }
	]);

	async function logout() {
		try {
			await api.logout();
		} catch {
			// The session may already be gone; the login page is still the right place.
		}
		await goto('/login', { replaceState: true });
	}

	function toggleTheme() {
		theme = theme === 'dark' ? 'light' : 'dark';
		document.documentElement.classList.toggle('dark', theme === 'dark');
		try {
			localStorage.setItem('my-notes-theme', theme);
		} catch {
			// ignore
		}
	}

	$effect(() => {
		theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
	});
</script>

<div
	class="flex min-h-dvh bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100"
>
	<aside
		class="hidden w-64 shrink-0 flex-col border-r border-slate-200/70 bg-white/70 px-4 py-5 backdrop-blur-xl lg:flex dark:border-slate-800 dark:bg-slate-950/60"
	>
		<div class="flex items-center justify-between gap-2 px-1">
			<div class="flex items-center gap-2.5">
				<span
					class="grid size-10 place-items-center rounded-2xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-lg shadow-indigo-500/25"
				>
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="2"
						stroke-linecap="round"
						stroke-linejoin="round"
						class="size-5"
						aria-hidden="true"
					>
						<path d="M4 2v20l2-1 2 1 2-1 2 1 2-1 2 1 2-1 2 1V2l-2 1-2-1-2 1-2-1-2 1-2-1-2 1Z" />
						<path d="M16 8h-6a2 2 0 1 0 0 4h4a2 2 0 1 1 0 4H8M12 17.5v-11" />
					</svg>
				</span>
				<div>
					<p class="text-sm font-semibold tracking-tight">My Notes</p>
					<p class="text-[11px] text-slate-500 dark:text-slate-400">Invoice</p>
				</div>
			</div>
			<div class="flex items-center gap-1">
				<HeaderControls onLogout={logout} />
				<button
					type="button"
					onclick={toggleTheme}
					class="grid size-9 place-items-center rounded-xl text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
					aria-label={theme === 'dark' ? t('modeLight') : t('modeDark')}
				>
					☾ / ☀
				</button>
			</div>
		</div>

		<nav class="mt-6 space-y-1" aria-label={t('navNavigation')}>
			{#each nav as item (item.href)}
				{#if !item.ownerOnly || user?.isOwner}
					<a
						href={item.href}
						class="flex items-center gap-2.5 rounded-xl px-3 py-2 text-sm font-medium transition {item.sub ? 'pl-7 text-xs' : ''} {item.active
							? 'bg-indigo-50 text-indigo-700 dark:bg-indigo-500/10 dark:text-indigo-300'
							: 'text-slate-600 hover:bg-slate-100/80 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800/60 dark:hover:text-slate-100'}"
						aria-current={item.active ? 'page' : undefined}
					>
						{item.label}
					</a>
				{/if}
			{/each}
		</nav>

		<div
			class="mt-auto flex items-center justify-between gap-2 border-t border-slate-200/70 pt-4 dark:border-slate-800"
		>
			<div class="min-w-0">
				{#if user}
					<p class="truncate text-xs font-medium">{user.displayName || user.username}</p>
				{/if}
			</div>
		</div>
	</aside>

	<main class="min-w-0 flex-1">
		<div class="flex items-center justify-between gap-2 border-b border-slate-200/70 bg-white/70 px-4 py-2 backdrop-blur-xl lg:hidden dark:border-slate-800 dark:bg-slate-950/60">
			<a href="/invoice" class="text-sm font-semibold">{t('navInvoice')}</a>
			<HeaderControls onLogout={logout} />
		</div>
		{@render children()}
		<AppFooter {version} />
	</main>
</div>
