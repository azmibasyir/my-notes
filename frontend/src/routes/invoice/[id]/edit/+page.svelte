<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import InvoiceAppShell from '#lib/components/InvoiceAppShell.svelte';
	import InvoiceForm from '#lib/components/InvoiceForm.svelte';
	import type { Invoice } from '#lib/types';

	let invoice = $state<Invoice | null>(null);
	let loading = $state(true);
	let error = $state('');

	const id = $derived(Number(page.params.id));

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			invoice = await api.getInvoice(id);
			const editable =
				(invoice.status === 'Draft' || invoice.status === 'Unpaid' || invoice.status === 'Overdue') &&
				invoice.paid_total === 0;
			if (!editable) {
				error = 'Invoice yang sudah dibayar (Paid / Partially Paid) atau dibatalkan tidak bisa diubah.';
			}
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Finvoice', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat invoice.';
		} finally {
			loading = false;
		}
	}
</script>

<svelte:head><title>Ubah Invoice — My Notes</title></svelte:head>

<InvoiceAppShell>
	{#if loading}
		<div class="p-6 text-sm text-slate-400">Memuat…</div>
	{:else if error}
		<div class="p-6">
			<p class="text-sm text-rose-600 dark:text-rose-300" role="alert">{error}</p>
			<a href="/invoice/{id}" class="mt-2 inline-block text-sm underline">Kembali ke invoice</a>
		</div>
	{:else if invoice}
		<InvoiceForm {invoice} />
	{/if}
</InvoiceAppShell>
