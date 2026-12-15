<script lang="ts">
	import type { AppVersion } from '#lib/types';

	let { version, class: className = '' }: { version: AppVersion | null; class?: string } =
		$props();

	const commitDate = $derived(
		version?.commitDate
			? new Intl.DateTimeFormat('id-ID', {
					day: 'numeric',
					month: 'short',
					year: 'numeric'
				}).format(new Date(version.commitDate))
			: ''
	);

	const title = $derived(
		version
			? [
					`My Notes v${version.version}`,
					version.commit !== 'unknown' ? `commit ${version.commit}` : '',
					commitDate ? `rilis ${commitDate}` : ''
				]
					.filter(Boolean)
					.join(' · ')
			: ''
	);
</script>

{#if version}
	<span
		class="inline-flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-[11px] leading-none text-slate-400 dark:text-slate-500 {className}"
		{title}
	>
		<span>v{version.version}</span>
		{#if version.commit !== 'unknown'}
			<span aria-hidden="true">·</span>
			<span class="font-mono">{version.commit}</span>
		{/if}
		{#if commitDate}
			<span aria-hidden="true">·</span>
			<time datetime={version.commitDate ?? undefined}>{commitDate}</time>
		{/if}
	</span>
{/if}
