<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import InvoiceAppShell from '#lib/components/InvoiceAppShell.svelte';
	import InvoiceStatusBadge from '#lib/components/InvoiceStatusBadge.svelte';
	import SignaturePad from '#lib/components/SignaturePad.svelte';
	import { formatRupiah } from '#lib/format';
	import { formatDate, formatPercentBasis, todayISO } from '#lib/invoice';
	import { t, tf } from '#lib/i18n.svelte';
	import type { Invoice, IssuerProfile } from '#lib/types';

	let invoice = $state<Invoice | null>(null);
	let loading = $state(true);
	let error = $state('');
	let notice = $state('');
	let busy = $state('');

	let payOpen = $state(false);
	let payAmount = $state<number | ''>('');
	let payDate = $state(todayISO());
	let payMethod = $state('TRANSFER');
	let payNote = $state('');
	let payError = $state('');

	let cancelOpen = $state(false);
	let cancelReason = $state('');
	let cancelError = $state('');

	let deleteOpen = $state(false);
	let deleteError = $state('');

	let sigOpen = $state(false);
	let sigError = $state('');
	let sigCaption = $state('');
	let sigShowNpwp = $state(false);
	let issuer = $state<IssuerProfile | null>(null);
	const canSign = $derived(invoice !== null && invoice.status !== 'Cancelled' && !invoice.deleted_at);

	const MONTHS_ID = [
		'Januari', 'Februari', 'Maret', 'April', 'Mei', 'Juni',
		'Juli', 'Agustus', 'September', 'Oktober', 'November', 'Desember'
	];
	/** "Jakarta, 20 Agustus 2027" from a YYYY-MM-DD date. */
	function indonesianDateLine(date: string, city: string): string {
		const [y, m, d] = date.split('-').map(Number);
		if (!y || !m || !d) return city;
		return `${city}, ${d} ${MONTHS_ID[m - 1] ?? m} ${y}`;
	}

	async function loadIssuer() {
		try {
			issuer = await api.getIssuerProfile();
		} catch {
			// issuer profile is optional; defaults apply
		}
	}

	function syncSignatureFields(inv: Invoice) {
		sigCaption = inv.signature_caption?.trim()
			? inv.signature_caption
			: indonesianDateLine(inv.invoice_date, issuer?.city?.trim() || 'Jakarta');
		sigShowNpwp = inv.show_npwp;
	}

	async function saveSignature(dataUrl: string) {
		if (!invoice) return;
		sigError = '';
		busy = 'signature';
		try {
			invoice = await api.setInvoiceSignature(invoice.id, {
				signature: dataUrl,
				signature_caption: sigCaption.trim(),
				show_npwp: sigShowNpwp
			});
			syncSignatureFields(invoice);
			sigOpen = false;
			notice = t('invoiceSignatureSaved');
		} catch (err) {
			sigError = err instanceof Error ? err.message : 'Gagal menyimpan tanda tangan.';
		} finally {
			busy = '';
		}
	}

	async function saveSignMeta() {
		if (!invoice) return;
		sigError = '';
		busy = 'signature';
		try {
			invoice = await api.setInvoiceSignature(invoice.id, {
				signature: invoice.signature ?? '',
				signature_caption: sigCaption.trim(),
				show_npwp: sigShowNpwp
			});
			syncSignatureFields(invoice);
			notice = t('invoiceCaptionSaved');
		} catch (err) {
			sigError = err instanceof Error ? err.message : 'Gagal menyimpan.';
		} finally {
			busy = '';
		}
	}

	async function removeSignature() {
		if (!invoice || !confirm(t('invoiceSignature') + '?')) return;
		sigError = '';
		busy = 'signature';
		try {
			invoice = await api.setInvoiceSignature(invoice.id, {
				signature: '',
				signature_caption: sigCaption.trim(),
				show_npwp: sigShowNpwp
			});
			sigOpen = false;
			notice = t('invoiceSignatureRemoved');
		} catch (err) {
			sigError = err instanceof Error ? err.message : 'Gagal menghapus tanda tangan.';
		} finally {
			busy = '';
		}
	}

	const id = $derived(Number(page.params.id));
	const isDeleted = $derived(!!invoice?.deleted_at);
	const canEdit = $derived(
		invoice !== null &&
			!invoice.deleted_at &&
			(invoice.status === 'Draft' || invoice.status === 'Unpaid' || invoice.status === 'Overdue') &&
			invoice.paid_total === 0
	);
	const canDelete = $derived(
		invoice !== null &&
			!invoice.deleted_at &&
			invoice.status !== 'Paid' &&
			invoice.status !== 'PartiallyPaid'
	);
	const canFinalize = $derived(invoice?.status === 'Draft' && !invoice.deleted_at);
	const canPay = $derived(
		invoice !== null &&
			!invoice.deleted_at &&
			(invoice.status === 'Unpaid' ||
				invoice.status === 'PartiallyPaid' ||
				invoice.status === 'Overdue') &&
			invoice.amount_due > 0
	);
	const canCancel = $derived(
		invoice !== null &&
			!invoice.deleted_at &&
			(invoice.status === 'Draft' || invoice.status === 'Unpaid' || invoice.status === 'Overdue') &&
			invoice.paid_total === 0
	);
	const canRevert = $derived(
		invoice !== null &&
			!invoice.deleted_at &&
			(invoice.status === 'Unpaid' || invoice.status === 'Overdue') &&
			invoice.paid_total === 0
	);

	onMount(() => {
		void loadIssuer().then(() => load());
	});

	async function load() {
		loading = true;
		error = '';
		try {
			invoice = await api.getInvoice(id);
			syncSignatureFields(invoice);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto(`/login?next=${encodeURIComponent(`/invoice/${id}`)}`, { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat invoice.';
		} finally {
			loading = false;
		}
	}

	async function run(action: string, fn: () => Promise<Invoice | void>, message: string) {
		busy = action;
		error = '';
		notice = '';
		try {
			const result = await fn();
			if (result) invoice = result;
			notice = message;
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto(`/login?next=${encodeURIComponent(`/invoice/${id}`)}`, { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Terjadi kesalahan.';
		} finally {
			busy = '';
		}
	}

	async function finalize() {
		await run(
			'finalize',
			async () => {
				const res = await api.finalizeInvoice(id, api.newIdempotencyKey());
				invoice = res.invoice;
				return undefined;
			},
			'Invoice berhasil difinalisasi.'
		);
	}

	async function revert() {
		await run('revert', () => api.revertInvoiceToDraft(id), 'Invoice dikembalikan ke Draft.');
	}

	function openPay() {
		payAmount = invoice?.amount_due ?? '';
		payDate = todayISO();
		payMethod = 'TRANSFER';
		payNote = '';
		payError = '';
		payOpen = true;
	}

	async function submitPayment() {
		if (!invoice) return;
		const amount = Number(payAmount);
		payError = '';
		if (!Number.isFinite(amount) || amount <= 0) {
			payError = 'Jumlah pembayaran tidak valid.';
			return;
		}
		if (amount > invoice.amount_due) {
			payError = `Jumlah melebihi sisa tagihan (${formatRupiah(invoice.amount_due)}).`;
			return;
		}
		busy = 'pay';
		try {
			const res = await api.addInvoicePayment(
				id,
				{ amount: Math.trunc(amount), paid_at: payDate, method: payMethod, note: payNote.trim() },
				api.newIdempotencyKey()
			);
			invoice = res.invoice;
			payOpen = false;
			notice = t('invoicePay') + ' ✓';
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto(`/login?next=${encodeURIComponent(`/invoice/${id}`)}`, { replaceState: true });
				return;
			}
			payError = err instanceof Error ? err.message : 'Gagal mencatat pembayaran.';
		} finally {
			busy = '';
		}
	}

	async function submitDelete() {
		if (!invoice) return;
		busy = 'delete';
		deleteError = '';
		try {
			await api.deleteInvoice(id);
			await goto('/invoice');
		} catch (err) {
			deleteError = err instanceof Error ? err.message : 'Gagal menghapus draft.';
		} finally {
			busy = '';
		}
	}

	async function restoreInvoice() {
		if (!invoice) return;
		busy = 'restore';
		error = '';
		try {
			invoice = await api.restoreInvoice(invoice.id);
			notice = t('invoiceRestored');
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal memulihkan invoice.';
		} finally {
			busy = '';
		}
	}

	function openCancel() {
		cancelReason = '';
		cancelError = '';
		cancelOpen = true;
	}

	async function submitCancel() {
		if (!invoice) return;
		busy = 'cancel';
		cancelError = '';
		try {
			invoice = await api.cancelInvoice(id, cancelReason.trim());
			cancelOpen = false;
			notice = 'Invoice dibatalkan.';
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto(`/login?next=${encodeURIComponent(`/invoice/${id}`)}`, { replaceState: true });
				return;
			}
			cancelError = err instanceof Error ? err.message : 'Gagal membatalkan invoice.';
		} finally {
			busy = '';
		}
	}
</script>

<svelte:head><title>{invoice ? `Invoice ${invoice.number ?? ''}` : 'Invoice'} — My Notes</title></svelte:head>

<InvoiceAppShell>
	<div class="mx-auto w-full max-w-4xl p-4 sm:p-6">
		<div class="mb-4 flex items-center justify-between gap-3">
			<a href="/invoice" class="text-sm font-medium text-slate-500 hover:text-slate-900 dark:text-slate-400 dark:hover:text-slate-100">
				← Semua invoice
			</a>
			{#if invoice}
				<a
					href="/invoice/{invoice.id}/preview"
					target="_blank"
					rel="noopener"
					class="rounded-xl border border-slate-200 px-3 py-1.5 text-sm font-semibold hover:border-indigo-300 dark:border-slate-700"
				>
					🖨 Print
				</a>
			{/if}
		</div>

		{#if loading}
			<div class="p-6 text-sm text-slate-400">Memuat…</div>
		{:else if error && !invoice}
			<div class="rounded-2xl border border-rose-200 bg-rose-50 p-4 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300" role="alert">
				{error}
				<button type="button" onclick={load} class="ml-2 underline">Coba lagi</button>
			</div>
		{:else if invoice}
			{#if error}
				<div class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300" role="alert">
					{error}
				</div>
			{/if}
			{#if isDeleted}
			<div class="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-amber-200 bg-amber-50 px-4 py-3 text-sm text-amber-800 dark:border-amber-900/60 dark:bg-amber-950/30 dark:text-amber-200">
				<span>{t('invoiceDeletedBanner')}</span>
				<button
					type="button"
					disabled={busy !== ''}
					onclick={() => void restoreInvoice()}
					class="rounded-xl border border-amber-300 bg-white px-3 py-1.5 text-xs font-semibold text-amber-800 hover:bg-amber-100 disabled:opacity-50 dark:border-amber-800 dark:bg-amber-950 dark:text-amber-200"
				>
					{busy === 'restore' ? t('invoiceRestoring') : t('invoiceRestore')}
				</button>
			</div>
		{/if}
		{#if notice}
				<div class="mb-3 rounded-xl border border-emerald-200 bg-emerald-50 px-3 py-2 text-sm text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/10 dark:text-emerald-300" role="status">
					{notice}
				</div>
			{/if}

			<article class="rounded-2xl border border-slate-200 bg-white p-5 dark:border-slate-800 dark:bg-slate-900">
				<div class="mb-5">
					<div>
						<h1 class="text-2xl font-extrabold tracking-tight">{t('invoiceInvoiceWord')}</h1>
						<p class="font-mono text-xs text-slate-500 dark:text-slate-400">
							{invoice.number ?? t('invoiceUnnumbered')}
						</p>
						<div class="mt-2"><InvoiceStatusBadge status={invoice.status} /></div>
						{#if invoice.status === 'Cancelled' && invoice.cancel_reason}
							<p class="mt-1 text-xs text-slate-500 dark:text-slate-400">
								{t('invoiceReason')}: {invoice.cancel_reason}
							</p>
						{/if}
						<div class="mt-2 text-xs text-slate-500 dark:text-slate-400">
							<p>{t('invoiceDateLabel')} <strong class="text-slate-800 dark:text-slate-200">{formatDate(invoice.invoice_date)}</strong></p>
							<p>{t('invoiceDueLabel')} <strong class="text-slate-800 dark:text-slate-200">{formatDate(invoice.due_date)}</strong></p>
						</div>
					</div>
				</div>

				<div class="mb-5 grid gap-5 sm:grid-cols-2">
					<div>
						<h3 class="mb-1 text-[11px] font-semibold uppercase tracking-wide text-slate-400">{t('invoiceBilledTo')}</h3>
						<p class="font-semibold">{invoice.customer_name}</p>
						{#if invoice.customer_email}<p class="text-xs text-slate-500 dark:text-slate-400">{invoice.customer_email}</p>{/if}
						{#if invoice.customer_phone}<p class="text-xs text-slate-500 dark:text-slate-400">{invoice.customer_phone}</p>{/if}
						{#if invoice.customer_address}<p class="text-xs text-slate-500 dark:text-slate-400">{invoice.customer_address}</p>{/if}
					</div>
					<div>
						<h3 class="mb-1 text-[11px] font-semibold uppercase tracking-wide text-slate-400">{t('invoiceCompanyInfo')}</h3>
						<p class="font-semibold">
							{issuer?.name || page.data.user?.displayName || page.data.user?.username || 'My Notes'}
						</p>
						{#if issuer?.address}<p class="text-xs text-slate-500 dark:text-slate-400">{issuer.address}</p>{/if}
						{#if issuer?.phone}<p class="text-xs text-slate-500 dark:text-slate-400">Telp : {issuer.phone}</p>{/if}
						{#if issuer?.email}<p class="text-xs text-slate-500 dark:text-slate-400">Email : {issuer.email}</p>{/if}
						{#if invoice.show_npwp && issuer?.npwp}<p class="text-xs text-slate-500 dark:text-slate-400">NPWP : {issuer.npwp}</p>{/if}
					</div>
				</div>

				<div class="overflow-x-auto">
					<table class="w-full text-left text-sm">
						<thead class="border-b border-slate-200 text-[11px] uppercase tracking-wide text-slate-400 dark:border-slate-800">
							<tr>
								<th class="py-2 pr-2 font-semibold">{t('invoiceItem')}</th>
								<th class="px-2 py-2 text-right font-semibold">{t('invoiceQty')}</th>
								<th class="px-2 py-2 text-right font-semibold">{t('invoicePrice')}</th>
								<th class="px-2 py-2 text-right font-semibold">{t('invoiceDiscount')}</th>
								<th class="py-2 pl-2 text-right font-semibold">{t('invoiceTotal')}</th>
							</tr>
						</thead>
						<tbody>
							{#each invoice.items ?? [] as item (item.id ?? item.position)}
								<tr class="border-b border-slate-100 last:border-0 dark:border-slate-800/60">
									<td class="py-2 pr-2">
										<p class="font-medium">{item.name}</p>
										{#if item.description}<p class="text-xs text-slate-500 dark:text-slate-400">{item.description}</p>{/if}
									</td>
									<td class="px-2 py-2 text-right tabular-nums">{item.quantity}</td>
									<td class="px-2 py-2 text-right tabular-nums">{formatRupiah(item.unit_price)}</td>
									<td class="px-2 py-2 text-right tabular-nums">{formatRupiah(item.discount)}</td>
									<td class="py-2 pl-2 text-right tabular-nums font-medium">{formatRupiah(item.line_total)}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>

				<div class="mt-4 flex justify-end">
					<dl class="w-full max-w-xs space-y-1.5 text-sm">
						<div class="flex justify-between"><dt>{t('invoiceSubtotal')}</dt><dd class="tabular-nums">{formatRupiah(invoice.subtotal)}</dd></div>
						<div class="flex justify-between"><dt>{t('invoiceDiscount')}</dt><dd class="tabular-nums">{formatRupiah(invoice.discount_total)}</dd></div>
						<div class="flex justify-between">
							<dt>PPN {formatPercentBasis(invoice.tax_percent)}</dt>
							<dd class="tabular-nums">{formatRupiah(invoice.tax_total)}</dd>
						</div>
						<div class="flex justify-between border-t border-slate-200 pt-2 text-base font-bold dark:border-slate-700">
							<dt>{t('invoiceGrandTotal')}</dt><dd class="tabular-nums">{formatRupiah(invoice.grand_total)}</dd>
						</div>
						{#if invoice.pph_percent > 0}
							<div class="flex justify-between text-xs text-slate-500 dark:text-slate-400">
								<dt>PPh {formatPercentBasis(invoice.pph_percent)} ({invoice.pph_code})</dt>
								<dd class="tabular-nums">−{formatRupiah(invoice.grand_total - invoice.amount_received)}</dd>
							</div>
							<div class="flex justify-between text-xs font-semibold">
								<dt>{t('invoiceFormReceived')}</dt><dd class="tabular-nums">{formatRupiah(invoice.amount_received)}</dd>
							</div>
						{/if}
						<div class="flex justify-between border-t border-slate-200 pt-2 text-sm font-semibold dark:border-slate-700">
							<dt>{t('invoiceAlreadyPaid')}</dt><dd class="tabular-nums">{formatRupiah(invoice.paid_total)}</dd>
						</div>
						<div class="flex justify-between text-sm font-bold">
							<dt>{t('invoiceAmountDue')}</dt><dd class="tabular-nums">{formatRupiah(invoice.amount_due)}</dd>
						</div>
					</dl>
				</div>

				{#if invoice.notes}
					<p class="mt-4 rounded-xl bg-slate-50 px-3 py-2 text-xs text-slate-600 dark:bg-slate-800/60 dark:text-slate-300">
						{invoice.notes}
					</p>
				{/if}

				<section class="mt-6">
					<h2 class="mb-2 text-sm font-semibold">{t('invoicePayment')}</h2>
					{#if (invoice.payments ?? []).length === 0}
						<p class="text-xs text-slate-400">{t('invoiceNoPayments')}</p>
					{:else}
						<ul class="divide-y divide-slate-100 rounded-xl border border-slate-200 dark:divide-slate-800 dark:border-slate-800">
							{#each invoice.payments ?? [] as payment (payment.id)}
								<li class="flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-sm">
									<span class="text-slate-500 dark:text-slate-400">
										{formatDate(payment.paid_at)} · {payment.method}{payment.note ? ` · ${payment.note}` : ''}
									</span>
									<span class="font-semibold tabular-nums">{formatRupiah(payment.amount)}</span>
								</li>
							{/each}
						</ul>
					{/if}
				</section>

				<section class="mt-4 rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
					<div class="flex flex-wrap items-center justify-between gap-3">
						<div>
							<h2 class="text-sm font-semibold">{t('invoiceSignature')}</h2>
							<p class="text-xs text-slate-500 dark:text-slate-400">
								{t('invoiceSignatureDesc')}
							</p>
						</div>
						{#if canSign}
							<div class="flex gap-2">
								<button
									type="button"
									disabled={busy !== ''}
									onclick={() => {
										sigError = '';
										sigOpen = !sigOpen;
									}}
									class="rounded-xl border border-slate-200 px-3 py-1.5 text-xs font-semibold hover:border-indigo-300 disabled:opacity-50 dark:border-slate-700"
								>
									{invoice.signature ? t('invoiceChangeSignature') : t('invoiceAddSignature')}
								</button>
								{#if invoice.signature}
									<button
										type="button"
										disabled={busy !== ''}
										onclick={() => void removeSignature()}
										class="rounded-xl px-3 py-1.5 text-xs font-semibold text-rose-600 hover:bg-rose-50 disabled:opacity-50 dark:text-rose-300"
									>
										{t('delete')}
									</button>
								{/if}
							</div>
						{/if}
					</div>
					{#if invoice.signature}
						<img
							src={invoice.signature}
							alt={t('invoiceSignature')}
							class="mt-3 h-24 w-auto rounded-lg border border-slate-200 bg-white"
						/>
					{/if}
					{#if canSign}
						<div class="mt-3 grid gap-3 sm:grid-cols-2">
							<label class="text-xs text-slate-500 dark:text-slate-400">
								{t('invoiceCaptionLabel')}
								<input
									bind:value={sigCaption}
									placeholder={t('invoiceCaptionPlaceholder')}
									class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
								/>
							</label>
							<label class="flex items-start gap-2 text-xs text-slate-600 sm:mt-6 dark:text-slate-300">
								<input type="checkbox" class="mt-0.5" bind:checked={sigShowNpwp} />
								<span>
									{t('invoiceShowNpwp')}
									{#if !issuer?.npwp}
										<span class="block text-[11px] text-amber-600 dark:text-amber-300">
											{t('invoiceNpwpMissing')}
										</span>
									{/if}
								</span>
							</label>
						</div>
						<div class="mt-2 flex flex-wrap gap-2">
							<button
								type="button"
								disabled={busy !== ''}
								onclick={() => void saveSignMeta()}
								class="rounded-xl border border-slate-200 px-3 py-1.5 text-xs font-semibold hover:border-indigo-300 disabled:opacity-50 dark:border-slate-700"
							>
								{t('invoiceSaveCaption')}
							</button>
							<a
								href="/issuer"
								class="rounded-xl px-3 py-1.5 text-xs font-semibold text-indigo-600 hover:underline"
							>
								{t('invoiceManageIssuer')}
							</a>
						</div>
					{/if}
					{#if sigError}
						<p class="mt-2 text-xs text-rose-600" role="alert">{sigError}</p>
					{/if}
					{#if sigOpen}
						<div class="mt-3">
							<SignaturePad
								initial={invoice.signature ?? ''}
								busy={busy === 'signature'}
								onsave={saveSignature}
								oncancel={() => (sigOpen = false)}
							/>
						</div>
					{/if}
				</section>

				<div class="mt-6 flex flex-wrap gap-2">
					{#if canEdit}
						<a
							href="/invoice/{invoice.id}/edit"
							class="rounded-xl border border-slate-200 px-3 py-2 text-sm font-semibold hover:border-indigo-300 dark:border-slate-700"
						>
							{t('invoiceEditButton')}
						</a>
					{/if}
					{#if canFinalize}
						<button
							type="button"
							onclick={finalize}
							disabled={busy !== ''}
							class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-3 py-2 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 disabled:opacity-50"
						>
							{busy === 'finalize' ? 'Memfinalisasi…' : 'Finalisasi'}
						</button>
					{/if}
					{#if canPay}
						<button
							type="button"
							onclick={openPay}
							disabled={busy !== ''}
							class="rounded-xl bg-emerald-600 px-3 py-2 text-sm font-semibold text-white disabled:opacity-50"
						>
							Catat Pembayaran
						</button>
					{/if}
					{#if canRevert}
						<button
							type="button"
							onclick={revert}
							disabled={busy !== ''}
							class="rounded-xl border border-slate-200 px-3 py-2 text-sm font-semibold hover:border-indigo-300 disabled:opacity-50 dark:border-slate-700"
						>
							{busy === 'revert' ? '…' : t('invoiceRevert')}
						</button>
					{/if}
					{#if canDelete}
						<button
							type="button"
							onclick={() => {
								deleteError = '';
								deleteOpen = true;
							}}
							disabled={busy !== ''}
							class="rounded-xl px-3 py-2 text-sm font-semibold text-rose-600 hover:bg-rose-50 disabled:opacity-50 dark:text-rose-300 dark:hover:bg-rose-500/10"
						>
							{t('invoiceDeleteButton')}
						</button>
					{/if}
					{#if canCancel}
						<button
							type="button"
							onclick={openCancel}
							disabled={busy !== ''}
							class="rounded-xl px-3 py-2 text-sm font-semibold text-rose-600 hover:bg-rose-50 disabled:opacity-50 dark:text-rose-300 dark:hover:bg-rose-500/10"
						>
							Batalkan
						</button>
					{/if}
				</div>
			</article>
		{/if}
	</div>

	{#if payOpen && invoice}
		<button
			type="button"
			class="fixed inset-0 z-[60] cursor-default bg-slate-950/60 backdrop-blur-sm"
			aria-label={t('close')}
			onclick={() => (payOpen = false)}
		></button>
		<div class="pointer-events-none fixed inset-0 z-[61] grid place-items-center p-4">
			<form
				class="pointer-events-auto w-full max-w-sm rounded-2xl border border-slate-200 bg-white p-5 shadow-2xl dark:border-slate-800 dark:bg-slate-900"
				aria-labelledby="pay-dialog-title"
				onsubmit={(e) => {
					e.preventDefault();
					void submitPayment();
				}}
			>
				<h2 id="pay-dialog-title" class="text-base font-bold">{t('invoicePay')}</h2>
				<p class="mb-3 text-xs text-slate-500 dark:text-slate-400">
					{t('invoiceAmountDue')}: <strong>{formatRupiah(invoice.amount_due)}</strong>
				</p>
				{#if payError}
					<p class="mb-2 rounded-lg bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:bg-rose-500/10 dark:text-rose-300" role="alert">
						{payError}
					</p>
				{/if}
				<label class="block text-xs text-slate-500 dark:text-slate-400">
					{t('invoicePayAmount')}
					<input
						type="number"
						min="1"
						max={invoice.amount_due}
						bind:value={payAmount}
						required
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<div class="mt-3 grid grid-cols-2 gap-3">
					<label class="block text-xs text-slate-500 dark:text-slate-400">
						{t('invoicePayDate')}
						<input
							type="date"
							bind:value={payDate}
							class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
						/>
					</label>
					<label class="block text-xs text-slate-500 dark:text-slate-400">
						{t('invoicePayMethod')}
						<select
							bind:value={payMethod}
							class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
						>
							<option value="TRANSFER">{t('invoicePayMethodTransfer')}</option>
							<option value="CASH">{t('invoicePayMethodCash')}</option>
							<option value="QRIS">QRIS</option>
							<option value="OTHER">{t('invoicePayMethodOther')}</option>
						</select>
					</label>
				</div>
				<label class="mt-3 block text-xs text-slate-500 dark:text-slate-400">
					{t('invoicePayNote')}
					<input
						bind:value={payNote}
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<div class="mt-4 flex justify-end gap-2">
					<button
						type="button"
						onclick={() => (payOpen = false)}
						disabled={busy === 'pay'}
						class="rounded-xl px-3 py-2 text-sm font-semibold text-slate-500"
					>
						{t('cancel')}
					</button>
					<button
						type="submit"
						disabled={busy === 'pay'}
						class="rounded-xl bg-emerald-600 px-3 py-2 text-sm font-semibold text-white disabled:opacity-50"
					>
						{busy === 'pay' ? t('saving') : t('invoiceSubmitPayment')}
					</button>
				</div>
			</form>
		</div>
	{/if}

	{#if deleteOpen && invoice}
		<ConfirmDialog
			title={t('invoiceDeleteTitle')}
			message={tf('invoiceDeleteMessage', { name: invoice.number ?? invoice.customer_name })}
			confirmLabel={t('delete')}
			danger
			busy={busy === 'delete'}
			error={deleteError}
			onConfirm={submitDelete}
			onCancel={() => (deleteOpen = false)}
		/>
	{/if}

	{#if cancelOpen && invoice}
		<div>
			<button
				type="button"
				class="fixed inset-0 z-[70] cursor-default bg-slate-950/60 backdrop-blur-sm"
				aria-label={t('close')}
				onclick={() => (cancelOpen = false)}
				disabled={busy === 'cancel'}
			></button>
			<div class="pointer-events-none fixed inset-0 z-[71] grid place-items-center p-4">
				<form
					class="pointer-events-auto w-full max-w-sm rounded-2xl border border-slate-200 bg-white p-5 shadow-2xl dark:border-slate-800 dark:bg-slate-900"
					onsubmit={(e) => {
						e.preventDefault();
						void submitCancel();
					}}
				>
					<h2 class="text-base font-bold">{t('invoiceConfirmCancelTitle')}</h2>
					<p class="mt-1 text-xs text-slate-500 dark:text-slate-400">
						{t('invoiceConfirmCancelMessage')}
					</p>
					{#if cancelError}
						<p class="mt-2 rounded-lg bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:bg-rose-500/10 dark:text-rose-300" role="alert">
							{cancelError}
						</p>
					{/if}
					<label class="mt-3 block text-xs text-slate-500 dark:text-slate-400">
						{t('invoiceReasonOptional')}
						<input
							bind:value={cancelReason}
							class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
						/>
					</label>
					<div class="mt-4 flex justify-end gap-2">
						<button
							type="button"
							onclick={() => (cancelOpen = false)}
							disabled={busy === 'cancel'}
							class="rounded-xl px-3 py-2 text-sm font-semibold text-slate-500"
						>
							{t('cancel')}
						</button>
						<button
							type="submit"
							disabled={busy === 'cancel'}
							class="rounded-xl bg-rose-600 px-3 py-2 text-sm font-semibold text-white disabled:opacity-50"
						>
							{busy === 'cancel' ? '…' : t('invoiceCancelConfirm')}
						</button>
					</div>
				</form>
			</div>
		</div>
	{/if}
</InvoiceAppShell>
