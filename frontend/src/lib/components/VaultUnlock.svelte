<script lang="ts">
	import { onMount } from 'svelte';

	let {
		onUnlock,
		busy = false,
		error = ''
	}: {
		onUnlock: (password: string) => Promise<void>;
		busy?: boolean;
		error?: string;
	} = $props();

	let password = $state('');
	let input: HTMLInputElement | undefined = $state();

	onMount(() => input?.focus());

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!password || busy) return;
		const submitted = password;
		password = '';
		await onUnlock(submitted);
		input?.focus();
	}
</script>

<div class="mx-auto w-full max-w-md">
	<div
		class="rounded-3xl border border-slate-200/80 bg-white p-6 text-center shadow-sm sm:p-8 dark:border-slate-800 dark:bg-slate-900/70"
	>
		<div
			class="mx-auto grid size-14 place-items-center rounded-2xl bg-indigo-50 text-indigo-500 dark:bg-indigo-500/10 dark:text-indigo-300"
		>
			<svg
				xmlns="http://www.w3.org/2000/svg"
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="1.8"
				stroke-linecap="round"
				stroke-linejoin="round"
				class="size-7"
				aria-hidden="true"
			>
				<rect width="18" height="11" x="3" y="11" rx="2" />
				<path d="M7 11V7a5 5 0 0 1 10 0v4" />
				<path d="M12 15v3" />
			</svg>
		</div>

		<h1 class="mt-4 text-lg font-semibold tracking-tight">Brankas terkunci</h1>
		<p class="mt-1.5 text-sm leading-relaxed text-slate-500 dark:text-slate-400">
			Masukkan password login untuk membuka brankas. Brankas terkunci kembali otomatis setelah
			beberapa menit.
		</p>

		<form onsubmit={submit} class="mt-5 space-y-3 text-left">
			<label for="vault-password" class="block text-xs font-medium text-slate-600 dark:text-slate-300">
				Password login
			</label>
			<input
				bind:this={input}
				bind:value={password}
				id="vault-password"
				type="password"
				required
				autocomplete="current-password"
				spellcheck="false"
				class="w-full rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
			/>

			{#if error}
				<p
					role="alert"
					class="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
				>
					{error}
				</p>
			{/if}

			<button
				type="submit"
				disabled={busy || !password}
				class="w-full rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2.5 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-60"
			>
				{busy ? 'Membuka…' : 'Buka brankas'}
			</button>
		</form>

		<p class="mt-4 text-[11px] leading-relaxed text-slate-400 dark:text-slate-500">
			Brankas melindungi data jika file database atau sesi dicuri, bukan jika perangkatmu
			dikuasai penyerang. Jangan tinggalkan brankas terbuka tanpa pengawasan.
		</p>
	</div>
</div>
