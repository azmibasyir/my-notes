<script lang="ts">
	import AppVersionBadge from '#lib/components/AppVersionBadge.svelte';
	import { t } from '#lib/i18n.svelte';
	import type { AppVersion } from '#lib/types';

	let { version = null }: { version?: AppVersion | null } = $props();
	const year = new Date().getFullYear();
</script>

<footer class="px-4 pb-6 pt-4 text-center text-[11px] leading-relaxed text-slate-400 dark:text-slate-500">
	<p>
		© {year} My Notes · {t('allRightsReserved')}
	</p>
	{#if version}
		<div class="mt-1 flex justify-center">
			<AppVersionBadge {version} />
		</div>
	{/if}
</footer>
