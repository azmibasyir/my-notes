<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { t } from '#lib/i18n.svelte';
	import { colorOptions } from '#lib/colors';
	import type { Note, NoteColor, NotePatch } from '#lib/types';

	let {
		note,
		onSave,
		onClose,
		onDelete
	}: {
		note: Note | null;
		onSave: (patch: NotePatch) => Promise<Note>;
		onClose: () => void;
		onDelete: (id: string | null) => Promise<void>;
	} = $props();

	// The editor is mounted once per open note, so the initial values are the
	// intended starting point; local state owns the draft afterwards.
	const initial = untrack(() => note);

	let id = $state<string | null>(initial?.id ?? null);
	let title = $state(initial?.title === 'Tanpa judul' ? '' : (initial?.title ?? ''));
	let content = $state(initial?.content ?? '');
	let color = $state<NoteColor>(initial?.color ?? 'default');
	let tags = $state<string[]>(initial?.tags ?? []);
	let pinned = $state(initial?.pinned ?? false);
	let archived = $state(initial?.archived ?? false);

	let tagDraft = $state('');
	let status = $state<'idle' | 'saving' | 'saved' | 'error'>('idle');
	let errorMessage = $state('');
	let confirmDelete = $state(false);

	let dirty = $state(false);
	let saveTimer: ReturnType<typeof setTimeout> | undefined;
	let savedTimer: ReturnType<typeof setTimeout> | undefined;
	let confirmTimer: ReturnType<typeof setTimeout> | undefined;
	let titleInput: HTMLInputElement | undefined;

	const statusLabel = $derived(
		status === 'saving'
			? 'Menyimpan…'
			: status === 'saved'
				? 'Tersimpan'
				: status === 'error'
					? 'Gagal menyimpan'
					: id
						? ''
						: 'Catatan baru'
	);

	onMount(() => {
		// Avoid popping the mobile keyboard for brand new notes.
		if (!note && window.matchMedia('(min-width: 640px)').matches) {
			titleInput?.focus();
		}

		return () => {
			clearTimeout(saveTimer);
			clearTimeout(savedTimer);
			clearTimeout(confirmTimer);
		};
	});

	function scheduleSave() {
		dirty = true;
		if (status === 'error') status = 'idle';
		clearTimeout(saveTimer);
		saveTimer = setTimeout(persist, 700);
	}

	async function persist() {
		if (!dirty) return;

		// Never create an empty note by simply opening and closing the editor.
		if (!id && !title.trim() && !content.trim() && tags.length === 0) {
			dirty = false;
			return;
		}

		dirty = false;
		status = 'saving';
		try {
			const saved = await onSave({
				title,
				content,
				color,
				tags: [...tags],
				pinned,
				archived
			});
			id = saved.id;
			status = 'saved';
			clearTimeout(savedTimer);
			savedTimer = setTimeout(() => {
				if (status === 'saved') status = 'idle';
			}, 1600);
		} catch (error) {
			dirty = true;
			status = 'error';
			errorMessage = error instanceof Error ? error.message : 'Gagal menyimpan catatan.';
		}
	}

	async function close() {
		clearTimeout(saveTimer);
		if (dirty) {
			await persist();
			if (status === 'error') return;
		}
		onClose();
	}

	async function handleDelete() {
		if (!confirmDelete) {
			confirmDelete = true;
			clearTimeout(confirmTimer);
			confirmTimer = setTimeout(() => (confirmDelete = false), 3000);
			return;
		}

		clearTimeout(saveTimer);
		try {
			await onDelete(id);
		} catch (error) {
			status = 'error';
			errorMessage = error instanceof Error ? error.message : 'Gagal menghapus catatan.';
		}
	}

	function togglePin() {
		pinned = !pinned;
		scheduleSave();
	}

	function toggleArchive() {
		archived = !archived;
		scheduleSave();
	}

	function pickColor(next: NoteColor) {
		color = next;
		scheduleSave();
	}

	function commitTag() {
		const value = tagDraft.trim().replace(/^#/, '').toLowerCase().slice(0, 24);
		tagDraft = '';
		if (!value || tags.includes(value) || tags.length >= 8) return;
		tags = [...tags, value];
		scheduleSave();
	}

	function removeTag(tag: string) {
		tags = tags.filter((item) => item !== tag);
		scheduleSave();
	}

	function handleTagKeydown(event: KeyboardEvent) {
		if (event.key === 'Enter' || event.key === ',') {
			event.preventDefault();
			commitTag();
		} else if (event.key === 'Backspace' && !tagDraft && tags.length > 0) {
			removeTag(tags[tags.length - 1]);
		}
	}

	function handleKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape') {
			event.preventDefault();
			void close();
		} else if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
			event.preventDefault();
			void close();
		}
	}
