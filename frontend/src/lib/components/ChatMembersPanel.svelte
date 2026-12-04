<script lang="ts">
	import { onMount } from 'svelte';
	import ConfirmDialog from './ConfirmDialog.svelte';
	import type { ChatUser, ConversationDetail } from '#lib/types';

	let {
		conversation,
		meId,
		users,
		busy = false,
		error = '',
		onClose,
		onRename,
		onAddMembers,
		onRemoveMember,
		onLeave,
		onDelete
	}: {
		conversation: ConversationDetail;
		meId: string;
		users: ChatUser[];
		busy?: boolean;
		error?: string;
		onClose: () => void;
		onRename: (title: string) => Promise<boolean>;
		onAddMembers: (userIds: string[]) => Promise<boolean>;
		onRemoveMember: (userId: string) => Promise<boolean>;
		onLeave: () => Promise<boolean>;
		onDelete: () => Promise<boolean>;
	} = $props();

	let view = $state<'list' | 'rename' | 'add'>('list');
	let renameTitle = $state('');
	let search = $state('');
	let selectedIds = $state<string[]>([]);
	let localError = $state('');
	let renameInput: HTMLInputElement | undefined = $state();
	let pending = $state<{ kind: 'leave' | 'delete' | 'remove'; userId?: string; name?: string } | null>(
		null
	);

	const isCreator = $derived(meId === conversation.createdBy);
	const candidates = $derived(
		users.filter((user) => {
			if (conversation.memberIds.includes(user.id)) return false;
			const query = search.trim().toLowerCase();
			if (!query) return true;
			return (
				user.displayName.toLowerCase().includes(query) ||
				user.username.toLowerCase().includes(query)
			);
		})
	);

	onMount(() => {
		if (view === 'rename') renameInput?.focus();
	});

	function handleKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && !busy && !pending) onClose();
	}

	function openRename() {
		renameTitle = conversation.title;
		localError = '';
		view = 'rename';
		setTimeout(() => renameInput?.focus(), 0);
	}

	function openAdd() {
		selectedIds = [];
		search = '';
		localError = '';
		view = 'add';
	}

	async function saveRename(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		const title = renameTitle.trim();
		if (!title) {
			localError = 'Nama grup wajib diisi.';
			return;
		}
		try {
			if (await onRename(title)) view = 'list';
		} catch (err) {
			localError = err instanceof Error ? err.message : 'Gagal mengganti nama grup.';
		}
	}

	async function saveMembers(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		if (selectedIds.length === 0) {
			localError = 'Pilih minimal satu akun.';
			return;
		}
		try {
			if (await onAddMembers(selectedIds)) {
				selectedIds = [];
				view = 'list';
			}
		} catch (err) {
			localError = err instanceof Error ? err.message : 'Gagal menambah anggota.';
		}
	}

	function ask(kind: 'leave' | 'delete' | 'remove', userId?: string, name?: string) {
		localError = '';
		pending = { kind, userId, name };
	}

	async function confirmPending() {
		if (!pending || busy) return;
		try {
			const ok =
				pending.kind === 'leave'
					? await onLeave()
					: pending.kind === 'delete'
						? await onDelete()
						: await onRemoveMember(pending.userId!);
			if (ok) pending = null;
		} catch (err) {
			localError = err instanceof Error ? err.message : 'Aksi gagal.';
			pending = null;
		}
	}

	const confirmCopy = $derived.by(() => {
		if (!pending) return null;
		if (pending.kind === 'leave') {
			return {
				title: 'Keluar dari grup?',
				message: 'Kamu tidak akan bisa membaca pesan baru sampai diundang kembali.',
				label: 'Keluar'
			};
		}
		if (pending.kind === 'delete') {
			return {
				title: 'Hapus grup?',
				message: 'Seluruh pesan dan daftar anggota grup akan dihapus untuk semua orang.',
				label: 'Hapus grup'
			};
		}
		return {
			title: `Keluarkan ${pending.name ?? 'anggota'}?`,
			message: 'Anggota ini akan kehilangan akses ke grup. Pesan yang sudah dikirim tetap tersimpan.',
			label: 'Keluarkan'
		};
	});
</script>

<svelte:window onkeydown={handleKeydown} />

