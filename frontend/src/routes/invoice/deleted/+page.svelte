<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import { formatRupiah } from '#lib/format';
	import { formatDate } from '#lib/invoice';
	import InvoiceAppShell from '#lib/components/InvoiceAppShell.svelte';
	import InvoiceStatusBadge from '#lib/components/InvoiceStatusBadge.svelte';
	import { t, tf } from '#lib/i18n.svelte';
	import type { Invoice } from '#lib/types';

	let invoices = $state<Invoice[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let error = $state('');
	let notice = $state('');
	let restoring = $state<number | null>(null);
	const limit = 50;

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			const data = await api.listInvoices({ deleted: true, limit, offset: 0 });
			invoices = data.items ?? [];
			total = data.total ?? 0;
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Finvoice%2Fdeleted', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat invoice terhapus.';
		} finally {
			loading = false;
		}
	}

	async function restore(inv: Invoice) {
		if (restoring !== null) return;
		restoring = inv.id;
		error = '';
		notice = '';
		try {
			await api.restoreInvoice(inv.id);
			notice = tf('deletedRestored', { name: inv.number ?? inv.customer_name });
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal memulihkan invoice.';
		} finally {
			restoring = null;
		}
	}
</script>

<svelte:head><title>Invoice Terhapus — My Notes</title></svelte:head>

<InvoiceAppShell>
	<div class="mx-auto w-full max-w-5xl p-4 sm:p-6">
		<header class="mb-4 flex flex-wrap items-center justify-between gap-3">
			<div>
				<h1 class="text-xl font-bold tracking-tight">{t('deletedTitle')}</h1>
				<p class="text-xs text-slate-500 dark:text-slate-400">
					{t('deletedSubtitle')}
				</p>
			</div>
			<a href="/invoice" class="text-sm font-medium text-slate-500 hover:text-slate-900 dark:text-slate-400">
				{t('deletedBack')}
			</a>
		</header>

		{#if notice}
			<p role="status" class="mb-3 rounded-xl border border-emerald-200 bg-emerald-50 px-3 py-2 text-sm text-emerald-700 dark:border-emerald-900/60 dark:bg-emerald-950/30 dark:text-emerald-300">
				{notice}
			</p>
		{/if}
		{#if error}
			<p role="alert" class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300">
				{error}
			</p>
		{/if}

		<div class="overflow-x-auto rounded-2xl border border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900">
			<table class="w-full text-left text-sm">
				<thead class="border-b border-slate-200 text-[11px] uppercase tracking-wide text-slate-400 dark:border-slate-800">
					<tr>
						<th class="px-3 py-2 font-semibold">{t('deletedColNo')}</th>
						<th class="px-3 py-2 font-semibold">{t('deletedColCustomer')}</th>
						<th class="px-3 py-2 font-semibold">{t('deletedColDate')}</th>
						<th class="px-3 py-2 font-semibold">{t('deletedColStatus')}</th>
						<th class="px-3 py-2 text-right font-semibold">{t('deletedColTotal')}</th>
						<th class="px-3 py-2 font-semibold">{t('deletedColDeleted')}</th>
						<th class="px-3 py-2 text-right font-semibold">{t('deletedColActions')}</th>
					</tr>
				</thead>
				<tbody>
					{#if loading}
						<tr><td colspan="7" class="px-3 py-10 text-center text-sm text-slate-400">{t('loading')}</td></tr>
					{:else if invoices.length === 0}
						<tr><td colspan="7" class="px-3 py-12 text-center text-sm text-slate-400">{t('deletedEmpty')}</td></tr>
					{:else}
						{#each invoices as inv (inv.id)}
							<tr class="border-b border-slate-100 last:border-0 dark:border-slate-800/60">
								<td class="px-3 py-2 font-mono text-xs">
									<a href="/invoice/{inv.id}" class="text-indigo-600 hover:underline dark:text-indigo-300">{inv.number ?? '—'}</a>
								</td>
								<td class="px-3 py-2 font-medium">{inv.customer_name}</td>
								<td class="px-3 py-2 whitespace-nowrap text-slate-500 dark:text-slate-400">{formatDate(inv.invoice_date)}</td>
								<td class="px-3 py-2"><InvoiceStatusBadge status={inv.status} /></td>
								<td class="px-3 py-2 text-right tabular-nums">{formatRupiah(inv.grand_total)}</td>
								<td class="px-3 py-2 whitespace-nowrap text-xs text-slate-500 dark:text-slate-400">
									{inv.deleted_at ? new Date(inv.deleted_at).toLocaleString('id-ID') : '—'}
								</td>
								<td class="px-3 py-2 text-right">
									<button
										type="button"
										disabled={restoring !== null}
										onclick={() => void restore(inv)}
										class="rounded-lg border border-slate-200 px-2 py-1 text-xs font-semibold text-indigo-600 hover:border-indigo-300 disabled:opacity-50 dark:border-slate-700 dark:text-indigo-300"
									>
										{restoring === inv.id ? t('deletedRestoring') : t('deletedRestore')}
									</button>
								</td>
							</tr>
						{/each}
					{/if}
				</tbody>
			</table>
		</div>
		{#if total > invoices.length}
			<p class="mt-2 text-xs text-slate-500">Menampilkan {invoices.length} dari {total} invoice terhapus.</p>
		{/if}
	</div>
</InvoiceAppShell>
