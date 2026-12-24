<script lang="ts">
	import LanguageSwitch from '#lib/components/LanguageSwitch.svelte';
	import LogoutButton from '#lib/components/LogoutButton.svelte';

	let {
		showLogout = true,
		onLogout,
		class: extraClass = ''
	}: {
		showLogout?: boolean;
		onLogout?: () => void;
		class?: string;
	} = $props();
</script>

<div class="flex shrink-0 items-center gap-1.5 {extraClass}">
	<LanguageSwitch />
	{#if showLogout && onLogout}
		<LogoutButton {onLogout} variant="compact" />
	{/if}
</div>
