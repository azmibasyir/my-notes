<script lang="ts">
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n.svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import KontrakanShell from '#lib/components/KontrakanShell.svelte';
	import { formatRupiah } from '#lib/format';
	import { formatDate, todayISO } from '#lib/invoice';
	import type { KontrakanExpense, KontrakanProperty } from '#lib/types';

	const categories: Record<string, string> = {
		listrik: 'Listrik',
		air: 'Air',
		perbaikan: 'Perbaikan',
		kebersihan: 'Kebersihan',
		lain: 'Lain'
	};

	let properties = $state<KontrakanProperty[]>([]);
	let expenses = $state<KontrakanExpense[]>([]);
	let loading = $state(true);
	let error = $state('');
	let busy = $state(false);
	let form = $state({ property_id: 0, date: todayISO(), category: 'listrik', amount: 0, description: '' });

	const inputClass =
		'mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100';
	const labelClass = 'block text-xs text-slate-500 dark:text-slate-400';
	const total = $derived(expenses.reduce((sum, e) => sum + e.amount, 0));

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			[properties, expenses] = await Promise.all([api.listProperties(), api.listExpenses()]);
			if (!form.property_id && properties.length > 0) form.property_id = properties[0].id;
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Fkontrakan%2Fexpenses', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat pengeluaran.';
		} finally {
			loading = false;
		}
	}

	async function save() {
		if (!form.property_id || form.amount <= 0) {
			error = 'Pilih properti dan isi jumlah.';
			return;
		}
		busy = true;
		error = '';
		try {
			await api.createExpense({
				property_id: Number(form.property_id),
				date: form.date,
				category: form.category,
				amount: Number(form.amount),
				description: form.description
			});
			form.description = '';
			form.amount = 0;
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menyimpan pengeluaran.';
		} finally {
			busy = false;
		}
	}

	async function remove(e: KontrakanExpense) {
		if (!confirm('Hapus pengeluaran ini?')) return;
		try {
			await api.deleteExpense(e.id);
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menghapus pengeluaran.';
		}
	}

	function propertyName(id: number) {
		return properties.find((p) => p.id === id)?.name ?? '';
	}
</script>

<svelte:head><title>{t('kontrakanExpenses')} — {t('navKontrakan')}</title></svelte:head>

<KontrakanShell title={t('kontrakanExpenses')}>
	{#if error}
		<div class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300" role="alert">{error}</div>
	{/if}

	<form
		class="mb-4 grid grid-cols-2 gap-3 rounded-2xl border border-slate-200 bg-white p-4 sm:grid-cols-5 dark:border-slate-800 dark:bg-slate-900"
		onsubmit={(e) => {
			e.preventDefault();
			void save();
		}}
	>
		<label class={labelClass}>Properti
			<select bind:value={form.property_id} class={inputClass}>
				{#each properties as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
			</select>
		</label>
		<label class={labelClass}>Tanggal<input type="date" bind:value={form.date} class={inputClass} /></label>
		<label class={labelClass}>Kategori
			<select bind:value={form.category} class={inputClass}>
				{#each Object.entries(categories) as [value, label] (value)}
					<option {value}>{label}</option>
				{/each}
			</select>
		</label>
		<label class={labelClass}>Jumlah (Rp)<input type="number" min="1" bind:value={form.amount} class={inputClass} /></label>
		<label class={labelClass}>Keterangan<input bind:value={form.description} class={inputClass} /></label>
		<button type="submit" disabled={busy || properties.length === 0} class="col-span-2 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-3 py-2 text-sm font-semibold text-white disabled:opacity-50 sm:col-span-5">{busy ? 'Menyimpan…' : '+ Catat Pengeluaran'}</button>
	</form>

	<section class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
		<div class="mb-2 flex items-center justify-between">
			<h2 class="text-sm font-semibold">{t('kHistory')} ({expenses.length})</h2>
			<span class="text-sm font-semibold tabular-nums">{formatRupiah(total)}</span>
		</div>
		{#if loading}
			<p class="text-sm text-slate-400">{t('loading')}</p>
		{:else if expenses.length === 0}
			<p class="text-xs text-slate-400">{t('kNoExpenses')}</p>
		{:else}
			<ul class="divide-y divide-slate-100 dark:divide-slate-800">
				{#each expenses as e (e.id)}
					<li class="flex items-center justify-between gap-2 py-2 text-sm">
						<span>
							<strong>{categories[e.category] ?? e.category}</strong> · {propertyName(e.property_id)}
							<span class="block text-xs text-slate-400">{formatDate(e.date)}{e.description ? ` · ${e.description}` : ''}</span>
						</span>
						<span class="flex items-center gap-2">
							<span class="font-semibold tabular-nums">{formatRupiah(e.amount)}</span>
							<button type="button" onclick={() => remove(e)} class="rounded-lg px-2 py-1 text-xs font-medium text-rose-600 hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-500/10">{t('delete')}</button>
						</span>
					</li>
				{/each}
			</ul>
		{/if}
	</section>
</KontrakanShell>
