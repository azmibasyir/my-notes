<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import { formatRupiah } from '#lib/format';
	import { formatDate } from '#lib/invoice';
	import InvoiceAppShell from '#lib/components/InvoiceAppShell.svelte';
	import InvoiceStatusBadge from '#lib/components/InvoiceStatusBadge.svelte';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import type { Invoice, InvoiceStats, InvoiceStatus } from '#lib/types';

	const statuses: InvoiceStatus[] = [
		'Draft',
		'Unpaid',
		'PartiallyPaid',
		'Paid',
		'Overdue',
		'Cancelled'
	];
	const statusLabels: Record<string, string> = {
		'': 'Semua status',
		Draft: 'Draft',
		Unpaid: 'Unpaid',
		PartiallyPaid: 'Partially Paid',
		Paid: 'Paid',
		Overdue: 'Overdue',
		Cancelled: 'Cancelled'
	};

	let invoices = $state<Invoice[]>([]);
	let total = $state(0);
	let stats = $state<InvoiceStats | null>(null);
	let loading = $state(true);
	let error = $state('');

	let status = $state<InvoiceStatus | ''>('');
	let query = $state('');
	let customer = $state('');
	let dateFrom = $state('');
	let dateTo = $state('');
	let dueFrom = $state('');
	let dueTo = $state('');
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

	let deleteTarget = $state<Invoice | null>(null);
	let deleteError = $state('');
	let deleting = $state(false);

	function askDelete(inv: Invoice) {
		deleteTarget = inv;
		deleteError = '';
	}

	async function confirmDelete() {
		if (!deleteTarget || deleting) return;
		deleting = true;
		deleteError = '';
		try {
			await api.deleteInvoice(deleteTarget.id);
			deleteTarget = null;
			await load();
			await loadStats();
		} catch (err) {
			deleteError = err instanceof Error ? err.message : 'Gagal menghapus invoice.';
		} finally {
			deleting = false;
		}
	}

	const pageCount = $derived(Math.max(1, Math.ceil(total / limit)));
	const pageNumber = $derived(Math.floor(offset / limit) + 1);
	const hasFilter = $derived(
		!!(status || query || customer || dateFrom || dateTo || dueFrom || dueTo || amount)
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
		customer = '';
		dateFrom = '';
		dateTo = '';
		dueFrom = '';
		dueTo = '';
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

<svelte:head><title>Invoice — My Notes</title></svelte:head>

<InvoiceAppShell>
	<div class="mx-auto w-full max-w-6xl p-4 sm:p-6">
		<header class="mb-4 flex flex-wrap items-center justify-between gap-3">
			<div>
				<h1 class="text-xl font-bold tracking-tight">Sales Invoice</h1>
				<p class="text-xs text-slate-500 dark:text-slate-400">
					Tagihan yang diterbitkan untuk pelanggan.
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
					+ Buat Invoice
				</a>
			</div>
		</header>

		{#if stats}
			<div class="mb-4 grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-6">
				<button
					type="button"
					onclick={() => {
						status = '';
						offset = 0;
						void load();
					}}
					class="rounded-xl border border-slate-200 bg-white px-3 py-2 text-left transition hover:border-indigo-300 dark:border-slate-800 dark:bg-slate-900"
				>
					<p class="text-[11px] uppercase tracking-wide text-slate-400">Semua</p>
					<p class="text-lg font-bold tabular-nums">{Object.values(stats).reduce((a, b) => a + b, 0)}</p>
				</button>
				{#each statuses as st (st)}
					<button
						type="button"
						onclick={() => {
							status = st;
							offset = 0;
							void load();
						}}
						class="rounded-xl border px-3 py-2 text-left transition {status === st
							? 'border-indigo-400 bg-indigo-50 dark:border-indigo-500/60 dark:bg-indigo-500/10'
							: 'border-slate-200 bg-white hover:border-indigo-300 dark:border-slate-800 dark:bg-slate-900'}"
					>
						<p class="text-[11px] uppercase tracking-wide text-slate-400">{statusLabels[st]}</p>
						<p class="text-lg font-bold tabular-nums">{stats[st] ?? 0}</p>
					</button>
				{/each}
			</div>
		{/if}

		<div class="mb-2 flex flex-wrap items-center gap-2">
			<input
				type="search"
				placeholder="Cari nomor atau customer…"
				bind:value={query}
				oninput={onSearchInput}
				aria-label="Cari invoice"
				class="min-w-40 flex-1 rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none focus:border-indigo-400 focus:ring-2 focus:ring-indigo-200 dark:border-slate-700 dark:bg-slate-900 dark:focus:ring-indigo-500/30"
			/>
			<label class="text-xs text-slate-500 dark:text-slate-400" for="status-filter">Status</label>
			<select
				id="status-filter"
				bind:value={status}
				onchange={onStatusChange}
				class="rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
			>
				<option value="">Semua status</option>
				{#each statuses as st (st)}
					<option value={st}>{statusLabels[st]}</option>
				{/each}
			</select>
			{#if hasFilter}
				<button
					type="button"
					onclick={resetFilter}
					class="text-xs font-medium text-indigo-600 hover:text-indigo-500 dark:text-indigo-300"
				>
					Reset filter
				</button>
			{/if}
			<span class="ml-auto text-xs text-slate-500 dark:text-slate-400">{total} invoice</span>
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

		<div
			class="overflow-hidden rounded-2xl border border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900"
		>
			<div class="overflow-x-auto">
				<table class="w-full text-left text-sm">
					<thead
						class="border-b border-slate-200 text-[11px] uppercase tracking-wide text-slate-400 dark:border-slate-800"
					>
						<tr>
							{#each [
								{ key: 'number' as SortColumn, label: 'No' },
								{ key: 'customer_name' as SortColumn, label: 'Customer' },
								{ key: 'invoice_date' as SortColumn, label: 'Tanggal' },
								{ key: 'due_date' as SortColumn, label: 'Jatuh Tempo' },
								{ key: 'status' as SortColumn, label: 'Status' },
								{ key: 'grand_total' as SortColumn, label: 'Total', align: 'right' as const },
								{ key: 'paid_total' as SortColumn, label: 'Dibayar', align: 'right' as const }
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
										title="Urutkan {col.label}"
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
							<th class="px-3 py-2 text-right font-semibold">Sisa</th>
						</tr>
						<tr class="normal-case tracking-normal">
							<th class="px-2 pb-2 font-normal">
								<input
									type="text"
									placeholder="Cari nomor…"
									aria-label="Filter nomor invoice"
									bind:value={query}
									oninput={onSearchInput}
									class="w-full min-w-24 rounded-lg border border-slate-200 bg-white px-2 py-1 text-xs text-slate-700 outline-none focus:border-indigo-400 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
								/>
							</th>
							<th class="px-2 pb-2 font-normal">
								<input
									type="text"
									placeholder="Cari customer…"
									aria-label="Filter customer"
									bind:value={customer}
									oninput={onSearchInput}
									class="w-full min-w-28 rounded-lg border border-slate-200 bg-white px-2 py-1 text-xs text-slate-700 outline-none focus:border-indigo-400 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
								/>
							</th>
							<th class="px-2 pb-2 font-normal">
								<div class="flex gap-1">
									<input
										type="date"
										aria-label="Tanggal invoice dari"
										bind:value={dateFrom}
										onchange={onFilterChange}
										class="w-full min-w-0 rounded-lg border border-slate-200 bg-white px-1.5 py-1 text-xs text-slate-700 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
									/>
									<input
										type="date"
										aria-label="Tanggal invoice sampai"
										bind:value={dateTo}
										onchange={onFilterChange}
										class="w-full min-w-0 rounded-lg border border-slate-200 bg-white px-1.5 py-1 text-xs text-slate-700 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
									/>
								</div>
							</th>
							<th class="px-2 pb-2 font-normal">
								<div class="flex gap-1">
									<input
										type="date"
										aria-label="Jatuh tempo dari"
										bind:value={dueFrom}
										onchange={onFilterChange}
										class="w-full min-w-0 rounded-lg border border-slate-200 bg-white px-1.5 py-1 text-xs text-slate-700 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
									/>
									<input
										type="date"
										aria-label="Jatuh tempo sampai"
										bind:value={dueTo}
										onchange={onFilterChange}
										class="w-full min-w-0 rounded-lg border border-slate-200 bg-white px-1.5 py-1 text-xs text-slate-700 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
									/>
								</div>
							</th>
							<th class="px-2 pb-2 font-normal">
								<select
									aria-label="Filter status"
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
										placeholder="Total"
										aria-label="Total tepat"
										title="Filter total tepat (grand total)"
										bind:value={amount}
										oninput={onSearchInput}
										class="w-24 rounded-lg border border-slate-200 bg-white px-1.5 py-1 text-xs text-slate-700 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
									/>
								</div>
							</th>
							<th class="px-2 pb-2"></th>
							<th class="px-2 pb-2"></th>
							<th class="px-3 pb-2 text-right font-normal">Aksi</th>
						</tr>
					</thead>
					<tbody>
						{#if loading}
							<tr><td colspan="9" class="px-3 py-10 text-center text-sm text-slate-400">Memuat…</td></tr>
						{:else if invoices.length === 0}
							<tr>
								<td colspan="9" class="px-3 py-12 text-center text-sm text-slate-400">
									Belum ada invoice untuk filter ini.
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
									<td class="px-3 py-2 font-mono text-xs">{inv.number ?? '—'}</td>
									<td class="px-3 py-2 font-medium">{inv.customer_name}</td>
									<td class="px-3 py-2 whitespace-nowrap text-slate-500 dark:text-slate-400">{formatDate(inv.invoice_date)}</td>
									<td class="px-3 py-2 whitespace-nowrap text-slate-500 dark:text-slate-400">{formatDate(inv.due_date)}</td>
									<td class="px-3 py-2"><InvoiceStatusBadge status={inv.status} /></td>
									<td class="px-3 py-2 text-right tabular-nums">{formatRupiah(inv.grand_total)}</td>
									<td class="px-3 py-2 text-right tabular-nums text-slate-500 dark:text-slate-400">{formatRupiah(inv.paid_total)}</td>
									<td class="px-3 py-2 text-right tabular-nums font-semibold">{formatRupiah(inv.amount_due)}</td>
									<td class="px-3 py-2 text-right">
										{#if canDeleteInvoice(inv)}
											<button
												type="button"
												class="rounded-lg px-2 py-1 text-xs font-semibold text-rose-600 hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-950/40"
												onclick={(e) => {
													e.stopPropagation();
													askDelete(inv);
												}}
												aria-label={`Hapus invoice ${inv.number ?? inv.customer_name}`}
											>
												Hapus
											</button>
										{/if}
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
						Halaman {pageNumber} dari {pageCount}
					</span>
					<div class="flex gap-2">
						<button
							type="button"
							onclick={() => goPage(-1)}
							disabled={offset === 0 || loading}
							class="rounded-lg border border-slate-200 px-2 py-1 font-medium disabled:opacity-40 dark:border-slate-700"
						>
							Sebelumnya
						</button>
						<button
							type="button"
							onclick={() => goPage(1)}
							disabled={offset + limit >= total || loading}
							class="rounded-lg border border-slate-200 px-2 py-1 font-medium disabled:opacity-40 dark:border-slate-700"
						>
							Berikutnya
						</button>
					</div>
				</div>
			{/if}
		</div>
	</div>

	{#if deleteTarget}
		<ConfirmDialog
			title="Hapus invoice?"
			message="Invoice {deleteTarget.number ?? deleteTarget.customer_name} akan dihapus. Invoice yang sudah dibayar (Paid / Partially Paid) tidak bisa dihapus. Invoice terhapus bisa dipulihkan dari menu Terhapus."
			confirmLabel="Hapus"
			danger
			busy={deleting}
			error={deleteError}
			onConfirm={() => void confirmDelete()}
			onCancel={() => (deleteTarget = null)}
		/>
	{/if}
</InvoiceAppShell>
