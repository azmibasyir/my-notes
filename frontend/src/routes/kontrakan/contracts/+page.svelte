<script lang="ts">
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n.svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import KontrakanShell from '#lib/components/KontrakanShell.svelte';
	import { formatRupiah } from '#lib/format';
	import { addDaysISO, formatDate, todayISO } from '#lib/invoice';
	import type { KontrakanContract, KontrakanRoom, KontrakanTenant } from '#lib/types';

	let contracts = $state<KontrakanContract[]>([]);
	let rooms = $state<KontrakanRoom[]>([]);
	let tenants = $state<KontrakanTenant[]>([]);
	let loading = $state(true);
	let error = $state('');
	let statusFilter = $state('active');
	let busy = $state('');

	let open = $state(false);
	let renewingId = $state(0);
	let form = $state({
		id: 0,
		room_id: 0,
		tenant_id: 0,
		start_date: todayISO(),
		end_date: addDaysISO(todayISO(), 365),
		monthly_rent: 0,
		deposit_amount: 0,
		deposit_paid: 0,
		billing_day: 1,
		notes: ''
	});

	const inputClass =
		'mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100';
	const labelClass = 'block text-xs text-slate-500 dark:text-slate-400';
	const statusClass: Record<string, string> = {
		active: 'bg-emerald-50 text-emerald-700 dark:bg-emerald-500/10 dark:text-emerald-300',
		ended: 'bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400',
		cancelled: 'bg-slate-100 text-slate-400 line-through dark:bg-slate-800 dark:text-slate-500'
	};

	const vacantRooms = $derived(rooms.filter((r) => r.status !== 'occupied' || r.id === form.room_id));

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			[contracts, rooms, tenants] = await Promise.all([api.listContracts(statusFilter || undefined), api.listRooms(), api.listTenants()]);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Fkontrakan%2Fcontracts', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat kontrak.';
		} finally {
			loading = false;
		}
	}

	function add() {
		renewingId = 0;
		form = {
			id: 0,
			room_id: 0,
			tenant_id: 0,
			start_date: todayISO(),
			end_date: addDaysISO(todayISO(), 365),
			monthly_rent: 0,
			deposit_amount: 0,
			deposit_paid: 0,
			billing_day: 1,
			notes: ''
		};
		open = true;
	}

	function onRoomChange() {
		const room = rooms.find((r) => r.id === Number(form.room_id));
		if (room) {
			form.monthly_rent = room.monthly_rent;
			form.deposit_amount = room.deposit_amount;
		}
	}

	function renew(c: KontrakanContract) {
		renewingId = c.id;
		const start = addDaysISO(c.end_date, 1);
		form = {
			id: 0,
			room_id: c.room_id,
			tenant_id: c.tenant_id,
			start_date: start,
			end_date: addDaysISO(start, 365),
			monthly_rent: c.monthly_rent,
			deposit_amount: c.deposit_amount,
			deposit_paid: 0,
			billing_day: c.billing_day,
			notes: ''
		};
		open = true;
	}

	async function save() {
		busy = 'save';
		error = '';
		try {
			const input = {
				room_id: Number(form.room_id),
				tenant_id: Number(form.tenant_id),
				start_date: form.start_date,
				end_date: form.end_date,
				monthly_rent: Number(form.monthly_rent),
				deposit_amount: Number(form.deposit_amount),
				deposit_paid: Number(form.deposit_paid),
				billing_day: Number(form.billing_day),
				notes: form.notes
			};
			if (renewingId) await api.renewContract(renewingId, input);
			else await api.createContract(input);
			open = false;
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menyimpan kontrak.';
		} finally {
			busy = '';
		}
	}

	async function end(c: KontrakanContract) {
		if (!confirm(`Akhiri kontrak ${c.tenant_name} (${c.room_name})? Kamar akan ditandai kosong.`)) return;
		busy = 'end';
		try {
			await api.endContract(c.id);
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal mengakhiri kontrak.';
		} finally {
			busy = '';
		}
	}
</script>

<svelte:head><title>{t('kontrakanContracts')} — {t('navKontrakan')}</title></svelte:head>

