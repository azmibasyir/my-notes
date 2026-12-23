<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import { formatRupiah } from '#lib/format';
	import { formatDate, formatPercentBasis } from '#lib/invoice';
	import { STATUS_LABELS } from '#lib/invoice';
	import type { Invoice, IssuerProfile } from '#lib/types';

	let invoice = $state<Invoice | null>(null);
	let issuer = $state<IssuerProfile | null>(null);
	let loading = $state(true);
	let error = $state('');

	const id = $derived(Number(page.params.id));

	onMount(() => {
		void load().then(() => {
			if (page.url.searchParams.get('print') === '1' && invoice) {
				setTimeout(() => window.print(), 300);
			}
		});
	});

	async function load() {
		loading = true;
		error = '';
		try {
			const [inv, profile] = await Promise.all([
				api.getInvoice(id),
				api.getIssuerProfile().catch(() => null)
			]);
			invoice = inv;
			issuer = profile;
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto(`/login?next=${encodeURIComponent(`/invoice/${id}/preview`)}`, { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat invoice.';
		} finally {
			loading = false;
		}
	}
</script>

<svelte:head>
	<title>{invoice ? `Invoice ${invoice.number ?? invoice.id}` : 'Invoice'} — Cetak</title>
	<style>
		@media print {
			body {
				background: #fff !important;
			}
		}
	</style>
</svelte:head>

<style>
	@media print {
		.no-print {
			display: none !important;
		}
		.sheet {
			box-shadow: none !important;
			border: none !important;
			margin: 0 !important;
			padding: 0 !important;
		}
	}
</style>



<div class="min-h-dvh bg-slate-100 p-4 text-slate-900 sm:p-8 print:bg-white print:p-0">
	<div class="no-print mx-auto mb-4 flex max-w-3xl items-center justify-between">
		<a href="/invoice/{id}" class="text-sm text-slate-500 hover:text-slate-900">← Kembali</a>
		<button
			type="button"
			onclick={() => window.print()}
			class="rounded-xl bg-slate-900 px-4 py-2 text-sm font-semibold text-white print:hidden dark:bg-slate-700"
		>
			Print / Simpan PDF
		</button>
	</div>

	{#if loading}
		<p class="mx-auto max-w-3xl text-sm text-slate-400">Memuat…</p>
	{:else if error}
		<p class="mx-auto max-w-3xl text-sm text-rose-600" role="alert">{error}</p>
	{:else if invoice}
		<article
			class="sheet mx-auto max-w-3xl rounded-xl border border-slate-200 bg-white p-8 shadow-sm"
		>
			<!-- Header: judul dokumen + status -->
			<div class="mb-6 flex flex-wrap items-start justify-between gap-4 border-b border-slate-200 pb-5">
				<div>
					<h1 class="text-2xl font-extrabold tracking-tight">Invoice Pembelian</h1>
				</div>
				<div class="text-right text-sm">
					<p class="text-lg font-bold">{STATUS_LABELS[invoice.status]}</p>
					<p class="text-2xl font-extrabold tracking-tight text-slate-900">INVOICE</p>
				</div>
			</div>

			<!-- Meta: Info Perusahaan | Tagihan Untuk | Invoice -->
			<div class="mb-6 grid gap-6 text-sm sm:grid-cols-[1.2fr_1.1fr_0.9fr]">
				<div>
					<p class="mb-1 text-[11px] font-semibold uppercase tracking-wide text-slate-400">Info Perusahaan</p>
					{#if issuer?.name}<p class="font-semibold">{issuer.name}</p>{/if}
					{#if issuer?.address}<p class="text-slate-600">{issuer.address}</p>{/if}
					{#if issuer?.phone}<p class="text-slate-600">Telp : {issuer.phone}</p>{/if}
					{#if issuer?.email}<p class="text-slate-600">Email : {issuer.email}</p>{/if}
					{#if invoice.show_npwp && issuer?.npwp}<p class="text-slate-600">NPWP : {issuer.npwp}</p>{/if}
				</div>
				<div>
					<p class="mb-1 text-[11px] font-semibold uppercase tracking-wide text-slate-400">Tagihan Untuk</p>
					<p class="font-semibold">{invoice.customer_name}</p>
					{#if invoice.customer_phone}<p class="text-slate-600">Telp : {invoice.customer_phone}</p>{/if}
					{#if invoice.customer_email}<p class="text-slate-600">Email : {invoice.customer_email}</p>{/if}
					{#if invoice.customer_address}<p class="text-slate-600">{invoice.customer_address}</p>{/if}
				</div>
				<div class="sm:text-right">
					<p class="mb-1 text-[11px] font-semibold uppercase tracking-wide text-slate-400">Invoice</p>
					<p class="font-mono text-sm font-semibold">{invoice.number ?? '—'}</p>
					<p class="text-slate-600">Tgl. Invoice: <strong class="text-slate-900">{formatDate(invoice.invoice_date)}</strong></p>
					<p class="text-slate-600">Tgl. Jatuh Tempo: <strong class="text-slate-900">{formatDate(invoice.due_date)}</strong></p>
				</div>
			</div>

			<table class="w-full text-sm">
				<thead>
					<tr class="border-b-2 border-slate-300 text-xs uppercase tracking-wide text-slate-500">
						<th class="py-2 text-left">Item</th>
						<th class="px-2 py-2 text-right">Qty</th>
						<th class="px-2 py-2 text-right">Harga</th>
						<th class="px-2 py-2 text-right">Diskon</th>
						<th class="py-2 pl-2 text-right">Total</th>
					</tr>
				</thead>
				<tbody>
					{#each invoice.items ?? [] as item (item.id ?? item.position)}
						<tr class="border-b border-slate-200">
							<td class="py-2">
								<p class="font-medium">{item.name}</p>
								{#if item.description}<p class="text-xs text-slate-500">{item.description}</p>{/if}
							</td>
							<td class="px-2 py-2 text-right tabular-nums">{item.quantity}</td>
							<td class="px-2 py-2 text-right tabular-nums">{formatRupiah(item.unit_price)}</td>
							<td class="px-2 py-2 text-right tabular-nums">{formatRupiah(item.discount)}</td>
							<td class="py-2 pl-2 text-right tabular-nums">{formatRupiah(item.line_total)}</td>
						</tr>
					{/each}
				</tbody>
			</table>

			<div class="mt-6 ml-auto w-full max-w-xs space-y-1 text-sm">
				<div class="flex justify-between"><span>Subtotal</span><span class="tabular-nums">{formatRupiah(invoice.subtotal)}</span></div>
				<div class="flex justify-between"><span>Diskon</span><span class="tabular-nums">{formatRupiah(invoice.discount_total)}</span></div>
				{#if invoice.tax_percent > 0}
					<div class="flex justify-between"><span>PPN {formatPercentBasis(invoice.tax_percent)}</span><span class="tabular-nums">{formatRupiah(invoice.tax_total)}</span></div>
				{/if}
				<div class="flex justify-between border-t border-slate-300 pt-2 text-base font-bold">
					<span>Total</span><span class="tabular-nums">{formatRupiah(invoice.grand_total)}</span>
				</div>
				<div class="flex justify-between text-slate-500"><span>Total Terbayar</span><span class="tabular-nums">{formatRupiah(invoice.paid_total)}</span></div>
				<div class="flex justify-between font-semibold"><span>Sisa Tagihan</span><span class="tabular-nums">{formatRupiah(invoice.amount_due)}</span></div>
			</div>

			{#if invoice.notes}
				<p class="mt-8 border-t border-slate-200 pt-4 text-xs text-slate-600">{invoice.notes}</p>
			{/if}

			{#if invoice.signature}
				<div class="mt-8 flex justify-end">
					<div class="text-center text-xs">
						{#if invoice.signature_caption}
							<p class="mb-1 text-slate-600">{invoice.signature_caption}</p>
						{/if}
						<img src={invoice.signature} alt="Tanda tangan" class="mx-auto h-24 w-auto" />
						<div class="mx-auto mt-1 w-48 border-t border-slate-400 pt-1 text-slate-500">
							{#if issuer?.name}
								<p class="font-semibold text-slate-700">{issuer.name}</p>
							{/if}
							<p>Penerbit</p>
						</div>
					</div>
				</div>
			{/if}

			<div class="mt-8 flex flex-wrap justify-between gap-3 border-t border-slate-200 pt-3 text-[11px] text-slate-400">
				<span>{invoice.number ?? '—'}</span>
				<span>Dokumen ini dibuat secara elektronik dan sah tanpa tanda tangan basah.</span>
			</div>
		</article>
	{/if}
</div>
