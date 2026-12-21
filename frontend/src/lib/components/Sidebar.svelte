<script lang="ts">
	import { onMount } from 'svelte';
	import * as api from '#lib/api';
	import AppVersionBadge from '#lib/components/AppVersionBadge.svelte';
	import type { AppVersion, Stats, ViewKey } from '#lib/types';

	let {
		view,
		activeTag,
		stats,
		theme,
		isOwner,
		permissions,
		version,
		onSelectView,
		onSelectTag,
		onNew,
		onToggleTheme,
		onLogout
	}: {
		view: ViewKey;
		activeTag: string | null;
		stats: Stats;
		theme: 'light' | 'dark';
		isOwner: boolean;
		permissions: string[];
		version: AppVersion | null;
		onSelectView: (view: ViewKey) => void;
		onSelectTag: (tag: string | null) => void;
		onNew: () => void;
		onToggleTheme: () => void;
		onLogout: () => void;
	} = $props();

	const can = (permission: string) => isOwner || permissions.includes(permission);

	const navItems: { key: ViewKey; label: string; count: number }[] = $derived([
		{ key: 'all', label: 'Semua catatan', count: stats.total },
		{ key: 'pinned', label: 'Disematkan', count: stats.pinned },
		{ key: 'archived', label: 'Arsip', count: stats.archived }
	]);

	const activeItem =
		'bg-indigo-50 text-indigo-700 dark:bg-indigo-500/10 dark:text-indigo-300';
	const idleItem =
		'text-slate-600 hover:bg-slate-100/80 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800/60 dark:hover:text-slate-100';

	let reminderCount = $state(0);

	onMount(() => {
		if (!isOwner) return;
		void api
			.getAiNotifications()
			.then((reminders) => {
				reminderCount = reminders.length;
			})
			.catch(() => {
				// AI is optional; a disabled or misconfigured assistant must not break the sidebar.
			});
	});
</script>

