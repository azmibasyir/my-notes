<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { t } from '#lib/i18n.svelte';
	import { goto } from '$app/navigation';
	import * as api from '#lib/api';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import type { AiAgent } from '#lib/types';

	let agents = $state<AiAgent[]>([]);
	let loading = $state(true);
	let bootError = $state('');
	let notice = $state('');

	let modalOpen = $state(false);
	let editing = $state<AiAgent | null>(null);
	let saving = $state(false);
	let formError = $state('');
	let nameInput: HTMLInputElement | undefined = $state();

	let name = $state('');
	let description = $state('');
	let instructions = $state('');
	let enabled = $state(true);

	let deleteTarget = $state<AiAgent | null>(null);
	let deleting = $state(false);
	let deleteError = $state('');
	let startingId = $state('');

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		bootError = '';
		try {
			agents = await api.listAiAgents();
		} catch (err) {
			bootError = errorMessage(err, 'Gagal memuat agen.');
		} finally {
			loading = false;
		}
	}

	function errorMessage(err: unknown, fallback: string): string {
		if (err instanceof api.UnauthorizedError) {
			const next = window.location.pathname + window.location.search;
			void goto(`/login?next=${encodeURIComponent(next)}`, { replace: true });
			return '';
		}
		return err instanceof Error ? err.message : fallback;
	}

	async function openCreate() {
		editing = null;
		name = '';
		description = '';
		instructions = '';
		enabled = true;
		formError = '';
		modalOpen = true;
		await tick();
		nameInput?.focus();
	}

	async function openEdit(agent: AiAgent) {
		editing = agent;
		name = agent.name;
		description = agent.description;
		instructions = agent.instructions;
		enabled = agent.enabled;
		formError = '';
		modalOpen = true;
		await tick();
		nameInput?.focus();
	}

	function closeModal() {
		if (saving) return;
		modalOpen = false;
		editing = null;
		formError = '';
	}

	async function save() {
		if (saving) return;
		formError = '';
		const trimmedName = name.trim();
		const trimmedInstructions = instructions.trim();
		if (!trimmedName) {
			formError = 'Nama agen wajib diisi.';
			return;
		}
		if (!trimmedInstructions) {
			formError = 'Instruksi agen wajib diisi.';
			return;
		}

		saving = true;
		try {
			if (editing) {
				await api.updateAiAgent(editing.id, {
					name: trimmedName,
					description: description.trim(),
					instructions: trimmedInstructions,
					enabled
				});
				notice = `Agen “${trimmedName}” diperbarui.`;
			} else {
				await api.createAiAgent({
					name: trimmedName,
					description: description.trim(),
					instructions: trimmedInstructions
				});
				notice = `Agen “${trimmedName}” dibuat.`;
			}
			modalOpen = false;
			editing = null;
			await load();
		} catch (err) {
			formError = errorMessage(err, 'Gagal menyimpan agen.');
		} finally {
			saving = false;
		}
	}

	function askArchive(agent: AiAgent) {
		deleteError = '';
		notice = '';
		deleteTarget = agent;
	}

	async function confirmArchive() {
		if (!deleteTarget || deleting) return;
		deleting = true;
		deleteError = '';
		try {
			await api.deleteAiAgent(deleteTarget.id);
			notice = `Agen “${deleteTarget.name}” diarsipkan.`;
			deleteTarget = null;
			await load();
		} catch (err) {
			deleteError = errorMessage(err, 'Gagal mengarsipkan agen.');
		} finally {
			deleting = false;
		}
	}

	async function startChat(agent: AiAgent) {
		if (startingId) return;
		startingId = agent.id;
		notice = '';
		try {
			const conversation = await api.createAiConversation('', agent.id);
			await goto(`/ai?conversation=${encodeURIComponent(conversation.id)}`);
		} catch (err) {
			notice = errorMessage(err, 'Gagal memulai percakapan.');
		} finally {
			startingId = '';
		}
	}

	function handleKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && modalOpen && !saving) closeModal();
	}
</script>

<svelte:window onkeydown={handleKeydown} />

<svelte:head>
	<title>{t('aiAgentsTitle')} — My Notes</title>
	<meta name="robots" content="noindex,nofollow" />
</svelte:head>

