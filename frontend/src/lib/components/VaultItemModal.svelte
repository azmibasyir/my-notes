<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import type { VaultItem, VaultItemInput, VaultKind } from '#lib/types';

	let {
		item,
		saving = false,
		error = '',
		onSave,
		onClose
	}: {
		item: VaultItem | null;
		saving?: boolean;
		error?: string;
		onSave: (input: VaultItemInput) => Promise<void>;
		onClose: () => void;
	} = $props();

	const isEdit = untrack(() => item !== null);

	// The form is a snapshot of the item at open time; the parent remounts it
	// when a different item is edited.
	let kind = $state<VaultKind>(untrack(() => item?.kind ?? 'credential'));
	let title = $state(untrack(() => item?.title ?? ''));
	let username = $state(untrack(() => item?.username ?? ''));
	let secret = $state('');
	let bankName = $state(untrack(() => item?.bankName ?? ''));
	let holderName = $state(untrack(() => item?.holderName ?? ''));
	let notes = $state(untrack(() => item?.notes ?? ''));
	let localError = $state('');
	let titleInput: HTMLInputElement | undefined = $state();

	onMount(() => titleInput?.focus());

	function handleKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && !saving) onClose();
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (saving) return;

		localError = '';
		const cleanTitle = title.trim();
		if (!cleanTitle) {
			localError = 'Judul wajib diisi.';
			return;
		}
		if (!isEdit && !secret) {
			localError =
				kind === 'credential' ? 'Password wajib diisi.' : 'Nomor rekening wajib diisi.';
			return;
		}
		if (isEdit && item && kind !== item.kind && !secret) {
			localError = 'Isi ulang password atau nomor rekening saat mengganti jenis item.';
			return;
		}
		if (kind === 'account') {
			if (!bankName.trim()) {
				localError = 'Nama bank wajib diisi.';
				return;
			}
			if (!holderName.trim()) {
				localError = 'Atas nama wajib diisi.';
				return;
			}
		}

		const payload: VaultItemInput = {
			kind,
			title: cleanTitle,
			notes: notes.trim()
		};
		if (kind === 'credential') {
			payload.username = username.trim();
		} else {
			payload.bankName = bankName.trim();
			payload.holderName = holderName.trim();
		}
		if (secret) payload.secret = secret;

		await onSave(payload);
	}
</script>

<svelte:window onkeydown={handleKeydown} />

<button
	type="button"
	class="fixed inset-0 z-[70] cursor-default bg-slate-950/65 backdrop-blur-sm"
	aria-label="Tutup formulir"
	onclick={onClose}
	disabled={saving}
></button>

