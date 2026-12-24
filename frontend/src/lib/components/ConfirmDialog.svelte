<script lang="ts">
	import { t } from '#lib/i18n.svelte';
	import { onMount } from 'svelte';

	let {
		title,
		message,
		confirmLabel = 'Ya, lanjutkan',
		cancelLabel = 'Batal',
		danger = false,
		busy = false,
		error = '',
		onConfirm,
		onCancel
	}: {
		title: string;
		message: string;
		confirmLabel?: string;
		cancelLabel?: string;
		danger?: boolean;
		busy?: boolean;
		error?: string;
		onConfirm: () => void;
		onCancel: () => void;
	} = $props();

	let cancelButton: HTMLButtonElement | undefined = $state();

	onMount(() => cancelButton?.focus());

	function handleKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && !busy) onCancel();
	}
</script>

<svelte:window onkeydown={handleKeydown} />

<button
	type="button"
	class="fixed inset-0 z-[70] cursor-default bg-slate-950/65 backdrop-blur-sm"
	aria-label={t('closeDialog')}
	onclick={onCancel}
	disabled={busy}
></button>

<div class="pointer-events-none fixed inset-0 z-[71] grid place-items-center p-4">
	<div
		class="pointer-events-auto w-full max-w-sm rounded-3xl border border-slate-200/80 bg-white p-5 text-center shadow-2xl dark:border-slate-800 dark:bg-slate-900"
		role="dialog"
		aria-modal="true"
		aria-labelledby="confirm-dialog-title"
		aria-describedby="confirm-dialog-message"
	>
		<div
			class="mx-auto grid size-12 place-items-center rounded-full {danger
				? 'bg-rose-50 text-rose-600 dark:bg-rose-500/10 dark:text-rose-300'
				: 'bg-amber-50 text-amber-600 dark:bg-amber-500/10 dark:text-amber-300'}"
		>
			{#if danger}
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="1.8"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-6"
					aria-hidden="true"
				>
					<path d="M3 6h18" />
					<path d="M8 6V4h8v2" />
					<path d="M19 6l-1 14H6L5 6" />
					<path d="M10 11v5M14 11v5" />
				</svg>
			{:else}
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="1.8"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-6"
					aria-hidden="true"
				>
					<path d="M3 7v6h6" />
					<path d="M21 17a9 9 0 0 0-9-9 9 9 0 0 0-7.5 4.2L3 13" />
				</svg>
			{/if}
		</div>

		<h2 id="confirm-dialog-title" class="mt-3 text-base font-semibold">{title}</h2>
		<p
			id="confirm-dialog-message"
			class="mt-1.5 text-sm leading-relaxed text-slate-500 dark:text-slate-400"
		>
			{message}
		</p>

		{#if error}
			<p
				role="alert"
				class="mt-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
			>
				{error}
			</p>
		{/if}

		<div class="mt-5 flex gap-2">
			<button
				bind:this={cancelButton}
				type="button"
				onclick={onCancel}
				disabled={busy}
				class="flex-1 rounded-xl border border-slate-200 bg-white px-4 py-2.5 text-sm font-semibold text-slate-700 transition hover:bg-slate-50 disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950/40 dark:text-slate-200 dark:hover:bg-slate-800"
			>
				{cancelLabel}
			</button>
			<button
				type="button"
				onclick={onConfirm}
				disabled={busy}
				class="flex-1 rounded-xl px-4 py-2.5 text-sm font-semibold text-white shadow-lg transition hover:brightness-110 disabled:opacity-60 {danger
					? 'bg-rose-600 shadow-rose-500/25 hover:bg-rose-500'
					: 'bg-gradient-to-r from-amber-500 to-orange-500 shadow-amber-500/25'}"
			>
				{busy ? 'Memproses…' : confirmLabel}
			</button>
		</div>
	</div>
</div>
