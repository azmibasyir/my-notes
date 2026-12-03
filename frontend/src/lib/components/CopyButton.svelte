<script lang="ts">
	import { onMount } from 'svelte';

	let {
		value,
		label = 'Salin',
		ariaLabel = 'Salin',
		compact = false
	}: {
		value: string;
		label?: string;
		ariaLabel?: string;
		compact?: boolean;
	} = $props();

	let copied = $state(false);
	let failed = $state(false);
	let timer: ReturnType<typeof setTimeout> | undefined;

	onMount(() => () => clearTimeout(timer));

	async function writeClipboard(text: string) {
		if (navigator.clipboard?.writeText) {
			await navigator.clipboard.writeText(text);
			return;
		}

		const area = document.createElement('textarea');
		area.value = text;
		area.setAttribute('readonly', '');
		area.style.position = 'fixed';
		area.style.opacity = '0';
		document.body.appendChild(area);
		area.select();
		const ok = document.execCommand('copy');
		document.body.removeChild(area);
		if (!ok) throw new Error('Clipboard tidak tersedia.');
	}

	async function copy() {
		clearTimeout(timer);
		failed = false;
		try {
			await writeClipboard(value);
			copied = true;
		} catch {
			copied = false;
			failed = true;
		}
		timer = setTimeout(() => {
			copied = false;
			failed = false;
		}, 1600);
	}
</script>

<button
	type="button"
	onclick={copy}
	disabled={!value}
	class="inline-flex shrink-0 items-center justify-center gap-1 rounded-lg border border-slate-200 bg-white/80 font-medium text-slate-500 transition hover:border-indigo-200 hover:text-indigo-600 disabled:cursor-not-allowed disabled:opacity-40 dark:border-slate-700 dark:bg-slate-950/40 dark:text-slate-400 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300 {compact
		? 'size-7 px-0'
		: 'px-2 py-1 text-[11px]'}"
	aria-label={failed ? 'Gagal menyalin' : copied ? 'Tersalin' : ariaLabel}
	title={failed ? 'Gagal menyalin' : copied ? 'Tersalin' : ariaLabel}
>
	{#if failed}
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="2"
			stroke-linecap="round"
			class="size-3.5"
			aria-hidden="true"
		>
			<path d="M18 6 6 18M6 6l12 12" />
		</svg>
	{:else if copied}
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="2.2"
			stroke-linecap="round"
			stroke-linejoin="round"
			class="size-3.5"
			aria-hidden="true"
		>
			<path d="m5 12 5 5L20 7" />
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
			class="size-3.5"
			aria-hidden="true"
		>
			<rect width="8" height="4" x="8" y="2" rx="1" />
			<path d="M8 4H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-2" />
		</svg>
	{/if}
	{#if !compact}<span>{failed ? 'Gagal' : copied ? 'Disalin' : label}</span>{/if}
</button>
<span class="sr-only" aria-live="polite">{failed ? 'Gagal menyalin' : copied ? 'Tersalin' : ''}</span>
