<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import VaultItemCard from '#lib/components/VaultItemCard.svelte';
	import VaultItemModal from '#lib/components/VaultItemModal.svelte';
	import VaultUnlock from '#lib/components/VaultUnlock.svelte';
	import type { VaultItem, VaultItemInput, VaultKind } from '#lib/types';

	type Tab = 'all' | VaultKind;

	const tabs: { key: Tab; label: string }[] = [
		{ key: 'all', label: 'Semua' },
		{ key: 'credential', label: 'Akun & sandi' },
		{ key: 'account', label: 'Rekening' }
	];

	let statusLoading = $state(true);
	let unlocked = $state(false);
	let expiresAt = $state<string | null>(null);
	let items = $state<VaultItem[]>([]);
	let loadingItems = $state(false);
	let error = $state('');
	let unlockError = $state('');
	let unlocking = $state(false);
	let nowMs = $state(Date.now());
	let tab = $state<Tab>('all');
	let query = $state('');
	let theme = $state<'light' | 'dark'>('light');

	let modalOpen = $state(false);
	let editing = $state<VaultItem | null>(null);
	let saving = $state(false);
	let modalError = $state('');

	let deleteTarget = $state<VaultItem | null>(null);
	let deleting = $state(false);
	let deleteError = $state('');

	const remainingMs = $derived(
		expiresAt ? Math.max(0, Date.parse(expiresAt) - nowMs) : 0
	);
	const countdown = $derived(formatRemaining(remainingMs));
	const counts = $derived.by(() => ({
		all: items.length,
		credential: items.filter((item) => item.kind === 'credential').length,
		account: items.filter((item) => item.kind === 'account').length
	}));
	const filteredItems = $derived.by(() => {
		const q = query.trim().toLowerCase();
		return items.filter((item) => {
			if (tab !== 'all' && item.kind !== tab) return false;
			if (!q) return true;
			return [item.title, item.username, item.bankName, item.holderName].some((value) =>
				value.toLowerCase().includes(q)
			);
		});
	});
	const emptyTitle = $derived.by(() => {
		if (query.trim()) return 'Tidak ada hasil';
		if (tab === 'credential') return 'Belum ada akun & sandi';
		if (tab === 'account') return 'Belum ada rekening';
		return 'Brankas masih kosong';
	});

	onMount(() => {
		theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
		void init();

		const tick = setInterval(() => {
			nowMs = Date.now();
			if (unlocked && expiresAt && Date.parse(expiresAt) <= nowMs) {
				lockLocal('Waktu buka brankas habis. Masukkan password lagi.');
			}
		}, 1000);

		function onVisibility() {
			nowMs = Date.now();
			if (unlocked && expiresAt && Date.parse(expiresAt) <= nowMs) {
				lockLocal('Waktu buka brankas habis. Masukkan password lagi.');
			}
		}
		document.addEventListener('visibilitychange', onVisibility);

		return () => {
			clearInterval(tick);
			document.removeEventListener('visibilitychange', onVisibility);
		};
	});

	function formatRemaining(ms: number): string {
		const total = Math.max(0, Math.ceil(ms / 1000));
		const minutes = Math.floor(total / 60);
		const seconds = total % 60;
		return `${minutes}:${String(seconds).padStart(2, '0')}`;
	}

	function redirectToLogin() {
		const next = window.location.pathname + window.location.search;
		void goto(`/login?next=${encodeURIComponent(next)}`, { replaceState: true });
	}

	function errorMessage(err: unknown, fallback: string): string {
		if (err instanceof api.UnauthorizedError) {
			redirectToLogin();
			return '';
		}
		if (err instanceof api.ApiError && err.status === 423) {
			lockLocal('Brankas terkunci. Masukkan password lagi.');
			return '';
		}
		return err instanceof Error ? err.message : fallback;
	}

	async function init() {
		statusLoading = true;
		error = '';
		try {
			const status = await api.getVaultStatus();
			if (status.unlocked && status.expiresAt) {
				unlocked = true;
				expiresAt = status.expiresAt;
				nowMs = Date.now();
				await loadItems();
			} else {
				lockLocal();
			}
		} catch (err) {
			error = errorMessage(err, 'Gagal memeriksa status brankas.');
		} finally {
			statusLoading = false;
		}
	}

	async function loadItems() {
		loadingItems = true;
		error = '';
		try {
			items = await api.listVault();
		} catch (err) {
			items = [];
			error = errorMessage(err, 'Gagal memuat item brankas.');
		} finally {
			loadingItems = false;
		}
	}

	function lockLocal(message = '') {
		unlocked = false;
		expiresAt = null;
		items = [];
		tab = 'all';
		query = '';
		modalOpen = false;
		editing = null;
		modalError = '';
		deleteTarget = null;
		deleteError = '';
		error = '';
		unlockError = message;
	}

	async function unlock(password: string) {
		unlocking = true;
		unlockError = '';
		try {
			const status = await api.unlockVault(password);
			if (!status.expiresAt) throw new Error('Brankas tidak dapat dibuka.');
			unlocked = true;
			expiresAt = status.expiresAt;
			nowMs = Date.now();
			await loadItems();
		} catch (err) {
			unlockError = errorMessage(err, 'Gagal membuka brankas.');
		} finally {
			unlocking = false;
		}
	}

	async function lockNow() {
		try {
			await api.lockVault();
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				redirectToLogin();
				return;
			}
		} finally {
			lockLocal();
		}
	}

	function openAdd() {
		editing = null;
		modalError = '';
		modalOpen = true;
	}

	function openEdit(item: VaultItem) {
		editing = item;
		modalError = '';
		modalOpen = true;
	}

	function closeModal() {
		if (saving) return;
		modalOpen = false;
		editing = null;
		modalError = '';
	}

	async function saveItem(input: VaultItemInput) {
		saving = true;
		modalError = '';
		try {
			if (editing) await api.updateVaultItem(editing.id, input);
			else await api.createVaultItem(input);
			modalOpen = false;
			editing = null;
			await loadItems();
		} catch (err) {
			modalError = errorMessage(err, 'Gagal menyimpan item.');
		} finally {
			saving = false;
		}
	}

	function askDelete(item: VaultItem) {
		deleteTarget = item;
		deleteError = '';
	}

	async function confirmDelete() {
		if (!deleteTarget) return;
		deleting = true;
		deleteError = '';
		try {
			await api.deleteVaultItem(deleteTarget.id);
			deleteTarget = null;
			await loadItems();
		} catch (err) {
			deleteError = errorMessage(err, 'Gagal menghapus item.');
		} finally {
			deleting = false;
		}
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
</script>

<svelte:head>
	<title>Brankas — My Notes</title>
	<meta name="robots" content="noindex,nofollow" />
	<meta
		name="description"
		content="Brankas terenkripsi untuk menyimpan akun, sandi, dan nomor rekening."
	/>
</svelte:head>

<div class="min-h-dvh bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
	<header
		class="sticky top-0 z-20 border-b border-slate-200/70 bg-slate-50/85 backdrop-blur-md dark:border-slate-800/80 dark:bg-slate-950/80"
		style="padding-top: env(safe-area-inset-top);"
	>
		<div class="mx-auto flex max-w-5xl items-center gap-3 px-4 py-3 sm:px-6 lg:px-8">
			<a
				href="/"
				class="grid size-10 shrink-0 place-items-center rounded-xl border border-slate-200/80 bg-white/90 text-slate-500 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-400 dark:hover:text-slate-100"
				aria-label="Kembali ke catatan"
				title="Kembali ke catatan"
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
					aria-hidden="true"
				>
					<path d="m12 19-7-7 7-7" />
					<path d="M19 12H5" />
				</svg>
			</a>

			<div class="min-w-0 flex-1">
				<h1 class="truncate text-base font-semibold tracking-tight">Brankas</h1>
				<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">
					{unlocked ? `${items.length} item tersimpan` : 'Terkunci'}
				</p>
			</div>

			{#if unlocked}
				<span
					class="hidden items-center gap-1.5 rounded-full bg-emerald-50 px-2.5 py-1 text-[11px] font-semibold text-emerald-700 ring-1 ring-emerald-200 sm:flex dark:bg-emerald-500/10 dark:text-emerald-300 dark:ring-emerald-500/30"
					title="Sisa waktu brankas terbuka"
				>
					<span class="size-1.5 rounded-full bg-emerald-500"></span>
					{countdown}
				</span>

				<button
					type="button"
					onclick={() => void lockNow()}
					class="flex shrink-0 items-center gap-1.5 rounded-xl border border-slate-200/80 bg-white/90 px-3 py-2 text-xs font-semibold text-slate-600 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-300 dark:hover:text-white"
					aria-label="Kunci brankas sekarang"
					title="Kunci sekarang"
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
					</svg>
					<span class="hidden sm:inline">Kunci</span>
				</button>
			{/if}

			<button
				type="button"
				onclick={toggleTheme}
				class="grid size-10 shrink-0 place-items-center rounded-xl border border-slate-200/80 bg-white/90 text-slate-500 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-400 dark:hover:text-slate-100"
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

			<button
				type="button"
				onclick={logout}
				class="grid size-10 shrink-0 place-items-center rounded-xl border border-slate-200/80 bg-white/90 text-slate-500 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-400 dark:hover:text-slate-100"
				aria-label="Keluar akun"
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
					class="size-4.5"
					aria-hidden="true"
				>
					<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
					<path d="m16 17 5-5-5-5" />
					<path d="M21 12H9" />
				</svg>
			</button>
		</div>
	</header>

	<main class="mx-auto w-full max-w-5xl px-4 pb-16 pt-5 sm:px-6 lg:px-8">
		{#if statusLoading}
			<div class="mx-auto w-full max-w-md space-y-4">
				<div
					class="h-72 animate-pulse rounded-3xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"
				></div>
			</div>
		{:else if !unlocked}
			{#if error}
				<div
					class="mx-auto mb-4 flex max-w-md flex-wrap items-center gap-3 rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
				>
					<span class="flex-1">{error}</span>
					<button
						type="button"
						onclick={() => void init()}
						class="rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-rose-500"
					>
						Coba lagi
					</button>
				</div>
			{/if}
			<VaultUnlock onUnlock={unlock} busy={unlocking} error={unlockError} />
		{:else}
			<section
				class="mb-4 rounded-2xl border border-slate-200/80 bg-white p-3 shadow-sm sm:p-4 dark:border-slate-800 dark:bg-slate-900/70"
			>
				<div class="flex flex-col gap-3 sm:flex-row sm:items-center">
					<div class="no-scrollbar flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto">
						{#each tabs as item (item.key)}
							<button
								type="button"
								onclick={() => (tab = item.key)}
								aria-pressed={tab === item.key}
								class="flex shrink-0 items-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-medium transition {tab ===
								item.key
									? 'bg-slate-900 text-white shadow-sm dark:bg-white dark:text-slate-900'
									: 'bg-slate-100 text-slate-600 hover:bg-slate-200/70 dark:bg-slate-800/60 dark:text-slate-300 dark:hover:bg-slate-800'}"
							>
								{item.label}
								<span class="tabular-nums opacity-60">{counts[item.key]}</span>
							</button>
						{/each}
					</div>

					<button
						type="button"
						onclick={openAdd}
						class="flex shrink-0 items-center justify-center gap-1.5 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-3.5 py-2 text-xs font-semibold text-white shadow-lg shadow-indigo-500/20 transition hover:brightness-110 active:scale-[0.99]"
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
							<path d="M12 5v14M5 12h14" />
						</svg>
						Tambah item
					</button>
				</div>

				<div class="relative mt-3">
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
						type="text"
						placeholder="Cari judul, username, bank, atau atas nama…"
						aria-label="Cari item brankas"
						class="w-full rounded-xl border border-slate-200/80 bg-white py-2.5 pl-9 pr-3 text-sm outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-800 dark:bg-slate-950/50 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					/>
				</div>
			</section>

			{#if error}
				<div
					class="mb-4 flex flex-wrap items-center gap-3 rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
				>
					<span class="flex-1">{error}</span>
					<button
						type="button"
						onclick={() => void loadItems()}
						class="rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-rose-500"
					>
						Coba lagi
					</button>
				</div>
			{/if}

			{#if loadingItems}
				<div class="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
					{#each Array(4) as _, index}
						<div
							class="h-56 animate-pulse rounded-2xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"
							style="animation-delay: {index * 70}ms"
						></div>
					{/each}
				</div>
			{:else if filteredItems.length === 0}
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
							<rect width="18" height="11" x="3" y="11" rx="2" />
							<path d="M7 11V7a5 5 0 0 1 10 0v4" />
							<path d="M12 15v3" />
						</svg>
					</span>
					<h2 class="mt-4 text-base font-semibold">{emptyTitle}</h2>
					<p class="mt-1 max-w-xs text-sm leading-relaxed text-slate-500 dark:text-slate-400">
						{query.trim()
							? `Tidak ada item yang cocok dengan “${query.trim()}”.`
							: 'Simpan username, password, atau nomor rekening agar bisa disalin dengan cepat.'}
					</p>
					{#if !query.trim()}
						<button
							type="button"
							onclick={openAdd}
							class="mt-5 rounded-xl bg-slate-900 px-4 py-2 text-sm font-semibold text-white transition hover:bg-slate-800 dark:bg-white dark:text-slate-900 dark:hover:bg-slate-200"
						>
							Tambah item
						</button>
					{/if}
				</div>
			{:else}
				<div class="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
					{#each filteredItems as item (item.id)}
						<VaultItemCard {item} onEdit={openEdit} onDelete={askDelete} />
					{/each}
				</div>
			{/if}
		{/if}
	</main>
</div>

{#if modalOpen}
	<VaultItemModal
		item={editing}
		saving={saving}
		error={modalError}
		onSave={saveItem}
		onClose={closeModal}
	/>
{/if}

{#if deleteTarget}
	<ConfirmDialog
		title="Hapus item ini?"
		message={`“${deleteTarget.title}” akan dihapus permanen. Tindakan ini tidak bisa dibatalkan.`}
		confirmLabel="Hapus"
		danger
		busy={deleting}
		error={deleteError}
		onConfirm={() => void confirmDelete()}
		onCancel={() => {
			if (!deleting) {
				deleteTarget = null;
				deleteError = '';
			}
		}}
	/>
{/if}
