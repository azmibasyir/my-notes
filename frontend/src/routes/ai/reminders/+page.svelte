<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { t } from '#lib/i18n.svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import {
		formatDateTime,
		fromDateTimeLocal,
		isSameLocalDay,
		recurrenceLabel,
		toDateTimeLocal
	} from '#lib/ai-format';
	import type { AiAgent, AiReminder, AiReminderRecurrence } from '#lib/types';

	const recurrenceOptions: { value: AiReminderRecurrence; label: string }[] = [
		{ value: 'none', label: 'Sekali' },
		{ value: 'daily', label: 'Harian' },
		{ value: 'weekly', label: 'Mingguan' },
		{ value: 'monthly', label: 'Bulanan' }
	];

	let reminders = $state<AiReminder[]>([]);
	let agents = $state<AiAgent[]>([]);
	let loading = $state(true);
	let bootError = $state('');
	let notice = $state('');
	let agentFilter = $state(page.url.searchParams.get('agent') ?? '');

	let modalOpen = $state(false);
	let editing = $state<AiReminder | null>(null);
	let saving = $state(false);
	let formError = $state('');
	let titleInput: HTMLInputElement | undefined = $state();

	let title = $state('');
	let notes = $state('');
	let dueLocal = $state('');
	let recurrence = $state<AiReminderRecurrence>('none');
	let formAgentId = $state('');

	let deleteTarget = $state<AiReminder | null>(null);
	let deleting = $state(false);
	let deleteError = $state('');
	let actingId = $state('');

	let nowMs = $state(Date.now());

	const active = $derived(
		reminders.filter(
			(reminder) =>
				reminder.status === 'active' &&
				!(reminder.recurrence === 'none' && reminder.acknowledgedAt)
		)
	);
	const overdue = $derived(active.filter((reminder) => Date.parse(reminder.dueAt) < nowMs));
	const today = $derived(
		active.filter((reminder) => {
			const due = Date.parse(reminder.dueAt);
			return due >= nowMs && isSameLocalDay(new Date(due), new Date(nowMs));
		})
	);
	const upcoming = $derived(
		active.filter((reminder) => {
			const due = Date.parse(reminder.dueAt);
			return due >= nowMs && !isSameLocalDay(new Date(due), new Date(nowMs));
		})
	);
	const finished = $derived(
		reminders.filter(
			(reminder) =>
				reminder.status !== 'active' ||
				(reminder.recurrence === 'none' && reminder.acknowledgedAt)
		)
	);

	onMount(() => {
		void load();
		const timer = setInterval(() => {
			nowMs = Date.now();
		}, 30_000);
		return () => clearInterval(timer);
	});

	async function load() {
		loading = true;
		bootError = '';
		try {
			const [loadedReminders, loadedAgents] = await Promise.all([
				api.listAiReminders(agentFilter ? { agentId: agentFilter } : {}),
				api.listAiAgents().catch(() => [])
			]);
			reminders = loadedReminders;
			agents = loadedAgents;
		} catch (err) {
			bootError = errorMessage(err, 'Gagal memuat pengingat.');
		} finally {
			loading = false;
		}
	}

	function statusLabel(reminder: AiReminder): string {
		if (reminder.status === 'done') return 'Selesai';
		if (reminder.status === 'dismissed') return 'Dihapus';
		return 'Dibaca';
	}

	function errorMessage(err: unknown, fallback: string): string {
		if (err instanceof api.UnauthorizedError) {
			const next = window.location.pathname + window.location.search;
			void goto(`/login?next=${encodeURIComponent(next)}`, { replace: true });
			return '';
		}
		return err instanceof Error ? err.message : fallback;
	}

	async function changeFilter(value: string) {
		agentFilter = value;
		const query = value ? `?agent=${encodeURIComponent(value)}` : '';
		await goto(`/ai/reminders${query}`, { replace: true, shallow: true });
		await load();
	}

	async function openCreate() {
		editing = null;
		title = '';
		notes = '';
		dueLocal = toDateTimeLocal(new Date(Date.now() + 60 * 60 * 1000).toISOString());
		recurrence = 'none';
		formAgentId = agentFilter;
		formError = '';
		modalOpen = true;
		await tick();
		titleInput?.focus();
	}

	async function openEdit(reminder: AiReminder) {
		editing = reminder;
		title = reminder.title;
		notes = reminder.notes;
		dueLocal = toDateTimeLocal(reminder.dueAt);
		recurrence = reminder.recurrence;
		formAgentId = reminder.agentId ?? '';
		formError = '';
		modalOpen = true;
		await tick();
		titleInput?.focus();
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
		const trimmedTitle = title.trim();
		if (!trimmedTitle) {
			formError = 'Judul pengingat wajib diisi.';
			return;
		}
		const dueAt = fromDateTimeLocal(dueLocal);
		if (!dueAt) {
			formError = 'Waktu pengingat tidak valid.';
			return;
		}

		saving = true;
		try {
			if (editing) {
				await api.updateAiReminder(editing.id, {
					title: trimmedTitle,
					notes: notes.trim(),
					dueAt,
					recurrence
				});
				notice = `Pengingat “${trimmedTitle}” diperbarui.`;
			} else {
				await api.createAiReminder({
					title: trimmedTitle,
					notes: notes.trim(),
					dueAt,
					recurrence,
					agentId: formAgentId || null
				});
				notice = `Pengingat “${trimmedTitle}” dibuat.`;
			}
			modalOpen = false;
			editing = null;
			await load();
		} catch (err) {
			formError = errorMessage(err, 'Gagal menyimpan pengingat.');
		} finally {
			saving = false;
		}
	}

	async function acknowledge(reminder: AiReminder) {
		if (actingId) return;
		actingId = reminder.id;
		notice = '';
		try {
			await api.ackAiReminder(reminder.id);
			notice =
				reminder.recurrence === 'none'
					? `Pengingat “${reminder.title}” ditandai sudah dibaca.`
					: `Pengingat “${reminder.title}” dijadwalkan ke kemunculan berikutnya.`;
			await load();
		} catch (err) {
			notice = errorMessage(err, 'Gagal menandai pengingat.');
		} finally {
			actingId = '';
		}
	}

	async function complete(reminder: AiReminder) {
		if (actingId) return;
		actingId = reminder.id;
		notice = '';
		try {
			await api.completeAiReminder(reminder.id);
			notice = `Pengingat “${reminder.title}” selesai.`;
			await load();
		} catch (err) {
			notice = errorMessage(err, 'Gagal menyelesaikan pengingat.');
		} finally {
			actingId = '';
		}
	}

	function askDelete(reminder: AiReminder) {
		deleteError = '';
		notice = '';
		deleteTarget = reminder;
	}

	async function confirmDelete() {
		if (!deleteTarget || deleting) return;
		deleting = true;
		deleteError = '';
		try {
			await api.deleteAiReminder(deleteTarget.id);
			notice = `Pengingat “${deleteTarget.title}” dihapus.`;
			deleteTarget = null;
			await load();
		} catch (err) {
			deleteError = errorMessage(err, 'Gagal menghapus pengingat.');
		} finally {
			deleting = false;
		}
	}

	function handleKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && modalOpen && !saving) closeModal();
	}
