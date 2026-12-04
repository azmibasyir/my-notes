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
		onToken,
		onError
	}: {
		siteKey: string;
		/** Action name sent with the token; the API validates it. */
		action?: string;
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

	onMount(() => {
		let cancelled = false;
		let widgetId: string | null = null;

		loadScript()
			.then(() => {
				const turnstile = api();
				if (cancelled || !turnstile || !container) return;

				widgetId = turnstile.render(container, {
					sitekey: siteKey,
					action,
					theme: 'auto',
					callback: (token: string) => onToken(token),
					'expired-callback': () => onToken(''),
					'error-callback': () => {
						onToken('');
						onError?.('Verifikasi keamanan gagal dimuat. Periksa koneksi lalu muat ulang.');
					}
				});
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
			if (widgetId && turnstile) turnstile.remove(widgetId);
		};
	});
</script>

<div class="flex min-h-[65px] w-full items-center justify-center">
	<div bind:this={container}></div>
	{#if !ready && !failed}
		<span class="text-xs text-slate-500 dark:text-slate-400">Memuat verifikasi keamanan…</span>
	{/if}
</div>
