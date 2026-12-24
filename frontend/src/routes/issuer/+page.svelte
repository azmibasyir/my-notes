<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import InvoiceAppShell from '#lib/components/InvoiceAppShell.svelte';
	import { t } from '#lib/i18n.svelte';

	let name = $state('');
	let npwp = $state('');
	let city = $state('Jakarta');
	let address = $state('');
	let phone = $state('');
	let email = $state('');
	let loading = $state(true);
	let saving = $state(false);
	let error = $state('');
	let notice = $state('');

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			const p = await api.getIssuerProfile();
			name = p.name ?? '';
			npwp = p.npwp ?? '';
			city = p.city ?? '';
			address = p.address ?? '';
			phone = p.phone ?? '';
			email = p.email ?? '';
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Fissuer', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat profil penerbit.';
		} finally {
			loading = false;
		}
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (saving) return;
		saving = true;
		error = '';
		notice = '';
		try {
			await api.saveIssuerProfile({
				name: name.trim(),
				npwp: npwp.trim(),
				city: city.trim(),
				address: address.trim(),
				phone: phone.trim(),
				email: email.trim()
			});
			notice = t('issuerSaved');
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menyimpan profil penerbit.';
		} finally {
			saving = false;
		}
	}
</script>

<svelte:head><title>Penerbit — My Notes</title></svelte:head>

<InvoiceAppShell>
	<div class="mx-auto w-full max-w-2xl p-4 sm:p-6">
		<header class="mb-4 flex items-center justify-between gap-3">
			<div>
				<h1 class="text-xl font-bold tracking-tight">{t('issuerTitle')}</h1>
				<p class="text-xs text-slate-500 dark:text-slate-400">
					{t('issuerSubtitle')}
				</p>
			</div>
			<a href="/invoice" class="text-sm font-medium text-slate-500 hover:text-slate-900 dark:text-slate-400">
				{t('customersBack')}
			</a>
		</header>

		{#if notice}
			<p role="status" class="mb-3 rounded-xl border border-emerald-200 bg-emerald-50 px-3 py-2 text-sm text-emerald-700 dark:border-emerald-900/60 dark:bg-emerald-950/30 dark:text-emerald-300">
				{notice}
			</p>
		{/if}
		{#if error}
			<p role="alert" class="mb-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300">
				{error}
			</p>
		{/if}

		{#if loading}
			<p class="text-sm text-slate-400">Memuat…</p>
		{:else}
			<form
				class="grid gap-3 rounded-2xl border border-slate-200 bg-white p-4 sm:grid-cols-2 dark:border-slate-800 dark:bg-slate-900"
				onsubmit={save}
			>
				<label class="text-xs text-slate-500 dark:text-slate-400 sm:col-span-2">
					Nama penerbit / perusahaan
					<input
						bind:value={name}
						placeholder="PT Maju Jaya"
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<label class="text-xs text-slate-500 dark:text-slate-400">
					NPWP
					<input
						bind:value={npwp}
						placeholder="01.234.567.8-901.000"
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<label class="text-xs text-slate-500 dark:text-slate-400">
					Kota
					<input
						bind:value={city}
						placeholder="Jakarta"
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<label class="text-xs text-slate-500 dark:text-slate-400 sm:col-span-2">
					Alamat
					<input
						bind:value={address}
						placeholder="Jl. …"
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<label class="text-xs text-slate-500 dark:text-slate-400">
					Telepon
					<input
						bind:value={phone}
						placeholder="08…"
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<label class="text-xs text-slate-500 dark:text-slate-400">
					Email
					<input
						type="email"
						bind:value={email}
						placeholder="nama@perusahaan.com"
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<p class="text-[11px] text-slate-500 sm:col-span-2">
					NPWP tidak dimunculkan di invoice kecuali checkbox "Tampilkan NPWP penerbit" dicentang pada invoice tersebut.
				</p>
				<div class="sm:col-span-2">
					<button
						type="submit"
						disabled={saving}
						class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 disabled:opacity-60"
					>
						{saving ? t('saving') : t('issuerSave')}
					</button>
				</div>
			</form>
		{/if}
	</div>
</InvoiceAppShell>
