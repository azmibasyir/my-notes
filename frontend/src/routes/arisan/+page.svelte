<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import DuckRace from '#lib/components/DuckRace.svelte';
	import {
		countdownLabel,
		formatDateTime,
		formatRupiah,
		formatShortDateTime
	} from '#lib/format';
	import type {
		ArisanCadence,
		ArisanDraw,
		ArisanGroup,
		ArisanParticipant,
		ArisanState
	} from '#lib/types';

	const cadences: { value: ArisanCadence; label: string }[] = [
		{ value: 'weekly', label: '1 minggu sekali' },
		{ value: 'biweekly', label: '2 minggu sekali' },
		{ value: 'monthly', label: '1 bulan sekali' }
	];

	const raceDurationPresets = [
		{ seconds: 5, label: 'Cepat' },
		{ seconds: 15, label: 'Normal' },
		{ seconds: 30, label: 'Seru' },
		{ seconds: 60, label: 'Dramatis' }
	];

	const avatarColors = ['#6366f1', '#8b5cf6', '#f59e0b', '#10b981', '#38bdf8', '#fb7185'];
	const GROUP_STORAGE_KEY = 'my-notes-arisan-group';

	let groups = $state<ArisanGroup[]>([]);
	let selectedId = $state<string | null>(null);
	let arisan = $state<ArisanState | null>(null);
	let loading = $state(true);
	let detailLoading = $state(false);
	let error = $state('');
	let nowMs = $state(Date.now());
	let theme = $state<'light' | 'dark'>('light');

	let newGroupName = $state('');
	let creatingGroup = $state(false);
	let groupError = $state('');
	let deletingGroup = $state(false);
	let deleteDialogOpen = $state(false);
	let deleteError = $state('');

	let resetTarget = $state<ArisanDraw | null>(null);
	let resettingDraw = $state(false);
	let resetDrawError = $state('');

	let newName = $state('');
	let adding = $state(false);
	let addError = $state('');
	let confirmRemoveId = $state<string | null>(null);
	let removeTimer: ReturnType<typeof setTimeout> | undefined;

	let drawing = $state(false);
	let drawError = $state('');
	let race = $state<{
		participants: ArisanParticipant[];
		winnerId: string;
		pot: number;
		durationSeconds: number;
	} | null>(null);

	let confirmReset = $state(false);
	let resetting = $state(false);
	let resetTimer: ReturnType<typeof setTimeout> | undefined;

	let formName = $state('');
	let formAmount = $state('0');
	let formCadence = $state<ArisanCadence>('weekly');
	let formNextDraw = $state('');
	let formRaceDuration = $state('30');
	let savingSettings = $state(false);
	let settingsMessage = $state('');
	let settingsError = $state('');

	const participants = $derived(arisan?.participants ?? []);
	const eligible = $derived(participants.filter((participant) => !participant.wonAt));
	const cycleComplete = $derived(participants.length > 0 && eligible.length === 0);
	const group = $derived(arisan?.group ?? null);
	const due = $derived(group ? new Date(group.nextDrawAt).getTime() <= nowMs : false);
	const canDraw = $derived(due && participants.length >= 2 && eligible.length > 0 && !drawing);
	const pot = $derived((group?.amount ?? 0) * participants.length);
	const cadenceLabel = $derived(
		cadences.find((option) => option.value === group?.cadence)?.label ?? ''
	);
	const latestDraw = $derived.by(() => {
		const current = arisan;
		if (!current) return null;
		return current.draws.find((draw) => draw.cycle === current.group.cycle) ?? null;
	});

	onMount(() => {
		theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
		const tick = setInterval(() => (nowMs = Date.now()), 1000);
		void load();

		return () => {
			clearInterval(tick);
			clearTimeout(removeTimer);
			clearTimeout(resetTimer);
		};
	});

	function storedGroupId(): string | null {
		try {
			return localStorage.getItem(GROUP_STORAGE_KEY);
		} catch {
			return null;
		}
	}

	function rememberGroup(id: string | null) {
		try {
			if (id) localStorage.setItem(GROUP_STORAGE_KEY, id);
			else localStorage.removeItem(GROUP_STORAGE_KEY);
		} catch {
			// Storage can be unavailable in private modes; selection still works in memory.
		}
	}

	function errorMessage(err: unknown, fallback: string): string {
		if (err instanceof api.UnauthorizedError) {
			void goto(`/login?next=${encodeURIComponent('/arisan')}`, { replaceState: true });
			return '';
		}
		return err instanceof Error ? err.message : fallback;
	}

	async function load() {
		loading = true;
		error = '';
		try {
			const list = await api.listArisan();
			groups = list.groups;
			const preferred = selectedId ?? storedGroupId();
			const id = groups.find((item) => item.id === preferred)?.id ?? groups[0]?.id ?? null;
			selectedId = id;
			rememberGroup(id);
			if (id) {
				await loadDetail(id, true);
			} else {
				arisan = null;
			}
		} catch (err) {
			error = errorMessage(err, 'Gagal memuat arisan.');
		} finally {
			loading = false;
		}
	}

	async function loadDetail(id: string, syncForm: boolean) {
		detailLoading = true;
		try {
			const detail = await api.getArisan(id);
			arisan = detail;
			if (syncForm) applySettings(detail.group);
		} catch (err) {
			error = errorMessage(err, 'Gagal memuat arisan.');
		} finally {
			detailLoading = false;
		}
	}

	async function selectGroup(id: string) {
		if (id === selectedId) return;
		selectedId = id;
		rememberGroup(id);
		arisan = null;
		error = '';
		settingsMessage = '';
		settingsError = '';
		addError = '';
		drawError = '';
		deleteDialogOpen = false;
		deleteError = '';
		resetTarget = null;
		resetDrawError = '';
		confirmRemoveId = null;
		confirmReset = false;
		clearTimeout(removeTimer);
		clearTimeout(resetTimer);
		await loadDetail(id, true);
	}

	async function refreshGroups() {
		groups = (await api.listArisan()).groups;
	}

	async function refreshCurrent() {
		if (!selectedId) return;
		const detail = await api.getArisan(selectedId);
		arisan = detail;
	}

	async function createGroup(event: SubmitEvent) {
		event.preventDefault();
		const name = newGroupName.trim();
		if (!name || creatingGroup) return;

		creatingGroup = true;
		groupError = '';
		try {
			const created = await api.createArisan(name);
			newGroupName = '';
			await refreshGroups();
			selectedId = created.id;
			rememberGroup(created.id);
			arisan = null;
			await loadDetail(created.id, true);
		} catch (err) {
			groupError = errorMessage(err, 'Gagal membuat arisan.');
		} finally {
			creatingGroup = false;
		}
	}

	function openDeleteDialog() {
		deleteError = '';
		deleteDialogOpen = true;
	}

	async function deleteGroup() {
		if (!selectedId || deletingGroup) return;

		const id = selectedId;
		deletingGroup = true;
		deleteError = '';
		try {
			await api.deleteArisan(id);
			deleteDialogOpen = false;
			arisan = null;
			const list = await api.listArisan();
			groups = list.groups;
			const nextId = groups[0]?.id ?? null;
			selectedId = nextId;
			rememberGroup(nextId);
			if (nextId) await loadDetail(nextId, true);
		} catch (err) {
			deleteError = errorMessage(err, 'Gagal menghapus arisan.');
		} finally {
			deletingGroup = false;
		}
	}

	function openResetDraw(draw: ArisanDraw) {
		resetDrawError = '';
		resetTarget = draw;
	}

	async function resetLatestDraw() {
		if (!selectedId || resettingDraw) return;

		resettingDraw = true;
		resetDrawError = '';
		try {
			const next = await api.resetLatestArisanDraw(selectedId);
			arisan = next;
			applySettings(next.group);
			resetTarget = null;
			drawError = '';
			await refreshGroups();
		} catch (err) {
			resetDrawError = errorMessage(err, 'Gagal mereset undian.');
		} finally {
			resettingDraw = false;
		}
	}

	function applySettings(settings: ArisanGroup) {
		formName = settings.name;
		formAmount = String(settings.amount);
		formCadence = settings.cadence;
		formNextDraw = toLocalInput(settings.nextDrawAt);
		formRaceDuration = String(settings.raceDurationSeconds);
	}

	function toLocalInput(iso: string): string {
		const date = new Date(iso);
		if (Number.isNaN(date.getTime())) return '';
		const pad = (value: number) => String(value).padStart(2, '0');
		return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(
			date.getHours()
		)}:${pad(date.getMinutes())}`;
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

	async function addParticipant(event: SubmitEvent) {
		event.preventDefault();
		const name = newName.trim();
		if (!name || adding || !selectedId) return;

		adding = true;
		addError = '';
		try {
			await api.addArisanParticipant(selectedId, name);
			newName = '';
			await refreshCurrent();
			await refreshGroups();
		} catch (err) {
			addError = errorMessage(err, 'Gagal menambah peserta.');
		} finally {
			adding = false;
		}
	}

	async function removeParticipant(id: string) {
		if (!selectedId) return;

		if (confirmRemoveId !== id) {
			confirmRemoveId = id;
			clearTimeout(removeTimer);
			removeTimer = setTimeout(() => (confirmRemoveId = null), 3000);
			return;
		}

		confirmRemoveId = null;
		clearTimeout(removeTimer);
		addError = '';
		try {
			await api.removeArisanParticipant(selectedId, id);
			await refreshCurrent();
			await refreshGroups();
		} catch (err) {
			addError = errorMessage(err, 'Gagal menghapus peserta.');
		}
	}

	async function saveSettings(event: SubmitEvent) {
		event.preventDefault();
		if (savingSettings || !selectedId) return;

		settingsMessage = '';
		settingsError = '';

		const amount = Number(formAmount);
		if (!Number.isFinite(amount) || amount < 0) {
			settingsError = 'Nominal setoran tidak valid.';
			return;
		}

		const nextDraw = new Date(formNextDraw);
		if (Number.isNaN(nextDraw.getTime())) {
			settingsError = 'Tanggal undian berikutnya tidak valid.';
			return;
		}

		const raceDuration = Number(formRaceDuration);
		if (!Number.isInteger(raceDuration) || raceDuration < 5 || raceDuration > 120) {
			settingsError = 'Durasi animasi harus 5–120 detik.';
			return;
		}

		savingSettings = true;
		try {
			const saved = await api.saveArisanSettings(selectedId, {
				name: formName.trim(),
				amount: Math.round(amount),
				cadence: formCadence,
				nextDrawAt: nextDraw.toISOString(),
				raceDurationSeconds: raceDuration
			});
			if (arisan) arisan = { ...arisan, group: saved };
			applySettings(saved);
			settingsMessage = 'Pengaturan tersimpan.';
			setTimeout(() => (settingsMessage = ''), 2500);
			await refreshGroups();
		} catch (err) {
			settingsError = errorMessage(err, 'Gagal menyimpan pengaturan.');
		} finally {
			savingSettings = false;
		}
	}

	async function startDraw() {
		if (!canDraw || !selectedId) return;

		drawing = true;
		drawError = '';
		try {
			const result = await api.drawArisan(selectedId);
			arisan = {
				group: result.group,
				participants: result.participants,
				draws: result.draws
			};
			applySettings(result.group);
			race = {
				participants: result.participants,
				winnerId: result.winner.id,
				pot: result.group.amount * result.participants.length,
				durationSeconds: result.group.raceDurationSeconds
			};
			await refreshGroups().catch(() => {});
		} catch (err) {
			drawError = errorMessage(err, 'Gagal mengundi.');
		} finally {
			drawing = false;
		}
	}

	async function resetCycle() {
		if (!selectedId) return;

		if (!confirmReset) {
			confirmReset = true;
			clearTimeout(resetTimer);
			resetTimer = setTimeout(() => (confirmReset = false), 4000);
			return;
		}

		confirmReset = false;
		clearTimeout(resetTimer);
		resetting = true;
		drawError = '';
		try {
			const next = await api.resetArisanCycle(selectedId);
			arisan = next;
			applySettings(next.group);
			await refreshGroups();
		} catch (err) {
			drawError = errorMessage(err, 'Gagal memulai putaran baru.');
		} finally {
			resetting = false;
		}
	}
</script>

<svelte:head>
	<title>Arisan · My Notes</title>
	<meta name="description" content="Kelola peserta arisan dan lakukan undian ala duck race." />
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
				<h1 class="truncate text-base font-semibold tracking-tight">Arisan</h1>
				<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">
					{group?.name ?? 'Kelola peserta dan undian'}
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

	<main class="mx-auto w-full max-w-5xl px-4 pb-16 pt-4 sm:px-6 sm:pt-5 lg:px-8">
		{#if loading}
			<div class="grid gap-4 lg:grid-cols-[minmax(0,1fr)_22rem]">
				<div class="space-y-4">
					<div class="h-56 animate-pulse rounded-3xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"></div>
					<div class="h-64 animate-pulse rounded-3xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"></div>
				</div>
				<div class="space-y-4">
					<div class="h-72 animate-pulse rounded-3xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"></div>
					<div class="h-40 animate-pulse rounded-3xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"></div>
				</div>
			</div>
		{:else if error}
			<div
				class="flex flex-wrap items-center gap-3 rounded-2xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
			>
				<span class="flex-1">{error}</span>
				<button
					type="button"
					onclick={() => load()}
					class="rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-rose-500"
				>
					Coba lagi
				</button>
			</div>
		{:else}
			<section
				class="mb-4 rounded-3xl border border-slate-200/80 bg-white p-4 shadow-sm sm:p-5 dark:border-slate-800 dark:bg-slate-900/70"
			>
				<div class="flex items-center justify-between gap-2">
					<h2 class="text-sm font-semibold">Daftar undian</h2>
					<span class="text-[11px] text-slate-400 dark:text-slate-500">
						{groups.length} arisan
					</span>
				</div>

				<form onsubmit={createGroup} class="mt-3 flex gap-2">
					<input
						bind:value={newGroupName}
						maxlength="80"
						placeholder="Nama arisan baru…"
						aria-label="Nama arisan baru"
						class="min-w-0 flex-1 rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					/>
					<button
						type="submit"
						disabled={creatingGroup || !newGroupName.trim()}
						class="shrink-0 rounded-xl bg-slate-900 px-4 py-2 text-sm font-semibold text-white transition hover:bg-slate-800 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-white dark:text-slate-900 dark:hover:bg-slate-200"
					>
						{creatingGroup ? '…' : 'Buat'}
					</button>
				</form>

				{#if groupError}
					<p class="mt-2 text-xs text-rose-500">{groupError}</p>
				{/if}

				{#if groups.length > 0}
					<div class="no-scrollbar mt-3 flex gap-2 overflow-x-auto pb-1">
						{#each groups as item (item.id)}
							{@const active = item.id === selectedId}
							{@const complete =
								item.participantCount > 0 && item.winnerCount === item.participantCount}
							<button
								type="button"
								onclick={() => selectGroup(item.id)}
								aria-pressed={active}
								class="min-w-44 shrink-0 rounded-2xl border px-3 py-2 text-left transition {active
									? 'border-indigo-300 bg-indigo-50 text-indigo-900 ring-2 ring-indigo-100 dark:border-indigo-500/50 dark:bg-indigo-500/15 dark:text-indigo-100 dark:ring-indigo-500/20'
									: 'border-slate-200 bg-white text-slate-700 hover:border-slate-300 hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-950/40 dark:text-slate-200 dark:hover:border-slate-700'}"
							>
								<span class="flex items-center gap-1.5">
									<span class="min-w-0 flex-1 truncate text-sm font-semibold">{item.name}</span>
									{#if complete}
										<span class="text-[10px]" title="Semua peserta sudah menang">✅</span>
									{/if}
								</span>
								<span class="mt-0.5 block text-[10.5px] text-slate-500 dark:text-slate-400">
									{item.winnerCount}/{item.participantCount} menang ·
									{item.participantCount > 0
										? countdownLabel(item.nextDrawAt, nowMs)
										: 'belum ada peserta'}
								</span>
							</button>
						{/each}
					</div>
				{/if}
			</section>

			{#if detailLoading}
				<div class="grid gap-4 lg:grid-cols-[minmax(0,1fr)_22rem]">
					<div class="space-y-4">
						<div class="h-56 animate-pulse rounded-3xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"></div>
						<div class="h-64 animate-pulse rounded-3xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"></div>
					</div>
					<div class="space-y-4">
						<div class="h-72 animate-pulse rounded-3xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"></div>
						<div class="h-40 animate-pulse rounded-3xl border border-slate-200/60 bg-white/70 dark:border-slate-800 dark:bg-slate-900/40"></div>
					</div>
				</div>
			{:else if arisan && group}
				<div class="grid gap-4 lg:grid-cols-[minmax(0,1fr)_22rem]">
					<div class="space-y-4">
						<section
							class="overflow-hidden rounded-3xl border border-slate-200/80 bg-white shadow-sm dark:border-slate-800 dark:bg-slate-900/70"
						>
							<div class="bg-gradient-to-br from-indigo-500 to-violet-500 px-5 py-5 text-white sm:px-6">
								<div class="flex flex-wrap items-start justify-between gap-3">
									<div class="min-w-0">
										<p class="text-[11px] font-semibold uppercase tracking-[0.18em] text-white/70">
											Undian berikutnya
										</p>
										<p class="mt-1 text-lg font-semibold leading-snug sm:text-xl">
											{formatDateTime(group.nextDrawAt)}
										</p>
										<span
											class="mt-2 inline-flex items-center gap-1 rounded-full bg-white/15 px-2.5 py-1 text-[11px] font-medium backdrop-blur"
										>
											{#if due}
												Jatuh tempo — siap diundi
											{:else}
												{countdownLabel(group.nextDrawAt, nowMs)}
											{/if}
										</span>
									</div>

									<div class="rounded-2xl bg-white/10 px-3 py-2 text-right backdrop-blur">
										<p class="text-[10px] uppercase tracking-wider text-white/60">Putaran</p>
										<p class="text-xl font-bold tabular-nums">{group.cycle}</p>
									</div>
								</div>

								<div class="mt-5 grid grid-cols-3 gap-2 text-center">
									<div class="rounded-xl bg-white/10 px-2 py-2">
										<p class="text-[10px] uppercase tracking-wider text-white/60">Peserta</p>
										<p class="text-base font-semibold tabular-nums">{participants.length}</p>
									</div>
									<div class="rounded-xl bg-white/10 px-2 py-2">
										<p class="text-[10px] uppercase tracking-wider text-white/60">Sudah menang</p>
										<p class="text-base font-semibold tabular-nums">
											{participants.length - eligible.length}
										</p>
									</div>
									<div class="rounded-xl bg-white/10 px-2 py-2">
										<p class="text-[10px] uppercase tracking-wider text-white/60">Pot</p>
										<p class="truncate text-base font-semibold">
											{pot > 0 ? formatRupiah(pot) : '—'}
										</p>
									</div>
								</div>
							</div>

							<div class="space-y-3 px-5 py-4 sm:px-6">
								{#if drawError}
									<p
										role="alert"
										class="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
									>
										{drawError}
									</p>
								{/if}

								{#if cycleComplete}
									<div
										class="rounded-xl bg-emerald-50 px-4 py-3 text-sm text-emerald-700 dark:bg-emerald-500/10 dark:text-emerald-300"
									>
										Putaran {group.cycle} selesai — semua peserta sudah pernah menang.
									</div>
									<button
										type="button"
										onclick={resetCycle}
										disabled={resetting}
										class="w-full rounded-xl border border-amber-300 bg-amber-50 px-4 py-2.5 text-sm font-semibold text-amber-700 transition hover:bg-amber-100 disabled:opacity-60 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-300 dark:hover:bg-amber-500/20"
									>
										{resetting
											? 'Memulai…'
											: confirmReset
												? 'Yakin mulai putaran baru?'
												: 'Mulai putaran baru'}
									</button>
								{:else}
									<button
										type="button"
										onclick={startDraw}
										disabled={!canDraw}
										class="flex w-full items-center justify-center gap-2 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-3 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 active:scale-[0.99] disabled:cursor-not-allowed disabled:opacity-50"
									>
										<span aria-hidden="true">🦆</span>
										{drawing
											? 'Menyiapkan undian…'
											: due
												? 'Mulai undian'
												: 'Menunggu jadwal'}
									</button>

									{#if !due}
										<p class="text-center text-[11px] text-slate-400 dark:text-slate-500">
											Undian bisa dimulai saat jatuh tempo
											({countdownLabel(group.nextDrawAt, nowMs)}).
										</p>
									{:else if participants.length < 2}
										<p class="text-center text-[11px] text-slate-400 dark:text-slate-500">
											Tambahkan minimal 2 peserta untuk mengundi.
										</p>
									{:else}
										<p class="text-center text-[11px] text-slate-400 dark:text-slate-500">
											{eligible.length} peserta ikut diundi · {cadenceLabel}
										</p>
									{/if}
								{/if}
							</div>
						</section>

						<section
							class="rounded-3xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-slate-800 dark:bg-slate-900/70"
						>
							<div class="flex items-center justify-between gap-2">
								<h2 class="text-sm font-semibold">Peserta</h2>
								<span class="text-[11px] text-slate-400 dark:text-slate-500">
									{eligible.length} belum menang
								</span>
							</div>

							<form onsubmit={addParticipant} class="mt-3 flex gap-2">
								<input
									bind:value={newName}
									maxlength="60"
									placeholder="Nama peserta…"
									aria-label="Nama peserta baru"
									class="min-w-0 flex-1 rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
								/>
								<button
									type="submit"
									disabled={adding || !newName.trim()}
									class="shrink-0 rounded-xl bg-slate-900 px-4 py-2 text-sm font-semibold text-white transition hover:bg-slate-800 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-white dark:text-slate-900 dark:hover:bg-slate-200"
								>
									{adding ? '…' : 'Tambah'}
								</button>
							</form>

							{#if addError}
								<p class="mt-2 text-xs text-rose-500">{addError}</p>
							{/if}

							{#if participants.length === 0}
								<p
									class="mt-3 rounded-xl border border-dashed border-slate-300/80 bg-slate-50/60 px-4 py-6 text-center text-sm text-slate-400 dark:border-slate-700 dark:bg-slate-950/30 dark:text-slate-500"
								>
									Belum ada peserta. Tambahkan nama-nama yang ikut arisan.
								</p>
							{:else}
								<ul class="mt-2 divide-y divide-slate-100 dark:divide-slate-800">
									{#each participants as participant, index (participant.id)}
										<li class="flex items-center gap-3 py-2.5">
											<span
												class="grid size-8 shrink-0 place-items-center rounded-full text-xs font-bold text-white"
												style="background-color: {avatarColors[index % avatarColors.length]}"
												aria-hidden="true"
											>
												{participant.name.slice(0, 1).toUpperCase()}
											</span>
											<div class="min-w-0 flex-1">
												<p class="truncate text-sm font-medium">{participant.name}</p>
												<p class="text-[11px] text-slate-400 dark:text-slate-500">
													{participant.wonAt
														? `Menang ${formatShortDateTime(participant.wonAt)}`
														: 'Menunggu undian'}
												</p>
											</div>
											{#if participant.wonAt}
												<span class="text-sm" title="Sudah menang" aria-label="Sudah menang">🏆</span>
											{/if}
											<button
												type="button"
												onclick={() => removeParticipant(participant.id)}
												class={confirmRemoveId === participant.id
													? 'rounded-lg bg-rose-50 px-2.5 py-1 text-[11px] font-semibold text-rose-600 dark:bg-rose-500/15 dark:text-rose-300'
													: 'grid size-7 place-items-center rounded-lg text-slate-400 transition hover:bg-rose-50 hover:text-rose-600 dark:hover:bg-rose-500/10 dark:hover:text-rose-400'}
												aria-label="Hapus peserta {participant.name}"
												title="Hapus peserta"
											>
												{#if confirmRemoveId === participant.id}
													Hapus?
												{:else}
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
												{/if}
											</button>
										</li>
									{/each}
								</ul>
							{/if}
						</section>
					</div>

					<div class="space-y-4">
						<section
							class="rounded-3xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-slate-800 dark:bg-slate-900/70"
						>
							<h2 class="text-sm font-semibold">Pengaturan</h2>
							<p class="mt-0.5 truncate text-[11px] text-slate-400 dark:text-slate-500">
								{group.name}
							</p>

							<form onsubmit={saveSettings} class="mt-3 space-y-3">
								<label class="block">
									<span class="text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
										Nama arisan
									</span>
									<input
										bind:value={formName}
										maxlength="80"
										class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
									/>
								</label>

								<label class="block">
									<span class="text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
										Nominal setoran (Rp)
									</span>
									<input
										bind:value={formAmount}
										type="number"
										min="0"
										step="1000"
										inputmode="numeric"
										class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
									/>
								</label>

								<label class="block">
									<span class="text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
										Jadwal undian
									</span>
									<select
										bind:value={formCadence}
										class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
									>
										{#each cadences as option (option.value)}
											<option value={option.value}>{option.label}</option>
										{/each}
									</select>
								</label>

								<label class="block">
									<span class="text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
										Undian berikutnya
									</span>
									<input
										bind:value={formNextDraw}
										type="datetime-local"
										class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
									/>
								</label>

								<div class="block">
									<span class="text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
										Durasi kocok (detik)
									</span>
									<div class="mt-1.5 grid grid-cols-2 gap-1.5 sm:grid-cols-4">
										{#each raceDurationPresets as preset (preset.seconds)}
											<button
												type="button"
												onclick={() => (formRaceDuration = String(preset.seconds))}
												class="rounded-xl border px-2 py-2 text-xs font-semibold transition {Number(formRaceDuration) === preset.seconds
													? 'border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-500/60 dark:bg-indigo-500/10 dark:text-indigo-300'
													: 'border-slate-200 bg-white text-slate-600 hover:border-indigo-300 dark:border-slate-700 dark:bg-slate-950/60 dark:text-slate-300'}"
												aria-pressed={Number(formRaceDuration) === preset.seconds}
											>
												{preset.label}
												<span class="block text-[10px] font-normal opacity-70">{preset.seconds} dtk</span>
											</button>
										{/each}
									</div>
									<label class="mt-2 flex items-center gap-2">
										<span class="shrink-0 text-[10.5px] text-slate-400 dark:text-slate-500">Custom:</span>
										<input
											bind:value={formRaceDuration}
											type="number"
											min="5"
											max="120"
											step="1"
											inputmode="numeric"
											aria-label="Durasi kocok custom (detik)"
											class="w-24 rounded-xl border border-slate-200 bg-white px-3 py-1.5 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
										/>
										<span class="text-[10.5px] text-slate-400 dark:text-slate-500">detik</span>
									</label>
									<span class="mt-1 block text-[10.5px] text-slate-400 dark:text-slate-500">
										Panjang balapan kocok, 5–120 detik. Pilih preset atau isi manual.
									</span>
								</div>

								{#if settingsError}
									<p role="alert" class="text-xs text-rose-500">{settingsError}</p>
								{/if}
								{#if settingsMessage}
									<p class="text-xs text-emerald-600 dark:text-emerald-400">{settingsMessage}</p>
								{/if}

								<button
									type="submit"
									disabled={savingSettings}
									class="w-full rounded-xl bg-slate-900 px-4 py-2.5 text-sm font-semibold text-white transition hover:bg-slate-800 disabled:opacity-60 dark:bg-white dark:text-slate-900 dark:hover:bg-slate-200"
								>
									{savingSettings ? 'Menyimpan…' : 'Simpan pengaturan'}
								</button>
							</form>

							<div class="mt-4 border-t border-slate-100 pt-3 dark:border-slate-800">
								<button
									type="button"
									onclick={openDeleteDialog}
									disabled={deletingGroup}
									class="w-full rounded-xl border border-rose-200 bg-rose-50 px-4 py-2 text-xs font-semibold text-rose-600 transition hover:bg-rose-100 disabled:opacity-60 dark:border-rose-500/40 dark:bg-rose-500/10 dark:text-rose-300 dark:hover:bg-rose-500/20"
								>
									{deletingGroup ? 'Menghapus…' : 'Hapus arisan'}
								</button>
								<p class="mt-1.5 text-[10.5px] leading-relaxed text-slate-400 dark:text-slate-500">
									Menghapus arisan juga menghapus peserta dan riwayatnya.
								</p>
							</div>
						</section>

						<section
							class="rounded-3xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-slate-800 dark:bg-slate-900/70"
						>
							<div class="flex items-center justify-between gap-2">
								<h2 class="text-sm font-semibold">Riwayat undian</h2>
								<span class="text-[11px] text-slate-400 dark:text-slate-500">
									{arisan.draws.length} undian
								</span>
							</div>

							{#if arisan.draws.length === 0}
								<p class="mt-3 text-xs leading-relaxed text-slate-400 dark:text-slate-500">
									Belum ada undian. Riwayat pemenang akan muncul di sini.
								</p>
							{:else}
								<ol class="mt-3 space-y-2">
									{#each arisan.draws as draw (draw.id)}
										<li
											class="flex items-start gap-2.5 rounded-xl bg-slate-50 px-3 py-2 dark:bg-slate-950/40"
										>
											<span class="text-sm" aria-hidden="true">🏆</span>
											<div class="min-w-0 flex-1">
												<p class="truncate text-sm font-medium">{draw.participantName}</p>
												<p class="text-[11px] text-slate-400 dark:text-slate-500">
													{formatShortDateTime(draw.drawnAt)} · Putaran {draw.cycle}
												</p>
											</div>
											{#if latestDraw?.id === draw.id}
												<button
													type="button"
													onclick={() => openResetDraw(draw)}
													class="shrink-0 rounded-lg border border-amber-200 bg-amber-50 px-2 py-1 text-[10.5px] font-semibold text-amber-700 transition hover:bg-amber-100 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-300 dark:hover:bg-amber-500/20"
													title="Batalkan undian terakhir dan kembalikan pemenang ke undian"
												>
													Reset
												</button>
											{/if}
										</li>
									{/each}
								</ol>
								{#if latestDraw}
									<p class="mt-2 text-[10.5px] leading-relaxed text-slate-400 dark:text-slate-500">
										Undian terakhir bisa direset: pemenang kembali ikut undian dan jadwal
										dipulihkan.
									</p>
								{/if}
							{/if}
						</section>
					</div>
				</div>
			{:else}
				<div
					class="rounded-3xl border border-dashed border-slate-300/80 bg-white/60 px-6 py-14 text-center dark:border-slate-700 dark:bg-slate-900/40"
				>
					<div class="text-4xl" aria-hidden="true">🦆</div>
					<h2 class="mt-3 text-base font-semibold">Belum ada undian arisan</h2>
					<p class="mx-auto mt-1.5 max-w-sm text-sm leading-relaxed text-slate-400 dark:text-slate-500">
						Buat arisan pertama lewat kolom di atas, tambahkan peserta, lalu tentukan jadwal
						undian. Kamu bisa membuat lebih dari satu arisan.
					</p>
				</div>
			{/if}
		{/if}
	</main>
</div>

{#if deleteDialogOpen}
	<ConfirmDialog
		title="Hapus arisan ini?"
		message={`Arisan "${group?.name ?? 'ini'}" beserta seluruh peserta dan riwayat undiannya akan dihapus permanen. Tindakan ini tidak bisa dibatalkan.`}
		confirmLabel="Hapus arisan"
		danger
		busy={deletingGroup}
		error={deleteError}
		onCancel={() => {
			if (!deletingGroup) deleteDialogOpen = false;
		}}
		onConfirm={deleteGroup}
	/>
{/if}

{#if resetTarget}
	<ConfirmDialog
		title="Reset undian terakhir?"
		message={`${resetTarget.participantName} akan dikembalikan ke daftar peserta yang belum menang, riwayat undian ini dihapus, dan jadwal undian dipulihkan sehingga bisa diundi ulang.`}
		confirmLabel="Reset undian"
		busy={resettingDraw}
		error={resetDrawError}
		onCancel={() => {
			if (!resettingDraw) {
				resetTarget = null;
				resetDrawError = '';
			}
		}}
		onConfirm={resetLatestDraw}
	/>
{/if}

{#if race}
	<DuckRace
		participants={race.participants}
		winnerId={race.winnerId}
		pot={race.pot}
		durationSeconds={race.durationSeconds}
		onClose={() => (race = null)}
	/>
{/if}

<style>
	.no-scrollbar {
		scrollbar-width: none;
	}

	.no-scrollbar::-webkit-scrollbar {
		display: none;
	}
</style>
