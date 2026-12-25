<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import { formatRupiah } from '#lib/format';
	import { formatDate } from '#lib/invoice';
	import { t, tf } from '#lib/i18n.svelte';
	import InvoiceAppShell from '#lib/components/InvoiceAppShell.svelte';
	import InvoiceStatusBadge from '#lib/components/InvoiceStatusBadge.svelte';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import InvoiceDateRange from '#lib/components/InvoiceDateRange.svelte';
	import type { Invoice, InvoiceStats, InvoiceStatus } from '#lib/types';

	const statuses: InvoiceStatus[] = [
		'Draft',
		'Unpaid',
		'PartiallyPaid',
		'Paid',
		'Overdue',
		'Cancelled'
	];
	const statusLabels = $derived<Record<string, string>>({
		'': 'Semua status',
		Draft: t('statusDraft'),
		Unpaid: t('statusUnpaid'),
		PartiallyPaid: t('statusPartiallyPaid'),
		Paid: t('statusPaid'),
		Overdue: t('statusOverdue'),
		Cancelled: t('statusCancelled')
	});

	let invoices = $state<Invoice[]>([]);
	let total = $state(0);
	let stats = $state<InvoiceStats | null>(null);
	let loading = $state(true);
	let error = $state('');

	let status = $state<InvoiceStatus | ''>('');
	let query = $state('');
	let numberFilter = $state('');
	let customer = $state('');
	// Rentang tanggal: satu datepicker per kolom (nilai from/to).
	let dateRange = $state<{ from?: string; to?: string }>({});
	let dueRange = $state<{ from?: string; to?: string }>({});
	const dateFrom = $derived(dateRange.from ?? '');
	const dateTo = $derived(dateRange.to ?? '');
	const dueFrom = $derived(dueRange.from ?? '');
	const dueTo = $derived(dueRange.to ?? '');
	let amount = $state('');
	type SortColumn = 'id' | 'number' | 'customer_name' | 'invoice_date' | 'due_date' | 'status' | 'grand_total' | 'paid_total';
	let sort = $state<SortColumn>('id');
	let order = $state<'asc' | 'desc'>('desc');


	/** Paper-style tri-state header sort: none → asc → desc → none. */
	function toggleSort(column: SortColumn) {
		if (sort !== column) {
			sort = column;
			order = 'asc';
		} else if (order === 'asc') {
			order = 'desc';
		} else {
			// Third click clears the sort and falls back to newest first.
			sort = 'id';
			order = 'desc';
		}
		onSortChange();
	}

	function sortIcon(column: SortColumn): 'none' | 'asc' | 'desc' {
		if (sort !== column) return 'none';
		return order;
	}

	function ariaSort(column: SortColumn): 'none' | 'ascending' | 'descending' {
		if (sort !== column) return 'none';
		return order === 'asc' ? 'ascending' : 'descending';
	}
	let limit = $state(50);
	let offset = $state(0);

	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	let loadToken = 0;

	/** Paid / PartiallyPaid tidak boleh dihapus. */
	function canDeleteInvoice(inv: Invoice): boolean {
		return inv.status !== 'Paid' && inv.status !== 'PartiallyPaid';
	}

	/** Bisa diubah: Draft, Unpaid, Overdue — selama belum ada pembayaran. */
	function canEditInvoice(inv: Invoice): boolean {
		return (
			(inv.status === 'Draft' || inv.status === 'Unpaid' || inv.status === 'Overdue') &&
			inv.paid_total === 0
		);
	}

	/**
	 * Daftar aksi baris (menu titik tiga) untuk status tertentu. Semua invoice
	 * menampilkan 5 aksi yang sama; aksi yang tidak berlaku untuk status itu
	 * dinonaktifkan dengan keterangan.
	 */
	function rowActions(inv: Invoice): { key: string; label: string; enabled: boolean; reason?: string }[] {
		const deletable = canDeleteInvoice(inv);
		return [
			{
				key: 'edit',
				label: t('invoiceRowEdit'),
				enabled: canEditInvoice(inv),
				reason: t('invoiceRowEditDisabled')
			},
			{
				key: 'duplicate',
				label: t('invoiceRowDuplicate'),
				enabled: true
			},
			{ key: 'download', label: t('invoiceRowDownload'), enabled: true },
			{
				key: 'delete',
				label: t('invoiceRowDelete'),
				enabled: deletable,
				reason: t('invoiceRowDeleteDisabled')
			},
			{ key: 'add', label: t('invoiceRowAdd'), enabled: true }
		];
	}

	function runRowAction(inv: Invoice, key: string) {
		if (key === 'edit') {
			closeMenu();
			void goto(`/invoice/${inv.id}/edit`);
		} else if (key === 'duplicate') {
			void duplicate(inv);
		} else if (key === 'download') {
			openDownload(inv);
		} else if (key === 'delete') {
			askSingleDelete(inv);
		}
	}

	// ==== Selection (checklist) & bulk delete ====
	let selected = $state<Set<number>>(new Set());
	let bulkConfirmOpen = $state(false);
	let bulkError = $state('');
	let bulkBusy = $state(false);
	let bulkNotice = $state('');

	const selectableIds = $derived(invoices.filter(canDeleteInvoice).map((inv) => inv.id));
	const allSelected = $derived(
		selectableIds.length > 0 && selectableIds.every((id) => selected.has(id))
	);

	function toggleSelect(id: number) {
		const next = new Set(selected);
		if (next.has(id)) next.delete(id);
		else next.add(id);
		selected = next;
	}

	function toggleSelectAll() {
		const next = new Set(selected);
		if (allSelected) selectableIds.forEach((id) => next.delete(id));
		else selectableIds.forEach((id) => next.add(id));
		selected = next;
	}

	function clearSelection() {
		selected = new Set();
	}

	async function confirmBulkDelete() {
		if (bulkBusy) return;
		bulkBusy = true;
		bulkError = '';
		bulkNotice = '';
		try {
			const ids = [...selected];
			const res = await api.bulkDeleteInvoices(ids);
			selected = new Set();
			bulkConfirmOpen = false;
			if (res.failed.length > 0) {
				bulkNotice = `${res.deleted.length} invoice dihapus; ${res.failed.length} gagal (sudah dibayar / tidak ditemukan).`;
			} else {
				bulkNotice = `${res.deleted.length} invoice dihapus.`;
			}
			await load();
			await loadStats();
		} catch (err) {
			bulkError = err instanceof Error ? err.message : 'Gagal menghapus invoice.';
		} finally {
			bulkBusy = false;
		}
	}

	// ==== Row actions (three-dot menu) ====
	const menuInvoice = $derived(invoices.find((inv) => inv.id === menuFor) ?? null);
	let menuFor = $state<number | null>(null);
	let menuPos = $state<{ top: number; left: number; openUp: boolean } | null>(null);
	let menuAnchor = $state<HTMLElement | null>(null);
	let actionBusy = $state<number | null>(null);
	let actionError = $state('');
	let singleDeleteTarget = $state<Invoice | null>(null);
	let singleDeleteError = $state('');

	const MENU_WIDTH = 208; // w-52
	const MENU_HEIGHT = 220; // perkiraan tinggi 5 item

	function positionMenu(anchor: HTMLElement) {
		const rect = anchor.getBoundingClientRect();
		const spaceBelow = window.innerHeight - rect.bottom;
		const openUp = spaceBelow < MENU_HEIGHT && rect.top > MENU_HEIGHT;
		menuPos = {
			top: openUp ? rect.top - 4 : rect.bottom + 4,
			left: Math.max(8, Math.min(rect.right - MENU_WIDTH, window.innerWidth - MENU_WIDTH - 8)),
			openUp
		};
	}

	function toggleMenu(id: number, event: MouseEvent) {
		event.stopPropagation();
		if (menuFor === id) {
			closeMenu();
			return;
		}
		// Menu dirender fixed (di luar tabel) supaya tidak terpotong overflow tabel.
		const anchor = event.currentTarget as HTMLElement;
		menuAnchor = anchor;
		positionMenu(anchor);
		menuFor = id;
	}

	/** Jika halaman di-scroll saat menu terbuka, ikut pindahkan menu. */
	function repositionMenu() {
		if (menuFor === null || !menuAnchor) return;
		if (!menuAnchor.isConnected) {
			closeMenu();
			return;
		}
		positionMenu(menuAnchor);
	}

	function closeMenu() {
		menuFor = null;
		menuPos = null;
		menuAnchor = null;
	}

	async function duplicate(inv: Invoice) {
		if (actionBusy !== null) return;
		actionBusy = inv.id;
		actionError = '';
		closeMenu();
		try {
			const copy = await api.duplicateInvoice(inv.id);
			await goto(`/invoice/${copy.id}/edit`);
		} catch (err) {
			actionError = err instanceof Error ? err.message : 'Gagal menduplikasi invoice.';
		} finally {
			actionBusy = null;
		}
	}

	function openDownload(inv: Invoice) {
		closeMenu();
		window.open(`/invoice/${inv.id}/preview?print=1`, '_blank', 'noopener');
	}

	function askSingleDelete(inv: Invoice) {
		closeMenu();
		singleDeleteError = '';
		singleDeleteTarget = inv;
	}

	async function confirmSingleDelete() {
		if (!singleDeleteTarget || actionBusy !== null) return;
		const target = singleDeleteTarget;
		actionBusy = target.id;
		singleDeleteError = '';
		try {
			await api.deleteInvoice(target.id);
			singleDeleteTarget = null;
			await load();
			await loadStats();
		} catch (err) {
			singleDeleteError = err instanceof Error ? err.message : 'Gagal menghapus invoice.';
		} finally {
			actionBusy = null;
		}
	}

	const pageCount = $derived(Math.max(1, Math.ceil(total / limit)));
	const pageNumber = $derived(Math.floor(offset / limit) + 1);
	const hasFilter = $derived(
		!!(status || query || numberFilter || customer || dateFrom || dateTo || dueFrom || dueTo || amount)
	);

	onMount(() => {
		void load();
		void loadStats();
		return () => clearTimeout(searchTimer);
	});

	async function load() {
		const token = ++loadToken;
		loading = true;
		error = '';
		try {
			const data = await api.listInvoices({
				status,
				q: query.trim(),
				number: numberFilter.trim(),
				customer: customer.trim(),
				date_from: dateFrom,
				date_to: dateTo,
				due_from: dueFrom,
				due_to: dueTo,
				amount: amount.trim() ? Number(amount) : undefined,
				sort,
				order,
				limit,
				offset
			});
			if (token !== loadToken) return;
			invoices = data.items ?? [];
			total = data.total ?? 0;
			// buang pilihan yang tidak ada lagi di halaman
			const visible = new Set(invoices.filter(canDeleteInvoice).map((inv) => inv.id));
			if ([...selected].some((id) => !visible.has(id))) {
				selected = new Set([...selected].filter((id) => visible.has(id)));
			}
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Finvoice', { replaceState: true });
				return;
			}
			if (token !== loadToken) return;
			error = err instanceof Error ? err.message : 'Gagal memuat invoice.';
		} finally {
			if (token === loadToken) loading = false;
		}
	}

	async function loadStats() {
		try {
			stats = await api.getInvoiceStats();
		} catch {
			// stats are a nicety; the list still works without them
		}
	}

	function onSearchInput() {
		clearTimeout(searchTimer);
		searchTimer = setTimeout(() => {
			offset = 0;
			void load();
		}, 250);
	}

	function onStatusChange() {
		offset = 0;
		void load();
	}

	function goPage(delta: number) {
		const next = offset + delta * limit;
		if (next < 0 || next >= total) return;
		offset = next;
		void load();
	}

	function resetFilter() {
		status = '';
		query = '';
		numberFilter = '';
		customer = '';
		dateRange = {};
		dueRange = {};
		amount = '';
		offset = 0;
		void load();
	}

	function onFilterChange() {
		offset = 0;
		void load();
	}

	function onSortChange() {
		offset = 0;
		void load();
	}

	function open(inv: Invoice) {
		void goto(`/invoice/${inv.id}`);
	}
