<script lang="ts">
	import '../app.css';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
</script>

<svelte:head>
	<title>My Notes</title>
	<meta name="description" content="Catatan pribadi yang cepat, rapi, dan responsif." />
</svelte:head>

{@render children()}
