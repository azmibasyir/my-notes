<script lang="ts">
	import { i18n, setLocale, t, type Locale } from '#lib/i18n.svelte';

	/** Compact "ID / EN" segmented switch; renders the active locale as a pill. */
	const options: { value: Locale; label: string }[] = [
		{ value: 'id', label: 'ID' },
		{ value: 'en', label: 'EN' }
	];
</script>

<div
	class="inline-flex shrink-0 items-center rounded-lg border border-slate-200 bg-white p-0.5 text-[10px] font-semibold dark:border-slate-700 dark:bg-slate-900"
	role="group"
	aria-label={t('langLabel')}
>
	{#each options as option (option.value)}
		<button
			type="button"
			onclick={() => setLocale(option.value)}
			aria-pressed={i18n.locale === option.value}
			class="rounded-md px-2 py-1 transition {i18n.locale === option.value
				? 'bg-indigo-50 text-indigo-700 dark:bg-indigo-500/15 dark:text-indigo-300'
				: 'text-slate-400 hover:text-slate-700 dark:text-slate-500 dark:hover:text-slate-200'}"
		>
			{option.label}
		</button>
	{/each}
</div>
