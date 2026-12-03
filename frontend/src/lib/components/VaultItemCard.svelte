<script lang="ts">
	import CopyButton from './CopyButton.svelte';
	import type { VaultItem } from '#lib/types';

	let {
		item,
		onEdit,
		onDelete
	}: {
		item: VaultItem;
		onEdit: (item: VaultItem) => void;
		onDelete: (item: VaultItem) => void;
	} = $props();

	let revealed = $state(false);

	$effect(() => {
		item.id;
		revealed = false;
	});

	const maskedSecret = $derived.by(() => {
		if (item.kind === 'account') {
			return item.secret.length > 4
				? `•••• ${item.secret.slice(-4)}`
				: '••••';
		}
		return '•'.repeat(Math.min(Math.max(item.secret.length, 8), 16));
	});

	const shownSecret = $derived(revealed ? item.secret : maskedSecret);
</script>

<article
	class="flex flex-col gap-3 rounded-2xl border border-slate-200/80 bg-white p-4 shadow-sm transition hover:shadow-md dark:border-slate-800 dark:bg-slate-900/70"
>
	<div class="flex items-start gap-3">
		<div
			class="grid size-10 shrink-0 place-items-center rounded-xl {item.kind === 'credential'
				? 'bg-indigo-50 text-indigo-500 dark:bg-indigo-500/10 dark:text-indigo-300'
				: 'bg-emerald-50 text-emerald-600 dark:bg-emerald-500/10 dark:text-emerald-300'}"
		>
			{#if item.kind === 'credential'}
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="1.8"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-5"
					aria-hidden="true"
				>
					<circle cx="8" cy="15" r="4" />
					<path d="m10.8 12.2 8.7-8.7M15 8l2 2M18 5l2 2" />
				</svg>
			{:else}
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="1.8"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-5"
					aria-hidden="true"
				>
					<path d="M3 10h18M5 6h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2Z" />
					<path d="M7 15h4" />
				</svg>
			{/if}
		</div>

		<div class="min-w-0 flex-1">
			<h3 class="truncate text-sm font-semibold tracking-tight">{item.title}</h3>
			<p class="mt-0.5 text-[11px] text-slate-400 dark:text-slate-500">
				{item.kind === 'credential' ? 'Akun & sandi' : 'Rekening'}
				{#if item.kind === 'account' && item.bankName}· {item.bankName}{/if}
			</p>
		</div>

		<div class="flex shrink-0 items-center gap-1">
			<button
				type="button"
				onclick={() => onEdit(item)}
				class="grid size-8 place-items-center rounded-lg text-slate-400 transition hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
				aria-label="Ubah {item.title}"
				title="Ubah"
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="1.9"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-4"
					aria-hidden="true"
				>
					<path d="M12 20h9" />
					<path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z" />
				</svg>
			</button>
			<button
				type="button"
				onclick={() => onDelete(item)}
				class="grid size-8 place-items-center rounded-lg text-slate-400 transition hover:bg-rose-50 hover:text-rose-600 dark:hover:bg-rose-500/10 dark:hover:text-rose-300"
				aria-label="Hapus {item.title}"
				title="Hapus"
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="1.9"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-4"
					aria-hidden="true"
				>
					<path d="M3 6h18" />
					<path d="M8 6V4h8v2" />
					<path d="M19 6l-1 14H6L5 6" />
					<path d="M10 11v5M14 11v5" />
				</svg>
			</button>
		</div>
	</div>

	<div class="space-y-1.5">
		{#if item.kind === 'credential'}
			{#if item.username}
				<div class="flex items-center gap-2 rounded-xl bg-slate-50 px-3 py-2 dark:bg-slate-950/40">
					<span class="w-16 shrink-0 text-[10.5px] font-medium text-slate-400">Username</span>
					<span class="min-w-0 flex-1 truncate text-xs text-slate-700 dark:text-slate-200">
						{item.username}
					</span>
					<CopyButton value={item.username} compact ariaLabel="Salin username" />
				</div>
			{/if}

			<div class="flex items-center gap-2 rounded-xl bg-slate-50 px-3 py-2 dark:bg-slate-950/40">
				<span class="w-16 shrink-0 text-[10.5px] font-medium text-slate-400">Password</span>
				<span class="min-w-0 flex-1 truncate font-mono text-xs text-slate-700 dark:text-slate-200">
					{shownSecret}
				</span>
				<button
					type="button"
					onclick={() => (revealed = !revealed)}
					class="grid size-7 shrink-0 place-items-center rounded-lg text-slate-400 transition hover:bg-slate-200/60 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
					aria-label={revealed ? 'Sembunyikan password' : 'Tampilkan password'}
					title={revealed ? 'Sembunyikan' : 'Tampilkan'}
				>
					{#if revealed}
						<svg
							xmlns="http://www.w3.org/2000/svg"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="1.9"
							stroke-linecap="round"
							stroke-linejoin="round"
							class="size-3.5"
							aria-hidden="true"
						>
							<path d="m3 3 18 18" />
							<path d="M10.6 10.6a2 2 0 0 0 2.8 2.8" />
							<path d="M9.4 5.3A10.5 10.5 0 0 1 12 5c5 0 8.5 4.5 9.5 7a12.8 12.8 0 0 1-2.2 3.2" />
							<path d="M6.2 6.2A13.4 13.4 0 0 0 2.5 12c1 2.5 4.5 7 9.5 7a10.6 10.6 0 0 0 3.2-.5" />
						</svg>
					{:else}
						<svg
							xmlns="http://www.w3.org/2000/svg"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="1.9"
							stroke-linecap="round"
							stroke-linejoin="round"
							class="size-3.5"
							aria-hidden="true"
						>
							<path d="M2.5 12S6 5 12 5s9.5 7 9.5 7-3.5 7-9.5 7-9.5-7-9.5-7Z" />
							<circle cx="12" cy="12" r="3" />
						</svg>
					{/if}
				</button>
				<CopyButton value={item.secret} compact ariaLabel="Salin password" />
			</div>
		{:else}
			<div class="flex items-center gap-2 rounded-xl bg-slate-50 px-3 py-2 dark:bg-slate-950/40">
				<span class="w-16 shrink-0 text-[10.5px] font-medium text-slate-400">No. rekening</span>
				<span class="min-w-0 flex-1 truncate font-mono text-xs text-slate-700 dark:text-slate-200">
					{shownSecret}
				</span>
				<button
					type="button"
					onclick={() => (revealed = !revealed)}
					class="grid size-7 shrink-0 place-items-center rounded-lg text-slate-400 transition hover:bg-slate-200/60 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
					aria-label={revealed ? 'Sembunyikan nomor rekening' : 'Tampilkan nomor rekening'}
					title={revealed ? 'Sembunyikan' : 'Tampilkan'}
				>
					{#if revealed}
						<svg
							xmlns="http://www.w3.org/2000/svg"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="1.9"
							stroke-linecap="round"
							stroke-linejoin="round"
							class="size-3.5"
							aria-hidden="true"
						>
							<path d="m3 3 18 18" />
							<path d="M10.6 10.6a2 2 0 0 0 2.8 2.8" />
							<path d="M9.4 5.3A10.5 10.5 0 0 1 12 5c5 0 8.5 4.5 9.5 7a12.8 12.8 0 0 1-2.2 3.2" />
							<path d="M6.2 6.2A13.4 13.4 0 0 0 2.5 12c1 2.5 4.5 7 9.5 7a10.6 10.6 0 0 0 3.2-.5" />
						</svg>
					{:else}
						<svg
							xmlns="http://www.w3.org/2000/svg"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="1.9"
							stroke-linecap="round"
							stroke-linejoin="round"
							class="size-3.5"
							aria-hidden="true"
						>
							<path d="M2.5 12S6 5 12 5s9.5 7 9.5 7-3.5 7-9.5 7-9.5-7-9.5-7Z" />
							<circle cx="12" cy="12" r="3" />
						</svg>
					{/if}
				</button>
				<CopyButton value={item.secret} compact ariaLabel="Salin nomor rekening" />
			</div>

			<div class="flex items-center gap-2 rounded-xl bg-slate-50 px-3 py-2 dark:bg-slate-950/40">
				<span class="w-16 shrink-0 text-[10.5px] font-medium text-slate-400">Atas nama</span>
				<span class="min-w-0 flex-1 truncate text-xs text-slate-700 dark:text-slate-200">
					{item.holderName}
				</span>
				<CopyButton value={item.holderName} compact ariaLabel="Salin atas nama" />
			</div>
		{/if}
	</div>

	{#if item.notes}
		<p
			class="whitespace-pre-line rounded-xl border border-dashed border-slate-200 px-3 py-2 text-[11.5px] leading-relaxed text-slate-500 dark:border-slate-800 dark:text-slate-400"
		>
			{item.notes}
		</p>
	{/if}
</article>
