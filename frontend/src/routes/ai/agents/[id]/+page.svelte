<script lang="ts">
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n.svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import { formatDateTime, recurrenceLabel } from '#lib/ai-format';
	import type { AiAgent, AiReminder } from '#lib/types';

	const agentId = page.params.id ?? '';

	let agent = $state<AiAgent | null>(null);
	let reminders = $state<AiReminder[]>([]);
	let loading = $state(true);
	let error = $state('');
	let notice = $state('');
	let starting = $state(false);
	let deleteOpen = $state(false);
	let deleting = $state(false);
	let deleteError = $state('');

	onMount(() => {
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			agent = await api.getAiAgent(agentId);
			try {
				reminders = await api.listAiReminders({ agentId, status: 'active' });
			} catch {
				reminders = [];
			}
		} catch (err) {
			error = errorMessage(err, 'Gagal memuat agen.');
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
		if (err instanceof api.ApiError && err.status === 404) {
			return 'Agen tidak ditemukan atau sudah diarsipkan.';
		}
		return err instanceof Error ? err.message : fallback;
	}

	async function startChat() {
		if (!agent || starting) return;
		starting = true;
		notice = '';
		try {
			const conversation = await api.createAiConversation('', agent.id);
			await goto(`/ai?conversation=${encodeURIComponent(conversation.id)}`);
		} catch (err) {
			notice = errorMessage(err, 'Gagal memulai percakapan.');
		} finally {
			starting = false;
		}
	}

	async function archive() {
		if (!agent || deleting) return;
		deleting = true;
		deleteError = '';
		try {
			await api.deleteAiAgent(agent.id);
			await goto('/ai/agents');
		} catch (err) {
			deleteError = errorMessage(err, 'Gagal mengarsipkan agen.');
		} finally {
			deleting = false;
		}
	}
</script>

<svelte:head>
	<title>{agent ? `${agent.name} — Agen AI` : 'Agen AI'} — My Notes</title>
	<meta name="robots" content="noindex,nofollow" />
</svelte:head>

<div class="min-h-dvh bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
	<header
		class="sticky top-0 z-20 border-b border-slate-200/70 bg-slate-50/85 backdrop-blur-md dark:border-slate-800/80 dark:bg-slate-950/80"
		style="padding-top: env(safe-area-inset-top);"
	>
		<div class="mx-auto flex max-w-4xl items-center gap-3 px-4 py-3 sm:px-6">
			<a
				href="/ai/agents"
				class="grid size-10 shrink-0 place-items-center rounded-xl border border-slate-200/80 bg-white/90 text-slate-500 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-400 dark:hover:text-slate-100"
				aria-label={t('aiBackAgents')}
				title="Kembali ke daftar agen"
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
				<h1 class="truncate text-base font-semibold tracking-tight">{agent?.name ?? 'Agen'}</h1>
				<p class="truncate text-xs text-slate-500 dark:text-slate-400">{t('aiAgentDetail')}</p>
			</div>
			{#if agent}
				<button
					type="button"
					onclick={startChat}
					disabled={!agent.enabled || starting}
					class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-50"
				>
					{starting ? 'Membuka…' : 'Mulai chat'}
				</button>
			{/if}
		</div>
	</header>

	<main class="mx-auto w-full max-w-4xl px-4 pb-16 pt-5 sm:px-6">
		{#if notice}
			<p
				class="mb-4 rounded-2xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300"
				role="alert"
			>
				{notice}
			</p>
		{/if}

		{#if loading}
			<p class="py-16 text-center text-sm text-slate-500 dark:text-slate-400">{t('loading')}</p>
		{:else if error}
			<p
				class="rounded-2xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300"
				role="alert"
			>
				{error}
			</p>
		{:else if agent}
			<div class="grid gap-4 lg:grid-cols-[minmax(0,1fr)_18rem]">
				<section
					class="rounded-3xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-slate-800 dark:bg-slate-900"
				>
					<div class="flex flex-wrap items-center gap-2">
						<span
							class="rounded-full bg-indigo-50 px-2.5 py-1 text-[11px] font-medium text-indigo-600 dark:bg-indigo-500/10 dark:text-indigo-300"
						>
							{agent.enabled ? 'Aktif' : 'Nonaktif'}
						</span>
						<span class="text-xs text-slate-400">{t('aiUpdatedAt')} {formatDateTime(agent.updatedAt)}</span>
					</div>
					{#if agent.description}
						<p class="mt-3 text-sm text-slate-600 dark:text-slate-300">{agent.description}</p>
					{/if}
					<h2 class="mt-5 text-xs font-semibold uppercase tracking-wide text-slate-400">
						Instruksi
					</h2>
					<pre
						class="mt-2 whitespace-pre-wrap break-words rounded-2xl bg-slate-50 p-4 font-sans text-sm leading-relaxed text-slate-700 dark:bg-slate-950 dark:text-slate-200">{agent.instructions}</pre>

					<div class="mt-5 flex flex-wrap gap-2">
						<a
							href="/ai/agents"
							class="rounded-xl border border-slate-200 px-4 py-2 text-sm font-medium text-slate-600 transition hover:text-slate-900 dark:border-slate-700 dark:text-slate-300"
						>
							Ubah
						</a>
						<button
							type="button"
							onclick={() => {
								deleteError = '';
								deleteOpen = true;
							}}
							class="rounded-xl px-3 py-2 text-sm font-medium text-rose-600 transition hover:bg-rose-50 dark:text-rose-300 dark:hover:bg-rose-500/10"
						>
							Arsipkan
						</button>
					</div>
				</section>

				<section
					class="rounded-3xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-slate-800 dark:bg-slate-900"
				>
					<div class="flex items-center justify-between gap-2">
						<h2 class="text-sm font-semibold">{t('aiAgentReminders')}</h2>
						<a
							href={`/ai/reminders?agent=${encodeURIComponent(agent.id)}`}
							class="text-xs font-medium text-indigo-600 hover:underline dark:text-indigo-300"
						>
							Kelola
						</a>
					</div>
					{#if reminders.length === 0}
						<p class="mt-3 text-xs text-slate-500 dark:text-slate-400">
							Belum ada pengingat aktif untuk agen ini.
						</p>
					{:else}
						<ul class="mt-3 space-y-2">
							{#each reminders.slice(0, 5) as reminder (reminder.id)}
								<li class="rounded-xl bg-slate-50 px-3 py-2 dark:bg-slate-950">
									<p class="truncate text-xs font-medium">{reminder.title}</p>
									<p class="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
										{formatDateTime(reminder.dueAt)} · {recurrenceLabel(reminder.recurrence)}
									</p>
								</li>
							{/each}
						</ul>
					{/if}
				</section>
			</div>
		{/if}
	</main>
</div>

{#if deleteOpen && agent}
	<ConfirmDialog
		title="Arsipkan agen?"
		message={`“${agent.name}” tidak akan muncul lagi. Percakapan dan pengingat yang memakainya beralih ke asisten utama.`}
		confirmLabel="Arsipkan"
		danger
		busy={deleting}
		error={deleteError}
		onConfirm={archive}
		onCancel={() => {
			if (!deleting) deleteOpen = false;
		}}
	/>
{/if}