</script>

<svelte:window onkeydown={handleKeydown} />

<svelte:head>
	<title>{t('aiRemindersTitle')} — My Notes</title>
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
				<h1 class="truncate text-base font-semibold tracking-tight">{t('aiRemindersTitle')}</h1>
				<p class="truncate text-xs text-slate-500 dark:text-slate-400">
					Muncul saat kamu membuka asisten
				</p>
			</div>
			<a
				href="/ai/agents"
				class="hidden rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 sm:block dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300"
			>
				Agen
			</a>
			<button
				type="button"
				onclick={openCreate}
				class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 active:scale-[0.99]"
			>
				Pengingat baru
			</button>
		</div>
	</header>

	<main class="mx-auto w-full max-w-4xl px-4 pb-16 pt-5 sm:px-6">
		<div class="mb-4 flex flex-wrap items-center gap-2">
			<label for="agent-filter" class="text-xs font-medium text-slate-500 dark:text-slate-400">
				Filter agen
			</label>
			<select
				id="agent-filter"
				value={agentFilter}
				onchange={(event) => void changeFilter(event.currentTarget.value)}
				class="rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
			>
				<option value="">{t('aiAllAgents')}</option>
				{#each agents as agent (agent.id)}
					<option value={agent.id}>{agent.name}</option>
				{/each}
			</select>
		</div>

		{#if notice}
			<p
				class="mb-4 rounded-2xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/10 dark:text-emerald-300"
				role="status"
			>
				{notice}
			</p>
		{/if}

		{#if loading}
			<p class="py-16 text-center text-sm text-slate-500 dark:text-slate-400">
				Memuat pengingat…
			</p>
		{:else if bootError}
			<p
				class="rounded-2xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300"
				role="alert"
			>
				{bootError}
			</p>
		{:else}
			{#each [
				{ key: 'overdue', title: 'Lewat waktu', items: overdue },
				{ key: 'today', title: 'Hari ini', items: today },
				{ key: 'upcoming', title: 'Berikutnya', items: upcoming },
				{ key: 'finished', title: 'Selesai', items: finished }
			] as group (group.key)}
				{#if group.key !== 'finished' || group.items.length > 0}
					<section class="mb-6">
						<h2 class="mb-2 flex items-center gap-2 text-xs font-semibold uppercase tracking-wide text-slate-400">
							{group.title}
							<span class="rounded-full bg-slate-100 px-2 py-0.5 text-[11px] font-medium text-slate-500 dark:bg-slate-800 dark:text-slate-400">
								{group.items.length}
							</span>
						</h2>
						{#if group.items.length === 0}
							<p class="rounded-2xl border border-dashed border-slate-200 px-4 py-5 text-center text-xs text-slate-400 dark:border-slate-800">
								Tidak ada pengingat.
							</p>
						{:else}
							<ul class="space-y-2">
								{#each group.items as reminder (reminder.id)}
									<li
										class="rounded-2xl border border-slate-200/80 bg-white px-4 py-3 shadow-sm dark:border-slate-800 dark:bg-slate-900"
									>
										<div class="flex flex-wrap items-start justify-between gap-2">
											<div class="min-w-0">
												<p class="text-sm font-medium">{reminder.title}</p>
												<p class="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
													{formatDateTime(reminder.dueAt)}
													{#if reminder.recurrence !== 'none'}
														· {recurrenceLabel(reminder.recurrence)}
													{/if}
													{#if reminder.agentName}
														· {reminder.agentName}
													{/if}
												</p>
												{#if reminder.notes}
													<p class="mt-1 whitespace-pre-wrap text-xs text-slate-600 dark:text-slate-300">
														{reminder.notes}
													</p>
												{/if}
											</div>
											{#if reminder.status !== 'active' || (reminder.recurrence === 'none' && reminder.acknowledgedAt)}
												<span class="rounded-full bg-slate-100 px-2 py-0.5 text-[11px] text-slate-500 dark:bg-slate-800 dark:text-slate-400">
													{statusLabel(reminder)}
												</span>
											{/if}
										</div>
										{#if reminder.status === 'active' && !(reminder.recurrence === 'none' && reminder.acknowledgedAt)}
											<div class="mt-3 flex flex-wrap gap-2 border-t border-slate-100 pt-2 dark:border-slate-800">
												{#if Date.parse(reminder.dueAt) <= nowMs}
													<button
														type="button"
														onclick={() => acknowledge(reminder)}
														disabled={actingId === reminder.id}
														class="rounded-lg bg-amber-500 px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-amber-400 disabled:opacity-60"
													>
														{reminder.recurrence === 'none' ? 'Tandai dibaca' : 'Tunda ke berikutnya'}
													</button>
												{/if}
												<button
													type="button"
													onclick={() => complete(reminder)}
													disabled={actingId === reminder.id}
													class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 transition hover:text-slate-900 disabled:opacity-60 dark:border-slate-700 dark:text-slate-300"
												>
													Selesai
												</button>
												<button
													type="button"
													onclick={() => openEdit(reminder)}
													class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 transition hover:text-slate-900 dark:border-slate-700 dark:text-slate-300"
												>
													Ubah
												</button>
												<button
													type="button"
													onclick={() => askDelete(reminder)}
													class="ml-auto rounded-lg px-2 py-1.5 text-xs font-medium text-rose-600 transition hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-500/10"
												>
													Hapus
												</button>
											</div>
										{:else}
											<button
												type="button"
												onclick={() => askDelete(reminder)}
												class="mt-2 rounded-lg px-2 py-1 text-xs font-medium text-rose-600 transition hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-500/10"
											>
												Hapus
											</button>
										{/if}
									</li>
								{/each}
							</ul>
						{/if}
					</section>
				{/if}
			{/each}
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
			aria-labelledby="reminder-dialog-title"
		>
			<h2 id="reminder-dialog-title" class="text-base font-semibold">
				{editing ? 'Ubah pengingat' : 'Pengingat baru'}
			</h2>
			<p class="mt-1 text-xs text-slate-500 dark:text-slate-400">
				Pengingat tampil sebagai banner saat kamu membuka asisten; tidak ada notifikasi push.
			</p>

			<form
				class="mt-4 space-y-4"
				onsubmit={(event) => {
					event.preventDefault();
					void save();
				}}
			>
				<div>
					<label for="reminder-title" class="text-xs font-medium text-slate-600 dark:text-slate-300">
						Judul
					</label>
					<input
						id="reminder-title"
						bind:this={titleInput}
						bind:value={title}
						maxlength="120"
						required
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-400 focus:ring-2 focus:ring-indigo-500/20 dark:border-slate-700 dark:bg-slate-950"
						placeholder="Contoh: Bayar listrik"
					/>
				</div>
				<div>
					<label for="reminder-due" class="text-xs font-medium text-slate-600 dark:text-slate-300">
						Waktu
					</label>
					<input
						id="reminder-due"
						type="datetime-local"
						bind:value={dueLocal}
						required
						class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-400 focus:ring-2 focus:ring-indigo-500/20 dark:border-slate-700 dark:bg-slate-950"
					/>
				</div>
				<div class="grid gap-4 sm:grid-cols-2">
					<div>
						<label
							for="reminder-recurrence"
							class="text-xs font-medium text-slate-600 dark:text-slate-300"
						>
							Ulangi
						</label>
						<select
							id="reminder-recurrence"
							bind:value={recurrence}
							class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
						>
							{#each recurrenceOptions as option (option.value)}
								<option value={option.value}>{option.label}</option>
							{/each}
						</select>
					</div>
					<div>
						<label
							for="reminder-agent"
							class="text-xs font-medium text-slate-600 dark:text-slate-300"
						>
							Agen
						</label>
						<select
							id="reminder-agent"
							bind:value={formAgentId}
							disabled={editing !== null}
							class="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950"
						>
							<option value="">{t('aiAllConversations')}</option>
							{#each agents as agent (agent.id)}
								<option value={agent.id}>{agent.name}</option>
							{/each}
						</select>
					</div>
				</div>
				<div>
					<label for="reminder-notes" class="text-xs font-medium text-slate-600 dark:text-slate-300">
						Catatan (opsional)
					</label>
					<textarea
						id="reminder-notes"
						bind:value={notes}
						rows="3"
						maxlength="1000"
						class="mt-1 w-full resize-y rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-400 focus:ring-2 focus:ring-indigo-500/20 dark:border-slate-700 dark:bg-slate-950"
					></textarea>
				</div>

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
		title="Hapus pengingat?"
		message={`“${deleteTarget.title}” akan dihapus permanen.`}
		confirmLabel="Hapus"
		danger
		busy={deleting}
		error={deleteError}
		onConfirm={confirmDelete}
		onCancel={() => {
			if (!deleting) deleteTarget = null;
		}}
	/>
{/if}
