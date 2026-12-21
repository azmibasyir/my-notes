<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import type { AiUsageReport, Role, RoleSummary, UserSummary } from '#lib/types';

	let users = $state<UserSummary[]>([]);
	let loading = $state(true);
	let error = $state('');
	let notice = $state('');
	let theme = $state<'light' | 'dark'>('light');

	let username = $state('');
	let displayName = $state('');
	let password = $state('');
	let createRole = $state<Role>('member');
	let creating = $state(false);
	let createError = $state('');

	let roles = $state<RoleSummary[]>([]);
	let roleError = $state('');
	const roleLabels: Record<Role, string> = {
		owner: 'Owner',
		admin: 'Admin',
		member: 'Member',
		guest: 'Guest'
	};
	const callerRole = $derived(page.data.user?.role ?? 'member');
	const canAssignRole = (role: Role) => role !== 'owner' || callerRole === 'owner';

	let resetTarget = $state<UserSummary | null>(null);
	let resetPassword = $state('');
	let resetting = $state(false);
	let resetError = $state('');

	let toggleTarget = $state<UserSummary | null>(null);
	let toggling = $state(false);
	let toggleError = $state('');

	let usage = $state<AiUsageReport | null>(null);
	let usageLoading = $state(true);
	let usageError = $state('');

	const currentUserId = $derived(page.data.user?.id ?? '');
	const usageTotals = $derived.by(() => {
		const rows = usage?.rows ?? [];
		return rows.reduce(
			(acc, row) => ({
				success: acc.success + row.successCount,
				failed: acc.failed + row.failedCount + row.abortedCount,
				tokens:
					acc.tokens +
					row.promptTokens +
					row.completionTokens
			}),
			{ success: 0, failed: 0, tokens: 0 }
		);
	});

	onMount(() => {
		theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
		void loadUsers();
		void loadRoles();
		// AI usage is owner-only; admin manages users without seeing AI data.
		if (callerRole === 'owner') void loadUsage();
	});

	async function loadRoles() {
		roleError = '';
		try {
			roles = await api.listRoles();
		} catch (err) {
			roleError = errorMessage(err, 'Gagal memuat daftar role.');
		}
	}

	async function changeRole(target: UserSummary, role: Role) {
		if (role === target.role) return;
		roleError = '';
		notice = '';
		try {
			const updated = await api.updateUser(target.id, { role });
			users = users.map((user) => (user.id === updated.id ? updated : user));
			notice = `Role @${updated.username} diubah menjadi ${roleLabels[updated.role]}.`;
		} catch (err) {
			roleError = errorMessage(err, 'Gagal mengubah role.');
		}
	}

	async function loadUsers(silent = false) {
		if (!silent) {
			loading = true;
			error = '';
		}
		try {
			users = await api.listUsers();
		} catch (err) {
			if (!silent) error = errorMessage(err, 'Gagal memuat daftar pengguna.');
		} finally {
			if (!silent) loading = false;
		}
	}

	async function loadUsage() {
		usageLoading = true;
		usageError = '';
		try {
			usage = await api.getAiUsageAll();
		} catch (err) {
			usageError = errorMessage(err, 'Gagal memuat pemakaian AI.');
		} finally {
			usageLoading = false;
		}
	}

	function errorMessage(err: unknown, fallback: string): string {
		if (err instanceof api.UnauthorizedError) {
			const next = window.location.pathname + window.location.search;
			void goto(`/login?next=${encodeURIComponent(next)}`, { replaceState: true });
			return '';
		}
		return err instanceof Error ? err.message : fallback;
	}

	async function createAccount() {
		if (creating) return;
		createError = '';
		notice = '';

		if (!username.trim() || !displayName.trim()) {
			createError = 'Username dan nama tampilan wajib diisi.';
			return;
		}
		if (password.length < 12) {
			createError = 'Password minimal 12 karakter.';
			return;
		}

		creating = true;
		try {
			const created = await api.createUser({
				username: username.trim(),
				displayName: displayName.trim(),
				password,
				role: createRole
			});
			users = [...users, created];
			username = '';
			displayName = '';
			password = '';
			createRole = 'member';
			notice = `Akun @${created.username} dibuat.`;
		} catch (err) {
			createError = errorMessage(err, 'Gagal membuat akun.');
		} finally {
			creating = false;
		}
	}

	function askToggle(target: UserSummary) {
		toggleError = '';
		notice = '';
		if (target.id === currentUserId) {
			toggleError = 'Tidak dapat menonaktifkan akun yang sedang dipakai.';
			return;
		}
		toggleTarget = target;
	}

	async function confirmToggle() {
		if (!toggleTarget || toggling) return;
		toggling = true;
		toggleError = '';
		try {
			const updated = await api.updateUser(toggleTarget.id, {
				disabled: toggleTarget.disabledAt === null
			});
			users = users.map((user) => (user.id === updated.id ? updated : user));
			notice = updated.disabledAt
				? `Akun @${updated.username} dinonaktifkan dan sesinya dikeluarkan.`
				: `Akun @${updated.username} diaktifkan kembali.`;
			toggleTarget = null;
		} catch (err) {
			toggleError = errorMessage(err, 'Gagal mengubah status akun.');
		} finally {
			toggling = false;
		}
	}

	function askReset(target: UserSummary) {
		resetTarget = target;
		resetPassword = '';
		resetError = '';
		notice = '';
	}

	async function confirmReset() {
		if (!resetTarget || resetting) return;
		resetError = '';
		if (resetPassword.length < 12) {
			resetError = 'Password minimal 12 karakter.';
			return;
		}

		resetting = true;
		try {
			await api.resetUserPassword(resetTarget.id, resetPassword);
			notice = `Password @${resetTarget.username} diperbarui. Semua sesinya sudah dikeluarkan.`;
			resetTarget = null;
			resetPassword = '';
		} catch (err) {
			resetError = errorMessage(err, 'Gagal mereset password.');
		} finally {
			resetting = false;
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

	function formatTokens(value: number): string {
		return new Intl.NumberFormat('id-ID').format(value);
	}

	function formatCost(costMicros: number | null, currency: string | null): string {
		if (costMicros === null || !currency) return '—';
		try {
			return new Intl.NumberFormat('id-ID', {
				style: 'currency',
				currency,
				minimumFractionDigits: 0,
				maximumFractionDigits: 4
			}).format(costMicros / 1_000_000);
		} catch {
			return `${(costMicros / 1_000_000).toFixed(4)} ${currency}`;
		}
	}

	function formatLatency(value: number | null): string {
		if (value === null) return '—';
		return `${Math.round(value)} ms`;
	}

	function formatDate(value: string | null): string {
		if (!value) return 'Belum pernah';
		const date = new Date(value);
		if (Number.isNaN(date.getTime())) return '—';
		return new Intl.DateTimeFormat('id-ID', {
			dateStyle: 'medium',
			timeStyle: 'short'
		}).format(date);
	}

	function initials(user: UserSummary): string {
		const source = user.displayName.trim() || user.username;
		return source.slice(0, 1).toUpperCase();
	}
</script>

<svelte:head>
	<title>Kelola pengguna — My Notes</title>
	<meta name="robots" content="noindex,nofollow" />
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
				<h1 class="truncate text-base font-semibold tracking-tight">Kelola pengguna</h1>
				<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">
					{users.length} akun terdaftar
				</p>
			</div>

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

	<main class="mx-auto w-full max-w-5xl px-4 py-6 sm:px-6 lg:px-8">
		{#if notice}
			<p
				role="status"
				class="mb-4 rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-2.5 text-sm text-emerald-700 dark:border-emerald-900/60 dark:bg-emerald-950/30 dark:text-emerald-300"
			>
				{notice}
			</p>
		{/if}

		<section
			class="rounded-3xl border border-slate-200/80 bg-white/80 p-5 shadow-sm dark:border-slate-800 dark:bg-slate-900/60"
			aria-labelledby="create-user-title"
		>
			<h2 id="create-user-title" class="text-sm font-semibold">Buat akun baru</h2>
			<p class="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
				Owner dan admin dapat mendaftarkan akun. Setiap akun punya catatan, arisan, dan brankas
				terpisah. Role menentukan fitur yang bisa dibuka.
			</p>

			<form
				class="mt-4 grid gap-3 sm:grid-cols-2"
				onsubmit={(event) => {
					event.preventDefault();
					void createAccount();
				}}
			>
				<label class="text-xs font-medium text-slate-600 dark:text-slate-300">
					Username
					<input
						bind:value={username}
						type="text"
						required
						autocomplete="off"
						placeholder="mis. budi.santoso"
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-normal text-slate-900 outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:text-slate-100 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					/>
				</label>

				<label class="text-xs font-medium text-slate-600 dark:text-slate-300">
					Nama tampilan
					<input
						bind:value={displayName}
						type="text"
						required
						autocomplete="off"
						placeholder="mis. Budi Santoso"
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-normal text-slate-900 outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:text-slate-100 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					/>
				</label>

				<label class="text-xs font-medium text-slate-600 dark:text-slate-300 sm:col-span-2">
					Password awal
					<input
						bind:value={password}
						type="password"
						required
						minlength={12}
						autocomplete="new-password"
						placeholder="Minimal 12 karakter"
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-normal text-slate-900 outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:text-slate-100 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					/>
				</label>

				<label class="text-xs font-medium text-slate-600 dark:text-slate-300 sm:col-span-2">
					Role
					<select
						bind:value={createRole}
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-normal text-slate-900 outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:text-slate-100 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					>
						{#each roles as role (role.name)}
							<option value={role.name} disabled={!canAssignRole(role.name)}>
								{roleLabels[role.name] ?? role.name}
							</option>
						{/each}
					</select>
				</label>

				{#if createError}
					<p
						role="alert"
						class="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700 sm:col-span-2 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
					>
						{createError}
					</p>
				{/if}

				<div class="sm:col-span-2">
					<button
						type="submit"
						disabled={creating}
						class="flex items-center justify-center gap-2 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2.5 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 disabled:opacity-60"
					>
						{creating ? 'Membuat…' : 'Buat akun'}
					</button>
				</div>
			</form>
		</section>

		{#if callerRole === 'owner'}
		<section
			class="mt-6 rounded-3xl border border-slate-200/80 bg-white/80 p-5 shadow-sm dark:border-slate-800 dark:bg-slate-900/60"
			aria-labelledby="ai-usage-title"
		>
			<div class="flex flex-wrap items-start justify-between gap-3">
				<div>
					<h2 id="ai-usage-title" class="text-sm font-semibold">Pemakaian asisten AI</h2>
					<p class="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
						Agregat 30 hari terakhir untuk seluruh akun. Tidak menampilkan isi percakapan.
					</p>
					{#if usage}
						<p class="mt-1 text-[11px] text-slate-400 dark:text-slate-500">
							{formatDate(usage.from)} — {formatDate(usage.to)}
						</p>
					{/if}
				</div>
				<button
					type="button"
					onclick={() => void loadUsage()}
					disabled={usageLoading}
					class="rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs font-semibold text-slate-600 transition hover:text-slate-900 disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950/40 dark:text-slate-300 dark:hover:text-white"
				>
					{usageLoading ? 'Memuat…' : 'Muat ulang'}
				</button>
			</div>

			{#if usageLoading}
				<p class="py-8 text-center text-sm text-slate-400">Memuat pemakaian…</p>
			{:else if usageError}
				<p role="alert" class="py-6 text-center text-sm text-rose-600 dark:text-rose-300">
					{usageError}
				</p>
			{:else if !usage || usage.rows.length === 0}
				<p class="py-8 text-center text-sm text-slate-400">
					Belum ada pemakaian AI dalam 30 hari terakhir.
				</p>
			{:else}
				<div class="mt-4 grid grid-cols-3 gap-2">
					<div class="rounded-2xl bg-slate-50 px-3 py-2 dark:bg-slate-950/50">
						<p class="text-[10px] uppercase tracking-wide text-slate-400">Sukses</p>
						<p class="text-sm font-semibold tabular-nums">{formatTokens(usageTotals.success)}</p>
					</div>
					<div class="rounded-2xl bg-slate-50 px-3 py-2 dark:bg-slate-950/50">
						<p class="text-[10px] uppercase tracking-wide text-slate-400">Gagal/batal</p>
						<p class="text-sm font-semibold tabular-nums">{formatTokens(usageTotals.failed)}</p>
					</div>
					<div class="rounded-2xl bg-slate-50 px-3 py-2 dark:bg-slate-950/50">
						<p class="text-[10px] uppercase tracking-wide text-slate-400">Token</p>
						<p class="text-sm font-semibold tabular-nums">{formatTokens(usageTotals.tokens)}</p>
					</div>
				</div>

				<div class="mt-4 overflow-x-auto">
					<table class="w-full min-w-[36rem] text-left text-xs">
						<thead>
							<tr class="border-b border-slate-200 text-[10px] uppercase tracking-wide text-slate-400 dark:border-slate-800">
								<th class="px-2 py-2 font-medium">Provider / model</th>
								<th class="px-2 py-2 text-right font-medium">Sukses</th>
								<th class="px-2 py-2 text-right font-medium">Gagal</th>
								<th class="px-2 py-2 text-right font-medium">Token</th>
								<th class="px-2 py-2 text-right font-medium">Biaya</th>
								<th class="px-2 py-2 text-right font-medium">Latensi</th>
							</tr>
						</thead>
						<tbody>
							{#each usage.rows as row, index (index)}
								<tr class="border-b border-slate-100 last:border-0 dark:border-slate-800/70">
									<td class="px-2 py-2">
										<p class="font-medium">{row.providerId ?? row.day ?? '—'}</p>
										{#if row.model}
											<p class="text-[11px] text-slate-400">{row.model}</p>
										{/if}
									</td>
									<td class="px-2 py-2 text-right tabular-nums">{formatTokens(row.successCount)}</td>
									<td class="px-2 py-2 text-right tabular-nums">
										{formatTokens(row.failedCount + row.abortedCount)}
									</td>
									<td class="px-2 py-2 text-right tabular-nums">
										{formatTokens(row.promptTokens + row.completionTokens)}
									</td>
									<td class="px-2 py-2 text-right tabular-nums">
										{formatCost(row.costMicros, row.currency)}
									</td>
									<td class="px-2 py-2 text-right tabular-nums">
										{formatLatency(row.avgLatencyMs)}
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		</section>
		{/if}

		{#if toggleError}
			<p
				role="alert"
				class="mt-4 rounded-xl border border-rose-200 bg-rose-50 px-4 py-2.5 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
			>
				{toggleError}
			</p>
		{/if}

		<section class="mt-6" aria-labelledby="user-list-title">
			<h2 id="user-list-title" class="px-1 text-sm font-semibold">Daftar akun</h2>

			{#if loading}
				<p class="px-1 py-8 text-center text-sm text-slate-400">Memuat akun…</p>
			{:else if error}
				<div class="px-1 py-8 text-center">
					<p class="text-sm text-rose-600 dark:text-rose-300">{error}</p>
					<button
						type="button"
						onclick={() => void loadUsers()}
						class="mt-3 rounded-xl border border-slate-200 bg-white px-4 py-2 text-sm font-medium text-slate-600 transition hover:text-slate-900 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:text-white"
					>
						Coba lagi
					</button>
				</div>
			{:else}
				<ul class="mt-3 space-y-2">
					{#each users as user (user.id)}
						<li
							class="flex flex-col gap-3 rounded-2xl border border-slate-200/80 bg-white/80 p-4 sm:flex-row sm:items-center dark:border-slate-800 dark:bg-slate-900/60 {user.disabledAt
								? 'opacity-70'
								: ''}"
						>
							<span
								class="grid size-10 shrink-0 place-items-center rounded-full bg-gradient-to-br from-indigo-500 to-violet-500 text-sm font-semibold text-white"
								aria-hidden="true"
							>
								{initials(user)}
							</span>

							<div class="min-w-0 flex-1">
								<div class="flex flex-wrap items-center gap-2">
									<p class="truncate text-sm font-semibold">{user.displayName}</p>
									<span class="truncate text-xs text-slate-500 dark:text-slate-400">
										@{user.username}
									</span>
									<span
										class="rounded-full bg-indigo-50 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-indigo-700 ring-1 ring-indigo-200 dark:bg-indigo-500/10 dark:text-indigo-300 dark:ring-indigo-500/30"
									>
										{roleLabels[user.role] ?? user.role}
									</span>
									{#if user.disabledAt}
										<span
											class="rounded-full bg-rose-50 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-rose-700 ring-1 ring-rose-200 dark:bg-rose-500/10 dark:text-rose-300 dark:ring-rose-500/30"
										>
											Nonaktif
										</span>
									{/if}
									{#if user.id === currentUserId}
										<span
											class="rounded-full bg-slate-100 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-slate-600 dark:bg-slate-800 dark:text-slate-300"
										>
											Kamu
										</span>
									{/if}
								</div>
								<p class="mt-1 text-[11px] text-slate-500 dark:text-slate-400">
									Terakhir aktif: {formatDate(user.lastSeenAt)}
								</p>
							</div>

							<div class="flex shrink-0 flex-wrap items-center gap-2">
								{#if callerRole === 'owner' || user.role !== 'owner'}
									<select
										aria-label={`Role ${user.username}`}
										value={user.role}
										onchange={(event) => void changeRole(user, (event.currentTarget as HTMLSelectElement).value as Role)}
										class="rounded-xl border border-slate-200 bg-white px-2 py-2 text-xs font-semibold text-slate-700 dark:border-slate-700 dark:bg-slate-950/40 dark:text-slate-200"
									>
										{#each roles as role (role.name)}
											<option value={role.name} disabled={!canAssignRole(role.name) || (user.role === 'owner' && role.name !== 'owner')}>
												{roleLabels[role.name] ?? role.name}
											</option>
										{/each}
									</select>
								{/if}
								<button
									type="button"
									onclick={() => askReset(user)}
									class="rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs font-semibold text-slate-600 transition hover:text-slate-900 dark:border-slate-700 dark:bg-slate-950/40 dark:text-slate-300 dark:hover:text-white"
								>
									Reset password
								</button>

								{#if !user.isOwner}
									<button
										type="button"
										onclick={() => askToggle(user)}
										class="rounded-xl border px-3 py-2 text-xs font-semibold transition {user.disabledAt
											? 'border-emerald-200 bg-emerald-50 text-emerald-700 hover:bg-emerald-100 dark:border-emerald-900/60 dark:bg-emerald-950/30 dark:text-emerald-300'
											: 'border-rose-200 bg-rose-50 text-rose-700 hover:bg-rose-100 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300'}"
									>
										{user.disabledAt ? 'Aktifkan' : 'Nonaktifkan'}
									</button>
								{/if}
							</div>
						</li>
					{/each}
				</ul>
			{/if}
		</section>
	</main>
</div>

{#if toggleTarget}
	<ConfirmDialog
		title={toggleTarget.disabledAt ? 'Aktifkan akun?' : 'Nonaktifkan akun?'}
		message={toggleTarget.disabledAt
			? `@${toggleTarget.username} dapat login lagi setelah diaktifkan.`
			: `@${toggleTarget.username} tidak dapat login dan semua sesinya langsung dikeluarkan.`}
		confirmLabel={toggleTarget.disabledAt ? 'Ya, aktifkan' : 'Ya, nonaktifkan'}
		danger={toggleTarget.disabledAt === null}
		busy={toggling}
		error={toggleError}
		onConfirm={() => void confirmToggle()}
		onCancel={() => {
			if (!toggling) toggleTarget = null;
		}}
	/>
{/if}

{#if resetTarget}
	<div class="fixed inset-0 z-[70] grid place-items-center p-4">
		<button
			type="button"
			class="absolute inset-0 cursor-default bg-slate-950/65 backdrop-blur-sm"
			aria-label="Tutup dialog"
			onclick={() => {
				if (!resetting) resetTarget = null;
			}}
			disabled={resetting}
		></button>

		<div
			class="relative w-full max-w-sm rounded-3xl border border-slate-200/80 bg-white p-5 shadow-2xl dark:border-slate-800 dark:bg-slate-900"
			role="dialog"
			aria-modal="true"
			aria-labelledby="reset-password-title"
		>
			<form
				onsubmit={(event) => {
					event.preventDefault();
					void confirmReset();
				}}
			>
			<h2 id="reset-password-title" class="text-base font-semibold">Reset password</h2>
			<p class="mt-1.5 text-sm leading-relaxed text-slate-500 dark:text-slate-400">
				Password baru untuk <span class="font-medium">@{resetTarget.username}</span>. Semua sesi
				akun ini akan dikeluarkan.
			</p>

			<label class="mt-4 block text-xs font-medium text-slate-600 dark:text-slate-300">
				Password baru
				<input
					bind:value={resetPassword}
					type="password"
					required
					minlength={12}
					autocomplete="new-password"
					placeholder="Minimal 12 karakter"
					class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-normal text-slate-900 outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:text-slate-100 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
				/>
			</label>

			{#if resetError}
				<p
					role="alert"
					class="mt-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
				>
					{resetError}
				</p>
			{/if}

			<div class="mt-5 flex gap-2">
				<button
					type="button"
					onclick={() => {
						if (!resetting) resetTarget = null;
					}}
					disabled={resetting}
					class="flex-1 rounded-xl border border-slate-200 bg-white px-4 py-2.5 text-sm font-semibold text-slate-700 transition hover:bg-slate-50 disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950/40 dark:text-slate-200 dark:hover:bg-slate-800"
				>
					Batal
				</button>
				<button
					type="submit"
					disabled={resetting}
					class="flex-1 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2.5 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 disabled:opacity-60"
				>
					{resetting ? 'Menyimpan…' : 'Simpan'}
				</button>
			</div>
			</form>
		</div>
	</div>
{/if}
