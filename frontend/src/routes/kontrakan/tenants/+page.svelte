<script lang="ts">
	import { onMount } from 'svelte';
	import { t as tr } from '#lib/i18n.svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import KontrakanShell from '#lib/components/KontrakanShell.svelte';
	import type { KontrakanTenant } from '#lib/types';

	let tenants = $state<KontrakanTenant[]>([]);
	let loading = $state(true);
	let error = $state('');
	let busy = $state(false);
	let open = $state(false);
	let form = $state({ id: 0, full_name: '', phone: '', id_number: '', email: '', emergency_contact: '', notes: '' });

	const inputClass =
		'mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100';
	const labelClass = 'block text-xs text-slate-500 dark:text-slate-400';

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			tenants = await api.listTenants();
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Fkontrakan%2Ftenants', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat penyewa.';
		} finally {
			loading = false;
		}
	}

	function add() {
		form = { id: 0, full_name: '', phone: '', id_number: '', email: '', emergency_contact: '', notes: '' };
		open = true;
	}

	function edit(t: KontrakanTenant) {
		form = { id: t.id, full_name: t.full_name, phone: t.phone, id_number: t.id_number, email: t.email, emergency_contact: t.emergency_contact, notes: t.notes };
		open = true;
	}

	async function save() {
		busy = true;
		error = '';
		try {
			const input = {
				full_name: form.full_name,
				phone: form.phone,
				id_number: form.id_number,
				email: form.email,
				emergency_contact: form.emergency_contact,
				notes: form.notes
			};
			if (form.id) await api.updateTenant(form.id, input);
			else await api.createTenant(input);
			open = false;
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menyimpan penyewa.';
		} finally {
			busy = false;
		}
	}

	async function remove(t: KontrakanTenant) {
		if (!confirm(`Hapus penyewa "${t.full_name}"?`)) return;
		try {
			await api.deleteTenant(t.id);
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menghapus penyewa.';
		}
	}
</script>

<svelte:head><title>{tr('kontrakanTenants')} — {tr('navKontrakan')}</title></svelte:head>

<KontrakanShell title={tr('kontrakanTenants')}>
	{#if error}
		<div class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300" role="alert">{error}</div>
	{/if}

	<section class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
		<div class="mb-3 flex items-center justify-between">
			<h2 class="text-sm font-semibold">{tr('kontrakanTenants')} ({tenants.length})</h2>
			<button type="button" onclick={add} class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-3 py-1.5 text-xs font-semibold text-white">+ Penyewa</button>
		</div>
		{#if loading}
			<p class="text-sm text-slate-400">{tr('loading')}</p>
		{:else if tenants.length === 0}
			<p class="text-xs text-slate-400">{tr('kNoTenants')}</p>
		{:else}
			<div class="overflow-x-auto">
				<table class="w-full text-left text-sm">
					<thead class="border-b border-slate-200 text-[11px] uppercase tracking-wide text-slate-400 dark:border-slate-800">
						<tr>
							<th class="px-2 py-2 font-semibold">{tr('customersName')}</th>
							<th class="px-2 py-2 font-semibold">WhatsApp</th>
							<th class="px-2 py-2 font-semibold">KTP</th>
							<th class="px-2 py-2 font-semibold">{tr('customersEmail')}</th>
							<th class="px-2 py-2"></th>
						</tr>
					</thead>
					<tbody>
						{#each tenants as t (t.id)}
							<tr class="border-b border-slate-100 last:border-0 dark:border-slate-800/60">
								<td class="px-2 py-2 font-medium">{t.full_name}</td>
								<td class="px-2 py-2 tabular-nums text-slate-500 dark:text-slate-400">{t.phone || '—'}</td>
								<td class="px-2 py-2 text-slate-500 dark:text-slate-400">{t.id_number || '—'}</td>
								<td class="px-2 py-2 text-slate-500 dark:text-slate-400">{t.email || '—'}</td>
								<td class="px-2 py-2 text-right whitespace-nowrap">
									<button type="button" onclick={() => edit(t)} class="rounded-lg px-2 py-1 text-xs font-medium text-indigo-600 hover:bg-indigo-50 dark:text-indigo-300 dark:hover:bg-indigo-500/10">{tr('edit')}</button>
									<button type="button" onclick={() => remove(t)} class="rounded-lg px-2 py-1 text-xs font-medium text-rose-600 hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-500/10">{tr('delete')}</button>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</section>

	{#if open}
		<button type="button" class="fixed inset-0 z-[60] cursor-default bg-slate-950/60 backdrop-blur-sm" aria-label={tr('close')} onclick={() => (open = false)}></button>
		<div class="pointer-events-none fixed inset-0 z-[61] grid place-items-center p-4">
			<form
				class="pointer-events-auto w-full max-w-md rounded-2xl border border-slate-200 bg-white p-5 shadow-2xl dark:border-slate-800 dark:bg-slate-900"
				onsubmit={(e) => {
					e.preventDefault();
					void save();
				}}
			>
				<h2 class="text-base font-bold">{form.id ? 'Ubah Penyewa' : 'Penyewa Baru'}</h2>
				<div class="mt-3 grid grid-cols-2 gap-3">
					<label class="{labelClass} col-span-2">Nama lengkap<input bind:value={form.full_name} required class={inputClass} /></label>
					<label class={labelClass}>No. WhatsApp<input bind:value={form.phone} placeholder="08…" class={inputClass} /></label>
					<label class={labelClass}>No. KTP<input bind:value={form.id_number} class={inputClass} /></label>
					<label class={labelClass}>Email<input type="email" bind:value={form.email} class={inputClass} /></label>
					<label class={labelClass}>Kontak darurat<input bind:value={form.emergency_contact} class={inputClass} /></label>
				</div>
				<label class="{labelClass} mt-3">Catatan<input bind:value={form.notes} class={inputClass} /></label>
				<div class="mt-4 flex justify-end gap-2">
					<button type="button" onclick={() => (open = false)} class="rounded-xl px-3 py-2 text-sm font-semibold text-slate-500">{tr('cancel')}</button>
					<button type="submit" disabled={busy} class="rounded-xl bg-indigo-600 px-3 py-2 text-sm font-semibold text-white disabled:opacity-50">{busy ? 'Menyimpan…' : 'Simpan'}</button>
				</div>
			</form>
		</div>
	{/if}
</KontrakanShell>
