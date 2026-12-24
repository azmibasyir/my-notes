<script lang="ts">
	import '../app.css';
	import { onMount } from 'svelte';
	import { i18n } from '#lib/i18n.svelte';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	// Keep <html lang> in sync with the selected language (accessibility, hyphenation).
	$effect(() => {
		if (typeof document !== 'undefined') document.documentElement.lang = i18n.locale;
	});

	onMount(() => {
		document.documentElement.lang = i18n.locale;
	});
</script>

<svelte:head>
	<title>My Notes</title>
	<meta name="description" content="Catatan pribadi yang cepat, rapi, dan responsif." />
</svelte:head>

{@render children()}