<button
	type="button"
	class="fixed inset-0 z-[60] cursor-default bg-slate-950/55 backdrop-blur-sm"
	aria-label="Tutup panel anggota"
	onclick={onClose}
	disabled={busy}
></button>

<div class="pointer-events-none fixed inset-0 z-[61] flex justify-end">
	<div
		class="pointer-events-auto flex h-full w-full max-w-sm flex-col border-l border-slate-200/80 bg-white shadow-2xl dark:border-slate-800 dark:bg-slate-900"
		role="dialog"
		aria-modal="true"
		aria-labelledby="chat-members-title"
	>
		<div class="flex items-center justify-between border-b border-slate-200/70 px-4 py-3.5 dark:border-slate-800">
			<div class="min-w-0">
				<h2 id="chat-members-title" class="truncate text-sm font-semibold">
					{view === 'rename' ? 'Ganti nama grup' : view === 'add' ? 'Tambah anggota' : 'Anggota grup'}
				</h2>
				<p class="mt-0.5 truncate text-[11px] text-slate-400">
					{conversation.memberCount} anggota · {conversation.onlineCount} online
				</p>
			</div>
			<button
				type="button"
				onclick={onClose}
				disabled={busy}
				class="grid size-8 shrink-0 place-items-center rounded-lg text-slate-400 transition hover:bg-slate-100 hover:text-slate-700 disabled:opacity-50 dark:hover:bg-slate-800 dark:hover:text-slate-200"
				aria-label="Tutup"
			>
				<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" class="size-4" aria-hidden="true">
					<path d="M18 6 6 18M6 6l12 12" />
				</svg>
			</button>
		</div>

		<div class="min-h-0 flex-1 overflow-y-auto px-4 py-3">
			{#if view === 'rename'}
				<form onsubmit={saveRename} class="space-y-3">
					<label class="block text-[11px] font-semibold uppercase tracking-wider text-slate-400" for="chat-rename">
						Nama grup
					</label>
					<input
						id="chat-rename"
						bind:this={renameInput}
						bind:value={renameTitle}
						maxlength="80"
						disabled={busy}
						class="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					/>
					{#if localError || error}
						<p class="text-xs text-rose-500">{localError || error}</p>
					{/if}
					<div class="flex justify-end gap-2">
						<button type="button" onclick={() => (view = 'list')} disabled={busy} class="rounded-lg px-3 py-1.5 text-xs text-slate-500 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800">
							Batal
						</button>
						<button type="submit" disabled={busy} class="rounded-lg bg-indigo-500 px-3 py-1.5 text-xs font-semibold text-white disabled:opacity-50">
							{busy ? 'Menyimpan…' : 'Simpan'}
						</button>
					</div>
				</form>
			{:else if view === 'add'}
				<form onsubmit={saveMembers} class="space-y-3">
					<input
						bind:value={search}
						disabled={busy}
						placeholder="Cari nama…"
						class="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					/>
					<div class="space-y-0.5">
						{#each candidates as user (user.id)}
							<label class="flex cursor-pointer items-center gap-3 rounded-xl px-2 py-2 transition hover:bg-slate-100/80 dark:hover:bg-slate-800/60">
								<input
									type="checkbox"
									checked={selectedIds.includes(user.id)}
									onchange={() =>
										(selectedIds = selectedIds.includes(user.id)
											? selectedIds.filter((id) => id !== user.id)
											: [...selectedIds, user.id])}
									disabled={busy}
									class="size-4 accent-indigo-500"
								/>
								<span class="min-w-0 flex-1">
									<span class="block truncate text-[13px] font-medium">{user.displayName}</span>
									<span class="block truncate text-[11px] text-slate-400">@{user.username}</span>
								</span>
							</label>
						{:else}
							<p class="px-2 py-6 text-center text-xs text-slate-400">
								{search ? 'Tidak ada akun yang cocok.' : 'Semua akun sudah ada di grup.'}
							</p>
						{/each}
					</div>
					{#if localError || error}
						<p class="text-xs text-rose-500">{localError || error}</p>
					{/if}
					<div class="flex justify-end gap-2">
						<button type="button" onclick={() => (view = 'list')} disabled={busy} class="rounded-lg px-3 py-1.5 text-xs text-slate-500 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800">
							Batal
						</button>
						<button type="submit" disabled={busy || selectedIds.length === 0} class="rounded-lg bg-indigo-500 px-3 py-1.5 text-xs font-semibold text-white disabled:opacity-50">
							{busy ? 'Menambah…' : `Tambah ${selectedIds.length || ''}`.trim()}
						</button>
					</div>
				</form>
			{:else}
				<div class="space-y-0.5">
					{#each conversation.members as member (member.id)}
						<div class="flex items-center gap-3 rounded-xl px-2 py-2">
							<span class="relative shrink-0">
								<span class="grid size-9 place-items-center rounded-full bg-gradient-to-br from-indigo-500 to-violet-500 text-[11px] font-semibold text-white">
									{member.displayName.slice(0, 2).toUpperCase()}
								</span>
								{#if member.online}
									<span class="absolute -bottom-0.5 -right-0.5 size-2.5 rounded-full border-2 border-white bg-emerald-500 dark:border-slate-900"></span>
								{/if}
							</span>
							<span class="min-w-0 flex-1">
								<span class="flex items-center gap-1.5">
									<span class="truncate text-[13px] font-medium">
										{member.displayName}{member.id === meId ? ' (kamu)' : ''}
									</span>
									{#if member.id === conversation.createdBy}
										<span class="shrink-0 rounded-full bg-amber-50 px-1.5 py-0.5 text-[9px] font-semibold text-amber-600 dark:bg-amber-500/10 dark:text-amber-300">
											Pembuat
										</span>
									{/if}
								</span>
								<span class="block truncate text-[11px] text-slate-400">
									{member.online ? 'Online' : `@${member.username}`}
								</span>
							</span>
							{#if member.id !== meId}
								<button
									type="button"
									onclick={() => ask('remove', member.id, member.displayName)}
									disabled={busy}
									class="rounded-lg px-2 py-1 text-[10px] font-medium text-rose-500 transition hover:bg-rose-50 disabled:opacity-50 dark:hover:bg-rose-500/10"
								>
									Keluarkan
								</button>
							{/if}
						</div>
					{/each}
				</div>

				{#if localError || error}
					<p class="mt-3 text-xs text-rose-500">{localError || error}</p>
				{/if}

				<div class="mt-4 grid gap-2">
					<button
						type="button"
						onclick={openRename}
						disabled={busy}
						class="rounded-xl border border-slate-200 px-3 py-2 text-xs font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 disabled:opacity-50 dark:border-slate-700 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
					>
						Ganti nama grup
					</button>
					<button
						type="button"
						onclick={openAdd}
						disabled={busy}
						class="rounded-xl border border-slate-200 px-3 py-2 text-xs font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 disabled:opacity-50 dark:border-slate-700 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
					>
						Tambah anggota
					</button>
					<button
						type="button"
						onclick={() => ask('leave')}
						disabled={busy}
						class="rounded-xl border border-slate-200 px-3 py-2 text-xs font-medium text-rose-500 transition hover:border-rose-200 hover:bg-rose-50 disabled:opacity-50 dark:border-slate-700 dark:hover:border-rose-500/40 dark:hover:bg-rose-500/10"
					>
						Keluar grup
					</button>
					{#if isCreator}
						<button
							type="button"
							onclick={() => ask('delete')}
							disabled={busy}
							class="rounded-xl border border-rose-200 px-3 py-2 text-xs font-semibold text-rose-600 transition hover:bg-rose-50 disabled:opacity-50 dark:border-rose-500/30 dark:text-rose-300 dark:hover:bg-rose-500/10"
						>
							Hapus grup
						</button>
					{/if}
				</div>
				<p class="mt-3 text-[10px] leading-relaxed text-slate-400">
					Semua anggota bisa rename, mengundang, dan mengeluarkan anggota lain. Hanya pembuat grup yang bisa menghapus grup.
				</p>
			{/if}
		</div>
	</div>
</div>

{#if pending && confirmCopy}
	<ConfirmDialog
		title={confirmCopy.title}
		message={confirmCopy.message}
		confirmLabel={confirmCopy.label}
		danger={pending.kind !== 'leave'}
		busy={busy}
		error={localError}
		onConfirm={() => void confirmPending()}
		onCancel={() => (pending = null)}
	/>
{/if}
