<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import { formatRupiah } from '#lib/format';
	import { t, tf } from '#lib/i18n.svelte';
	import {
		addDaysISO,
		formatPercentBasis,
		previewTotals,
		todayISO
	} from '#lib/invoice';
	import type { Customer, Invoice, InvoiceInput, InvoiceInputItem, TaxOption } from '#lib/types';

	let { invoice = null }: { invoice?: Invoice | null } = $props();

	const isEdit = $derived(invoice !== null);
	/** Draft: tombol finalize + nomor bisa diubah. Non-draft (Unpaid/Overdue): edit biasa, nomor tetap. */
	const isDraftEdit = $derived(invoice === null || invoice.status === 'Draft');

	let loading = $state(true);
	let loadError = $state('');
	let saving = $state(false);
	let savingFinalize = $state(false);
	let error = $state('');

	let ppnOptions = $state<TaxOption[]>([]);
	let pphOptions = $state<TaxOption[]>([]);

	let invoiceNumber = $state('');
	let numberSuggestion = $state('');
	let customerName = $state('');
	let customerEmail = $state('');
	let customerPhone = $state('');
	let customerAddress = $state('');
	// Saved-customer picker (autocomplete by name/email/phone).
	let customerSearch = $state('');
	let customerMatches = $state<Customer[]>([]);
	let pickedCustomerId = $state<number | null>(null);
	let customerDropdownOpen = $state(false);
	let customerLookupError = $state('');
	let customerSearchTimer: ReturnType<typeof setTimeout> | undefined;

	function onCustomerSearchInput() {
		pickedCustomerId = null;
		customerDropdownOpen = true;
		if (customerSearchTimer) clearTimeout(customerSearchTimer);
		customerSearchTimer = setTimeout(() => void searchCustomers(customerSearch), 200);
	}

	async function searchCustomers(q: string) {
		customerLookupError = '';
		try {
			const res = await api.listCustomers(q, 8);
			customerMatches = res.items ?? [];
		} catch (err) {
			customerLookupError = err instanceof Error ? err.message : 'Gagal mencari customer.';
			customerMatches = [];
		}
	}

	function pickCustomer(c: Customer) {
		customerName = c.name;
		customerEmail = c.email;
		customerPhone = c.phone;
		customerAddress = c.address;
		pickedCustomerId = c.id;
		customerSearch = c.name;
		customerDropdownOpen = false;
	}
	let invoiceDate = $state(todayISO());
	let dueDate = $state(addDaysISO(todayISO(), 30));
	let taxCode = $state('PPN_11');
	let pphCode = $state('NONE');
	let notes = $state('');
	let items = $state<InvoiceInputItem[]>([emptyItem()]);

	function emptyItem(): InvoiceInputItem {
		return { name: '', description: '', quantity: 1, unit_price: 0, discount: 0 };
	}

	const selectedPpn = $derived(ppnOptions.find((o) => o.code === taxCode) ?? ppnOptions[0]);
	const selectedPph = $derived(pphOptions.find((o) => o.code === pphCode));
	const totals = $derived(previewTotals(items, selectedPpn, selectedPph ?? { code: 'NONE', label: 'Tanpa PPh', percent: 0 }));

	onMount(() => {
		void init();
	});

	async function init() {
		loading = true;
		loadError = '';
		try {
			const taxes = await api.getInvoiceTaxes();
			ppnOptions = taxes.ppn ?? [];
			pphOptions = taxes.pph ?? [];
			if (invoice) {
				invoiceNumber = invoice.number ?? '';
				customerName = invoice.customer_name;
				customerEmail = invoice.customer_email;
				customerPhone = invoice.customer_phone;
				customerAddress = invoice.customer_address;
				invoiceDate = invoice.invoice_date;
				dueDate = invoice.due_date;
				taxCode = ppnOptions.some((o) => o.code === invoice.tax_code)
					? invoice.tax_code
					: (ppnOptions[0]?.code ?? 'NONE');
				pphCode = pphOptions.some((o) => o.code === invoice.pph_code)
					? invoice.pph_code
					: (pphOptions[0]?.code ?? 'NONE');
				notes = invoice.notes;
				items = (invoice.items ?? []).map((it) => ({
					name: it.name,
					description: it.description ?? '',
					quantity: it.quantity,
					unit_price: it.unit_price,
					discount: it.discount
				}));
				if (items.length === 0) items = [emptyItem()];
			} else {
				if (ppnOptions.length > 0 && !ppnOptions.some((o) => o.code === taxCode)) {
					taxCode = ppnOptions[0].code;
				}
				try {
					numberSuggestion = await api.getNextInvoiceNumber();
					// Isi langsung ke input; user bisa ubah atau hapus untuk otomatis.
					invoiceNumber = numberSuggestion;
				} catch {
					// nomor otomatis tetap dihitung saat finalize
				}
			}
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Finvoice', { replaceState: true });
				return;
			}
			loadError = err instanceof Error ? err.message : 'Gagal memuat formulir.';
		} finally {
			loading = false;
		}
	}

	function addItem() {
		items = [...items, emptyItem()];
	}

	function removeItem(index: number) {
		items = items.filter((_, i) => i !== index);
	}

	function payload(): InvoiceInput {
		return {
			number: invoiceNumber.trim(),
			customer_name: customerName.trim(),
			customer_email: customerEmail.trim(),
			customer_phone: customerPhone.trim(),
			customer_address: customerAddress.trim(),
			invoice_date: invoiceDate,
			due_date: dueDate,
			tax_code: taxCode,
			pph_code: pphCode,
			notes: notes.trim(),
			items: items.map((it) => ({
				name: it.name.trim(),
				description: it.description.trim(),
				quantity: Math.max(1, Math.trunc(Number(it.quantity) || 0)),
				unit_price: Math.max(0, Math.trunc(Number(it.unit_price) || 0)),
				discount: Math.max(0, Math.trunc(Number(it.discount) || 0))
			}))
		};
	}

	function validate(): string {
		if (!customerName.trim()) return 'Nama customer wajib diisi.';
		if (!invoiceDate || !dueDate) return 'Tanggal invoice dan jatuh tempo wajib diisi.';
		if (dueDate < invoiceDate) return 'Jatuh tempo tidak boleh sebelum tanggal invoice.';
		if (items.length === 0) return 'Tambahkan minimal satu item.';
		for (const [i, it] of items.entries()) {
			if (!it.name.trim()) return `Nama item #${i + 1} wajib diisi.`;
			if (!(Number(it.quantity) > 0)) return `Qty item #${i + 1} harus lebih dari 0.`;
			if (Number(it.unit_price) < 0 || Number(it.discount) < 0) return `Harga/diskon item #${i + 1} tidak valid.`;
		}
		return '';
	}

	async function save(finalizeAfter: boolean) {
		if (saving || savingFinalize) return;
		error = validate();
		if (error) return;

		if (finalizeAfter) savingFinalize = true;
		else saving = true;
		try {
			let saved: Invoice;
			if (invoice) {
				saved = await api.updateInvoice(invoice.id, payload());
			} else {
				saved = await api.createInvoice(payload());
			}
			// Keep the customer list fresh: save a customer typed by hand when
			// it isn't already in the saved list (best effort, never blocks the invoice).
			if (pickedCustomerId === null && customerName.trim()) {
				try {
					const found = await api.listCustomers(customerName.trim(), 8);
					const dup = (found.items ?? []).some(
						(c) =>
							(customerEmail && c.email.toLowerCase() === customerEmail.trim().toLowerCase()) ||
							c.name.toLowerCase() === customerName.trim().toLowerCase()
					);
					if (!dup) {
						await api.createCustomer({
							name: customerName.trim(),
							email: customerEmail.trim(),
							phone: customerPhone.trim(),
							address: customerAddress.trim()
						});
					}
				} catch {
					// duplicates or validation problems must not fail the invoice save
				}
			}
			if (finalizeAfter) {
				await api.finalizeInvoice(saved.id, api.newIdempotencyKey());
			}
			await goto(`/invoice/${saved.id}`);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto(`/login?next=${encodeURIComponent(`/invoice/${invoice?.id ?? 'new'}`)}`, {
					replaceState: true
				});
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal menyimpan invoice.';
		} finally {
			saving = false;
			savingFinalize = false;
		}
	}

	function onKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && !saving && !savingFinalize) void goto(invoice ? `/invoice/${invoice.id}` : '/invoice');
	}
