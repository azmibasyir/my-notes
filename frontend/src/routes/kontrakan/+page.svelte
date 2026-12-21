<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import KontrakanShell from '#lib/components/KontrakanShell.svelte';
	import { formatDate } from '#lib/invoice';
	import { formatRupiah } from '#lib/format';
	import type { KontrakanBillingResult, KontrakanDashboard } from '#lib/types';

	let dash = $state<KontrakanDashboard | null>(null);
	let loading = $state(true);
	let error = $state('');
	let notice = $state('');
	let generating = $state(false);

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			dash = await api.getKontrakanDashboard();
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Fkontrakan', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat dashboard.';
		} finally {
			loading = false;
		}
	}

	async function generate() {
		generating = true;
		error = '';
		notice = '';
		try {
			const results: KontrakanBillingResult[] = (await api.generateBilling()) ?? [];
			const created = results.filter((r) => r.status === 'created').length;
			const skipped = results.filter((r) => r.status === 'skipped_exists').length;
			const failed = results.filter((r) => r.status === 'failed');
			notice = `${created} invoice dibuat, ${skipped} sudah ada` + (failed.length ? `, ${failed.length} gagal: ${failed[0].error}` : '');
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal generate tagihan.';
		} finally {
			generating = false;
		}
	}
</script>

<svelte:head><title>Kontrakan — My Notes</title></svelte:head>

<KontrakanShell>
	{#if loading}
		<p class="text-sm text-slate-400">Memuat…</p>
	{:else if error && !dash}
		<div class="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300" role="alert">
			{error} <button type="button" class="underline" onclick={load}>Coba lagi</button>
		</div>
	{:else if dash}
		{#if error}
			<div class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700" role="alert">{error}</div>
		{/if}
		{#if notice}
			<div class="mb-3 rounded-xl border border-emerald-200 bg-emerald-50 px-3 py-2 text-sm text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/10 dark:text-emerald-300" role="status">{notice}</div>
		{/if}

		<div class="mb-4 flex flex-wrap items-center justify-between gap-3">
			<p class="text-sm text-slate-500 dark:text-slate-400">Periode {dash.period}</p>
			<button
				type="button"
				onclick={generate}
				disabled={generating}
				class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 disabled:opacity-50"
			>
				{generating ? 'Memproses…' : `Generate Tagihan ${dash.period}`}
			</button>
		</div>

		<div class="mb-4 grid grid-cols-2 gap-3 sm:grid-cols-4">
			<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
				<p class="text-xs text-slate-500 dark:text-slate-400">Kamar terisi</p>
				<p class="text-2xl font-bold tabular-nums">{dash.rooms_occupied}<span class="text-sm font-normal text-slate-400"> / {dash.rooms}</span></p>
				<p class="text-xs text-slate-400">{dash.rooms_vacant} kosong · {dash.rooms_maintenance} perawatan</p>
			</div>
			<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
				<p class="text-xs text-slate-500 dark:text-slate-400">Ditagih bulan ini</p>
				<p class="text-2xl font-bold tabular-nums">{formatRupiah(dash.billed)}</p>
				<p class="text-xs text-slate-400">{dash.active_contracts} kontrak aktif</p>
			</div>
			<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
				<p class="text-xs text-slate-500 dark:text-slate-400">Terbayar</p>
				<p class="text-2xl font-bold tabular-nums text-emerald-600 dark:text-emerald-400">{formatRupiah(dash.paid)}</p>
				<p class="text-xs text-slate-400">Sisa {formatRupiah(dash.outstanding)}</p>
			</div>
			<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
				<p class="text-xs text-slate-500 dark:text-slate-400">Pengeluaran bulan ini</p>
				<p class="text-2xl font-bold tabular-nums">{formatRupiah(dash.expenses)}</p>
				<p class="text-xs text-slate-400">{dash.properties} properti</p>
			</div>
		</div>

		<div class="grid gap-4 lg:grid-cols-2">
			<section class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
				<h2 class="mb-2 text-sm font-semibold">Tunggakan ({dash.overdue_count})</h2>
				{#if dash.overdue.length === 0}
					<p class="text-xs text-slate-400">Tidak ada tunggakan.</p>
				{:else}
					<ul class="divide-y divide-slate-100 dark:divide-slate-800">
						{#each dash.overdue as item (item.invoice_id)}
							<li class="flex items-center justify-between gap-2 py-2 text-sm">
								<span>
									<strong>{item.tenant_name}</strong> · {item.property_name} {item.room_name}
									<span class="block text-xs text-slate-400">Jatuh tempo {formatDate(item.due_date)} · {item.number ?? ''}</span>
								</span>
								<a href="/invoice/{item.invoice_id}" class="shrink-0 font-semibold tabular-nums text-indigo-600 hover:underline dark:text-indigo-300">{formatRupiah(item.amount_due)}</a>
							</li>
						{/each}
					</ul>
				{/if}
			</section>

			<section class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
				<h2 class="mb-2 text-sm font-semibold">Belum jatuh tempo ({dash.unpaid.length})</h2>
				{#if dash.unpaid.length === 0}
					<p class="text-xs text-slate-400">Semua tagihan sudah dibayar atau belum ada.</p>
				{:else}
					<ul class="divide-y divide-slate-100 dark:divide-slate-800">
						{#each dash.unpaid as item (item.invoice_id)}
							<li class="flex items-center justify-between gap-2 py-2 text-sm">
								<span>
									<strong>{item.tenant_name}</strong> · {item.property_name} {item.room_name}
									<span class="block text-xs text-slate-400">Jatuh tempo {formatDate(item.due_date)}</span>
								</span>
								<a href="/invoice/{item.invoice_id}" class="shrink-0 font-semibold tabular-nums text-indigo-600 hover:underline dark:text-indigo-300">{formatRupiah(item.amount_due)}</a>
							</li>
						{/each}
					</ul>
				{/if}
			</section>

			<section class="rounded-2xl border border-slate-200 bg-white p-4 lg:col-span-2 dark:border-slate-800 dark:bg-slate-900">
				<h2 class="mb-2 text-sm font-semibold">Kontrak berakhir ≤ 30 hari ({dash.expiring_soon.length})</h2>
				{#if dash.expiring_soon.length === 0}
					<p class="text-xs text-slate-400">Tidak ada kontrak yang segera berakhir.</p>
				{:else}
					<ul class="divide-y divide-slate-100 dark:divide-slate-800">
						{#each dash.expiring_soon as c (c.id)}
							<li class="flex items-center justify-between gap-2 py-2 text-sm">
								<span><strong>{c.tenant_name}</strong> · {c.property_name} {c.room_name}</span>
								<span class="text-xs text-slate-500 dark:text-slate-400">sampai {formatDate(c.end_date)}</span>
							</li>
						{/each}
					</ul>
				{/if}
			</section>
		</div>
	{/if}
</KontrakanShell>
