<script lang="ts">
	import { onMount } from 'svelte';
	import LanguageSwitch from '#lib/components/LanguageSwitch.svelte';
	import AppFooter from '#lib/components/AppFooter.svelte';
	import { page } from '$app/state';
	import DuckRace from '#lib/components/DuckRace.svelte';
	import { t, tf } from '#lib/i18n.svelte';
	import {
		drawBlocker,
		drawWinner,
		MAX_NAMES,
		participantId,
		parseNames
	} from '#lib/kocok';
	import type { ArisanParticipant } from '#lib/types';

	// Stateless guest tool: names live only in this component, nothing is stored
	// or sent to the server. The full Arisan (groups, schedule, history) needs an
	// account; the guest banner links there.
	const isGuest = $derived(!page.data.user);

	const AVATAR_COLORS = ['#6366f1', '#8b5cf6', '#f59e0b', '#10b981', '#38bdf8', '#fb7185'];

	const DURATION_PRESETS = $derived([
		{ seconds: 5, label: t('arisanPresetFast') },
		{ seconds: 15, label: t('arisanPresetNormal') },
		{ seconds: 30, label: t('arisanPresetFun') },
		{ seconds: 60, label: t('arisanPresetDramatic') }
	]);
	const DURATION_MIN = 5;
	const DURATION_MAX = 120;

	let rawNames = $state('Budi\nSari\nDewi');
	let theme = $state<'light' | 'dark'>('light');
	let race = $state<{
		participants: ArisanParticipant[];
		winnerId: string;
		pot: number;
		durationSeconds: number;
	} | null>(null);
	let winner = $state<string | null>(null);
	let raceCount = $state(0);
	let durationInput = $state('5');

	const parsed = $derived(parseNames(rawNames));
	const blocker = $derived(drawBlocker(parsed));

	onMount(() => {
		theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
	});

	function toggleTheme() {
		theme = theme === 'dark' ? 'light' : 'dark';
		document.documentElement.classList.toggle('dark', theme === 'dark');
		try {
			localStorage.setItem('my-notes-theme', theme);
		} catch {
			// Storage can be unavailable in private modes; the in-memory theme still works.
		}
	}

	function effectiveDuration(): number {
		const n = Number(durationInput);
		if (!Number.isFinite(n)) return 5;
		return Math.min(DURATION_MAX, Math.max(DURATION_MIN, Math.round(n)));
	}

	function startDraw(event?: SubmitEvent) {
		event?.preventDefault();
		if (blocker) return;
		const names = parsed.names;
		const picked = drawWinner(names);
		const participants: ArisanParticipant[] = names.map((name, index) => ({
			id: participantId(index),
			name,
			createdAt: new Date().toISOString(),
			wonAt: null
		}));
		raceCount += 1;
		race = {
			participants,
			winnerId: participants[names.indexOf(picked)]?.id ?? participants[0].id,
			pot: 0,
			durationSeconds: effectiveDuration()
		};
		winner = picked;
	}

	function clearNames() {
		rawNames = '';
	}

	function closeRace() {
		race = null;
	}

	function drawAgain() {
		if (parsed.names.length < 2) return;
		startDraw();
	}
</script>

<svelte:head>
	<title>Kocok Arisan · My Notes</title>
	<meta name="description" content="Kocok arisan tanpa akun: tulis nama peserta, lalu undi pemenangnya." />
</svelte:head>

