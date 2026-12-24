<script lang="ts">
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n.svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import KontrakanShell from '#lib/components/KontrakanShell.svelte';
	import { formatRupiah } from '#lib/format';
	import type { KontrakanProperty, KontrakanRoom } from '#lib/types';

	let properties = $state<KontrakanProperty[]>([]);
	let rooms = $state<KontrakanRoom[]>([]);
	let loading = $state(true);
	let error = $state('');
	let filterProperty = $state<number | ''>('');
	let busy = $state('');

	let propForm = $state({ id: 0, name: '', address: '', notes: '' });
	let propFormOpen = $state(false);

	let roomForm = $state({
		id: 0,
		property_id: 0,
		name: '',
		floor: '',
		type: 'kamar',
		monthly_rent: 0,
		deposit_amount: 0,
		status: 'vacant',
		notes: ''
	});
	let roomFormOpen = $state(false);

	const statusLabel: Record<string, string> = {
		vacant: 'Kosong',
		occupied: 'Terisi',
		maintenance: 'Perawatan'
	};
	const statusClass: Record<string, string> = {
		vacant: 'bg-emerald-50 text-emerald-700 dark:bg-emerald-500/10 dark:text-emerald-300',
		occupied: 'bg-rose-50 text-rose-700 dark:bg-rose-500/10 dark:text-rose-300',
		maintenance: 'bg-amber-50 text-amber-700 dark:bg-amber-500/10 dark:text-amber-300'
	};

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			properties = await api.listProperties();
			rooms = await api.listRooms(filterProperty || undefined);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Fkontrakan%2Frooms', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat data.';
		} finally {
			loading = false;
		}
	}

	function editProperty(p: KontrakanProperty) {
		propForm = { id: p.id, name: p.name, address: p.address, notes: p.notes };
		propFormOpen = true;
	}

	function newProperty() {
		propForm = { id: 0, name: '', address: '', notes: '' };
		propFormOpen = true;
	}

	async function saveProperty() {
		busy = 'prop';
		error = '';
		try {
			const input = { name: propForm.name, address: propForm.address, notes: propForm.notes };
			if (propForm.id) await api.updateProperty(propForm.id, input);
			else await api.createProperty(input);
			propFormOpen = false;
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menyimpan properti.';
		} finally {
			busy = '';
		}
	}

	async function removeProperty(p: KontrakanProperty) {
		if (!confirm(`Hapus properti "${p.name}"? Kamar tanpa kontrak aktif ikut terhapus.`)) return;
		busy = 'prop';
		try {
			await api.deleteProperty(p.id);
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menghapus properti.';
		} finally {
			busy = '';
		}
	}

	function newRoom() {
		roomForm = {
			id: 0,
			property_id: properties[0]?.id ?? 0,
			name: '',
			floor: '',
			type: 'kamar',
			monthly_rent: 0,
			deposit_amount: 0,
			status: 'vacant',
			notes: ''
		};
		roomFormOpen = true;
	}

	function editRoom(r: KontrakanRoom) {
		roomForm = {
			id: r.id,
			property_id: r.property_id,
			name: r.name,
			floor: r.floor,
			type: r.type,
			monthly_rent: r.monthly_rent,
			deposit_amount: r.deposit_amount,
			status: r.status,
			notes: r.notes
		};
		roomFormOpen = true;
	}

	async function saveRoom() {
		busy = 'room';
		error = '';
		try {
			const input = {
				property_id: Number(roomForm.property_id),
				name: roomForm.name,
				floor: roomForm.floor,
				type: roomForm.type,
				monthly_rent: Number(roomForm.monthly_rent),
				deposit_amount: Number(roomForm.deposit_amount),
				status: roomForm.status,
				notes: roomForm.notes
			};
			if (roomForm.id) await api.updateRoom(roomForm.id, input);
			else await api.createRoom(input);
			roomFormOpen = false;
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menyimpan kamar.';
		} finally {
			busy = '';
		}
	}

	async function removeRoom(r: KontrakanRoom) {
		if (!confirm(`Hapus kamar "${r.name}"?`)) return;
		busy = 'room';
		try {
			await api.deleteRoom(r.id);
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menghapus kamar.';
		} finally {
			busy = '';
		}
	}

	async function toggleMaintenance(r: KontrakanRoom) {
		if (r.status === 'occupied') return;
		busy = 'status';
		try {
			await api.setRoomStatus(r.id, r.status === 'maintenance' ? 'vacant' : 'maintenance');
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal mengubah status.';
		} finally {
			busy = '';
		}
	}

	function propertyName(id: number) {
		return properties.find((p) => p.id === id)?.name ?? '';
	}

	const inputClass =
		'mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100';
	const labelClass = 'block text-xs text-slate-500 dark:text-slate-400';
