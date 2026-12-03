<script lang="ts">
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';

	let username = $state('');
	let password = $state('');
	let remember = $state(true);
	let submitting = $state(false);
	let errorMessage = $state('');

	function nextPath(): string {
		const raw = new URLSearchParams(window.location.search).get('next');
		if (!raw || !raw.startsWith('/') || raw.startsWith('//')) return '/';
		return raw;
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (submitting) return;

		errorMessage = '';
		submitting = true;
		try {
			await api.login(username.trim(), password, remember);
			await goto(nextPath(), { replaceState: true });
		} catch (error) {
			errorMessage = error instanceof Error ? error.message : 'Gagal masuk.';
			password = '';
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head>
	<title>Masuk · My Notes</title>
	<meta name="description" content="Masuk ke catatan pribadi kamu." />
</svelte:head>

<div
	class="grid min-h-dvh place-items-center bg-slate-50 px-4 py-10 text-slate-900 dark:bg-slate-950 dark:text-slate-100"
	style="padding-top: max(2.5rem, env(safe-area-inset-top)); padding-bottom: max(2.5rem, env(safe-area-inset-bottom));"
>
	<div class="w-full max-w-sm">
		<div class="flex flex-col items-center text-center">
			<span
				class="grid size-14 place-items-center rounded-2xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-lg shadow-indigo-500/25"
				aria-hidden="true"
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-6"
				>
					<path d="M4 4h11a3 3 0 0 1 3 3v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z" />
					<path d="M18 20a2 2 0 0 0 2-2V7" />
					<path d="M8 8h6M8 12h6M8 16h4" />
				</svg>
			</span>
			<h1 class="mt-4 text-2xl font-semibold tracking-tight">Masuk ke My Notes</h1>
			<p class="mt-1 text-sm text-slate-500 dark:text-slate-400">
				Catatan pribadi kamu, hanya untuk kamu.
			</p>
		</div>

		<form
			onsubmit={submit}
			class="mt-7 space-y-4 rounded-3xl border border-slate-200/80 bg-white p-6 shadow-sm dark:border-slate-800 dark:bg-slate-900/70"
		>
			{#if errorMessage}
				<p
					role="alert"
					class="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
				>
					{errorMessage}
				</p>
			{/if}

			<label class="block">
				<span class="text-xs font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
					Username
				</span>
				<input
					bind:value={username}
					type="text"
					name="username"
					autocomplete="username"
					required
					autocapitalize="none"
					spellcheck="false"
					class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-sm outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					placeholder="username kamu"
				/>
			</label>

			<label class="block">
				<span class="text-xs font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
					Password
				</span>
				<input
					bind:value={password}
					type="password"
					name="password"
					autocomplete="current-password"
					required
					class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-sm outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					placeholder="••••••••"
				/>
			</label>

			<label class="flex items-start gap-2.5 rounded-xl bg-slate-50 px-3 py-2.5 dark:bg-slate-950/50">
				<input
					bind:checked={remember}
					type="checkbox"
					name="remember"
					class="mt-0.5 size-4 shrink-0 rounded border-slate-300 text-indigo-600 accent-indigo-600"
				/>
				<span class="text-xs leading-relaxed text-slate-600 dark:text-slate-300">
					Ingat saya di perangkat ini
					<span class="text-slate-400 dark:text-slate-500">— sesi aktif sampai 90 hari.</span>
				</span>
			</label>

			<button
				type="submit"
				disabled={submitting}
				class="flex w-full items-center justify-center gap-2 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2.5 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 active:scale-[0.99] disabled:cursor-not-allowed disabled:opacity-60"
			>
				{#if submitting}
					<span
						class="size-4 animate-spin rounded-full border-2 border-white/40 border-t-white"
						aria-hidden="true"
					></span>
					Memproses…
				{:else}
					Masuk
				{/if}
			</button>
		</form>

		<p class="mt-5 text-center text-[11px] leading-relaxed text-slate-400 dark:text-slate-600">
			Tanpa centang, sesi berakhir setelah 12 jam atau saat browser ditutup.
		</p>
	</div>
</div>