<div class="pointer-events-none fixed inset-0 z-[71] overflow-y-auto">
	<div class="flex min-h-full items-start justify-center p-4 sm:items-center">
		<div
			class="pointer-events-auto w-full max-w-lg rounded-3xl border border-slate-200/80 bg-white p-5 shadow-2xl sm:p-6 dark:border-slate-800 dark:bg-slate-900"
			role="dialog"
			aria-modal="true"
			aria-labelledby="vault-modal-title"
		>
			<form onsubmit={submit}>
			<div class="flex items-start justify-between gap-3">
				<div>
					<h2 id="vault-modal-title" class="text-base font-semibold tracking-tight">
						{isEdit ? 'Ubah item brankas' : 'Tambah item brankas'}
					</h2>
					<p class="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
						{kind === 'credential'
							? 'Simpan username dan password yang bisa disalin.'
							: 'Simpan nomor rekening dan atas nama yang bisa disalin.'}
					</p>
				</div>
				<button
					type="button"
					onclick={onClose}
					disabled={saving}
					class="grid size-8 shrink-0 place-items-center rounded-lg text-slate-400 transition hover:bg-slate-100 hover:text-slate-700 disabled:opacity-50 dark:hover:bg-slate-800 dark:hover:text-slate-200"
					aria-label="Tutup"
				>
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="2.2"
						stroke-linecap="round"
						class="size-4"
						aria-hidden="true"
					>
						<path d="M18 6 6 18M6 6l12 12" />
					</svg>
				</button>
			</div>

			<div class="mt-4 grid grid-cols-2 gap-1.5 rounded-xl bg-slate-100 p-1 dark:bg-slate-950/60">
				<button
					type="button"
					onclick={() => (kind = 'credential')}
					aria-pressed={kind === 'credential'}
					class="rounded-lg px-3 py-2 text-xs font-semibold transition {kind ===
					'credential'
						? 'bg-white text-slate-900 shadow-sm dark:bg-slate-800 dark:text-white'
						: 'text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200'}"
				>
					Akun & sandi
				</button>
				<button
					type="button"
					onclick={() => (kind = 'account')}
					aria-pressed={kind === 'account'}
					class="rounded-lg px-3 py-2 text-xs font-semibold transition {kind === 'account'
						? 'bg-white text-slate-900 shadow-sm dark:bg-slate-800 dark:text-white'
						: 'text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200'}"
				>
					Rekening
				</button>
			</div>

			<div class="mt-4 space-y-3">
				<label class="block">
					<span class="text-[11px] font-medium text-slate-500 dark:text-slate-400">
						Judul
					</span>
					<input
						bind:this={titleInput}
						bind:value={title}
						maxlength="120"
						required
						placeholder={kind === 'credential' ? 'Email kantor' : 'BCA utama'}
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					/>
				</label>

				{#if kind === 'credential'}
					<label class="block">
						<span class="text-[11px] font-medium text-slate-500 dark:text-slate-400">
							Username / email
						</span>
						<input
							bind:value={username}
							maxlength="200"
							autocomplete="off"
							spellcheck="false"
							placeholder="user@example.com"
							class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
						/>
					</label>

					<label class="block">
						<span class="text-[11px] font-medium text-slate-500 dark:text-slate-400">
							Password {#if isEdit}<span class="font-normal text-slate-400">(biarkan kosong untuk tetap)</span>{/if}
						</span>
						<input
							bind:value={secret}
							type="password"
							maxlength="500"
							autocomplete="new-password"
							spellcheck="false"
							placeholder={isEdit ? '••••••••' : 'Password'}
							class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
						/>
					</label>
				{:else}
					<div class="grid gap-3 sm:grid-cols-2">
						<label class="block">
							<span class="text-[11px] font-medium text-slate-500 dark:text-slate-400">
								Nama bank
							</span>
							<input
								bind:value={bankName}
								maxlength="80"
								required
								placeholder="BCA"
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
							/>
						</label>
						<label class="block">
							<span class="text-[11px] font-medium text-slate-500 dark:text-slate-400">
								Atas nama
							</span>
							<input
								bind:value={holderName}
								maxlength="120"
								required
								placeholder="Nama pemilik rekening"
								class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
							/>
						</label>
					</div>

					<label class="block">
						<span class="text-[11px] font-medium text-slate-500 dark:text-slate-400">
							Nomor rekening {#if isEdit}<span class="font-normal text-slate-400">(biarkan kosong untuk tetap)</span>{/if}
						</span>
						<input
							bind:value={secret}
							inputmode="numeric"
							maxlength="64"
							autocomplete="off"
							spellcheck="false"
							placeholder={isEdit ? '••••••••' : '1234567890'}
							class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 font-mono text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
						/>
					</label>
				{/if}

				<label class="block">
					<span class="text-[11px] font-medium text-slate-500 dark:text-slate-400">
						Catatan <span class="font-normal text-slate-400">(opsional)</span>
					</span>
					<textarea
						bind:value={notes}
						maxlength="2000"
						rows="2"
						placeholder="Tambahan info, misalnya pertanyaan keamanan…"
						class="mt-1 w-full resize-y rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950/60 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					></textarea>
				</label>
			</div>

			{#if localError || error}
				<p
					role="alert"
					class="mt-3 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
				>
					{localError || error}
				</p>
			{/if}

			<div class="mt-5 flex gap-2">
				<button
					type="button"
					onclick={onClose}
					disabled={saving}
					class="flex-1 rounded-xl border border-slate-200 bg-white px-4 py-2.5 text-sm font-semibold text-slate-700 transition hover:bg-slate-50 disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950/40 dark:text-slate-200 dark:hover:bg-slate-800"
				>
					Batal
				</button>
				<button
					type="submit"
					disabled={saving}
					class="flex-1 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2.5 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 disabled:opacity-60"
				>
					{saving ? 'Menyimpan…' : isEdit ? 'Simpan perubahan' : 'Simpan'}
				</button>
			</div>
			</form>
		</div>
	</div>
</div>