</script>

<svelte:head><title>{t('kRoomsTitle')} — {t('navKontrakan')}</title></svelte:head>

<KontrakanShell title={t('kRoomsTitle')}>
	{#if error}
		<div class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300" role="alert">{error}</div>
	{/if}

	<section class="mb-4 rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
		<div class="mb-2 flex items-center justify-between">
			<h2 class="text-sm font-semibold">{t('kProperties')}</h2>
			<button type="button" onclick={newProperty} class="rounded-xl border border-slate-200 px-3 py-1.5 text-xs font-semibold hover:border-indigo-300 dark:border-slate-700">+ Properti</button>
		</div>
		{#if properties.length === 0}
			<p class="text-xs text-slate-400">{t('kNoProperties')}</p>
		{:else}
			<ul class="divide-y divide-slate-100 dark:divide-slate-800">
				{#each properties as p (p.id)}
					<li class="flex flex-wrap items-center justify-between gap-2 py-2 text-sm">
						<span><strong>{p.name}</strong> <span class="text-xs text-slate-400">{p.address}</span></span>
						<span class="flex gap-1.5">
							<button type="button" onclick={() => editProperty(p)} class="rounded-lg px-2 py-1 text-xs font-medium text-indigo-600 hover:bg-indigo-50 dark:text-indigo-300 dark:hover:bg-indigo-500/10">{t('edit')}</button>
							<button type="button" onclick={() => removeProperty(p)} class="rounded-lg px-2 py-1 text-xs font-medium text-rose-600 hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-500/10">{t('delete')}</button>
						</span>
					</li>
				{/each}
			</ul>
		{/if}
	</section>

	<section class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
		<div class="mb-3 flex flex-wrap items-center justify-between gap-2">
			<h2 class="text-sm font-semibold">{t('kRooms')} ({rooms.length})</h2>
			<div class="flex flex-wrap gap-2">
				<select
					bind:value={filterProperty}
					onchange={load}
					aria-label={t('kFilterProperty')}
					class="rounded-xl border border-slate-200 bg-white px-2 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950"
				>
					<option value="">{t('kAllProperties')}</option>
					{#each properties as p (p.id)}
						<option value={p.id}>{p.name}</option>
					{/each}
				</select>
				<button type="button" onclick={newRoom} disabled={properties.length === 0} class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-3 py-1.5 text-xs font-semibold text-white disabled:opacity-50">+ Kamar</button>
			</div>
		</div>
		{#if loading}
			<p class="text-sm text-slate-400">{t('loading')}</p>
		{:else if rooms.length === 0}
			<p class="text-xs text-slate-400">{t('kNoRooms')}</p>
		{:else}
			<div class="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
				{#each rooms as r (r.id)}
					<div class="rounded-xl border border-slate-200 p-3 dark:border-slate-800">
						<div class="flex items-start justify-between gap-2">
							<div>
								<p class="font-semibold">{r.name} <span class="text-xs font-normal text-slate-400">{propertyName(r.property_id)}</span></p>
								<p class="text-xs text-slate-500 dark:text-slate-400">{r.floor ? `Lantai ${r.floor} · ` : ''}{formatRupiah(r.monthly_rent)}/bln</p>
							</div>
							<span class="rounded-full px-2 py-0.5 text-[11px] font-semibold {statusClass[r.status] ?? ''}">{statusLabel[r.status] ?? r.status}</span>
						</div>
						{#if r.active_contract}
							<p class="mt-1 text-xs text-slate-500 dark:text-slate-400">
								Penyewa: <strong>{r.active_contract.tenant_name}</strong> · {r.active_contract.tenant_phone}
							</p>
						{/if}
						<div class="mt-2 flex flex-wrap gap-1.5">
							{#if r.status === 'occupied' && r.active_contract}
								<a href="/kontrakan/contracts?room={r.id}" class="rounded-lg px-2 py-1 text-xs font-medium text-indigo-600 hover:bg-indigo-50 dark:text-indigo-300 dark:hover:bg-indigo-500/10">{t('kViewContracts')}</a>
							{/if}
							<button type="button" onclick={() => editRoom(r)} class="rounded-lg px-2 py-1 text-xs font-medium text-indigo-600 hover:bg-indigo-50 dark:text-indigo-300 dark:hover:bg-indigo-500/10">{t('edit')}</button>
							{#if r.status !== 'occupied'}
								<button type="button" onclick={() => toggleMaintenance(r)} disabled={busy === 'status'} class="rounded-lg px-2 py-1 text-xs font-medium text-amber-600 hover:bg-amber-50 dark:text-amber-300 dark:hover:bg-amber-500/10">
									{r.status === 'maintenance' ? 'Selesai perawatan' : 'Perawatan'}
								</button>
							{/if}
							<button type="button" onclick={() => removeRoom(r)} class="rounded-lg px-2 py-1 text-xs font-medium text-rose-600 hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-500/10">{t('delete')}</button>
						</div>
					</div>
				{/each}
			</div>
		{/if}
	</section>

	{#if propFormOpen}
		<button type="button" class="fixed inset-0 z-[60] cursor-default bg-slate-950/60 backdrop-blur-sm" aria-label={t('close')} onclick={() => (propFormOpen = false)}></button>
		<div class="pointer-events-none fixed inset-0 z-[61] grid place-items-center p-4">
			<form
				class="pointer-events-auto w-full max-w-md rounded-2xl border border-slate-200 bg-white p-5 shadow-2xl dark:border-slate-800 dark:bg-slate-900"
				onsubmit={(e) => {
					e.preventDefault();
					void saveProperty();
				}}
			>
				<h2 class="text-base font-bold">{propForm.id ? 'Ubah Properti' : 'Properti Baru'}</h2>
				<label class="{labelClass} mt-3">Nama<input bind:value={propForm.name} required class={inputClass} /></label>
				<label class="{labelClass} mt-3">Alamat<input bind:value={propForm.address} class={inputClass} /></label>
				<label class="{labelClass} mt-3">Catatan<input bind:value={propForm.notes} class={inputClass} /></label>
				<div class="mt-4 flex justify-end gap-2">
					<button type="button" onclick={() => (propFormOpen = false)} class="rounded-xl px-3 py-2 text-sm font-semibold text-slate-500">{t('cancel')}</button>
					<button type="submit" disabled={busy === 'prop'} class="rounded-xl bg-indigo-600 px-3 py-2 text-sm font-semibold text-white disabled:opacity-50">{busy === 'prop' ? 'Menyimpan…' : 'Simpan'}</button>
				</div>
			</form>
		</div>
	{/if}

	{#if roomFormOpen}
		<button type="button" class="fixed inset-0 z-[60] cursor-default bg-slate-950/60 backdrop-blur-sm" aria-label={t('close')} onclick={() => (roomFormOpen = false)}></button>
		<div class="pointer-events-none fixed inset-0 z-[61] grid place-items-center p-4">
			<form
				class="pointer-events-auto w-full max-w-md rounded-2xl border border-slate-200 bg-white p-5 shadow-2xl dark:border-slate-800 dark:bg-slate-900"
				onsubmit={(e) => {
					e.preventDefault();
					void saveRoom();
				}}
			>
				<h2 class="text-base font-bold">{roomForm.id ? 'Ubah Kamar' : 'Kamar Baru'}</h2>
				<label class="{labelClass} mt-3">Properti
					<select bind:value={roomForm.property_id} class={inputClass}>
						{#each properties as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
					</select>
				</label>
				<div class="mt-3 grid grid-cols-2 gap-3">
					<label class={labelClass}>Nama / nomor kamar<input bind:value={roomForm.name} required class={inputClass} /></label>
					<label class={labelClass}>Lantai<input bind:value={roomForm.floor} class={inputClass} /></label>
					<label class={labelClass}>Tipe
						<select bind:value={roomForm.type} class={inputClass}>
							<option value="kamar">Kamar</option>
							<option value="kos">Kos</option>
							<option value="ruko">Ruko</option>
						</select>
					</label>
					<label class={labelClass}>Status
						<select bind:value={roomForm.status} class={inputClass}>
							<option value="vacant">Kosong</option>
							<option value="occupied">Terisi</option>
							<option value="maintenance">Perawatan</option>
						</select>
					</label>
					<label class={labelClass}>Sewa / bulan (Rp)<input type="number" min="0" bind:value={roomForm.monthly_rent} class={inputClass} /></label>
					<label class={labelClass}>Deposit (Rp)<input type="number" min="0" bind:value={roomForm.deposit_amount} class={inputClass} /></label>
				</div>
				<label class="{labelClass} mt-3">Catatan<input bind:value={roomForm.notes} class={inputClass} /></label>
				<div class="mt-4 flex justify-end gap-2">
					<button type="button" onclick={() => (roomFormOpen = false)} class="rounded-xl px-3 py-2 text-sm font-semibold text-slate-500">{t('cancel')}</button>
					<button type="submit" disabled={busy === 'room'} class="rounded-xl bg-indigo-600 px-3 py-2 text-sm font-semibold text-white disabled:opacity-50">{busy === 'room' ? 'Menyimpan…' : 'Simpan'}</button>
				</div>
			</form>
		</div>
	{/if}
</KontrakanShell>