</script>

<svelte:window onkeydown={onKeydown} />

{#if loading}
	<div class="p-6 text-sm text-slate-400">{t('loading')}</div>
{:else if loadError}
	<div class="p-6" role="alert">
		<p class="text-sm text-rose-600 dark:text-rose-300">{loadError}</p>
		<button type="button" onclick={init} class="mt-2 text-sm underline">{t('retry')}</button>
	</div>
{:else}
	<div class="mx-auto w-full max-w-6xl p-4 sm:p-6">
		<header class="mb-4 flex items-center justify-between gap-3">
			<div>
				<h1 class="text-xl font-bold tracking-tight">
					{isEdit ? t('invoiceEditButton') + ' ' + t('invoiceInvoiceNo') : t('invoiceNew').replace('+ ', '')}
				</h1>
				<p class="text-xs text-slate-500 dark:text-slate-400">
					Invoice disimpan sebagai Draft; finalisasi untuk mendapat nomor.
				</p>
			</div>
			<a
				href={isEdit ? `/invoice/${invoice?.id}` : '/invoice'}
				class="text-sm font-medium text-slate-500 hover:text-slate-900 dark:text-slate-400 dark:hover:text-slate-100"
			>
				Kembali
			</a>
		</header>

		{#if error}
			<div
				class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300"
				role="alert"
			>
				{error}
			</div>
		{/if}

		<div class="grid gap-4 lg:grid-cols-[1fr_300px] lg:items-start">
			<div class="space-y-4">
				<section class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
					<h2 class="mb-3 text-sm font-semibold">{t('invoiceFormCustomer')}</h2>
					<div class="relative mb-3">
						<label class="block text-xs text-slate-500 dark:text-slate-400">
							Cari customer tersimpan
							<input
								bind:value={customerSearch}
								oninput={onCustomerSearchInput}
								onfocus={() => (customerDropdownOpen = true)}
								onblur={() => setTimeout(() => (customerDropdownOpen = false), 150)}
								placeholder={t('invoiceFormCustomerSearch')}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
							/>
						</label>
						{#if customerDropdownOpen && (customerMatches.length > 0 || customerLookupError)}
							<ul class="absolute z-20 mt-1 max-h-56 w-full overflow-auto rounded-xl border border-slate-200 bg-white p-1 text-sm shadow-lg dark:border-slate-700 dark:bg-slate-900">
								{#if customerLookupError}
									<li class="px-2 py-1 text-xs text-rose-600">{customerLookupError}</li>
								{/if}
								{#each customerMatches as c (c.id)}
									<li>
										<button
											type="button"
											class="w-full rounded-lg px-2 py-1.5 text-left hover:bg-slate-100 dark:hover:bg-slate-800"
											onmousedown={(e) => e.preventDefault()}
											onclick={() => pickCustomer(c)}
										>
											<span class="block font-medium">{c.name}</span>
											<span class="block text-xs text-slate-500">{[c.email, c.phone].filter(Boolean).join(' · ') || '—'}</span>
										</button>
									</li>
								{/each}
								{#if customerMatches.length === 0 && !customerLookupError}
									<li class="px-2 py-1 text-xs text-slate-400">{t('invoiceFormCustomerSaved')}</li>
								{/if}
							</ul>
						{/if}
					</div>
					<div class="grid gap-3 sm:grid-cols-2">
						<label class="block text-xs text-slate-500 dark:text-slate-400">
							Nama
							<input
								bind:value={customerName}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
							/>
						</label>
						<label class="block text-xs text-slate-500 dark:text-slate-400">
							Email
							<input
								type="email"
								bind:value={customerEmail}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
							/>
						</label>
						<label class="block text-xs text-slate-500 dark:text-slate-400">
							Telepon
							<input
								bind:value={customerPhone}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
							/>
						</label>
						<label class="block text-xs text-slate-500 dark:text-slate-400">
							Alamat
							<input
								bind:value={customerAddress}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
							/>
						</label>
					</div>
				</section>

				<section class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
					<h2 class="mb-3 text-sm font-semibold">{t('invoiceFormDetail')}</h2>
					<div class="grid gap-3 sm:grid-cols-2">
						<label class="block text-xs text-slate-500 dark:text-slate-400 sm:col-span-2">
							No. Invoice
							<input
								bind:value={invoiceNumber}
								readonly={!isDraftEdit}
								placeholder={numberSuggestion || t('invoiceUnnumbered')}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 read-only:bg-slate-50 read-only:text-slate-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100 dark:read-only:bg-slate-900"
							/>
							{#if isDraftEdit}
								<span class="mt-1 block text-[11px] text-slate-400">
									Default nomor berikutnya{numberSuggestion ? ` (${numberSuggestion})` : ''}. Boleh diubah, atau hapus untuk memakai nomor otomatis saat finalisasi.
								</span>
							{:else}
								<span class="mt-1 block text-[11px] text-slate-400">
									Nomor invoice yang sudah difinalisasi tidak dapat diubah.
								</span>
							{/if}
						</label>
						<label class="block text-xs text-slate-500 dark:text-slate-400">
							Tanggal Invoice
							<input
								type="date"
								bind:value={invoiceDate}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
							/>
						</label>
						<label class="block text-xs text-slate-500 dark:text-slate-400">
							Jatuh Tempo
							<input
								type="date"
								bind:value={dueDate}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
							/>
						</label>
						<label class="block text-xs text-slate-500 dark:text-slate-400">
							Jenis Pajak (PPN)
							<select
								bind:value={taxCode}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
							>
								{#each ppnOptions as opt (opt.code)}
									<option value={opt.code}>{opt.label}</option>
								{/each}
							</select>
						</label>
						<label class="block text-xs text-slate-500 dark:text-slate-400">
							PPh (potongan, opsional)
							<select
								bind:value={pphCode}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
							>
								{#each pphOptions as opt (opt.code)}
									<option value={opt.code}>{opt.label}</option>
								{/each}
							</select>
						</label>
						<label class="block text-xs text-slate-500 dark:text-slate-400 sm:col-span-2">
							Catatan
							<input
								bind:value={notes}
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
							/>
						</label>
					</div>
				</section>

				<section class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
					<h2 class="mb-3 text-sm font-semibold">{t('invoiceFormItem')}</h2>
					<div class="space-y-2">
						{#each items as item, index (index)}
							<div class="grid grid-cols-2 items-end gap-2 sm:grid-cols-[1.6fr_.6fr_.9fr_.8fr_auto]">
								<label class="col-span-2 text-[11px] text-slate-500 sm:col-span-1 dark:text-slate-400">
									Nama item
									<input
										bind:value={item.name}
										class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
									/>
								</label>
								<label class="text-[11px] text-slate-500 dark:text-slate-400">
									Qty
									<input
										type="number"
										min="1"
										bind:value={item.quantity}
										class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
									/>
								</label>
								<label class="text-[11px] text-slate-500 dark:text-slate-400">
									Harga
									<input
										type="number"
										min="0"
										bind:value={item.unit_price}
										class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
									/>
								</label>
								<label class="text-[11px] text-slate-500 dark:text-slate-400">
									Diskon
									<input
										type="number"
										min="0"
										bind:value={item.discount}
										class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
									/>
								</label>
								<button
									type="button"
									onclick={() => removeItem(index)}
									aria-label={`${t('delete')} ${t('invoiceItem')} ${index + 1}`}
									disabled={items.length === 1}
									class="rounded-xl px-2 py-2 text-lg leading-none text-slate-400 hover:text-rose-600 disabled:opacity-30"
								>
									✕
								</button>
							</div>
						{/each}
					</div>
					<button
						type="button"
						onclick={addItem}
						class="mt-3 rounded-xl border border-slate-200 px-3 py-1.5 text-xs font-semibold hover:border-indigo-300 dark:border-slate-700"
					>
						{t('invoiceFormAddItem')}
					</button>
				</section>
			</div>

			<aside class="space-y-3 lg:sticky lg:top-4">
				<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
					<h2 class="mb-2 text-sm font-semibold">{t('invoiceFormSummary')}</h2>
					<dl class="space-y-1.5 text-sm">
						<div class="flex justify-between"><dt>{t('invoiceFormSubtotal')}</dt><dd class="tabular-nums">{formatRupiah(totals.subtotal)}</dd></div>
						<div class="flex justify-between"><dt>{t('invoiceFormDiscount')}</dt><dd class="tabular-nums">{formatRupiah(totals.discountTotal)}</dd></div>
						<div class="flex justify-between">
							<dt>{selectedPpn ? selectedPpn.label : 'Pajak'}</dt>
							<dd class="tabular-nums">{formatRupiah(totals.taxTotal)}</dd>
						</div>
						<div class="flex justify-between border-t border-slate-200 pt-2 text-base font-bold dark:border-slate-700">
							<dt>{t('invoiceFormGrandTotal')}</dt><dd class="tabular-nums">{formatRupiah(totals.grandTotal)}</dd>
						</div>
						<div class="flex justify-between text-xs text-slate-500 dark:text-slate-400">
							<dt>{selectedPph && selectedPph.percent > 0 ? `${selectedPph.label} (${formatPercentBasis(selectedPph.percent)})` : 'PPh'}</dt>
							<dd class="tabular-nums">{formatRupiah(totals.pphTotal)}</dd>
						</div>
						<div class="flex justify-between text-xs font-semibold">
							<dt>{t('invoiceFormReceived')}</dt><dd class="tabular-nums">{formatRupiah(totals.amountReceived)}</dd>
						</div>
					</dl>
					<p class="mt-3 text-[11px] text-slate-400">
						{isDraftEdit ? t('invoiceFormDraftHint') : t('invoiceFormEditHint')}
					</p>
					<button
						type="button"
						onclick={() => save(false)}
						disabled={saving || savingFinalize}
						class="mt-3 w-full rounded-xl border border-slate-200 px-3 py-2 text-sm font-semibold hover:border-indigo-300 disabled:opacity-50 dark:border-slate-700"
					>
						{saving ? t('saving') : isDraftEdit ? t('invoiceFormSaveDraft') : t('save')}
					</button>
					{#if isDraftEdit}
						<button
							type="button"
							onclick={() => save(true)}
							disabled={saving || savingFinalize}
							class="mt-2 w-full rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-3 py-2 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 disabled:opacity-50"
						>
							{savingFinalize ? t('invoiceFormSavingFinalize') : t('invoiceFinalize')}
						</button>
					{/if}
				</div>
			</aside>
		</div>
	</div>
{/if}
