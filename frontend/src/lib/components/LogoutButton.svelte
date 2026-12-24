<script lang="ts">
	import { t } from '#lib/i18n.svelte';

	let {
		onLogout,
		/** `full` shows icon + label; `compact` shows only the icon (still labelled for assistive tech). */
		variant = 'full',
		class: extraClass = ''
	}: {
		onLogout: () => void;
		variant?: 'full' | 'compact';
		class?: string;
	} = $props();
</script>

{#if variant === 'compact'}
	<button
		type="button"
		onclick={onLogout}
		class="grid size-10 shrink-0 place-items-center rounded-xl border border-rose-200 bg-rose-50 text-rose-600 transition hover:bg-rose-100 hover:text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300 dark:hover:bg-rose-950/50 {extraClass}"
		aria-label={t('logout')}
		title={t('logout')}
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
{:else}
	<button
		type="button"
		onclick={onLogout}
		class="inline-flex shrink-0 items-center gap-1.5 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm font-semibold text-rose-600 transition hover:bg-rose-100 hover:text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300 dark:hover:bg-rose-950/50 {extraClass}"
		aria-label={t('logout')}
		title={t('logout')}
	>
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="2"
			stroke-linecap="round"
			stroke-linejoin="round"
			class="size-4"
			aria-hidden="true"
		>
			<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
			<path d="m16 17 5-5-5-5" />
			<path d="M21 12H9" />
		</svg>
		<span class="hidden sm:inline">{t('logoutShort')}</span>
	</button>
{/if}
