<script lang="ts">
	import { onMount } from 'svelte';

	interface TurnstileApi {
		render: (container: HTMLElement, options: Record<string, unknown>) => string;
		remove: (widgetId: string) => void;
	}

	type TurnstileWindow = Window & { turnstile?: TurnstileApi };

	let {
		siteKey,
		action = 'login',
		theme = 'light',
		onToken,
		onError
	}: {
		siteKey: string;
		/** Action name sent with the token; the API validates it. */
		action?: string;
		/**
		 * Widget theme. Pass the app's current theme (`'light'` / `'dark'`).
		 * Turnstile's default `'auto'` follows the OS preference, which renders
		 * a dark widget on a light page when the OS is in dark mode.
		 */
		theme?: 'light' | 'dark';
		/** Receives the challenge token, or '' when it expires or fails. */
		onToken: (token: string) => void;
		onError?: (message: string) => void;
	} = $props();

	const SCRIPT_SRC = 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit';

	let container = $state<HTMLDivElement | null>(null);
	let ready = $state(false);
	let failed = $state(false);

	// Shared across mounts: the script only needs to be injected once, and a
	// failed load should be retryable after a remount.
	let scriptPromise: Promise<void> | null = null;

	// Widget handle and the theme it was rendered with. A theme change removes
	// and re-renders the widget so the iframe picks up the new colors.
	let widgetId: string | null = null;
	let renderedTheme: string | null = null;

	function api(): TurnstileApi | undefined {
		return (window as TurnstileWindow).turnstile;
	}

	function loadScript(): Promise<void> {
		if (api()) return Promise.resolve();
		if (scriptPromise) return scriptPromise;

		scriptPromise = new Promise<void>((resolve, reject) => {
			const script = document.createElement('script');
			script.src = SCRIPT_SRC;
			script.async = true;
			script.defer = true;
			script.addEventListener('load', () => resolve(), { once: true });
			script.addEventListener(
				'error',
				() => {
					script.remove();
					scriptPromise = null;
					reject(new Error('Turnstile script failed to load'));
				},
				{ once: true }
			);
			document.head.appendChild(script);
		});

		return scriptPromise;
	}

	function renderWidget(turnstile: TurnstileApi, currentTheme: string) {
		if (!container) return;
		renderedTheme = currentTheme;
		widgetId = turnstile.render(container, {
			sitekey: siteKey,
			action,
			theme: currentTheme,
			callback: (token: string) => onToken(token),
			'expired-callback': () => onToken(''),
			'error-callback': () => {
				onToken('');
				onError?.('Verifikasi keamanan gagal dimuat. Periksa koneksi lalu muat ulang.');
			}
		});
	}

	onMount(() => {
		let cancelled = false;

		loadScript()
			.then(() => {
				const turnstile = api();
				if (cancelled || !turnstile) return;
				renderWidget(turnstile, theme);
				ready = true;
			})
			.catch(() => {
				if (cancelled) return;
				failed = true;
				onError?.('Tidak dapat memuat verifikasi keamanan. Periksa koneksi lalu muat ulang.');
			});

		return () => {
			cancelled = true;
			const turnstile = api();
			if (widgetId && turnstile) {
				turnstile.remove(widgetId);
				widgetId = null;
				renderedTheme = null;
			}
		};
	});

	// Re-render on theme change (e.g. the user toggles light/dark).
	$effect(() => {
		const currentTheme = theme;
		if (!ready || !widgetId || renderedTheme === currentTheme) return;
		const turnstile = api();
		if (!turnstile) return;
		turnstile.remove(widgetId);
		renderWidget(turnstile, currentTheme);
	});
</script>

<div class="flex min-h-[65px] w-full items-center justify-center">
	<div bind:this={container} class="turnstile-container"></div>
	{#if !ready && !failed}
		<span class="text-xs text-slate-500 dark:text-slate-400">Memuat verifikasi keamanan…</span>
	{/if}
</div>

<style>
	/*
	 * Turnstile renders its widget inside an iframe with a fixed light/dark
	 * chrome and no transparent mode. The container lets the page background
	 * show through around it; the widget itself follows the `theme` prop.
	 */
	.turnstile-container {
		display: flex;
		justify-content: center;
		background: transparent;
	}
</style>