</script>

<svelte:window
	onclick={() => closeMenu()}
	onscroll={repositionMenu}
	onresize={() => menuFor !== null && repositionMenu()}
/>

<svelte:head><title>Invoice — My Notes</title></svelte:head>

<InvoiceAppShell>
	<div class="mx-auto w-full max-w-6xl p-4 sm:p-6">
		<header class="mb-4 flex flex-wrap items-center justify-between gap-3">
			<div>
				<h1 class="text-xl font-bold tracking-tight">{t('invoiceTitle')}</h1>
				<p class="text-xs text-slate-500 dark:text-slate-400">
					{t('invoiceSubtitle')}
				</p>
			</div>
			<div class="flex gap-2">
				<a
					href="/customers"
					class="rounded-xl border border-slate-200 px-3 py-2 text-sm font-medium text-slate-600 hover:text-slate-900 dark:border-slate-700 dark:text-slate-300"
				>
					Customer
				</a>
				<a
					href="/invoice/new"
					class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110"
				>
					{t('invoiceNew')}
				</a>
			</div>
		</header>

		{#if stats}
			<div class="mb-3 flex flex-wrap items-center gap-1.5" role="group" aria-label={t('invoiceStatusFilter')}>
				<button
					type="button"
					onclick={() => {
						status = '';
						offset = 0;
						void load();
					}}
					class="inline-flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-xs font-semibold transition {status === ''
						? 'border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-500/60 dark:bg-indigo-500/10 dark:text-indigo-300'
						: 'border-slate-200 bg-white text-slate-600 hover:border-indigo-300 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300'}"
				>
					<span>{t('invoiceStatusAll')}</span>
					<span class="tabular-nums opacity-70">{Object.entries(stats).filter(([k]) => k !== 'Cancelled' && k !== 'Overdue').reduce((a, [, v]) => a + v, 0)}</span>
				</button>
				{#each statuses.filter((st) => st !== 'Cancelled') as st (st)}
					<button
						type="button"
						onclick={() => {
							status = st;
							offset = 0;
							void load();
						}}
						class="inline-flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-xs font-semibold transition {status === st
							? 'border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-500/60 dark:bg-indigo-500/10 dark:text-indigo-300'
							: 'border-slate-200 bg-white text-slate-600 hover:border-indigo-300 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300'}"
					>
						<span>{statusLabels[st]}</span>
						<span class="tabular-nums opacity-70">{stats[st] ?? 0}</span>
					</button>
				{/each}
			</div>
		{/if}

		<div class="mb-2 flex flex-wrap items-center gap-2">
			<input
				type="search"
				placeholder={t('invoiceSearchPlaceholder')}
				bind:value={query}
				oninput={onSearchInput}
				aria-label={t('invoiceSearchLabel')}
				class="min-w-40 flex-1 rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none focus:border-indigo-400 focus:ring-2 focus:ring-indigo-200 dark:border-slate-700 dark:bg-slate-900 dark:focus:ring-indigo-500/30"
			/>
			{#if hasFilter}
				<button
					type="button"
					onclick={resetFilter}
					class="text-xs font-medium text-indigo-600 hover:text-indigo-500 dark:text-indigo-300"
				>
					{t('invoiceResetFilter')}
				</button>
			{/if}
			<span class="ml-auto text-xs text-slate-500 dark:text-slate-400">{tf('invoiceCount', { n: total })}</span>
		</div>


		{#if error}
			<div
				class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300"
				role="alert"
			>
				{error}
				<button type="button" onclick={load} class="ml-2 underline">Coba lagi</button>
			</div>
		{/if}

		{#if bulkNotice}
			<p role="status" class="mb-2 rounded-xl border border-emerald-200 bg-emerald-50 px-3 py-2 text-sm text-emerald-700 dark:border-emerald-900/60 dark:bg-emerald-950/30 dark:text-emerald-300">
				{bulkNotice}
			</p>
		{/if}
		{#if actionError}
			<p role="alert" class="mb-2 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300">
				{actionError}
			</p>
		{/if}
		{#if selected.size > 0}
			<div class="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-indigo-200 bg-indigo-50 px-3 py-2 text-sm dark:border-indigo-500/40 dark:bg-indigo-500/10">
				<span class="font-medium text-indigo-700 dark:text-indigo-200">{tf('invoiceSelected', { n: selected.size })}</span>
				<div class="flex gap-2">
					<button
						type="button"
						onclick={clearSelection}
						class="rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs font-medium text-slate-600 hover:text-slate-900 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300"
					>
						{t('invoiceClearSelection')}
					</button>
					<button
						type="button"
						onclick={() => {
							bulkError = '';
							bulkConfirmOpen = true;
						}}
						class="rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-rose-500"
					>
						{t('invoiceBulkDelete')}
					</button>
				</div>
			</div>
		{/if}
		<div
			class="overflow-hidden rounded-2xl border border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900"
		>
			<div class="overflow-x-auto">
				<table class="w-full text-left text-sm">
					<thead
						class="border-b border-slate-200 text-[11px] uppercase tracking-wide text-slate-400 dark:border-slate-800"
					>
						<tr>
							<th class="w-9 px-2 py-2">
								<input
									type="checkbox"
									class="h-[18px] w-[18px] cursor-pointer accent-indigo-600"
									aria-label={t('invoiceSelectAll')}
									checked={allSelected}
									disabled={selectableIds.length === 0}
									onchange={toggleSelectAll}
								/>
							</th>
							{#each [
								{ key: 'number' as SortColumn, label: t('invoiceNumber') },
								{ key: 'customer_name' as SortColumn, label: t('invoiceCustomer') },
								{ key: 'invoice_date' as SortColumn, label: t('invoiceDate') },
								{ key: 'due_date' as SortColumn, label: t('invoiceDueDate') },
								{ key: 'status' as SortColumn, label: t('invoiceStatus') },
								{ key: 'grand_total' as SortColumn, label: t('invoiceTotal'), align: 'right' as const },
								{ key: 'paid_total' as SortColumn, label: t('invoicePaid'), align: 'right' as const }
							] as col (col.key)}
								{@const icon = sortIcon(col.key)}
								<th
									class="px-3 py-2 font-semibold {col.align === 'right' ? 'text-right' : 'text-left'}"
									aria-sort={ariaSort(col.key)}
								>
									<button
										type="button"
										onclick={() => toggleSort(col.key)}
										class="inline-flex items-center gap-1 font-semibold uppercase tracking-wide hover:text-slate-700 dark:hover:text-slate-200 {icon !==
										'none'
											? 'text-indigo-600 dark:text-indigo-300'
											: ''}"
										title={tf('invoiceSortBy', { label: col.label })}
									>
										{col.label}
										<svg
											xmlns="http://www.w3.org/2000/svg"
											viewBox="0 0 24 24"
											fill="none"
											stroke="currentColor"
											stroke-width="2"
											stroke-linecap="round"
											stroke-linejoin="round"
											class="size-3 {icon === 'none' ? 'opacity-40' : ''}"
											aria-hidden="true"
										>
											{#if icon === 'asc'}
												<path d="m18 15-6-6-6 6" />
											{:else if icon === 'desc'}
												<path d="m6 9 6 6 6-6" />
											{:else}
												<path d="m7 15 5 5 5-5" />
												<path d="m7 9 5-5 5 5" />
											{/if}
										</svg>
									</button>
								</th>
							{/each}
							<th class="px-3 py-2 text-right font-semibold">{t('invoiceRemaining')}</th>
							<th class="px-3 py-2 text-right font-semibold"><span class="sr-only">{t('invoiceActions')}</span></th>
						</tr>
						<tr class="normal-case tracking-normal">
							<th class="px-2 pb-2"></th>
							<th class="px-2 pb-2 font-normal">
								<input
									type="text"
									placeholder={t('invoiceFilterNumberHint')}
									aria-label={t('invoiceFilterNumber')}
									bind:value={numberFilter}
									oninput={onSearchInput}
									class="w-full min-w-24 rounded-lg border border-slate-200 bg-white px-2 py-1 text-xs text-slate-700 outline-none focus:border-indigo-400 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
								/>
							</th>
							<th class="px-2 pb-2 font-normal">
								<input
									type="text"
									placeholder={t('invoiceFilterCustomerHint')}
									aria-label={t('invoiceFilterCustomer')}
									bind:value={customer}
									oninput={onSearchInput}
									class="w-full min-w-28 rounded-lg border border-slate-200 bg-white px-2 py-1 text-xs text-slate-700 outline-none focus:border-indigo-400 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
								/>
							</th>
							<th class="px-2 pb-2 font-normal">
								<InvoiceDateRange
									label="Rentang tanggal invoice"
									bind:value={dateRange}
									onchange={onFilterChange}
								/>
							</th>
							<th class="px-2 pb-2 font-normal">
								<InvoiceDateRange
									label="Rentang jatuh tempo"
									bind:value={dueRange}
									onchange={onFilterChange}
								/>
							</th>
							<th class="px-2 pb-2 font-normal">
								<select
									aria-label={t('invoiceStatusFilter')}
									bind:value={status}
									onchange={onStatusChange}
									class="w-full rounded-lg border border-slate-200 bg-white px-1.5 py-1 text-xs text-slate-700 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
								>
									<option value="">Semua</option>
									{#each statuses as st (st)}
										<option value={st}>{statusLabels[st]}</option>
									{/each}
								</select>
							</th>
							<th class="px-2 pb-2 font-normal">
								<div class="flex justify-end">
									<input
										type="number"
										min="0"
										placeholder={t('invoiceFilterTotal')}
										aria-label={t('invoiceFilterTotal')}
										title="Filter total tepat (grand total)"
										bind:value={amount}
										oninput={onSearchInput}
										class="w-24 rounded-lg border border-slate-200 bg-white px-1.5 py-1 text-xs text-slate-700 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
									/>
								</div>
							</th>
							<th class="px-2 pb-2"></th>
							<th class="px-2 pb-2"></th>
							<th class="px-3 pb-2 text-right font-normal"><span class="sr-only">{t('invoiceActions')}</span></th>
						</tr>
					</thead>
					<tbody>
						{#if loading}
							<tr><td colspan="10" class="px-3 py-10 text-center text-sm text-slate-400">Memuat…</td></tr>
						{:else if invoices.length === 0}
							<tr>
								<td colspan="10" class="px-3 py-12 text-center text-sm text-slate-400">
									{t('invoiceEmpty')}
								</td>
							</tr>
						{:else}
							{#each invoices as inv (inv.id)}
								<tr
									class="cursor-pointer border-b border-slate-100 transition last:border-0 hover:bg-slate-50 dark:border-slate-800/60 dark:hover:bg-slate-800/40"
									onclick={() => open(inv)}
									onkeydown={(e) => {
										if (e.key === 'Enter') open(inv);
									}}
									tabindex="0"
									role="link"
									aria-label={`Buka invoice ${inv.number ?? inv.customer_name}`}
								>
									<td class="px-2 py-2" onclick={(e) => e.stopPropagation()}>
										{#if canDeleteInvoice(inv)}
											<input
												type="checkbox"
												class="h-[18px] w-[18px] cursor-pointer accent-indigo-600"
												aria-label={tf('invoiceSelectRow', { name: inv.number ?? inv.customer_name })}
												checked={selected.has(inv.id)}
												onchange={() => toggleSelect(inv.id)}
											/>
										{/if}
									</td>
									<td class="px-3 py-2 font-mono text-xs">{inv.number ?? '—'}</td>
									<td class="px-3 py-2 font-medium">{inv.customer_name}</td>
									<td class="px-3 py-2 whitespace-nowrap text-slate-500 dark:text-slate-400">{formatDate(inv.invoice_date)}</td>
									<td class="px-3 py-2 whitespace-nowrap text-slate-500 dark:text-slate-400">{formatDate(inv.due_date)}</td>
									<td class="px-3 py-2"><InvoiceStatusBadge status={inv.status} /></td>
									<td class="px-3 py-2 text-right tabular-nums">{formatRupiah(inv.grand_total)}</td>
									<td class="px-3 py-2 text-right tabular-nums text-slate-500 dark:text-slate-400">{formatRupiah(inv.paid_total)}</td>
									<td class="px-3 py-2 text-right tabular-nums font-semibold">{formatRupiah(inv.amount_due)}</td>
									<td class="px-2 py-2 text-right" onclick={(e) => e.stopPropagation()}>
										<div class="relative inline-block">
											<button
												type="button"
												class="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
												aria-label={tf('invoiceRowActionLabel', { name: inv.number ?? inv.customer_name })}
												aria-haspopup="menu"
												aria-expanded={menuFor === inv.id}
												onclick={(e) => toggleMenu(inv.id, e)}
											>
												<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor" class="h-5 w-5" aria-hidden="true">
													<circle cx="5" cy="12" r="2" /><circle cx="12" cy="12" r="2" /><circle cx="19" cy="12" r="2" />
												</svg>
											</button>
										</div>
									</td>
								</tr>
							{/each}
						{/if}
					</tbody>
				</table>
			</div>
			{#if total > limit}
				<div
					class="flex items-center justify-between border-t border-slate-200 px-3 py-2 text-xs dark:border-slate-800"
				>
					<span class="text-slate-500 dark:text-slate-400">
						{tf('invoicePage', { page: pageNumber, count: pageCount })}
					</span>
					<div class="flex gap-2">
						<button
							type="button"
							onclick={() => goPage(-1)}
							disabled={offset === 0 || loading}
							class="rounded-lg border border-slate-200 px-2 py-1 font-medium disabled:opacity-40 dark:border-slate-700"
						>
							{t('invoicePrev')}
						</button>
						<button
							type="button"
							onclick={() => goPage(1)}
							disabled={offset + limit >= total || loading}
							class="rounded-lg border border-slate-200 px-2 py-1 font-medium disabled:opacity-40 dark:border-slate-700"
						>
							{t('invoiceNext')}
						</button>
					</div>
				</div>
			{/if}
		</div>
	</div>

	{#if singleDeleteTarget}
		<ConfirmDialog
			title={t('invoiceDeleteTitle')}
			message={tf('invoiceDeleteMessage', { name: singleDeleteTarget.number ?? singleDeleteTarget.customer_name })}
			confirmLabel={t('delete')}
			danger
			busy={actionBusy === singleDeleteTarget.id}
			error={singleDeleteError}
			onConfirm={() => void confirmSingleDelete()}
			onCancel={() => (singleDeleteTarget = null)}
		/>
	{/if}

	{#if bulkConfirmOpen}
		<ConfirmDialog
			title={tf('invoiceBulkDeleteTitle', { n: selected.size })}
			message={t('invoiceBulkDeleteMessage')}
			confirmLabel={t('delete')}
			danger
			busy={bulkBusy}
			error={bulkError}
			onConfirm={() => void confirmBulkDelete()}
			onCancel={() => (bulkConfirmOpen = false)}
		/>
	{/if}

	{#if menuFor !== null && menuPos && menuInvoice}
		<div
			class="fixed z-[80] w-52 overflow-hidden rounded-xl border border-slate-200 bg-white py-1 text-left text-sm shadow-lg dark:border-slate-700 dark:bg-slate-900"
			style="left: {menuPos.left}px; top: {menuPos.top}px; transform: {menuPos.openUp ? 'translateY(-100%)' : 'none'};"
			role="menu"
			aria-label={t('invoiceActions')}
		>
			{#each rowActions(menuInvoice) as action (action.key)}
				{#if action.key === 'add'}
					{#if action.enabled}
						<a
							href="/invoice/new"
							role="menuitem"
							class="block w-full px-3 py-2 text-left hover:bg-slate-50 dark:hover:bg-slate-800"
							onclick={() => closeMenu()}
						>
							{action.label}
						</a>
					{/if}
				{:else}
					<button
						type="button"
						role="menuitem"
						disabled={!action.enabled || actionBusy !== null}
						title={action.reason ?? ''}
						class="block w-full px-3 py-2 text-left disabled:cursor-not-allowed disabled:opacity-40 {action.key === 'delete' && action.enabled
							? 'text-rose-600 hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-950/40'
							: 'hover:bg-slate-50 dark:hover:bg-slate-800'}"
						onclick={() => runRowAction(menuInvoice, action.key)}
					>
						{action.label}
					</button>
				{/if}
			{/each}
		</div>
	{/if}
</InvoiceAppShell>