</script>

<svelte:window onkeydown={handleKeydown} />

<div class="fixed inset-0 z-50 flex sm:items-center sm:justify-center sm:p-6">
	<button
		type="button"
		class="absolute inset-0 cursor-default bg-slate-900/40 backdrop-blur-sm"
		aria-label={t('noteCloseEditor')}
		onclick={close}
	></button>

	<div
		class="relative flex h-dvh w-full flex-col overflow-hidden bg-white text-slate-900 shadow-2xl dark:bg-slate-900 dark:text-slate-100 sm:h-auto sm:max-h-[88dvh] sm:max-w-2xl sm:rounded-3xl sm:border sm:border-slate-200 dark:sm:border-slate-800"
	>
		<header
			class="flex items-center justify-between gap-2 border-b border-slate-200/80 px-3 py-2.5 dark:border-slate-800 sm:px-4"
		>
			<button
				type="button"
				onclick={close}
				class="flex items-center gap-1 rounded-xl px-2 py-1.5 text-sm font-medium text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-4"
					aria-hidden="true"
				>
					<path d="m12 19-7-7 7-7" />
					<path d="M19 12H5" />
				</svg>
				<span class="hidden sm:inline">{t('invoiceFormBack')}</span>
			</button>

			<span
				class="text-[11px] font-medium {status === 'error'
					? 'text-rose-500'
					: status === 'saving'
						? 'text-amber-500'
						: 'text-slate-400 dark:text-slate-500'}"
				aria-live="polite"
			>
				{statusLabel}
			</span>

			<div class="flex items-center gap-0.5">
				<button
					type="button"
					onclick={togglePin}
					class="grid size-9 place-items-center rounded-lg transition {pinned
						? 'bg-indigo-50 text-indigo-600 dark:bg-indigo-500/15 dark:text-indigo-300'
						: 'text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200'}"
					aria-label={pinned ? t('noteUnpin') : t('notePin')}
					aria-pressed={pinned}
				>
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill={pinned ? 'currentColor' : 'none'}
						stroke="currentColor"
						stroke-width="1.9"
						stroke-linecap="round"
						stroke-linejoin="round"
						class="size-4"
						aria-hidden="true"
					>
						<path d="M12 17v5" />
						<path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z" />
					</svg>
				</button>

				<button
					type="button"
					onclick={toggleArchive}
					class="grid size-9 place-items-center rounded-lg transition {archived
						? 'bg-amber-50 text-amber-600 dark:bg-amber-500/15 dark:text-amber-300'
						: 'text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200'}"
					aria-label={archived ? t('noteUnarchive') : t('noteArchive')}
					aria-pressed={archived}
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
						<rect width="20" height="5" x="2" y="3" rx="1" />
						<path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8" />
						<path d="M10 12h4" />
					</svg>
				</button>

				<button
					type="button"
					onclick={handleDelete}
					class={confirmDelete
						? 'rounded-lg bg-rose-50 px-2.5 py-1.5 text-[11px] font-semibold text-rose-600 dark:bg-rose-500/15 dark:text-rose-300'
						: 'grid size-9 place-items-center rounded-lg text-slate-400 transition hover:bg-rose-50 hover:text-rose-600 dark:hover:bg-rose-500/10 dark:hover:text-rose-400'}
					aria-label={t('noteDelete')}
				>
					{#if confirmDelete}
						Hapus?
					{:else}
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
							<path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" />
							<path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
						</svg>
					{/if}
				</button>
			</div>
		</header>

		{#if status === 'error'}
			<p class="bg-rose-50 px-4 py-2 text-xs font-medium text-rose-600 dark:bg-rose-950/40 dark:text-rose-300">
				{errorMessage}
			</p>
		{/if}

		<div class="flex flex-1 flex-col overflow-y-auto px-5 pb-4 sm:px-7">
			<input
				bind:this={titleInput}
				bind:value={title}
				oninput={scheduleSave}
				placeholder={t('noteTitle')}
				aria-label={t('noteTitle')}
				class="w-full border-0 bg-transparent px-0 pt-4 text-2xl font-bold tracking-tight outline-none placeholder:text-slate-300 dark:placeholder:text-slate-600 sm:text-[26px]"
			/>

			<textarea
				bind:value={content}
				oninput={scheduleSave}
				placeholder={t('noteBodyPlaceholder')}
				aria-label={t('noteBody')}
				class="min-h-[30dvh] w-full flex-1 resize-none border-0 bg-transparent px-0 py-2 text-[15px] leading-relaxed outline-none placeholder:text-slate-400 dark:placeholder:text-slate-600 sm:min-h-64"
			></textarea>

			<div class="flex flex-wrap items-center gap-1.5 border-t border-slate-100 pt-3 dark:border-slate-800">
				{#each tags as tag (tag)}
					<span
						class="inline-flex items-center gap-1 rounded-full bg-indigo-50 py-1 pl-2.5 pr-1 text-xs font-medium text-indigo-700 dark:bg-indigo-500/10 dark:text-indigo-300"
					>
						#{tag}
						<button
							type="button"
							onclick={() => removeTag(tag)}
							class="grid size-4 place-items-center rounded-full text-indigo-400 transition hover:bg-indigo-100 hover:text-indigo-700 dark:hover:bg-indigo-500/20"
							aria-label={`Hapus label ${tag}`}
						>
							<svg
								xmlns="http://www.w3.org/2000/svg"
								viewBox="0 0 24 24"
								fill="none"
								stroke="currentColor"
								stroke-width="2.4"
								stroke-linecap="round"
								class="size-2.5"
								aria-hidden="true"
							>
								<path d="M18 6 6 18M6 6l12 12" />
							</svg>
						</button>
					</span>
				{/each}

				<input
					bind:value={tagDraft}
					onkeydown={handleTagKeydown}
					onblur={commitTag}
					placeholder={tags.length > 0 ? t('noteAddTag') + '…' : t('noteAddTagHint')}
					aria-label={t('noteAddTag')}
					class="min-w-28 flex-1 bg-transparent py-1 text-xs outline-none placeholder:text-slate-400"
				/>
			</div>
		</div>

		<footer
			class="flex items-center gap-3 border-t border-slate-200/80 px-4 py-3 dark:border-slate-800 sm:px-7"
			style="padding-bottom: max(0.75rem, env(safe-area-inset-bottom));"
		>
			<div class="flex items-center gap-2">
				{#each colorOptions as option (option.value)}
					<button
						type="button"
						onclick={() => pickColor(option.value)}
						class="grid size-6 place-items-center rounded-full ring-offset-2 transition hover:scale-110 ring-offset-white dark:ring-offset-slate-900 {color ===
						option.value
							? 'ring-2 ring-indigo-400'
							: ''}"
						style="background-color: {option.swatch}"
						aria-label={`Warna ${option.label}`}
						aria-pressed={color === option.value}
					>
						{#if color === option.value}
							<svg
								xmlns="http://www.w3.org/2000/svg"
								viewBox="0 0 24 24"
								fill="none"
								stroke="currentColor"
								stroke-width="3"
								stroke-linecap="round"
								stroke-linejoin="round"
								class="size-3 text-slate-900/70"
								aria-hidden="true"
							>
								<path d="M20 6 9 17l-5-5" />
							</svg>
						{/if}
					</button>
				{/each}
			</div>

			<span class="ml-auto text-[11px] tabular-nums text-slate-400 dark:text-slate-500">
				{content.length.toLocaleString('id-ID')} karakter
			</span>
		</footer>
	</div>
</div>
