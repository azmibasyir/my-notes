<script lang="ts">
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n.svelte';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import { formatRupiah } from '#lib/format';
	import type { PublicShare } from '#lib/types';

	let share = $state<PublicShare | null>(null);
	let loading = $state(true);
	let error = $state('');

	const token = $derived(page.params.token ?? '');

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			share = await api.getPublicShare(token);
		} catch (err) {
			error = err instanceof Error ? err.message : 'Link tidak ditemukan.';
		} finally {
			loading = false;
		}
	}

	function initials(name: string) {
		return name
			.split(' ')
			.filter(Boolean)
			.map((w) => w[0])
			.join('')
			.slice(0, 2)
			.toUpperCase();
	}

	function shareOf(pid: string): number {
		if (!share) return 0;
		return share.split.shares.find((s) => s.participantId === pid)?.total ?? 0;
	}

	function itemsOf(pid: string) {
		if (!share) return [];
		return share.items.filter((i) => i.assigned.includes(pid));
	}

	function waText(name: string, pid: string): string {
		if (!share) return '';
		return `Hai ${name} 🍽️ ${share.merchant}\nBagianmu: ${formatRupiah(shareOf(pid))}`;
	}
</script>

<svelte:head>
	<title>{share ? `Bagian ${share.merchant} — BagiBill` : 'BagiBill'}</title>
</svelte:head>

<div class="min-h-dvh bg-slate-50 px-4 py-8 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
	<div class="mx-auto max-w-lg">
		{#if loading}
			<p class="text-center text-sm text-slate-500">{t('loading')}</p>
		{:else if error}
			<div class="rounded-2xl border border-slate-200 bg-white p-6 text-center dark:border-slate-800 dark:bg-slate-900">
				<p class="text-3xl">🔗</p>
				<p class="mt-2 font-semibold">{t('bagiInvalidLink')}</p>
				<p class="mt-1 text-sm text-slate-500">{error}</p>
			</div>
		{:else if share}
			<header class="text-center">
				<p class="text-xs font-semibold uppercase tracking-widest text-indigo-600">BagiBill</p>
				<h1 class="mt-1 text-2xl font-bold tracking-tight">{share.merchant}</h1>
				<p class="mt-1 text-xs text-slate-500">
					{share.items.length} item · {share.participants.length} orang
				</p>
			</header>

			<div class="mt-5 rounded-2xl bg-slate-900 px-4 py-3 text-white dark:bg-slate-800">
				<div class="flex items-center justify-between">
					<span class="text-xs uppercase tracking-wide text-slate-400">{t('invoiceTotal')}</span>
					<span class="text-xl font-bold">{formatRupiah(share.split.total)}</span>
				</div>
				<p class="mt-1 text-[11px] text-slate-400">
					{formatRupiah(share.split.subtotal)} item
					{#if share.split.service} + {formatRupiah(share.split.service)} service{/if}
					{#if share.split.tax} + {formatRupiah(share.split.tax)} PB{/if}
					{#if share.split.other} + {formatRupiah(share.split.other)} biaya lain{/if}
				</p>
			</div>

			<ul class="mt-4 space-y-3">
				{#each share.participants as p (p.id)}
					<li class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
						<div class="flex items-center gap-3">
							<span class="size-10 shrink-0 rounded-full text-center text-sm font-bold leading-10 text-white" style="background:{p.color ?? '#64748b'}">
								{initials(p.name) || '?'}
							</span>
							<div class="min-w-0 flex-1">
								<p class="text-sm font-semibold">
									{p.name || 'Tanpa nama'}
									{#if p.isPayer}<span class="text-xs font-normal text-slate-500"> · yang bayar</span>{/if}
								</p>
								<p class="text-xs text-slate-500">
									{itemsOf(p.id).map((i) => `${i.qty}× ${i.name}`).join(', ') || '—'}
								</p>
							</div>
							<p class="shrink-0 text-sm font-bold">{formatRupiah(shareOf(p.id))}</p>
						</div>
						{#if p.paid}
							<p class="mt-2 text-xs font-semibold text-emerald-600">✓ Sudah lunas</p>
						{/if}
					</li>
				{/each}
			</ul>

			<div class="mt-5 rounded-2xl border border-dashed border-slate-300 p-4 text-center dark:border-slate-700">
				<p class="text-sm font-semibold">{t('bagiSeeShare')}</p>
				<p class="mt-1 text-xs text-slate-500">
					BagiBill adalah fitur catatan pribadi. Buka bill ini di akunmu untuk menyimpan &amp; menandai lunas.
				</p>
			</div>

			{#each share.participants as p (p.id)}
				<a
					href={`https://wa.me/?text=${encodeURIComponent(waText(p.name, p.id))}`}
					target="_blank"
					rel="noreferrer"
					class="mt-2 flex items-center justify-between rounded-xl border border-slate-200 bg-white px-4 py-2.5 text-xs dark:border-slate-800 dark:bg-slate-900"
				>
					<span>Kirim ke {p.name || 'teman'}</span>
					<span class="font-semibold text-emerald-600">WA ↗</span>
				</a>
			{/each}
		{/if}
	</div>
</div>
