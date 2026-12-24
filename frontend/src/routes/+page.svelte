<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import NoteCard from '#lib/components/NoteCard.svelte';
	import NoteEditor from '#lib/components/NoteEditor.svelte';
	import AppFooter from '#lib/components/AppFooter.svelte';
	import HeaderControls from '#lib/components/HeaderControls.svelte';
	import Sidebar from '#lib/components/Sidebar.svelte';
	import * as api from '#lib/api';
	import { t, tf } from '#lib/i18n.svelte';
	import type { AppVersion, Note, NotePatch, Stats, ViewKey } from '#lib/types';

	const views = $derived<{ key: ViewKey; label: string }[]>([
		{ key: 'all', label: t('noteViewAll') },
		{ key: 'pinned', label: t('navPinned') },
		{ key: 'archived', label: t('navArchived') }
	]);

	const viewTitles = $derived<Record<ViewKey, string>>({
		all: t('navAllNotes'),
		pinned: t('navPinned'),
		archived: t('navArchived')
	});

	let notes = $state<Note[]>([]);
	let stats = $state<Stats>({ total: 0, pinned: 0, archived: 0, tags: [] });
	let view = $state<ViewKey>('all');
	let activeTag = $state<string | null>(null);
	let query = $state('');
	let loading = $state(true);
	let error = $state('');
	let editorOpen = $state(false);
	let editing = $state<Note | null>(null);
	let theme = $state<'light' | 'dark'>('light');
	let mobileMenuOpen = $state(false);

	const isOwner = $derived(page.data.user?.isOwner ?? false);
	const permissions = $derived(page.data.user?.permissions ?? []);
	const can = (permission: string) => isOwner || permissions.includes(permission);

	const mobileLinks = $derived([
		{ href: '/arisan', label: t('navArisan'), visible: true, icon: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" class="size-4" aria-hidden="true"><rect width="18" height="18" x="3" y="3" rx="2"/><circle cx="8.5" cy="8.5" r="1" fill="currentColor" stroke="none"/><circle cx="15.5" cy="8.5" r="1" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1" fill="currentColor" stroke="none"/><circle cx="8.5" cy="15.5" r="1" fill="currentColor" stroke="none"/><circle cx="15.5" cy="15.5" r="1" fill="currentColor" stroke="none"/></svg>' },
		{ href: '/vault', label: t('navVault'), visible: true, icon: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" class="size-4" aria-hidden="true"><rect width="18" height="11" x="3" y="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/><path d="M12 15v3"/></svg>' },
		{ href: '/chat', label: t('navChat'), visible: true, icon: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" class="size-4" aria-hidden="true"><path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2Z"/><path d="M8 9h8M8 13h5"/></svg>' },
		{ href: '/invoice', label: t('navInvoice'), visible: true, icon: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" class="size-4" aria-hidden="true"><path d="M4 2v20l2-1 2 1 2-1 2 1 2-1 2 1 2-1 2 1V2l-2 1-2-1-2 1-2-1-2 1-2-1-2 1Z"/><path d="M16 8h-6a2 2 0 1 0 0 4h4a2 2 0 1 1 0 4H8M12 17.5v-11"/></svg>' },
		{ href: '/billsplit', label: t('navBillsplit'), visible: true, icon: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" class="size-4" aria-hidden="true"><path d="M3 5h18l-7 8v6l-4 2v-8Z"/></svg>' },
		{ href: '/kontrakan', label: t('navKontrakan'), visible: true, icon: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" class="size-4" aria-hidden="true"><path d="M3 10.5 12 3l9 7.5"/><path d="M5 9.5V21h14V9.5"/><path d="M9 21v-6h6v6"/></svg>' },
		{ href: '/ai', label: t('navAi'), visible: isOwner, icon: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" class="size-4" aria-hidden="true"><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M18.4 5.6l-2.1 2.1M7.7 16.3l-2.1 2.1"/><circle cx="12" cy="12" r="3"/></svg>' },
		{ href: '/users', label: t('navUsers'), visible: can('users'), icon: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" class="size-4" aria-hidden="true"><path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/></svg>' }
	]);

	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	let loadToken = 0;

	const emptyTitle = $derived(
		query.trim()
			? t('notesEmptySearch')
			: activeTag
				? t('notesEmptyTag')
				: view === 'archived'
					? t('notesEmptyArchived')
					: view === 'pinned'
						? t('notesEmptyPinned')
						: t('notesEmpty')
	);

	const emptyBody = $derived(
		query.trim()
			? tf('notesEmptySearchBody', { q: query.trim() })
			: t('notesEmptyBody')
	);

	onMount(() => {
		theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
		void refresh();

		return () => clearTimeout(searchTimer);
	});

	function onKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && mobileMenuOpen) mobileMenuOpen = false;
	}

	async function refresh(silent = false) {
		const token = ++loadToken;
		if (!silent) {
			loading = true;
			error = '';
		}

		try {
			const [list, nextStats] = await Promise.all([
				api.listNotes({
					q: query.trim(),
					tag: activeTag,
					archived: view === 'archived',
					pinned: view === 'pinned'
				}),
				api.getStats()
			]);

			if (token !== loadToken) return;

			notes = list;
			stats = nextStats;

			// The active label may have vanished with the note that carried it.
			if (activeTag && !nextStats.tags.some((tag) => tag.name === activeTag)) {
				activeTag = null;
				await refresh(silent);
			}
		} catch (err) {
			if (token !== loadToken) return;
			if (err instanceof api.UnauthorizedError) {
				const next = window.location.pathname + window.location.search;
				await goto(`/login?next=${encodeURIComponent(next)}`, { replaceState: true });
				return;
			}
			if (!silent) {
				error = err instanceof Error ? err.message : 'Gagal memuat catatan.';
			}
		} finally {
			if (!silent && token === loadToken) loading = false;
		}
	}

	function selectView(next: ViewKey) {
		if (view === next) return;
		view = next;
		void refresh();
	}

	function selectTag(tag: string | null) {
		activeTag = activeTag === tag ? null : tag;
		void refresh();
	}

	function onSearch() {
		clearTimeout(searchTimer);
		searchTimer = setTimeout(() => void refresh(), 250);
	}

	function clearSearch() {
		query = '';
		void refresh();
	}

	function toggleTheme() {
		theme = theme === 'dark' ? 'light' : 'dark';
		document.documentElement.classList.toggle('dark', theme === 'dark');
		try {
			localStorage.setItem('my-notes-theme', theme);
		} catch {
			// Storage can be unavailable in private modes; the in-memory theme still works.
		}
	}

	async function logout() {
		try {
			await api.logout();
		} catch {
			// The session may already be gone; the login page is still the right place.
		}
		await goto('/login', { replaceState: true });
	}

	function countFor(key: ViewKey) {
		return key === 'archived' ? stats.archived : key === 'pinned' ? stats.pinned : stats.total;
	}

	function newNote() {
		editing = null;
		editorOpen = true;
	}

	function openNote(note: Note) {
		editing = note;
		editorOpen = true;
	}

	function closeEditor() {
		editorOpen = false;
		editing = null;
	}

	async function save(patch: NotePatch): Promise<Note> {
		if (editing?.id) {
			const updated = await api.updateNote(editing.id, patch);
			editing = updated;
			await refresh(true);
			return updated;
		}

		const created = await api.createNote(patch);
		editing = created;
		await refresh(true);
		return created;
	}

	async function removeNote(id: string | null) {
		if (id) await api.deleteNote(id);
		editorOpen = false;
		editing = null;
		await refresh(true);
	}
</script>

<svelte:window onkeydown={onKeydown} />

<div class="flex min-h-dvh bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
	<Sidebar
		{view}
		{activeTag}
		{stats}
		{theme}
		{isOwner}
		{permissions}
		version={page.data.version}
		onSelectView={selectView}
		onSelectTag={selectTag}
		onNew={newNote}
		onToggleTheme={toggleTheme}
		onLogout={logout}
	/>

	<main class="flex min-h-dvh min-w-0 flex-1 flex-col">
		<header
			class="sticky top-0 z-20 border-b border-slate-200/70 bg-slate-50/85 px-4 pb-3 backdrop-blur-md dark:border-slate-800/80 dark:bg-slate-950/80 sm:px-6 lg:px-8"
			style="padding-top: max(0.75rem, env(safe-area-inset-top));"
		>
			<div class="mx-auto flex max-w-5xl items-center gap-2 sm:gap-3">
				<span
					class="grid size-9 shrink-0 place-items-center rounded-xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-md shadow-indigo-500/25 lg:hidden"
					aria-hidden="true"
				>
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="2"
						stroke-linecap="round"
						stroke-linejoin="round"
						class="size-4.5"
					>
						<path d="M4 4h11a3 3 0 0 1 3 3v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z" />
						<path d="M18 20a2 2 0 0 0 2-2V7" />
						<path d="M8 8h6M8 12h6M8 16h4" />
					</svg>
				</span>

				<div class="relative min-w-0 flex-1">
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="2"
						stroke-linecap="round"
						stroke-linejoin="round"
						class="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-slate-400"
						aria-hidden="true"
					>
						<circle cx="11" cy="11" r="7" />
						<path d="m20 20-3.2-3.2" />
					</svg>
					<input
						bind:value={query}
						oninput={onSearch}
						type="text"
						placeholder={t('notesSearch')}
						aria-label={t('notesSearch')}
						class="w-full rounded-xl border border-slate-200/80 bg-white/90 py-2.5 pl-9 pr-9 text-sm outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-800 dark:bg-slate-900/80 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					/>
					{#if query}
						<button
							type="button"
							onclick={clearSearch}
							class="absolute right-2 top-1/2 grid size-6 -translate-y-1/2 place-items-center rounded-full text-slate-400 transition hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
							aria-label={t('notesClearSearch')}
						>
							<svg
								xmlns="http://www.w3.org/2000/svg"
								viewBox="0 0 24 24"
								fill="none"
								stroke="currentColor"
								stroke-width="2.2"
								stroke-linecap="round"
								class="size-3.5"
								aria-hidden="true"
							>
								<path d="M18 6 6 18M6 6l12 12" />
							</svg>
						</button>
					{/if}
				</div>

				<HeaderControls onLogout={logout} class="hidden sm:flex" />
				<button
					type="button"
					onclick={() => (mobileMenuOpen = !mobileMenuOpen)}
					class="grid size-10 shrink-0 place-items-center rounded-xl border border-slate-200/80 bg-white/90 text-slate-500 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-400 dark:hover:text-slate-100 lg:hidden"
					aria-label={mobileMenuOpen ? t('closeMenu') : t('openMenu')}
					aria-expanded={mobileMenuOpen}
					aria-controls="mobile-menu"
				>
					{#if mobileMenuOpen}
						<svg
							xmlns="http://www.w3.org/2000/svg"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2.2"
							stroke-linecap="round"
							class="size-5"
							aria-hidden="true"
						>
							<path d="M18 6 6 18M6 6l12 12" />
						</svg>
					{:else}
						<svg
							xmlns="http://www.w3.org/2000/svg"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2.2"
							stroke-linecap="round"
							class="size-5"
							aria-hidden="true"
						>
							<path d="M4 6h16M4 12h16M4 18h16" />
						</svg>
					{/if}
				</button>
			</div>

			<div class="mx-auto max-w-5xl lg:hidden">
				<div class="no-scrollbar mt-3 flex items-center gap-1.5 overflow-x-auto pb-0.5">
					{#each views as item (item.key)}
						<button
							type="button"
							onclick={() => selectView(item.key)}
							class="flex shrink-0 items-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-medium transition {view ===
							item.key
								? 'bg-slate-900 text-white shadow-sm dark:bg-white dark:text-slate-900'
								: 'bg-white text-slate-600 ring-1 ring-slate-200 dark:bg-slate-900 dark:text-slate-300 dark:ring-slate-800'}"
						>
							{item.label}
							<span class="tabular-nums opacity-60">{countFor(item.key)}</span>
						</button>
					{/each}
				</div>

				{#if stats.tags.length > 0}
					<div class="no-scrollbar mt-2 flex items-center gap-1.5 overflow-x-auto pb-0.5">
						{#each stats.tags as tag (tag.name)}
							<button
								type="button"
								onclick={() => selectTag(tag.name)}
								class="shrink-0 rounded-full px-2.5 py-1 text-[11px] font-medium transition {activeTag ===
								tag.name
									? 'bg-indigo-500 text-white'
									: 'bg-white text-slate-500 ring-1 ring-slate-200 dark:bg-slate-900 dark:text-slate-400 dark:ring-slate-800'}"
							>
								#{tag.name}
							</button>
						{/each}
					</div>
				{/if}
			</div>
		</header>

		<section class="mx-auto w-full max-w-5xl flex-1 px-4 pb-28 pt-4 sm:px-6 sm:pt-5 lg:px-8 lg:pb-10">
			<div class="mb-4 hidden items-end justify-between gap-3 lg:flex">
				<div>
					<h1 class="text-xl font-semibold tracking-tight">{viewTitles[view]}</h1>
					<p class="mt-0.5 text-sm text-slate-500 dark:text-slate-400">
						{notes.length} catatan{activeTag ? ` · #${activeTag}` : ''}
					</p>
				</div>
				{#if activeTag}
					<button
						type="button"
						onclick={() => selectTag(null)}
						class="rounded-lg bg-indigo-50 px-3 py-1.5 text-xs font-semibold text-indigo-600 transition hover:bg-indigo-100 dark:bg-indigo-500/10 dark:text-indigo-300 dark:hover:bg-indigo-500/20"
					>
						Hapus filter #{activeTag}
					</button>
				{/if}
			</div>

			{#if error}
				<div
					class="mb-4 flex flex-wrap items-center gap-3 rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
				>
					<span class="flex-1">{error}</span>
					<button
						type="button"
						onclick={() => refresh()}
						class="rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-rose-500"
					>
						Coba lagi
					</button>
				</div>
			{/if}

			{#if loading}
				<div class="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
					{#each Array(6) as _, index}
						<div
							class="h-40 animate-pulse rounded-2xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"
							style="animation-delay: {index * 70}ms"
						></div>
					{/each}
				</div>
			{:else if notes.length === 0}
				<div
					class="grid place-items-center rounded-3xl border border-dashed border-slate-300/80 bg-white/40 px-6 py-16 text-center dark:border-slate-700 dark:bg-slate-900/30"
				>
					<span
						class="grid size-14 place-items-center rounded-2xl bg-indigo-50 text-indigo-500 dark:bg-indigo-500/10 dark:text-indigo-300"
					>
						<svg
							xmlns="http://www.w3.org/2000/svg"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="1.7"
							stroke-linecap="round"
							stroke-linejoin="round"
							class="size-6"
							aria-hidden="true"
						>
							<path d="M4 4h11a3 3 0 0 1 3 3v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z" />
							<path d="M18 20a2 2 0 0 0 2-2V7" />
							<path d="M8 8h6M8 12h6M8 16h4" />
						</svg>
					</span>
					<h2 class="mt-4 text-base font-semibold">{emptyTitle}</h2>
					<p class="mt-1 max-w-xs text-sm leading-relaxed text-slate-500 dark:text-slate-400">
						{emptyBody}
					</p>
					{#if !query.trim() && !activeTag}
						<button
							type="button"
							onclick={newNote}
							class="mt-5 rounded-xl bg-slate-900 px-4 py-2 text-sm font-semibold text-white transition hover:bg-slate-800 dark:bg-white dark:text-slate-900 dark:hover:bg-slate-200"
						>
							Tulis catatan
						</button>
					{/if}
				</div>
			{:else}
				<div class="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
					{#each notes as note (note.id)}
						<NoteCard {note} onOpen={openNote} />
					{/each}
				</div>

				<p class="mt-6 text-center text-[11px] text-slate-400 dark:text-slate-600 lg:hidden">
					{notes.length} catatan
				</p>
			{/if}

		</section>
		<AppFooter version={page.data.version as AppVersion | null} />
	</main>
</div>

{#if mobileMenuOpen}
	<button
		type="button"
		class="fixed inset-0 z-40 bg-slate-950/50 backdrop-blur-sm lg:hidden"
		aria-label={t('closeMenu')}
		onclick={() => (mobileMenuOpen = false)}
	></button>
	<nav
		id="mobile-menu"
		aria-label={t('navNavigation')}
		class="fixed inset-y-0 right-0 z-50 flex w-72 max-w-[85vw] flex-col gap-1 overflow-y-auto border-l border-slate-200/80 bg-white p-4 shadow-2xl dark:border-slate-800 dark:bg-slate-950 lg:hidden"
		style="padding-top: max(1rem, env(safe-area-inset-top)); padding-bottom: max(1rem, env(safe-area-inset-bottom));"
	>
		<div class="mb-2 flex items-center justify-between px-1">
			<div class="min-w-0">
				<p class="truncate text-sm font-semibold">{page.data.user?.displayName || page.data.user?.username}</p>
				<p class="text-[11px] text-slate-400">{isOwner ? 'Owner' : 'Anggota'}</p>
			</div>
			<button
				type="button"
				onclick={() => (mobileMenuOpen = false)}
				class="grid size-9 place-items-center rounded-xl text-slate-500 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800"
				aria-label={t('closeMenu')}
			>
				<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" class="size-4.5" aria-hidden="true">
					<path d="M18 6 6 18M6 6l12 12" />
				</svg>
			</button>
		</div>

		{#each mobileLinks as link (link.href)}
			{#if link.visible}
				<a
					href={link.href}
					onclick={() => (mobileMenuOpen = false)}
					class="flex items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium text-slate-700 transition hover:bg-slate-100 dark:text-slate-200 dark:hover:bg-slate-800"
				>
					<span class="grid size-8 shrink-0 place-items-center rounded-lg bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-300">{@html link.icon}</span>
					{link.label}
				</a>
			{/if}
		{/each}

		<div class="mt-3 border-t border-slate-200/70 pt-3 dark:border-slate-800">
			<button
				type="button"
				onclick={toggleTheme}
				class="flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium text-slate-700 transition hover:bg-slate-100 dark:text-slate-200 dark:hover:bg-slate-800"
			>
				<span class="grid size-8 shrink-0 place-items-center rounded-lg bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-300">◐</span>
				{theme === 'dark' ? t('modeLight') : t('modeDark')}
			</button>
			<button
				type="button"
				onclick={() => {
					mobileMenuOpen = false;
					void logout();
				}}
				class="flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium text-rose-600 transition hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-500/10"
			>
				<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="size-4.5" aria-hidden="true">
					<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
					<path d="m16 17 5-5-5-5" />
					<path d="M21 12H9" />
				</svg>
				{t('logout')}
			</button>
		</div>
	</nav>
{/if}

<button
	type="button"
	onclick={newNote}
	class="fixed right-5 z-30 grid size-14 place-items-center rounded-2xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-xl shadow-indigo-500/35 transition hover:scale-105 active:scale-95 lg:hidden"
	style="bottom: max(1.5rem, env(safe-area-inset-bottom));"
	aria-label={t('notesNew')}
>
	<svg
		xmlns="http://www.w3.org/2000/svg"
		viewBox="0 0 24 24"
		fill="none"
		stroke="currentColor"
		stroke-width="2.4"
		stroke-linecap="round"
		class="size-6"
		aria-hidden="true"
	>
		<path d="M12 5v14M5 12h14" />
	</svg>
</button>

{#if editorOpen}
	<NoteEditor note={editing} onSave={save} onClose={closeEditor} onDelete={removeNote} />
{/if}
