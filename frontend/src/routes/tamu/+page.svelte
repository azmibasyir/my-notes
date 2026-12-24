<script lang="ts">
	import { page } from '$app/state';
	import LanguageSwitch from '#lib/components/LanguageSwitch.svelte';
	import AppFooter from '#lib/components/AppFooter.svelte';
	import { t } from '#lib/i18n.svelte';
	import type { SessionUser } from '#lib/types';

	// Anonymous visitors arrive here from the login page's "Lanjut sebagai tamu".
	// Accounts that open the route see the same cards without the guest notice.
	const isGuest = $derived(!page.data.user);
	const user = $derived(page.data.user as SessionUser | null);

	const initials = $derived.by(() => {
		const name = user?.displayName || user?.username || '';
		return name
			.split(' ')
			.filter(Boolean)
			.map((part) => part[0])
			.join('')
			.slice(0, 2)
			.toUpperCase();
	});
</script>

<svelte:head>
	<title>{t('tamuTitle')}</title>
	<meta name="description" content="Pilih fitur yang bisa dipakai tanpa akun: BagiBill atau Kocok Arisan." />
</svelte:head>

<div class="min-h-dvh bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
	<header
		class="sticky top-0 z-20 border-b border-slate-200/70 bg-slate-50/85 backdrop-blur-md dark:border-slate-800/80 dark:bg-slate-950/80"
		style="padding-top: env(safe-area-inset-top);"
	>
		<div class="mx-auto flex max-w-3xl items-center gap-3 px-4 py-3 sm:px-6">
			{#if isGuest}
				<a
					href="/login"
					class="grid size-10 shrink-0 place-items-center rounded-xl border border-slate-200/80 bg-white/90 text-slate-500 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-400 dark:hover:text-slate-100"
					aria-label={t('backToLogin')}
					title={t('backToLogin')}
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
			{:else}
				<span
					class="grid size-10 shrink-0 place-items-center rounded-xl bg-gradient-to-br from-indigo-500 to-violet-500 text-xs font-bold text-white shadow-lg shadow-indigo-500/25"
					aria-hidden="true"
				>{initials || 'MN'}</span>
			{/if}

			<div class="min-w-0 flex-1">
				<h1 class="truncate text-base font-semibold tracking-tight">
					{isGuest ? 'Mode tamu' : 'Pilih fitur'}
				</h1>
				<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">
					{isGuest ? 'Pilih fitur yang mau dipakai' : user?.displayName || user?.username || ''}
				</p>
			</div>

			<LanguageSwitch />
			{#if isGuest}
				<a
					href="/login?next=%2Ftamu"
					class="inline-flex shrink-0 items-center justify-center rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-sm font-semibold text-slate-700 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
				>
					Masuk
				</a>
			{:else}
				<a
					href="/"
					class="inline-flex shrink-0 items-center justify-center rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-sm font-semibold text-slate-700 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
				>
					Buka catatan
				</a>
			{/if}
		</div>
	</header>

	<main class="mx-auto w-full max-w-3xl px-4 pb-16 pt-5 sm:px-6">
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
					Kamu masuk sebagai <strong>tamu</strong>. Data tersimpan di perangkat ini (30 hari).
					<a href="/login?next=%2Ftamu" class="font-semibold underline underline-offset-2">Masuk</a>
					untuk menghapus batasan.
				</span>
			</p>
		{/if}

		<div class="mt-4 grid gap-4 sm:grid-cols-2">
			<a
				href="/billsplit"
				class="group flex flex-col rounded-3xl border border-slate-200/80 bg-white p-5 shadow-sm transition hover:-translate-y-0.5 hover:border-indigo-300 hover:shadow-lg hover:shadow-indigo-500/10 dark:border-slate-800 dark:bg-slate-900/70 dark:hover:border-indigo-500/50"
			>
				<span
					class="grid size-11 place-items-center rounded-2xl bg-gradient-to-br from-sky-500 to-indigo-500 text-white shadow-lg shadow-indigo-500/25"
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
						class="size-5"
					>
						<path d="M3 5h18l-7 8v6l-4 2v-8Z" />
					</svg>
				</span>
				<h2 class="mt-3 text-base font-semibold tracking-tight">{t('tamuBillsplit')}</h2>
				<p class="mt-1 text-sm leading-relaxed text-slate-500 dark:text-slate-400">
					Bagi biaya struk ke teman. Scan atau isi manual, lalu bagikan link.
				</p>
				<div class="mt-3 flex flex-wrap gap-1.5">
					<span
						class="rounded-full border border-slate-200 px-2 py-0.5 text-[11px] font-semibold text-slate-500 dark:border-slate-700 dark:text-slate-400"
					>
						{t('tamuBillsplit')}
					</span>
					<span
						class="rounded-full border border-slate-200 px-2 py-0.5 text-[11px] font-semibold text-slate-500 dark:border-slate-700 dark:text-slate-400"
					>
						{t('guestBackNotes')}
					</span>
				</div>
				<span class="mt-auto pt-4 text-sm font-semibold text-indigo-600 dark:text-indigo-300">
					Buka BagiBill →
				</span>
			</a>

			<a
				href="/kocok-arisan"
				class="group flex flex-col rounded-3xl border border-slate-200/80 bg-white p-5 shadow-sm transition hover:-translate-y-0.5 hover:border-indigo-300 hover:shadow-lg hover:shadow-indigo-500/10 dark:border-slate-800 dark:bg-slate-900/70 dark:hover:border-indigo-500/50"
			>
				<span
					class="grid size-11 place-items-center rounded-2xl bg-gradient-to-br from-amber-500 to-orange-500 text-white shadow-lg shadow-orange-500/25"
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
						class="size-5"
					>
						<rect width="18" height="18" x="3" y="3" rx="2" />
						<circle cx="8.5" cy="8.5" r="1" fill="currentColor" stroke="none" />
						<circle cx="15.5" cy="8.5" r="1" fill="currentColor" stroke="none" />
						<circle cx="12" cy="12" r="1" fill="currentColor" stroke="none" />
						<circle cx="8.5" cy="15.5" r="1" fill="currentColor" stroke="none" />
						<circle cx="15.5" cy="15.5" r="1" fill="currentColor" stroke="none" />
					</svg>
				</span>
				<h2 class="mt-3 text-base font-semibold tracking-tight">{t('tamuKocok')}</h2>
				<p class="mt-1 text-sm leading-relaxed text-slate-500 dark:text-slate-400">
					Tentukan siapa yang dapat arisan. Tulis nama pesertanya, lalu kocok.
				</p>
				<div class="mt-3 flex flex-wrap gap-1.5">
					<span
						class="rounded-full border border-slate-200 px-2 py-0.5 text-[11px] font-semibold text-slate-500 dark:border-slate-700 dark:text-slate-400"
					>
						{t('guestReadParticipants')}
					</span>
					<span
						class="rounded-full border border-slate-200 px-2 py-0.5 text-[11px] font-semibold text-slate-500 dark:border-slate-700 dark:text-slate-400"
					>
						{t('guestBackNotes')}
					</span>
				</div>
				<span class="mt-auto pt-4 text-sm font-semibold text-indigo-600 dark:text-indigo-300">
					Buka Kocok Arisan →
				</span>
			</a>
		</div>

		<p class="mt-5 text-center text-[11px] leading-relaxed text-slate-400 dark:text-slate-600">
			{t('tamuBackNotes')}
			{#if isGuest}
				<a href="/login?next=%2Ftamu" class="font-semibold text-slate-500 underline underline-offset-2 dark:text-slate-400">
					Masuk ke akun
				</a>
			{:else}
				<a href="/" class="font-semibold text-slate-500 underline underline-offset-2 dark:text-slate-400">
					Kembali ke catatan
				</a>
			{/if}
		</p>
			<AppFooter version={page.data.version} />
	</main>
</div>