<div class="min-h-dvh bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
	<header
		class="sticky top-0 z-20 border-b border-slate-200/70 bg-slate-50/85 backdrop-blur-md dark:border-slate-800/80 dark:bg-slate-950/80"
		style="padding-top: env(safe-area-inset-top);"
	>
		<div class="mx-auto flex max-w-4xl items-center gap-3 px-4 py-3 sm:px-6">
			<a
				href="/ai"
				class="grid size-10 shrink-0 place-items-center rounded-xl border border-slate-200/80 bg-white/90 text-slate-500 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-400 dark:hover:text-slate-100"
				aria-label={t('aiBackAssistant')}
				title="Kembali ke asisten"
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-4.5"
					aria-hidden="true"
				>
					<path d="M19 12H5M12 19l-7-7 7-7" />
				</svg>
			</a>
			<div class="min-w-0 flex-1">
				<h1 class="truncate text-base font-semibold tracking-tight">{t('aiAgentsHeading')}</h1>
				<p class="truncate text-xs text-slate-500 dark:text-slate-400">
					Preset instruksi untuk percakapan asisten
				</p>
			</div>
			<a
				href="/ai/reminders"
				class="hidden rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 sm:block dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300"
			>
				Pengingat
			</a>
			<button
				type="button"
				onclick={openCreate}
				class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 active:scale-[0.99]"
			>
				Agen baru
			</button>
		</div>
	</header>

	<main class="mx-auto w-full max-w-4xl px-4 pb-16 pt-5 sm:px-6">
		{#if notice}
			<p
				class="mb-4 rounded-2xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/10 dark:text-emerald-300"
				role="status"
			>
				{notice}
			</p>
		{/if}

		{#if loading}
			<p class="py-16 text-center text-sm text-slate-500 dark:text-slate-400">{t('loading')}</p>
		{:else if bootError}
			<p
				class="rounded-2xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300"
				role="alert"
			>
				{bootError}
			</p>
		{:else if agents.length === 0}
			<div class="rounded-3xl border border-dashed border-slate-300 p-10 text-center dark:border-slate-700">
				<p class="text-sm font-medium">{t('aiNoAgents')}</p>
				<p class="mx-auto mt-1 max-w-sm text-sm text-slate-500 dark:text-slate-400">
					Buat preset seperti “Jawaban formal” atau “Tutor sabar”, lalu mulai percakapan
					khusus dari agen itu.
				</p>
			</div>
		{:else}
			<ul class="grid gap-3 sm:grid-cols-2">
				{#each agents as agent (agent.id)}
					<li
						class="flex flex-col rounded-3xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-slate-800 dark:bg-slate-900"
					>
						<div class="flex items-start justify-between gap-3">
							<div class="min-w-0">
								<h2 class="truncate text-sm font-semibold">{agent.name}</h2>
								{#if agent.description}
									<p class="mt-0.5 line-clamp-2 text-xs text-slate-500 dark:text-slate-400">
										{agent.description}
									</p>
								{/if}
							</div>
							{#if !agent.enabled}
								<span
									class="shrink-0 rounded-full bg-slate-100 px-2 py-0.5 text-[11px] font-medium text-slate-500 dark:bg-slate-800 dark:text-slate-400"
								>
									Nonaktif
								</span>
							{/if}
						</div>
						<p
							class="mt-3 line-clamp-3 whitespace-pre-wrap text-xs leading-relaxed text-slate-600 dark:text-slate-300"
						>
							{agent.instructions}
						</p>
						<div class="mt-4 flex flex-wrap items-center gap-2 border-t border-slate-100 pt-3 dark:border-slate-800">
							<button
								type="button"
								onclick={() => startChat(agent)}
								disabled={!agent.enabled || startingId === agent.id}
								class="rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-indigo-500 disabled:cursor-not-allowed disabled:opacity-50"
							>
								{startingId === agent.id ? 'Membuka…' : 'Mulai chat'}
							</button>
							<a
								href={`/ai/agents/${encodeURIComponent(agent.id)}`}
								class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 transition hover:text-slate-900 dark:border-slate-700 dark:text-slate-300"
							>
								Detail
							</a>
							<button
								type="button"
								onclick={() => openEdit(agent)}
								class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 transition hover:text-slate-900 dark:border-slate-700 dark:text-slate-300"
							>
								Ubah
							</button>
							<button
								type="button"
								onclick={() => askArchive(agent)}
								class="ml-auto rounded-lg px-2 py-1.5 text-xs font-medium text-rose-600 transition hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-500/10"
							>
								Arsipkan
							</button>
						</div>
					</li>
				{/each}
			</ul>
		{/if}
	</main>
</div>

{#if modalOpen}
	<button
		type="button"
		class="fixed inset-0 z-[60] cursor-default bg-slate-950/60 backdrop-blur-sm"
		aria-label={t('closeDialog')}
		onclick={closeModal}
	></button>
	<div class="pointer-events-none fixed inset-0 z-[61] grid place-items-center overflow-y-auto p-4">
		<div
			class="pointer-events-auto my-8 w-full max-w-lg rounded-3xl border border-slate-200/80 bg-white p-5 shadow-2xl dark:border-slate-800 dark:bg-slate-900"
			role="dialog"
			aria-modal="true"
			aria-labelledby="agent-dialog-title"
		>
			<h2 id="agent-dialog-title" class="text-base font-semibold">
				{editing ? 'Ubah agen' : 'Agen baru'}
			</h2>
			<p class="mt-1 text-xs text-slate-500 dark:text-slate-400">
				Instruksi ini ditambahkan ke percakapan yang dimulai dari agen ini.
			</p>

			<form class="mt-4 space-y-4" onsubmit={(event) => {
				event.preventDefault();
				void save();
			}}>
				<div>
					<label for="agent-name" class="text-xs font-medium text-slate-600 dark:text-slate-300">
						Nama
					</label>
					<input
						id="agent-name"
						bind:this={nameInput}
						bind:value={name}
						maxlength="40"
						required
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-400 focus:ring-2 focus:ring-indigo-500/20 dark:border-slate-700 dark:bg-slate-950"
						placeholder="Contoh: Jawaban formal"
					/>
				</div>
				<div>
					<label
						for="agent-description"
						class="text-xs font-medium text-slate-600 dark:text-slate-300"
					>
						Deskripsi singkat (opsional)
					</label>
					<input
						id="agent-description"
						bind:value={description}
						maxlength="200"
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-400 focus:ring-2 focus:ring-indigo-500/20 dark:border-slate-700 dark:bg-slate-950"
					/>
				</div>
				<div>
					<label
						for="agent-instructions"
						class="text-xs font-medium text-slate-600 dark:text-slate-300"
					>
						Instruksi
					</label>
					<textarea
						id="agent-instructions"
						bind:value={instructions}
						rows="5"
						maxlength="8000"
						required
						class="mt-1 w-full resize-y rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-400 focus:ring-2 focus:ring-indigo-500/20 dark:border-slate-700 dark:bg-slate-950"
						placeholder="Contoh: Selalu jawab dengan bahasa Indonesia formal dan ringkas."
					></textarea>
				</div>
				{#if editing}
					<label class="flex items-center gap-2 text-sm text-slate-600 dark:text-slate-300">
						<input
							type="checkbox"
							bind:checked={enabled}
							class="size-4 rounded border-slate-300 text-indigo-600"
						/>
						Aktif dan bisa dipilih untuk percakapan baru
					</label>
				{/if}

				{#if formError}
					<p class="text-sm text-rose-600 dark:text-rose-300" role="alert">{formError}</p>
				{/if}

				<div class="flex justify-end gap-2">
					<button
						type="button"
						onclick={closeModal}
						disabled={saving}
						class="rounded-xl border border-slate-200 px-4 py-2 text-sm font-medium text-slate-600 transition hover:text-slate-900 disabled:opacity-50 dark:border-slate-700 dark:text-slate-300"
					>
						Batal
					</button>
					<button
						type="submit"
						disabled={saving}
						class="rounded-xl bg-indigo-600 px-4 py-2 text-sm font-semibold text-white transition hover:bg-indigo-500 disabled:opacity-60"
					>
						{saving ? 'Menyimpan…' : 'Simpan'}
					</button>
				</div>
			</form>
		</div>
	</div>
{/if}

{#if deleteTarget}
	<ConfirmDialog
		title="Arsipkan agen?"
		message={`“${deleteTarget.name}” tidak akan muncul lagi. Percakapan dan pengingat yang memakainya beralih ke asisten utama.`}
		confirmLabel="Arsipkan"
		danger
		busy={deleting}
		error={deleteError}
		onConfirm={confirmArchive}
		onCancel={() => {
			if (!deleting) deleteTarget = null;
		}}
	/>
{/if}