<KontrakanShell title={t('kontrakanContracts')}>
	{#if error}
		<div class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300" role="alert">{error}</div>
	{/if}

	<section class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
		<div class="mb-3 flex flex-wrap items-center justify-between gap-2">
			<h2 class="text-sm font-semibold">{t('kontrakanContracts')} ({contracts.length})</h2>
			<div class="flex gap-2">
				<select bind:value={statusFilter} onchange={load} aria-label={t('invoiceStatusFilter')} class="rounded-xl border border-slate-200 bg-white px-2 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950">
					<option value="active">{t('kActive')}</option>
					<option value="ended">{t('kEnded')}</option>
					<option value="cancelled">{t('kCancelled')}</option>
					<option value="">{t('invoiceStatusAll')}</option>
				</select>
				<button type="button" onclick={add} class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-3 py-1.5 text-xs font-semibold text-white">+ Kontrak</button>
			</div>
		</div>
		{#if loading}
			<p class="text-sm text-slate-400">{t('loading')}</p>
		{:else if contracts.length === 0}
			<p class="text-xs text-slate-400">{t('kNoContracts')}</p>
		{:else}
			<div class="overflow-x-auto">
				<table class="w-full text-left text-sm">
					<thead class="border-b border-slate-200 text-[11px] uppercase tracking-wide text-slate-400 dark:border-slate-800">
						<tr>
							<th class="px-2 py-2 font-semibold">{t('kontrakanRooms')}</th>
							<th class="px-2 py-2 font-semibold">{t('kontrakanTenants')}</th>
							<th class="px-2 py-2 font-semibold">{t('kontrakanPeriod')}</th>
							<th class="px-2 py-2 text-right font-semibold">{t('kRent')}</th>
							<th class="px-2 py-2 font-semibold">Status</th>
							<th class="px-2 py-2"></th>
						</tr>
					</thead>
					<tbody>
						{#each contracts as c (c.id)}
							<tr class="border-b border-slate-100 last:border-0 dark:border-slate-800/60">
								<td class="px-2 py-2"><strong>{c.room_name}</strong><span class="block text-xs text-slate-400">{c.property_name}</span></td>
								<td class="px-2 py-2">{c.tenant_name}<span class="block text-xs text-slate-400">{c.tenant_phone}</span></td>
								<td class="px-2 py-2 whitespace-nowrap text-xs text-slate-500 dark:text-slate-400">{formatDate(c.start_date)} → {formatDate(c.end_date)}<span class="block">Jatuh tempo tgl {c.billing_day}</span></td>
								<td class="px-2 py-2 text-right tabular-nums">{formatRupiah(c.monthly_rent)}</td>
								<td class="px-2 py-2"><span class="rounded-full px-2 py-0.5 text-[11px] font-semibold {statusClass[c.status] ?? ''}">{c.status}</span></td>
								<td class="px-2 py-2 text-right whitespace-nowrap">
									{#if c.status === 'active'}
										<button type="button" onclick={() => renew(c)} class="rounded-lg px-2 py-1 text-xs font-medium text-indigo-600 hover:bg-indigo-50 dark:text-indigo-300 dark:hover:bg-indigo-500/10">Perpanjang</button>
										<button type="button" onclick={() => end(c)} disabled={busy === 'end'} class="rounded-lg px-2 py-1 text-xs font-medium text-rose-600 hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-500/10">Akhiri</button>
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</section>

	{#if open}
		<button type="button" class="fixed inset-0 z-[60] cursor-default bg-slate-950/60 backdrop-blur-sm" aria-label="Tutup" onclick={() => (open = false)}></button>
		<div class="pointer-events-none fixed inset-0 z-[61] grid place-items-center p-4">
			<form
				class="pointer-events-auto max-h-[90dvh] w-full max-w-md overflow-y-auto rounded-2xl border border-slate-200 bg-white p-5 shadow-2xl dark:border-slate-800 dark:bg-slate-900"
				onsubmit={(e) => {
					e.preventDefault();
					void save();
				}}
			>
				<h2 class="text-base font-bold">{renewingId ? 'Perpanjang Kontrak' : 'Kontrak Baru'}</h2>
				{#if !renewingId}
					<label class="{labelClass} mt-3">Kamar
						<select bind:value={form.room_id} onchange={onRoomChange} required class={inputClass}>
							<option value={0} disabled>Pilih kamar…</option>
							{#each vacantRooms as r (r.id)}
								<option value={r.id}>{r.name} — {formatRupiah(r.monthly_rent)}/bln ({(r.status)})</option>
							{/each}
						</select>
					</label>
					<label class="{labelClass} mt-3">Penyewa
						<select bind:value={form.tenant_id} required class={inputClass}>
							<option value={0} disabled>Pilih penyewa…</option>
							{#each tenants as t (t.id)}
								<option value={t.id}>{t.full_name} {t.phone ? `· ${t.phone}` : ''}</option>
							{/each}
						</select>
					</label>
				{/if}
				<div class="mt-3 grid grid-cols-2 gap-3">
					<label class={labelClass}>Mulai<input type="date" bind:value={form.start_date} required class={inputClass} /></label>
					<label class={labelClass}>Selesai<input type="date" bind:value={form.end_date} required class={inputClass} /></label>
					<label class={labelClass}>Sewa / bulan (Rp)<input type="number" min="0" bind:value={form.monthly_rent} class={inputClass} /></label>
					<label class={labelClass}>Tgl jatuh tempo (1–28)<input type="number" min="1" max="28" bind:value={form.billing_day} class={inputClass} /></label>
					<label class={labelClass}>Deposit (Rp)<input type="number" min="0" bind:value={form.deposit_amount} class={inputClass} /></label>
					<label class={labelClass}>Deposit dibayar (Rp)<input type="number" min="0" bind:value={form.deposit_paid} class={inputClass} /></label>
				</div>
				<label class="{labelClass} mt-3">Catatan<input bind:value={form.notes} class={inputClass} /></label>
				<div class="mt-4 flex justify-end gap-2">
					<button type="button" onclick={() => (open = false)} class="rounded-xl px-3 py-2 text-sm font-semibold text-slate-500">Batal</button>
					<button type="submit" disabled={busy === 'save'} class="rounded-xl bg-indigo-600 px-3 py-2 text-sm font-semibold text-white disabled:opacity-50">{busy === 'save' ? 'Menyimpan…' : 'Simpan'}</button>
				</div>
			</form>
		</div>
	{/if}
</KontrakanShell>