<div class="min-h-dvh bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
	<header
		class="sticky top-0 z-20 border-b border-slate-200/70 bg-slate-50/85 backdrop-blur-md dark:border-slate-800/80 dark:bg-slate-950/80"
		style="padding-top: env(safe-area-inset-top);"
	>
		<div class="mx-auto flex w-full max-w-2xl items-center gap-3 px-4 py-3 sm:px-6">
			<a
				href="/tamu"
				class="grid size-10 shrink-0 place-items-center rounded-xl border border-slate-200/80 bg-white/90 text-slate-500 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-400 dark:hover:text-slate-100"
				aria-label={t('guestBackHub')}
				title={t('guestBackHub')}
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
				<h1 class="truncate text-base font-semibold tracking-tight">{t('guestTitle')}</h1>
				<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">
					{t('guestSubtitle')}
				</p>
			</div>

			<LanguageSwitch />
			<button
				type="button"
				onclick={toggleTheme}
				class="grid size-10 shrink-0 place-items-center rounded-xl border border-slate-200/80 bg-white/90 text-slate-500 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-400 dark:hover:text-slate-100"
				aria-label={theme === 'dark' ? t('modeLight') : t('modeDark')}
			>
				{#if theme === 'dark'}
					<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="size-4.5" aria-hidden="true">
						<circle cx="12" cy="12" r="4" />
						<path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41" />
					</svg>
				{:else}
					<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="size-4.5" aria-hidden="true">
						<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z" />
					</svg>
				{/if}
			</button>

			{#if isGuest}
				<a
					href="/login?next=%2Fkocok-arisan"
					class="inline-flex shrink-0 items-center justify-center rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-sm font-semibold text-slate-700 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
				>
					{t('guestSignIn')}
				</a>
			{:else}
				<a
					href="/arisan"
					class="inline-flex shrink-0 items-center justify-center rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-sm font-semibold text-slate-700 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
				>
					Buka arisan
				</a>
			{/if}
		</div>
	</header>

	<main class="mx-auto w-full max-w-2xl px-4 py-5 sm:px-6">
		{#if isGuest}
			<p
				class="flex items-start gap-2.5 rounded-2xl border border-amber-200 bg-amber-50 px-3.5 py-3 text-xs leading-relaxed text-amber-800 dark:border-amber-900/60 dark:bg-amber-950/30 dark:text-amber-300"
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="mt-0.5 size-4 shrink-0"
					aria-hidden="true"
				>
					<circle cx="12" cy="12" r="10" />
					<path d="M12 8v5" />
					<path d="M12 16h.01" />
				</svg>
				<span>
					{t('guestBanner')}
					<a
						href="/login?next=%2Farisan"
						class="font-semibold underline underline-offset-2">{t('guestSignInLink')}</a
					>
					{t('guestBannerRest')}
				</span>
			</p>
		{/if}

		<section class="mt-4 rounded-3xl border border-slate-200/80 bg-white p-4 shadow-sm sm:p-5 dark:border-slate-800 dark:bg-slate-900/70">
			<label for="kocok-names" class="block text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
				Nama peserta
			</label>
			<textarea
				id="kocok-names"
				bind:value={rawNames}
				rows="6"
				placeholder={t('guestNamesPlaceholder')}
				class="mt-1.5 w-full resize-y rounded-xl border border-slate-200 bg-slate-50 px-3 py-2.5 text-sm leading-relaxed outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
			></textarea>

			<div class="mt-2 flex flex-wrap items-center justify-between gap-2 text-xs text-slate-500 dark:text-slate-400">
				<span class="tabular-nums">
					{tf('guestNamesCount', { n: parsed.names.length, max: MAX_NAMES })}
				</span>
				{#if parsed.duplicates > 0}
					<span class="text-amber-700 dark:text-amber-300">
						{tf('guestDuplicates', { n: parsed.duplicates })}
					</span>
				{/if}
			</div>

			{#if parsed.names.length > 0}
				<ul class="mt-3 flex flex-wrap gap-1.5" aria-label="Peserta yang sudah dibaca">
					{#each parsed.names as name, index (name.toLowerCase())}
						<li
							class="inline-flex items-center gap-1.5 rounded-full border border-slate-200 bg-slate-50 py-0.5 pl-1 pr-2.5 text-xs font-semibold dark:border-slate-700 dark:bg-slate-950/50"
						>
							<span
								class="grid size-4.5 place-items-center rounded-full text-[9px] font-bold text-white"
								style="background: {AVATAR_COLORS[index % AVATAR_COLORS.length]}"
								aria-hidden="true"
							>
								{name.slice(0, 1).toUpperCase()}
							</span>
							{name}
						</li>
					{/each}
				</ul>
			{/if}

			<div class="mt-4">
				<span class="block text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
					Durasi kocok (detik)
				</span>
				<div class="mt-1.5 grid grid-cols-2 gap-1.5 sm:grid-cols-4">
					{#each DURATION_PRESETS as preset (preset.seconds)}
						<button
							type="button"
							onclick={() => (durationInput = String(preset.seconds))}
							class="rounded-xl border px-2 py-2 text-xs font-semibold transition {effectiveDuration() === preset.seconds
								? 'border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-500/60 dark:bg-indigo-500/10 dark:text-indigo-300'
								: 'border-slate-200 bg-white text-slate-600 hover:border-indigo-300 dark:border-slate-700 dark:bg-slate-950/60 dark:text-slate-300'}"
							aria-pressed={effectiveDuration() === preset.seconds}
						>
							{preset.label}
							<span class="block text-[10px] font-normal opacity-70">{preset.seconds} dtk</span>
						</button>
					{/each}
				</div>
				<label class="mt-2 flex items-center gap-2">
					<span class="shrink-0 text-[10.5px] text-slate-400 dark:text-slate-500">{t('arisanDurationCustom')}</span>
					<input
						bind:value={durationInput}
						type="number"
						min={DURATION_MIN}
						max={DURATION_MAX}
						step="1"
						inputmode="numeric"
						aria-label={t('arisanDurationCustom')}
						class="w-24 rounded-xl border border-slate-200 bg-white px-3 py-1.5 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					/>
					<span class="text-[10.5px] text-slate-400 dark:text-slate-500">detik (5–120)</span>
				</label>
			</div>

			<form onsubmit={startDraw} class="mt-4 flex flex-col gap-2 sm:flex-row">
				<button
					type="submit"
					disabled={blocker !== null}
					class="flex-1 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-3 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 active:scale-[0.99] disabled:cursor-not-allowed disabled:opacity-50"
				>
					Kocok sekarang 🦆
				</button>
				<button
					type="button"
					onclick={clearNames}
					class="rounded-xl border border-slate-200 px-4 py-3 text-sm font-semibold transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
				>
					Kosongkan
				</button>
			</form>

			{#if blocker}
				<p class="mt-2 text-xs text-amber-700 dark:text-amber-300" role="status">{blocker}</p>
			{:else}
				<p class="mt-2 text-xs text-slate-500 dark:text-slate-400">
					{t('guestDrawHint')}
				</p>
			{/if}
		</section>

		{#if winner}
			<div
				class="mt-4 flex flex-col items-center gap-2 rounded-3xl border border-slate-200/80 bg-white p-5 text-center shadow-sm dark:border-slate-800 dark:bg-slate-900/70"
				aria-live="polite"
			>
				<p class="text-[11px] font-semibold uppercase tracking-[0.18em] text-indigo-500">
					{tf('guestWinner', { n: raceCount })}
				</p>
				<p class="text-2xl font-bold tracking-tight">{winner}</p>
				<p class="text-[11px] text-slate-400 dark:text-slate-500">
					{t('guestWinnerNote')}
				</p>
				<div class="mt-1 flex flex-wrap justify-center gap-2">
					<button
						type="button"
						onclick={drawAgain}
						class="rounded-xl border border-slate-200 px-3.5 py-2 text-xs font-semibold transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
					>
						Kocok lagi
					</button>
					<button
						type="button"
						onclick={() => document.getElementById('kocok-names')?.focus()}
						class="rounded-xl border border-transparent px-3.5 py-2 text-xs font-semibold text-slate-500 transition hover:text-slate-900 dark:text-slate-400 dark:hover:text-slate-100"
					>
						Ubah nama
					</button>
				</div>
			</div>
		{/if}

		<p class="mt-4 text-center text-[11px] leading-relaxed text-slate-400 dark:text-slate-600">
			Tidak ada data yang tersimpan di server. Kalau kamu perlu arisan yang tersimpan (peserta,
			jadwal, riwayat pemenang),
			<a href="/login?next=%2Farisan" class="font-semibold text-slate-500 underline underline-offset-2 dark:text-slate-400">
				masuk ke akun
			</a>.
		</p>
			<AppFooter version={page.data.version} />
	</main>
</div>

{#if race}
	<DuckRace
		participants={race.participants}
		winnerId={race.winnerId}
		pot={race.pot}
		durationSeconds={race.durationSeconds}
		onClose={closeRace}
	/>
{/if}
