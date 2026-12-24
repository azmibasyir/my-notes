<script lang="ts">
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n.svelte';
	import type { ChatUser } from '#lib/types';

	let {
		users,
		busy = false,
		error = '',
		onCreateGroup,
		onStartDirect,
		onClose
	}: {
		users: ChatUser[];
		busy?: boolean;
		error?: string;
		onCreateGroup: (title: string, memberIds: string[]) => Promise<void>;
		onStartDirect: (userId: string) => Promise<void>;
		onClose: () => void;
	} = $props();

	let mode = $state<'group' | 'direct'>('group');
	let title = $state('');
	let search = $state('');
	let selectedIds = $state<string[]>([]);
	let localError = $state('');
	let titleInput: HTMLInputElement | undefined = $state();

	const filteredUsers = $derived(
		users.filter((user) => {
			const query = search.trim().toLowerCase();
			if (!query) return true;
			return (
				user.displayName.toLowerCase().includes(query) ||
				user.username.toLowerCase().includes(query)
			);
		})
	);

	onMount(() => titleInput?.focus());

	function handleKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && !busy) onClose();
	}

	function toggleMember(id: string) {
		selectedIds = selectedIds.includes(id)
			? selectedIds.filter((item) => item !== id)
			: [...selectedIds, id];
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		localError = '';
		if (mode === 'group') {
			const cleanTitle = title.trim();
			if (!cleanTitle) {
				localError = 'Nama grup wajib diisi.';
				return;
			}
			if (selectedIds.length === 0) {
				localError = 'Pilih minimal satu anggota.';
				return;
			}
			await onCreateGroup(cleanTitle, selectedIds);
		} else {
			if (selectedIds.length !== 1) {
				localError = 'Pilih satu akun untuk chat langsung.';
				return;
			}
			await onStartDirect(selectedIds[0]);
		}
	}
</script>

<svelte:window onkeydown={handleKeydown} />

<button
	type="button"
	class="fixed inset-0 z-[70] cursor-default bg-slate-950/65 backdrop-blur-sm"
	aria-label={t('closeDialog')}
	onclick={onClose}
	disabled={busy}
></button>

<div
	class="pointer-events-none fixed inset-0 z-[71] grid place-items-center p-4"
	role="dialog"
	aria-modal="true"
	aria-labelledby="chat-new-title"
>
	<form
		onsubmit={submit}
		class="pointer-events-auto flex max-h-[90dvh] w-full max-w-md flex-col overflow-hidden rounded-3xl border border-slate-200/80 bg-white shadow-2xl dark:border-slate-800 dark:bg-slate-900"
	>
		<div class="flex items-center justify-between border-b border-slate-200/70 px-5 py-4 dark:border-slate-800">
			<div>
				<h2 id="chat-new-title" class="text-sm font-semibold">{t('chatNew')}</h2>
				<p class="mt-0.5 text-[11px] text-slate-400">{t('chatNewSub')}</p>
			</div>
			<button
				type="button"
				onclick={onClose}
				disabled={busy}
				class="grid size-8 place-items-center rounded-lg text-slate-400 transition hover:bg-slate-100 hover:text-slate-700 disabled:opacity-50 dark:hover:bg-slate-800 dark:hover:text-slate-200"
				aria-label={t('close')}
			>
				<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" class="size-4" aria-hidden="true">
					<path d="M18 6 6 18M6 6l12 12" />
				</svg>
			</button>
		</div>

		<div class="flex gap-1 border-b border-slate-200/70 px-5 py-2.5 dark:border-slate-800">
			{#each [{ id: 'group', label: 'Grup' }, { id: 'direct', label: 'Langsung' }] as tab}
				<button
					type="button"
					onclick={() => {
						mode = tab.id as 'group' | 'direct';
						localError = '';
					}}
					disabled={busy}
					class="rounded-lg px-3 py-1.5 text-xs font-semibold transition {mode === tab.id
						? 'bg-indigo-50 text-indigo-600 dark:bg-indigo-500/10 dark:text-indigo-300'
						: 'text-slate-500 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800'}"
				>
					{tab.label}
				</button>
			{/each}
		</div>

		<div class="min-h-0 flex-1 overflow-y-auto px-5 py-4">
			{#if mode === 'group'}
				<label class="block text-[11px] font-semibold uppercase tracking-wider text-slate-400" for="chat-group-title">
					Nama grup
				</label>
				<input
					id="chat-group-title"
					bind:this={titleInput}
					bind:value={title}
					maxlength="80"
					disabled={busy}
					placeholder="Contoh: Keluarga"
					class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
				/>
				<p class="mt-2 text-[11px] text-slate-400">Semua anggota bisa rename dan mengundang orang lain.</p>
			{:else}
				<p class="text-[11px] leading-relaxed text-slate-400">
					Pilih satu akun. Percakapan langsung tidak bisa diberi judul atau diubah anggotanya.
				</p>
			{/if}

			<div class="mt-4 flex items-center justify-between">
				<p class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">{t('chatMembers')}</p>
				<span class="text-[10px] tabular-nums text-slate-400">{selectedIds.length} dipilih</span>
			</div>
			<input
				bind:value={search}
				disabled={busy}
				placeholder={t('chatSearchName')}
				class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
			/>

			<div class="mt-2 space-y-0.5">
				{#each filteredUsers as user (user.id)}
					<label class="flex cursor-pointer items-center gap-3 rounded-xl px-2 py-2 transition hover:bg-slate-100/80 dark:hover:bg-slate-800/60">
						<input
							type={mode === 'group' ? 'checkbox' : 'radio'}
							name={mode === 'group' ? undefined : 'chat-direct-user'}
							checked={selectedIds.includes(user.id)}
							onchange={() => {
								if (mode === 'group') toggleMember(user.id);
								else selectedIds = [user.id];
								localError = '';
							}}
							disabled={busy}
							class="size-4 accent-indigo-500"
						/>
						<span class="min-w-0 flex-1">
							<span class="flex items-center gap-2">
								<span class="truncate text-[13px] font-medium">{user.displayName}</span>
								{#if user.online}
									<span class="size-1.5 shrink-0 rounded-full bg-emerald-500" aria-label="Online"></span>
								{/if}
							</span>
							<span class="block truncate text-[11px] text-slate-400">@{user.username}</span>
						</span>
					</label>
				{:else}
					<p class="px-2 py-6 text-center text-xs text-slate-400">{t('chatNoMatch')}</p>
				{/each}
			</div>
		</div>

		<div class="border-t border-slate-200/70 px-5 py-4 dark:border-slate-800">
			{#if localError || error}
				<p class="mb-2 text-xs text-rose-500">{localError || error}</p>
			{/if}
			<div class="flex justify-end gap-2">
				<button
					type="button"
					onclick={onClose}
					disabled={busy}
					class="rounded-xl px-3 py-2 text-xs font-medium text-slate-500 transition hover:bg-slate-100 disabled:opacity-50 dark:text-slate-400 dark:hover:bg-slate-800"
				>
					Batal
				</button>
				<button
					type="submit"
					disabled={busy}
					class="rounded-xl bg-gradient-to-br from-indigo-500 to-violet-500 px-4 py-2 text-xs font-semibold text-white shadow-md shadow-indigo-500/25 transition hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-50"
				>
					{busy ? 'Memproses…' : mode === 'group' ? 'Buat grup' : 'Mulai chat'}
				</button>
			</div>
		</div>
	</form>
</div>
