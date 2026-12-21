<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import InvoiceAppShell from '#lib/components/InvoiceAppShell.svelte';
	import type { Customer, CustomerInput } from '#lib/types';

	let customers = $state<Customer[]>([]);
	let total = $state(0);
	let q = $state('');
	let loading = $state(true);
	let error = $state('');
	let notice = $state('');
	let saving = $state(false);
	let deleting = $state<number | null>(null);

	let editingId = $state<number | null>(null);
	let form = $state<CustomerInput>({ name: '', email: '', phone: '', address: '', notes: '' });
	let formError = $state('');

	let searchTimer: ReturnType<typeof setTimeout> | undefined;

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			const res = await api.listCustomers(q.trim(), 100);
			customers = res.items ?? [];
			total = res.total ?? customers.length;
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Fcustomers', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat customer.';
		} finally {
			loading = false;
		}
	}

	function onSearch() {
		if (searchTimer) clearTimeout(searchTimer);
		searchTimer = setTimeout(() => void load(), 250);
	}

	function startCreate() {
		editingId = null;
		form = { name: '', email: '', phone: '', address: '', notes: '' };
		formError = '';
		notice = '';
	}

	function startEdit(c: Customer) {
		editingId = c.id;
		form = {
			name: c.name,
			email: c.email,
			phone: c.phone,
			address: c.address,
			notes: c.notes
		};
		formError = '';
		notice = '';
		scrollTo({ top: 0, behavior: 'smooth' });
	}

	async function save() {
		if (saving) return;
		formError = '';
		notice = '';
		if (!form.name.trim()) {
			formError = 'Nama customer wajib diisi.';
			return;
		}
		saving = true;
		try {
			const saved =
				editingId !== null
					? await api.updateCustomer(editingId, form)
					: await api.createCustomer(form);
			notice = editingId !== null ? `Customer ${saved.name} diperbarui.` : `Customer ${saved.name} ditambahkan.`;
			await load();
			startCreate();
		} catch (err) {
			formError = err instanceof Error ? err.message : 'Gagal menyimpan customer.';
		} finally {
			saving = false;
		}
	}

	async function remove(c: Customer) {
		if (!confirm(`Hapus customer "${c.name}"?`)) return;
		deleting = c.id;
		error = '';
		notice = '';
		try {
			await api.deleteCustomer(c.id);
			notice = `Customer ${c.name} dihapus.`;
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menghapus customer.';
		} finally {
			deleting = null;
		}
	}
</script>

<svelte:head><title>Customer — My Notes</title></svelte:head>

<InvoiceAppShell>
	<div class="mx-auto w-full max-w-4xl p-4 sm:p-6">
		<header class="mb-4 flex flex-wrap items-center justify-between gap-3">
			<div>
				<h1 class="text-xl font-bold tracking-tight">Customer</h1>
				<p class="text-xs text-slate-500 dark:text-slate-400">
					Data customer tersimpan untuk dipakai ulang saat membuat invoice.
				</p>
			</div>
			<div class="flex gap-2">
				<a
					href="/invoice"
					class="rounded-xl border border-slate-200 px-3 py-2 text-sm font-medium text-slate-600 hover:text-slate-900 dark:border-slate-700 dark:text-slate-300"
				>
					← Invoice
				</a>
				<button
					type="button"
					onclick={startCreate}
					class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25"
				>
					+ Customer
				</button>
			</div>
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

		<section class="mb-5 rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
			<h2 class="mb-3 text-sm font-semibold">{editingId !== null ? 'Ubah customer' : 'Tambah customer'}</h2>
			<form
				class="grid gap-3 sm:grid-cols-2"
				onsubmit={(e) => {
					e.preventDefault();
					void save();
				}}
			>
				<label class="text-xs text-slate-500 dark:text-slate-400">
					Nama
					<input
						bind:value={form.name}
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<label class="text-xs text-slate-500 dark:text-slate-400">
					Email
					<input
						type="email"
						bind:value={form.email}
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<label class="text-xs text-slate-500 dark:text-slate-400">
					Telepon
					<input
						bind:value={form.phone}
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<label class="text-xs text-slate-500 dark:text-slate-400">
					Alamat
					<input
						bind:value={form.address}
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				<label class="text-xs text-slate-500 dark:text-slate-400 sm:col-span-2">
					Catatan
					<input
						bind:value={form.notes}
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
					/>
				</label>
				{#if formError}
					<p role="alert" class="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700 sm:col-span-2 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300">
						{formError}
					</p>
				{/if}
				<div class="flex gap-2 sm:col-span-2">
					<button
						type="submit"
						disabled={saving}
						class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 disabled:opacity-60"
					>
						{saving ? 'Menyimpan…' : editingId !== null ? 'Simpan perubahan' : 'Simpan customer'}
					</button>
					{#if editingId !== null}
						<button
							type="button"
							onclick={startCreate}
							class="rounded-xl border border-slate-200 px-4 py-2 text-sm font-medium text-slate-600 dark:border-slate-700 dark:text-slate-300"
						>
							Batal
						</button>
					{/if}
				</div>
			</form>
		</section>

		<div class="mb-3 flex items-center gap-2">
			<input
				bind:value={q}
				oninput={onSearch}
				placeholder="Cari nama / email / telepon…"
				class="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
			/>
			<span class="whitespace-nowrap text-xs text-slate-500">{total} customer</span>
		</div>

		{#if loading}
			<p class="text-sm text-slate-400">Memuat…</p>
		{:else if customers.length === 0}
			<p class="rounded-2xl border border-dashed border-slate-300 p-8 text-center text-sm text-slate-500 dark:border-slate-700">
				Belum ada customer tersimpan.
			</p>
		{:else}
			<ul class="space-y-2">
				{#each customers as c (c.id)}
					<li class="flex flex-wrap items-center gap-3 rounded-2xl border border-slate-200 bg-white p-3 dark:border-slate-800 dark:bg-slate-900">
						<div class="min-w-0 flex-1">
							<p class="truncate text-sm font-semibold">{c.name}</p>
							<p class="truncate text-xs text-slate-500 dark:text-slate-400">
								{[c.email, c.phone, c.address].filter(Boolean).join(' · ') || '—'}
							</p>
						</div>
						<div class="flex gap-2">
							<button
								type="button"
								onclick={() => startEdit(c)}
								class="rounded-xl border border-slate-200 px-3 py-1.5 text-xs font-semibold text-slate-600 dark:border-slate-700 dark:text-slate-300"
							>
								Ubah
							</button>
							<button
								type="button"
								disabled={deleting === c.id}
								onclick={() => remove(c)}
								class="rounded-xl border border-slate-200 px-3 py-1.5 text-xs font-semibold text-rose-600 disabled:opacity-60 dark:border-slate-700"
							>
								{deleting === c.id ? 'Menghapus…' : 'Hapus'}
							</button>
						</div>
					</li>
				{/each}
			</ul>
		{/if}
	</div>
</InvoiceAppShell>
