<script lang="ts">
	import { goto } from '$app/navigation';
	import AppFooter from '#lib/components/AppFooter.svelte';
	import { page } from '$app/state';
	import { onMount } from 'svelte';
	import * as api from '#lib/api';
	import AppVersionBadge from '#lib/components/AppVersionBadge.svelte';
	import TurnstileWidget from '#lib/components/TurnstileWidget.svelte';
	import LanguageSwitch from '#lib/components/LanguageSwitch.svelte';
	import { t } from '#lib/i18n.svelte';

	let username = $state('');
	let password = $state('');
	let showPassword = $state(false);
	let remember = $state(true);
	let submitting = $state(false);
	let errorMessage = $state('');

	let configLoaded = $state(false);
	let configError = $state('');
	let turnstileEnabled = $state(false);
	let turnstileSiteKey = $state('');
	let turnstileAction = $state('login');
	let turnstileToken = $state('');
	let turnstileAttempt = $state(0);
	// The app theme comes from app.html (saved preference, else OS). The Turnstile
	// widget uses it instead of its own "auto", which follows the OS and shows a
	// dark widget on a light page when the OS is in dark mode.
	let theme = $state<'light' | 'dark'>('light');

	let canSubmit = $derived(
		!submitting && configLoaded && !configError && (!turnstileEnabled || turnstileToken !== '')
	);

	function nextPath(): string {
		const raw = new URLSearchParams(window.location.search).get('next');
		if (!raw || !raw.startsWith('/') || raw.startsWith('//')) return '/';
		return raw;
	}

	async function loadConfig() {
		configError = '';
		try {
			const config = await api.getAuthConfig();
			turnstileSiteKey = config.turnstileSiteKey ?? '';
			turnstileAction = config.turnstileAction || 'login';
			turnstileEnabled = config.turnstileEnabled && turnstileSiteKey !== '';
			if (config.turnstileEnabled && !turnstileSiteKey) {
				configError = 'Verifikasi keamanan belum dikonfigurasi dengan benar.';
			}
		} catch {
			configError = 'Tidak dapat memuat pengaturan login.';
		} finally {
			configLoaded = true;
		}
	}

	onMount(() => {
		theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
		void loadConfig();
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!canSubmit) return;

		errorMessage = '';
		submitting = true;
		try {
			await api.login(username.trim(), password, remember, turnstileToken || undefined);
			await goto(nextPath(), { replaceState: true });
		} catch (error) {
			errorMessage = error instanceof Error ? error.message : 'Gagal masuk.';
			password = '';
			if (turnstileEnabled) {
				// Tokens are single use; remount the widget for a fresh challenge.
				turnstileToken = '';
				turnstileAttempt += 1;
			}
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head>
	<title>{t('login')} · My Notes</title>
	<meta name="description" content="Masuk ke catatan pribadi kamu." />
</svelte:head>

<div
	class="grid min-h-dvh place-items-center bg-slate-50 px-4 py-10 text-slate-900 dark:bg-slate-950 dark:text-slate-100"
	style="padding-top: max(2.5rem, env(safe-area-inset-top)); padding-bottom: max(2.5rem, env(safe-area-inset-bottom));"
>
	<div class="w-full max-w-sm">
		<div class="flex flex-col items-center text-center">
			<span
				class="grid size-14 place-items-center rounded-2xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-lg shadow-indigo-500/25"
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
					class="size-6"
				>
					<path d="M4 4h11a3 3 0 0 1 3 3v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z" />
					<path d="M18 20a2 2 0 0 0 2-2V7" />
					<path d="M8 8h6M8 12h6M8 16h4" />
				</svg>
			</span>
			<h1 class="mt-4 text-2xl font-semibold tracking-tight">{t('loginTitle')}</h1>
			<p class="mt-1 text-sm text-slate-500 dark:text-slate-400">
				{t('personalNotesSubtitle')}
			</p>
		</div>

		<form
			onsubmit={submit}
			class="mt-7 space-y-4 rounded-3xl border border-slate-200/80 bg-white p-6 shadow-sm dark:border-slate-800 dark:bg-slate-900/70"
		>
			{#if errorMessage}
				<p
					role="alert"
					class="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
				>
					{errorMessage}
				</p>
			{/if}

			<label class="block">
				<span class="text-xs font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
					Username
				</span>
				<input
					bind:value={username}
					type="text"
					name="username"
					autocomplete="username"
					required
					autocapitalize="none"
					spellcheck="false"
					class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-sm outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					placeholder={t('usernamePlaceholder')}
				/>
			</label>

			<div class="block">
				<label for="login-password" class="text-xs font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
					Password
				</label>
				<div class="relative mt-1.5">
					<input
						id="login-password"
						bind:value={password}
						type={showPassword ? 'text' : 'password'}
						name="password"
						autocomplete="current-password"
						required
						class="w-full rounded-xl border border-slate-200 bg-white px-3 py-2.5 pr-11 text-sm outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
						placeholder="••••••••"
					/>
					<button
						type="button"
						onclick={() => (showPassword = !showPassword)}
						aria-label={showPassword ? t('hidePassword') : t('showPassword')}
						aria-pressed={showPassword}
						title={showPassword ? t('hidePassword') : t('showPassword')}
						class="absolute inset-y-0 right-0 grid w-10 place-items-center rounded-r-xl text-slate-400 transition hover:text-slate-700 dark:hover:text-slate-200"
					>
						{#if showPassword}
							<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="size-4.5" aria-hidden="true">
								<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z" />
								<circle cx="12" cy="12" r="3" />
							</svg>
						{:else}
							<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="size-4.5" aria-hidden="true">
								<path d="M9.88 9.88a3 3 0 1 0 4.24 4.24" />
								<path d="M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68" />
								<path d="M6.61 6.61A13.53 13.53 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61" />
								<path d="m2 2 20 20" />
							</svg>
						{/if}
					</button>
				</div>
			</div>

			{#if configError}
				<p
					role="alert"
					class="rounded-xl border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-800 dark:border-amber-900/60 dark:bg-amber-950/30 dark:text-amber-300"
				>
					{configError}
					<button
						type="button"
						onclick={() => {
							configLoaded = false;
							void loadConfig();
						}}
						class="ml-1 font-semibold underline underline-offset-2"
					>
						Coba lagi
					</button>
				</p>
			{:else if turnstileEnabled}
				<div class="flex justify-center">
					{#key turnstileAttempt}
						<TurnstileWidget
							siteKey={turnstileSiteKey}
							action={turnstileAction}
							{theme}
							onToken={(token) => (turnstileToken = token)}
							onError={(message) => (errorMessage = message)}
						/>
					{/key}
				</div>
			{/if}

			<label class="flex items-start gap-2.5 rounded-xl bg-slate-50 px-3 py-2.5 dark:bg-slate-950/50">
				<input
					bind:checked={remember}
					type="checkbox"
					name="remember"
					class="mt-0.5 size-4 shrink-0 rounded border-slate-300 text-indigo-600 accent-indigo-600"
				/>
				<span class="text-xs leading-relaxed text-slate-600 dark:text-slate-300">
					{t('rememberMe')}
					<span class="text-slate-400 dark:text-slate-500">{t('sessionNote')}</span>
				</span>
			</label>

			<button
				type="submit"
				disabled={!canSubmit}
				class="flex w-full items-center justify-center gap-2 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2.5 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 active:scale-[0.99] disabled:cursor-not-allowed disabled:opacity-60"
			>
				{#if submitting}
					<span
						class="size-4 animate-spin rounded-full border-2 border-white/40 border-t-white"
						aria-hidden="true"
					></span>
					Memproses…
				{:else if !configLoaded}
					Memuat…
				{:else}
					Masuk
				{/if}
			</button>
		</form>

		<div class="mt-5 rounded-3xl border border-dashed border-slate-200 p-4 text-center dark:border-slate-800">
			<p class="text-sm font-semibold">{t('noAccount')}</p>
			<p class="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
				{t('guestBanner')}
			</p>
			<p class="mt-1 text-[11px] leading-relaxed text-slate-400 dark:text-slate-600">
				{t('guestBannerRest')}
			</p>
			<a
				href="/tamu"
				class="mt-3 inline-flex w-full items-center justify-center rounded-xl border border-slate-200 bg-white px-4 py-2.5 text-sm font-semibold text-slate-700 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
			>
				{t('continueAsGuest')}
			</a>
		</div>

		<p class="mt-5 text-center text-[11px] leading-relaxed text-slate-400 dark:text-slate-600">
			Tanpa centang, sesi berakhir setelah 12 jam atau saat browser ditutup.
		</p>

		<div class="mt-3 flex items-center justify-center gap-3">
			<LanguageSwitch />
		</div>
		<AppFooter version={page.data.version} />
	</div>
</div>