<aside
	class="hidden w-72 shrink-0 flex-col border-r border-slate-200/70 bg-white/70 px-4 py-5 backdrop-blur-xl lg:flex dark:border-slate-800 dark:bg-slate-950/60"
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
					<path d="M4 4h11a3 3 0 0 1 3 3v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z" />
					<path d="M18 20a2 2 0 0 0 2-2V7" />
					<path d="M8 8h6M8 12h6M8 16h4" />
				</svg>
			</span>
			<div>
				<p class="text-sm font-semibold tracking-tight">My Notes</p>
				<p class="text-[11px] text-slate-500 dark:text-slate-400">Catatan pribadi</p>
			</div>
		</div>

		<button
			type="button"
			onclick={onToggleTheme}
			class="grid size-9 place-items-center rounded-xl text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
			aria-label={theme === 'dark' ? 'Aktifkan mode terang' : 'Aktifkan mode gelap'}
		>
			{#if theme === 'dark'}
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-4.5"
					aria-hidden="true"
				>
					<circle cx="12" cy="12" r="4" />
					<path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41" />
				</svg>
			{:else}
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-4.5"
					aria-hidden="true"
				>
					<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z" />
				</svg>
			{/if}
		</button>
	</div>

	<button
		type="button"
		onclick={onNew}
		class="mt-6 flex items-center justify-center gap-2 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2.5 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 active:scale-[0.99]"
	>
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="2.2"
			stroke-linecap="round"
			class="size-4"
			aria-hidden="true"
		>
			<path d="M12 5v14M5 12h14" />
		</svg>
		Catatan baru
	</button>

	{#if can('arisan')}
	<a
		href="/arisan"
		class="mt-2 flex items-center justify-center gap-2 rounded-xl border border-slate-200 bg-white px-4 py-2 text-sm font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
	>
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="1.9"
			stroke-linecap="round"
			stroke-linejoin="round"
			class="size-4"
			aria-hidden="true"
		>
			<rect width="18" height="18" x="3" y="3" rx="2" />
			<circle cx="8.5" cy="8.5" r="1" fill="currentColor" stroke="none" />
			<circle cx="15.5" cy="8.5" r="1" fill="currentColor" stroke="none" />
			<circle cx="12" cy="12" r="1" fill="currentColor" stroke="none" />
			<circle cx="8.5" cy="15.5" r="1" fill="currentColor" stroke="none" />
			<circle cx="15.5" cy="15.5" r="1" fill="currentColor" stroke="none" />
		</svg>
		Arisan
	</a>
	{/if}


	{#if can('invoice')}
	<a
		href="/invoice"
		class="mt-2 flex items-center justify-center gap-2 rounded-xl border border-slate-200 bg-white px-4 py-2 text-sm font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
	>
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="1.9"
			stroke-linecap="round"
			stroke-linejoin="round"
			class="size-4"
			aria-hidden="true"
		>
			<path d="M4 2v20l2-1 2 1 2-1 2 1 2-1 2 1 2-1 2 1V2l-2 1-2-1-2 1-2-1-2 1-2-1-2 1Z" />
			<path d="M16 8h-6a2 2 0 1 0 0 4h4a2 2 0 1 1 0 4H8M12 17.5v-11" />
		</svg>
		Invoice
	</a>
	{/if}


	{#if can('billsplit')}
	<a
		href="/billsplit"
		class="mt-2 flex items-center justify-center gap-2 rounded-xl border border-slate-200 bg-white px-4 py-2 text-sm font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
	>
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="1.9"
			stroke-linecap="round"
			stroke-linejoin="round"
			class="size-4"
			aria-hidden="true"
		>
			<path d="M3 5h18l-7 8v6l-4 2v-8Z" />
		</svg>
		BagiBill
	</a>
	{/if}


	{#if can('kontrakan')}
	<a
		href="/kontrakan"
		class="mt-2 flex items-center justify-center gap-2 rounded-xl border border-slate-200 bg-white px-4 py-2 text-sm font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
	>
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="1.9"
			stroke-linecap="round"
			stroke-linejoin="round"
			class="size-4"
			aria-hidden="true"
		>
			<path d="M3 10.5 12 3l9 7.5" />
			<path d="M5 9.5V21h14V9.5" />
			<path d="M9 21v-6h6v6" />
		</svg>
		Kontrakan
	</a>
	{/if}


	{#if can('vault')}
	<a
		href="/vault"
		class="mt-2 flex items-center justify-center gap-2 rounded-xl border border-slate-200 bg-white px-4 py-2 text-sm font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
	>
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="1.9"
			stroke-linecap="round"
			stroke-linejoin="round"
			class="size-4"
			aria-hidden="true"
		>
			<rect width="18" height="11" x="3" y="11" rx="2" />
			<path d="M7 11V7a5 5 0 0 1 10 0v4" />
			<path d="M12 15v3" />
		</svg>
		Brankas
	</a>
	{/if}


	{#if can('chat')}
	<a
		href="/chat"
		class="mt-2 flex items-center justify-center gap-2 rounded-xl border border-slate-200 bg-white px-4 py-2 text-sm font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
	>
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="1.9"
			stroke-linecap="round"
			stroke-linejoin="round"
			class="size-4"
			aria-hidden="true"
		>
			<path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2Z" />
			<path d="M8 9h8M8 13h5" />
		</svg>
		Chat
	</a>
	{/if}


	{#if isOwner}
		<a
			href="/ai"
		class="mt-2 flex items-center justify-center gap-2 rounded-xl border border-slate-200 bg-white px-4 py-2 text-sm font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
	>
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="1.9"
			stroke-linecap="round"
			stroke-linejoin="round"
			class="size-4"
			aria-hidden="true"
		>
			<path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M18.4 5.6l-2.1 2.1M7.7 16.3l-2.1 2.1" />
			<circle cx="12" cy="12" r="3" />
		</svg>
		Asisten AI
		{#if reminderCount > 0}
			<span
				class="rounded-full bg-amber-500 px-1.5 text-[10px] font-semibold tabular-nums text-white"
				title={`${reminderCount} pengingat jatuh tempo`}
			>
				{reminderCount}
			</span>
		{/if}
		</a>
	{/if}

	{#if can('users')}
		<a
			href="/users"
			class="mt-2 flex items-center justify-center gap-2 rounded-xl border border-slate-200 bg-white px-4 py-2 text-sm font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
		>
			<svg
				xmlns="http://www.w3.org/2000/svg"
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="1.9"
				stroke-linecap="round"
				stroke-linejoin="round"
				class="size-4"
				aria-hidden="true"
			>
				<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
				<circle cx="9" cy="7" r="4" />
				<path d="M22 21v-2a4 4 0 0 0-3-3.87" />
				<path d="M16 3.13a4 4 0 0 1 0 7.75" />
			</svg>
			Kelola pengguna
		</a>
	{/if}

	<nav class="mt-6 space-y-1" aria-label="Filter catatan">
		{#each navItems as item (item.key)}
			<button
				type="button"
				onclick={() => onSelectView(item.key)}
				class="flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-sm font-medium transition {view ===
				item.key
					? activeItem
					: idleItem}"
				aria-current={view === item.key ? 'page' : undefined}
			>
				{#if item.key === 'all'}
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="1.9"
						stroke-linecap="round"
						stroke-linejoin="round"
						class="size-4"
						aria-hidden="true"
					>
						<path d="m12 3 9 5-9 5-9-5 9-5Z" />
						<path d="m3 13 9 5 9-5" />
					</svg>
				{:else if item.key === 'pinned'}
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="1.9"
						stroke-linecap="round"
						stroke-linejoin="round"
						class="size-4"
						aria-hidden="true"
					>
						<path d="M12 17v5" />
						<path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z" />
					</svg>
				{:else}
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="1.9"
						stroke-linecap="round"
						stroke-linejoin="round"
						class="size-4"
						aria-hidden="true"
					>
						<rect width="20" height="5" x="2" y="3" rx="1" />
						<path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8" />
						<path d="M10 12h4" />
					</svg>
				{/if}
				<span class="flex-1 text-left">{item.label}</span>
				<span class="text-[11px] font-normal tabular-nums text-slate-400">{item.count}</span>
			</button>
		{/each}
	</nav>

	<div class="mt-7 flex min-h-0 flex-1 flex-col">
		<div class="flex items-center justify-between px-2">
			<p class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">Label</p>
			{#if activeTag}
				<button
					type="button"
					onclick={() => onSelectTag(null)}
					class="text-[11px] font-medium text-indigo-500 hover:text-indigo-600"
				>
					Reset
				</button>
			{/if}
		</div>

		<div class="mt-2 -mx-2 min-h-0 flex-1 overflow-y-auto px-2">
			{#if stats.tags.length === 0}
				<p class="px-2 pt-1 text-xs leading-relaxed text-slate-400 dark:text-slate-600">
					Label muncul di sini setelah kamu menambahkan label pada catatan.
				</p>
			{:else}
				<div class="space-y-0.5">
					{#each stats.tags as tag (tag.name)}
						<button
							type="button"
							onclick={() => onSelectTag(tag.name)}
							class="flex w-full items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-left text-[13px] transition {activeTag ===
							tag.name
								? 'bg-indigo-50 font-medium text-indigo-700 dark:bg-indigo-500/10 dark:text-indigo-300'
								: 'text-slate-500 hover:bg-slate-100/80 hover:text-slate-800 dark:text-slate-400 dark:hover:bg-slate-800/60 dark:hover:text-slate-200'}"
						>
							<span class="truncate">#{tag.name}</span>
							<span class="ml-auto text-[11px] tabular-nums text-slate-400">{tag.count}</span>
						</button>
					{/each}
				</div>
			{/if}
		</div>
	</div>

	<div
		class="mt-4 flex items-center justify-between gap-2 border-t border-slate-200/70 pt-4 dark:border-slate-800"
	>
		<div class="min-w-0">
			<p class="text-[11px] leading-relaxed text-slate-400 dark:text-slate-600">
				Disimpan otomatis di server lokal.
			</p>
			<AppVersionBadge {version} class="mt-1" />
		</div>
		<button
			type="button"
			onclick={onLogout}
			class="flex shrink-0 items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
			title="Keluar akun"
		>
			<svg
				xmlns="http://www.w3.org/2000/svg"
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="2"
				stroke-linecap="round"
				stroke-linejoin="round"
				class="size-3.5"
				aria-hidden="true"
			>
				<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
				<path d="m16 17 5-5-5-5" />
				<path d="M21 12H9" />
			</svg>
			Keluar
		</button>
	</div>
</aside>
