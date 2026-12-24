<script lang="ts">
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n.svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import KontrakanShell from '#lib/components/KontrakanShell.svelte';
	import { formatRupiah } from '#lib/format';
	import type { KontrakanReport } from '#lib/types';

	let report = $state<KontrakanReport | null>(null);
	let loading = $state(true);
	let error = $state('');
	let from = $state(new Date().toISOString().slice(0, 7));
	let to = $state(new Date().toISOString().slice(0, 7));
	let theme = $state<'light' | 'dark'>('light');

	const inputClass =
		'mt-1 rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100';
	const labelClass = 'block text-xs text-slate-500 dark:text-slate-400';

	onMount(() => {
		theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			report = await api.getKontrakanReport(from, to);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Fkontrakan%2Freports', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat laporan.';
		} finally {
			loading = false;
		}
	}

	function exportCsv() {
		const search = new URLSearchParams({ from, to });
		window.location.href = `/api/kontrakan/reports/export.csv?${search}`;
	}
</script>

<svelte:head><title>{t('kontrakanReports')} — {t('navKontrakan')}</title></svelte:head>

<KontrakanShell title={t('kontrakanReports')}>
	{#if error}
		<div class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300" role="alert">{error}</div>
	{/if}

	<div class="mb-4 flex flex-wrap items-end gap-3">
		<label class={labelClass}>{t('kFromMonth')}<input type="month" bind:value={from} class={inputClass} /></label>
		<label class={labelClass}>{t('kToMonth')}<input type="month" bind:value={to} class={inputClass} /></label>
		<button type="button" onclick={load} class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-3 py-2 text-sm font-semibold text-white">{t('kShow')}</button>
		<button type="button" onclick={exportCsv} class="rounded-xl border border-slate-200 px-3 py-2 text-sm font-semibold hover:border-indigo-300 dark:border-slate-700">{t('kDownloadCsv')}</button>
	</div>

	{#if loading}
		<p class="text-sm text-slate-400">{t('loading')}</p>
	{:else if report}
		<div class="mb-4 grid grid-cols-2 gap-3 sm:grid-cols-4">
			<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
				<p class="text-xs text-slate-500 dark:text-slate-400">{t('kBilledRevenue')}</p>
				<p class="text-xl font-bold tabular-nums">{formatRupiah(report.income)}</p>
			</div>
			<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
				<p class="text-xs text-slate-500 dark:text-slate-400">{t('kontrakanPaid')}</p>
				<p class="text-xl font-bold tabular-nums text-emerald-600 dark:text-emerald-400">{formatRupiah(report.paid)}</p>
			</div>
			<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
				<p class="text-xs text-slate-500 dark:text-slate-400">{t('kUnpaid')}</p>
				<p class="text-xl font-bold tabular-nums text-amber-600 dark:text-amber-400">{formatRupiah(report.receivable)}</p>
			</div>
			<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
				<p class="text-xs text-slate-500 dark:text-slate-400">{t('kontrakanExpenses')}</p>
				<p class="text-xl font-bold tabular-nums">{formatRupiah(report.expenses)}</p>
			</div>
		</div>

		<section class="mb-4 rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
			<h2 class="mb-2 text-sm font-semibold">{t('kPerProperty')}</h2>
			{#if report.by_property.length === 0}
				<p class="text-xs text-slate-400">{t('kNoData')}</p>
			{:else}
				<div class="overflow-x-auto">
					<table class="w-full text-left text-sm">
						<thead class="border-b border-slate-200 text-[11px] uppercase tracking-wide text-slate-400 dark:border-slate-800">
							<tr>
								<th class="px-2 py-2 font-semibold">{t('kProperties')}</th>
								<th class="px-2 py-2 text-right font-semibold">Ditagih</th>
								<th class="px-2 py-2 text-right font-semibold">Terbayar</th>
								<th class="px-2 py-2 text-right font-semibold">Pengeluaran</th>
								<th class="px-2 py-2 text-right font-semibold">Laba</th>
							</tr>
						</thead>
						<tbody>
							{#each report.by_property as p (p.property_id)}
								<tr class="border-b border-slate-100 last:border-0 dark:border-slate-800/60">
									<td class="px-2 py-2 font-medium">{p.property_name}</td>
									<td class="px-2 py-2 text-right tabular-nums">{formatRupiah(p.income)}</td>
									<td class="px-2 py-2 text-right tabular-nums">{formatRupiah(p.paid)}</td>
									<td class="px-2 py-2 text-right tabular-nums">{formatRupiah(p.expenses)}</td>
									<td class="px-2 py-2 text-right tabular-nums font-semibold">{formatRupiah(p.net)}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
			<p class="mt-3 text-sm font-semibold">Laba bersih: <span class="tabular-nums">{formatRupiah(report.net)}</span></p>
		</section>

		<section class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
			<h2 class="mb-2 text-sm font-semibold">Rincian</h2>
			{#if report.rows.length === 0}
				<p class="text-xs text-slate-400">Tidak ada transaksi di rentang ini.</p>
			{:else}
				<div class="overflow-x-auto">
					<table class="w-full text-left text-sm">
						<thead class="border-b border-slate-200 text-[11px] uppercase tracking-wide text-slate-400 dark:border-slate-800">
							<tr>
								<th class="px-2 py-2 font-semibold">Periode</th>
								<th class="px-2 py-2 font-semibold">{t('kProperties')}</th>
								<th class="px-2 py-2 font-semibold">Jenis</th>
								<th class="px-2 py-2 font-semibold">Uraian</th>
								<th class="px-2 py-2 text-right font-semibold">Jumlah</th>
							</tr>
						</thead>
						<tbody>
							{#each report.rows as r, i (i)}
								<tr class="border-b border-slate-100 last:border-0 dark:border-slate-800/60">
									<td class="px-2 py-2 tabular-nums">{r.period}</td>
									<td class="px-2 py-2">{r.property_name}</td>
									<td class="px-2 py-2 text-xs">{r.kind === 'invoice' ? 'Tagihan' : 'Pengeluaran'}</td>
									<td class="px-2 py-2">{r.primary}</td>
									<td class="px-2 py-2 text-right tabular-nums">{formatRupiah(r.amount)}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		</section>
	{/if}
</KontrakanShell>
