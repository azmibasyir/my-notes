<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { t, tf } from '#lib/i18n.svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import AppFooter from '#lib/components/AppFooter.svelte';
	import HeaderControls from '#lib/components/HeaderControls.svelte';
	import { formatDateTime } from '#lib/ai-format';
	import type {
		AiConfig,
		AiConversation,
		AiMessage,
		AiReminder,
		AiSettings,
		SessionUser
	} from '#lib/types';

	const timeFormat = new Intl.DateTimeFormat('id-ID', { hour: '2-digit', minute: '2-digit' });
	const shortDate = new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'short' });
	const numberFormat = new Intl.NumberFormat('id-ID');

	async function logout() {
		try {
			await api.logout();
		} catch {
			// The session may already be gone; the login page is still the right place.
		}
		await goto('/login', { replaceState: true });
	}

	const me = $derived(page.data.user as SessionUser);

	let config = $state<AiConfig | null>(null);
	let settings = $state<AiSettings | null>(null);
	let conversations = $state<AiConversation[]>([]);
	let conversation = $state<AiConversation | null>(null);
	let notifications = $state<AiReminder[]>([]);
	let ackingId = $state('');
	let messages = $state<AiMessage[]>([]);
	let selectedId = $state<string | null>(null);
	let threadOpen = $state(false);

	let initialLoading = $state(true);
	let bootError = $state('');
	let messagesLoading = $state(false);
	let threadError = $state('');
	let streaming = $state(false);
	let draft = $state('');

	let settingsOpen = $state(false);
	let settingsSaving = $state(false);
	let settingsError = $state('');
	let settingsDraft = $state<AiSettings>({
		assistantName: '',
		customInstructions: '',
		timezone: ''
	});
	let timezoneOptions = $state<string[]>([]);

	let deleteTarget = $state<AiConversation | null>(null);
	let deleting = $state(false);
	let deleteError = $state('');

	let renaming = $state(false);
	let renameDraft = $state('');
	let renameSaving = $state(false);

	let scrollEl = $state<HTMLDivElement | undefined>();
	let textareaEl = $state<HTMLTextAreaElement | undefined>();
	let renameEl = $state<HTMLInputElement | undefined>();
	let abortController: AbortController | null = null;
	let streamToken = 0;
	let loadToken = 0;

	const assistantName = $derived(settings?.assistantName || config?.assistantName || 'Asisten');
	const quota = $derived(config?.quota ?? null);
	const quotaExhausted = $derived(Boolean(quota && quota.requestsRemaining <= 0));
	const quotaPercent = $derived(
		quota && config && config.dailyRequests > 0
			? Math.min(100, Math.round((quota.requestsUsed / config.dailyRequests) * 100))
			: 0
	);
	const providerSummary = $derived.by(() => {
		const providers = config?.providers ?? [];
		if (providers.length === 0) return 'Belum ada provider aktif';
		const first = providers[0];
		const extra = providers.length > 1 ? ` +${providers.length - 1}` : '';
		return `${first.label}${extra} · ${first.model}`;
	});
	const threadTitle = $derived(conversation?.title?.trim() || 'Percakapan baru');
	const suggestions = [
		'Ringkas ide utama ini dalam 3 poin',
		'Bantu saya menyusun agenda mingguan',
		'Jelaskan konsep ini dengan bahasa sederhana'
	];

	$effect(() => {
		document.title = `${assistantName} · My Notes`;
	});

	onMount(() => {
		void bootstrap();

		try {
			const supported = (
				Intl as unknown as { supportedValuesOf?: (key: string) => string[] }
			).supportedValuesOf;
			timezoneOptions = supported ? supported('timeZone') : [];
		} catch {
			timezoneOptions = [];
		}

		return () => {
			streamToken += 1;
			abortController?.abort();
		};
	});

	async function bootstrap() {
		initialLoading = true;
		bootError = '';
		try {
			const nextConfig = await api.getAiConfig();
			config = nextConfig;
			if (!nextConfig.enabled) return;

			const [nextConversations, nextSettings, nextNotifications] = await Promise.all([
				api.listAiConversations(),
				api.getAiSettings(),
				api.getAiNotifications().catch(() => [])
			]);
			conversations = nextConversations;
			settings = nextSettings;
			notifications = nextNotifications;

			const requested = new URLSearchParams(window.location.search).get('conversation');
			if (requested) await openConversation(requested, false);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) return toLogin();
			bootError = err instanceof Error ? err.message : 'Gagal memuat asisten AI.';
		} finally {
			initialLoading = false;
		}
	}

	async function toLogin() {
		const next = window.location.pathname + window.location.search;
		await goto(`/login?next=${encodeURIComponent(next)}`, { replace: true });
	}

	function report(err: unknown, fallback: string): string {
		if (err instanceof api.UnauthorizedError) {
			void toLogin();
			return '';
		}
		return err instanceof Error ? err.message : fallback;
	}

	function updateUrl(id: string | null) {
		const target = id ? `/ai?conversation=${encodeURIComponent(id)}` : '/ai';
		// Shallow navigation only rewrites the query string; it must not reload
		// the page or rerun the layout guard.
		void goto(target, { replace: true, shallow: true });
	}

	function replaceConversation(next: AiConversation) {
		const index = conversations.findIndex((item) => item.id === next.id);
		if (index === -1) conversations = [next, ...conversations];
		else conversations = conversations.map((item) => (item.id === next.id ? next : item));
	}

	async function refreshConversations() {
		if (!config?.enabled) return;
		try {
			const next = await api.listAiConversations();
			conversations = next;
			if (selectedId) {
				const current = next.find((item) => item.id === selectedId);
				if (current) conversation = current;
			}
		} catch (err) {
			if (err instanceof api.UnauthorizedError) void toLogin();
		}
	}

	async function refreshConfig() {
		try {
			config = await api.getAiConfig();
		} catch (err) {
			if (err instanceof api.UnauthorizedError) void toLogin();
		}
	}

	async function loadNotifications() {
		try {
			notifications = await api.getAiNotifications();
		} catch (err) {
			if (err instanceof api.UnauthorizedError) void toLogin();
		}
	}

	async function acknowledgeReminder(reminder: AiReminder) {
		if (ackingId) return;
		ackingId = reminder.id;
		try {
			await api.ackAiReminder(reminder.id);
			notifications = notifications.filter((item) => item.id !== reminder.id);
		} catch (err) {
			threadError = report(err, 'Gagal menandai pengingat.');
		} finally {
			ackingId = '';
		}
	}

	async function openConversation(id: string, updateHistory = true) {
		if (streaming) cancelStream();
		const token = ++loadToken;

		selectedId = id;
		threadOpen = true;
		messages = [];
		messagesLoading = true;
		threadError = '';
		conversation = conversations.find((item) => item.id === id) ?? null;
		if (updateHistory) updateUrl(id);

		try {
			const detail = await api.getAiConversation(id);
			if (token !== loadToken) return;
			conversation = detail.conversation;
			messages = detail.messages;
			replaceConversation(detail.conversation);
			await scrollToBottom();
		} catch (err) {
			if (token !== loadToken) return;
			if (err instanceof api.UnauthorizedError) return toLogin();
			if (err instanceof api.ApiError && err.status === 404) {
				selectedId = null;
				conversation = null;
				threadError = 'Percakapan tidak ditemukan.';
				await refreshConversations();
				return;
			}
			threadError = err instanceof Error ? err.message : 'Gagal memuat percakapan.';
		} finally {
			if (token === loadToken) messagesLoading = false;
		}
	}

	function goBack() {
		cancelStream();
		loadToken += 1;
		threadOpen = false;
		selectedId = null;
		conversation = null;
		messages = [];
		threadError = '';
		updateUrl(null);
	}

	function startNewConversation() {
		cancelStream();
		loadToken += 1;
		selectedId = null;
		conversation = null;
		messages = [];
		threadError = '';
		threadOpen = true;
		updateUrl(null);
		focusComposer();
	}

	function cancelStream() {
		streamToken += 1;
		abortController?.abort();
		abortController = null;
		streaming = false;
	}

	function isNearBottom(): boolean {
		if (!scrollEl) return true;
		return scrollEl.scrollHeight - scrollEl.scrollTop - scrollEl.clientHeight < 120;
	}

	async function scrollToBottom() {
		await tick();
		scrollEl?.scrollTo({ top: scrollEl.scrollHeight, behavior: 'auto' });
	}

	async function focusComposer() {
		await tick();
		textareaEl?.focus();
	}

	function resizeComposer(event: Event) {
		const el = event.currentTarget as HTMLTextAreaElement;
		el.style.height = 'auto';
		el.style.height = `${Math.min(el.scrollHeight, 160)}px`;
	}

	function onComposerKeydown(event: KeyboardEvent) {
		if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
			event.preventDefault();
			void sendMessage();
		}
	}

	async function sendMessage() {
		const body = draft.trim();
		if (!body || streaming || !config?.enabled || quotaExhausted) return;
		if (body.length > config.maxMessageChars) {
			threadError = `Pesan maksimal ${config.maxMessageChars} karakter.`;
			return;
		}

		const token = ++streamToken;
		const tempUserId = `local-user-${Date.now()}-${Math.random().toString(16).slice(2)}`;
		const tempAssistantId = `local-assistant-${Date.now()}-${Math.random().toString(16).slice(2)}`;
		let currentUserId = tempUserId;
		let currentAssistantId = tempAssistantId;
		let metaReceived = false;

		streaming = true;
		threadError = '';
		draft = '';
		if (textareaEl) textareaEl.style.height = 'auto';

		try {
			if (!selectedId) {
				const title = body.length > 80 ? `${body.slice(0, 79)}…` : body;
				const created = await api.createAiConversation(title);
				if (token !== streamToken) return;
				conversations = [created, ...conversations];
				selectedId = created.id;
				conversation = created;
				messages = [];
				threadOpen = true;
				updateUrl(created.id);
			}

			const conversationId = selectedId;
			if (!conversationId) return;

			const createdAt = new Date().toISOString();
			messages = [
				...messages,
				{
					id: tempUserId,
					role: 'user',
					content: body,
					status: 'complete',
					errorCode: null,
					providerId: null,
					model: null,
					promptTokens: null,
					completionTokens: null,
					createdAt
				},
				{
					id: tempAssistantId,
					role: 'assistant',
					content: '',
					status: 'pending',
					errorCode: null,
					providerId: null,
					model: null,
					promptTokens: null,
					completionTokens: null,
					createdAt
				}
			];
			await scrollToBottom();

			const controller = new AbortController();
			abortController = controller;

			await api.sendAiMessage(
				conversationId,
				body,
				{
					onMeta(meta) {
						if (token !== streamToken) return;
						metaReceived = true;
						currentUserId = meta.userMessageId;
						currentAssistantId = meta.assistantMessageId;
						messages = messages.map((message) => {
							if (message.id === tempUserId) return { ...message, id: meta.userMessageId };
							if (message.id === tempAssistantId) {
								return {
									...message,
									id: meta.assistantMessageId,
									providerId: meta.providerId,
									model: meta.model
								};
							}
							return message;
						});
					},
					onDelta(text) {
						if (token !== streamToken) return;
						const stick = isNearBottom();
						messages = messages.map((message) =>
							message.id === currentAssistantId
								? { ...message, content: message.content + text }
								: message
						);
						if (stick) void scrollToBottom();
					},
					onDone(message) {
						if (token !== streamToken) return;
						messages = messages.map((item) =>
							item.id === currentAssistantId ? message : item
						);
						void scrollToBottom();
					},
					onError(code) {
						if (token !== streamToken) return;
						messages = messages.map((item) =>
							item.id === currentAssistantId
								? { ...item, status: 'failed', errorCode: code }
								: item
						);
						threadError = errorLabel(code);
						void scrollToBottom();
					}
				},
				controller.signal
			);

			if (token !== streamToken) return;
			if (controller.signal.aborted) {
				messages = messages.map((message) =>
					message.id === currentAssistantId && message.status === 'pending'
						? { ...message, status: 'failed', errorCode: 'client_closed' }
						: message
				);
			}
		} catch (err) {
			if (token !== streamToken) return;
			if (err instanceof api.UnauthorizedError) return toLogin();
			if (!metaReceived) {
				messages = messages.filter(
					(message) => message.id !== tempUserId && message.id !== tempAssistantId
				);
				if (!draft.trim()) draft = body;
				if (textareaEl) textareaEl.style.height = 'auto';
			} else {
				messages = messages.map((message) =>
					message.id === currentAssistantId && message.status === 'pending'
						? { ...message, status: 'failed', errorCode: 'network' }
						: message
				);
			}
			threadError = report(err, 'Pesan gagal dikirim.');
		} finally {
			if (token === streamToken) {
				streaming = false;
				abortController = null;
			}
			void refreshConfig();
			void loadNotifications();
			await refreshConversations();
			if (token === streamToken) await scrollToBottom();
		}
	}

	async function retryMessage(target: AiMessage) {
		const conversationId = selectedId;
		if (!conversationId || streaming) return;
		if (target.role !== 'assistant' || target.status !== 'failed') return;

		const token = ++streamToken;
		const tempAssistantId = `local-retry-${Date.now()}`;
		let currentAssistantId = tempAssistantId;
		let metaReceived = false;

		streaming = true;
		threadError = '';
		messages = [
			...messages,
			{
				id: tempAssistantId,
				role: 'assistant',
				content: '',
				status: 'pending',
				errorCode: null,
				providerId: target.providerId,
				model: target.model,
				promptTokens: null,
				completionTokens: null,
				createdAt: new Date().toISOString()
			}
		];
		const controller = new AbortController();
		abortController = controller;
		await scrollToBottom();

		try {
			await api.retryAiMessage(
				conversationId,
				target.id,
				{
					onMeta(meta) {
						if (token !== streamToken) return;
						metaReceived = true;
						currentAssistantId = meta.assistantMessageId;
						messages = messages.map((message) =>
							message.id === tempAssistantId
								? {
										...message,
										id: meta.assistantMessageId,
										providerId: meta.providerId,
										model: meta.model
									}
								: message
						);
					},
					onDelta(text) {
						if (token !== streamToken) return;
						const stick = isNearBottom();
						messages = messages.map((message) =>
							message.id === currentAssistantId
								? { ...message, content: message.content + text }
								: message
						);
						if (stick) void scrollToBottom();
					},
					onDone(message) {
						if (token !== streamToken) return;
						messages = messages.map((item) =>
							item.id === currentAssistantId ? message : item
						);
						void scrollToBottom();
					},
					onError(code) {
						if (token !== streamToken) return;
						messages = messages.map((item) =>
							item.id === currentAssistantId
								? { ...item, status: 'failed', errorCode: code }
								: item
						);
						threadError = errorLabel(code);
						void scrollToBottom();
					}
				},
				controller.signal
			);

			if (token !== streamToken) return;
			if (controller.signal.aborted) {
				messages = messages.map((message) =>
					message.id === currentAssistantId && message.status === 'pending'
						? { ...message, status: 'failed', errorCode: 'client_closed' }
						: message
				);
			}
		} catch (err) {
			if (token !== streamToken) return;
			if (err instanceof api.UnauthorizedError) return toLogin();
			if (metaReceived) {
				messages = messages.map((message) =>
					message.id === currentAssistantId && message.status === 'pending'
						? { ...message, status: 'failed', errorCode: 'network' }
						: message
				);
			} else {
				messages = messages.filter((message) => message.id !== tempAssistantId);
			}
			threadError = report(err, 'Gagal mengulang jawaban.');
		} finally {
			if (token === streamToken) {
				streaming = false;
				abortController = null;
			}
			void refreshConfig();
			void loadNotifications();
			await refreshConversations();
			if (token === streamToken) await scrollToBottom();
		}
	}

	function stopStream() {
		if (!abortController) return;
		abortController.abort();
	}

	function errorLabel(code: string | null): string {
		switch (code) {
			case 'client_closed':
				return 'Jawaban dihentikan.';
			case 'timeout':
			case 'provider_timeout':
				return 'Provider AI terlalu lama merespons. Coba lagi.';
			case 'network':
				return 'Tidak dapat menghubungi provider AI. Periksa koneksi server.';
			case 'invalid_stream':
				return 'Respons provider AI tidak valid.';
			default:
				if (code?.startsWith('http_')) {
					return `Provider AI menolak permintaan (${code.slice(5)}).`;
				}
				return 'Asisten gagal menjawab. Coba lagi.';
		}
	}

	async function startRename() {
		if (!conversation) return;
		renameDraft = conversation.title;
		renaming = true;
		await tick();
		renameEl?.select();
	}

	async function saveRename() {
		if (!conversation || renameSaving) return;
		const title = renameDraft.trim();
		// The API rejects empty titles; treat an empty field as "keep the old one".
		if (!title || title === conversation.title) {
			renaming = false;
			return;
		}
		renameSaving = true;
		try {
			const saved = await api.updateAiConversation(conversation.id, { title });
			conversation = saved;
			replaceConversation(saved);
			renaming = false;
		} catch (err) {
			threadError = report(err, 'Gagal mengganti judul.');
		} finally {
			renameSaving = false;
		}
	}

	function askDelete(target: AiConversation) {
		deleteError = '';
		deleteTarget = target;
	}

	async function confirmDelete() {
		const target = deleteTarget;
		if (!target || deleting) return;
		if (target.id === selectedId && streaming) cancelStream();

		deleting = true;
		deleteError = '';
		try {
			await api.deleteAiConversation(target.id);
			deleteTarget = null;
			conversations = conversations.filter((item) => item.id !== target.id);
			if (selectedId === target.id) {
				loadToken += 1;
				selectedId = null;
				conversation = null;
				messages = [];
				threadOpen = false;
				updateUrl(null);
			}
		} catch (err) {
			deleteError = report(err, 'Gagal menghapus percakapan.');
		} finally {
			deleting = false;
		}
	}

	function openSettings() {
		settingsError = '';
		const fallbackTimezone =
			Intl.DateTimeFormat().resolvedOptions().timeZone || 'Asia/Jakarta';
		settingsDraft = {
			assistantName: settings?.assistantName || config?.assistantName || 'Asisten',
			customInstructions: settings?.customInstructions ?? '',
			timezone: settings?.timezone || fallbackTimezone
		};
		settingsOpen = true;
		if (!settings) void loadSettings();
	}

	async function loadSettings() {
		try {
			const loaded = await api.getAiSettings();
			settings = loaded;
			if (settingsOpen) settingsDraft = { ...loaded };
		} catch (err) {
			settingsError = report(err, 'Gagal memuat pengaturan.');
		}
	}

	async function saveSettings() {
		const name = settingsDraft.assistantName.trim();
		if (!name) {
			settingsError = 'Nama asisten tidak boleh kosong.';
			return;
		}
		if (settingsDraft.customInstructions.length > 4000) {
			settingsError = 'Instruksi maksimal 4000 karakter.';
			return;
		}
		if (!settingsDraft.timezone.trim()) {
			settingsError = 'Zona waktu wajib diisi, misalnya Asia/Jakarta.';
			return;
		}

		settingsSaving = true;
		settingsError = '';
		try {
			const saved = await api.updateAiSettings({
				assistantName: name,
				customInstructions: settingsDraft.customInstructions,
				timezone: settingsDraft.timezone.trim()
			});
			settings = saved;
			if (config) config = { ...config, assistantName: saved.assistantName };
			settingsOpen = false;
		} catch (err) {
			settingsError = report(err, 'Gagal menyimpan pengaturan.');
		} finally {
			settingsSaving = false;
		}
	}

	function onWindowKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && settingsOpen && !settingsSaving) settingsOpen = false;
	}

	function conversationName(item: AiConversation): string {
		return item.title.trim() || 'Percakapan baru';
	}

	function preview(item: AiConversation): string {
		if (!item.lastMessage) return 'Belum ada pesan';
		const text =
			item.lastMessage.length > 70 ? `${item.lastMessage.slice(0, 70)}…` : item.lastMessage;
		if (item.lastMessageRole === 'user') return `Kamu: ${text}`;
		return text;
	}

	function formatTime(iso: string): string {
		const date = new Date(iso);
		return Number.isNaN(date.getTime()) ? '' : timeFormat.format(date);
	}

	function formatWhen(iso: string): string {
		const date = new Date(iso);
		if (Number.isNaN(date.getTime())) return '';
		const now = new Date();
		if (date.toDateString() === now.toDateString()) return timeFormat.format(date);
		const yesterday = new Date(now.getTime() - 86_400_000);
		if (date.toDateString() === yesterday.toDateString()) return 'Kemarin';
		return shortDate.format(date);
	}

	async function useSuggestion(text: string) {
		draft = text;
		await focusComposer();
	}

	function initials(name: string): string {
		const parts = name.trim().split(/\s+/).filter(Boolean);
		if (parts.length === 0) return '?';
		if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
		return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
	}
</script>

<svelte:window onkeydown={onWindowKeydown} />

<svelte:head>
	<title>{assistantName} · My Notes</title>
</svelte:head>

{#if initialLoading}
	<div class="grid h-dvh place-items-center bg-slate-50 dark:bg-slate-950">
		<div class="text-center">
			<span
				class="mx-auto grid size-12 place-items-center rounded-2xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-lg shadow-indigo-500/25"
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="1.9"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-6 animate-pulse"
					aria-hidden="true"
				>
					<path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M18.4 5.6l-2.1 2.1M7.7 16.3l-2.1 2.1" />
					<circle cx="12" cy="12" r="3" />
				</svg>
			</span>
			<p class="mt-3 text-sm font-medium text-slate-600 dark:text-slate-300">
				Memuat asisten…
			</p>
		</div>
	</div>
{:else if bootError}
	<div class="grid h-dvh place-items-center bg-slate-50 px-6 dark:bg-slate-950">
		<div class="max-w-sm text-center">
			<p class="text-sm text-rose-500">{bootError}</p>
			<button
				type="button"
				onclick={() => void bootstrap()}
				class="mt-4 rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs font-semibold text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300"
			>
				Coba lagi
			</button>
		</div>
	</div>
{:else if config && !config.enabled}
	<div class="grid h-dvh place-items-center bg-slate-50 px-6 dark:bg-slate-950">
		<div class="max-w-md rounded-3xl border border-slate-200/80 bg-white p-6 text-center shadow-sm dark:border-slate-800 dark:bg-slate-900">
			<span
				class="mx-auto grid size-12 place-items-center rounded-2xl bg-slate-100 text-slate-400 dark:bg-slate-800 dark:text-slate-500"
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="1.9"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-6"
					aria-hidden="true"
				>
					<path d="M12 3v3M12 18v3M3 12h3M18 12h3" />
					<circle cx="12" cy="12" r="3" />
					<path d="m4 4 16 16" />
				</svg>
			</span>
			<h1 class="mt-4 text-base font-semibold">{t('aiDisabled')}</h1>
			<p class="mt-2 text-sm leading-relaxed text-slate-500 dark:text-slate-400">
				Admin perlu mengaktifkan <code class="rounded bg-slate-100 px-1.5 py-0.5 text-[11px] dark:bg-slate-800">AI_ENABLED</code>
				dan mengisi provider pada konfigurasi server. Catatan dan fitur lain tetap berjalan normal.
			</p>
			<a
				href="/"
				class="mt-5 inline-flex rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2.5 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110"
			>
				Kembali ke catatan
			</a>
		</div>
	</div>
{:else}
	<div
		class="flex h-dvh overflow-hidden bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100"
	>
		<aside
			class="{threadOpen
				? 'hidden lg:flex'
				: 'flex'} w-full shrink-0 flex-col border-slate-200/70 bg-white/80 backdrop-blur-xl lg:w-80 lg:border-r dark:border-slate-800 dark:bg-slate-950/70"
		>
			<div
				class="flex items-center gap-2.5 border-b border-slate-200/70 px-4 pb-3 dark:border-slate-800"
				style="padding-top: max(0.9rem, env(safe-area-inset-top));"
			>
				<a
					href="/"
					class="grid size-9 place-items-center rounded-xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-md shadow-indigo-500/25"
					aria-label={t('guestBackNotes')}
					title={t('navNotes')}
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
						<path d="M4 4h11a3 3 0 0 1 3 3v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z" />
						<path d="M18 20a2 2 0 0 0 2-2V7" />
						<path d="M8 8h6M8 12h6M8 16h4" />
					</svg>
				</a>
				<div class="min-w-0 flex-1">
					<h1 class="truncate text-sm font-semibold tracking-tight">{assistantName}</h1>
					<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">
						{conversations.length} percakapan
					</p>
				</div>
				<button
					type="button"
					onclick={openSettings}
					class="grid size-9 shrink-0 place-items-center rounded-xl text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
					aria-label={t('aiSettings')}
					title={t('aiSettings')}
				>
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="1.9"
						stroke-linecap="round"
						stroke-linejoin="round"
						class="size-4.5"
						aria-hidden="true"
					>
						<path d="M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z" />
						<path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.55V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1-1.55 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.55-1H3a2 2 0 1 1 0-4h.09a1.7 1.7 0 0 0 1.55-1 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.6a1.7 1.7 0 0 0 1-1.55V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1 1.55 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 19.4 9c.14.64.66 1.12 1.32 1.12H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51.88Z" />
					</svg>
				</button>
				<button
					type="button"
					onclick={startNewConversation}
					class="grid size-9 shrink-0 place-items-center rounded-xl bg-slate-100 text-slate-600 transition hover:bg-indigo-50 hover:text-indigo-600 dark:bg-slate-800 dark:text-slate-300 dark:hover:bg-indigo-500/10 dark:hover:text-indigo-300"
					aria-label={t('aiNewConversation')}
					title={t('aiNewConversation')}
				>
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="2"
						stroke-linecap="round"
						class="size-4"
						aria-hidden="true"
					>
						<path d="M12 5v14M5 12h14" />
					</svg>
				</button>
				<HeaderControls onLogout={logout} />
				<span
					class="grid size-9 shrink-0 place-items-center rounded-full bg-gradient-to-br from-indigo-500 to-violet-500 text-[11px] font-semibold text-white"
					title={me.displayName}
				>
					{initials(me.displayName)}
				</span>
			</div>

			<div class="mt-2 min-h-0 flex-1 overflow-y-auto px-2 pb-4">
				{#if conversations.length === 0}
					<div class="px-4 py-10 text-center">
						<p class="text-sm font-medium text-slate-600 dark:text-slate-300">
							Belum ada percakapan
						</p>
						<p class="mt-1 text-xs leading-relaxed text-slate-400">
							Mulai dengan menulis pertanyaan di panel kanan.
						</p>
						<button
							type="button"
							onclick={startNewConversation}
							class="mt-4 rounded-xl bg-indigo-500 px-3 py-2 text-xs font-semibold text-white"
						>
							Tulis pesan pertama
						</button>
					</div>
				{:else}
					<div class="space-y-0.5">
						{#each conversations as item (item.id)}
							<button
								type="button"
								onclick={() => void openConversation(item.id)}
								class="flex w-full items-start gap-3 rounded-xl px-2 py-2.5 text-left transition {selectedId ===
								item.id
									? 'bg-indigo-50 dark:bg-indigo-500/10'
									: 'hover:bg-slate-100/80 dark:hover:bg-slate-800/60'}"
								aria-current={selectedId === item.id ? 'true' : undefined}
							>
								<span
									class="mt-0.5 grid size-9 shrink-0 place-items-center rounded-xl bg-gradient-to-br from-indigo-500/90 to-violet-500/90 text-white"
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
										<path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2Z" />
										<path d="M8 9h8M8 13h5" />
									</svg>
								</span>
								<span class="min-w-0 flex-1">
									<span class="flex items-baseline gap-2">
										<span class="truncate text-[13px] font-semibold">{conversationName(item)}</span>
										<span class="ml-auto shrink-0 text-[10px] tabular-nums text-slate-400">
											{formatWhen(item.updatedAt)}
										</span>
									</span>
									<span class="mt-0.5 block truncate text-[11px] text-slate-400 dark:text-slate-500">
										{preview(item)}
									</span>
									{#if item.agentName}
										<span
											class="mt-1 inline-flex rounded-full bg-indigo-50 px-1.5 py-0.5 text-[10px] font-medium text-indigo-600 dark:bg-indigo-500/10 dark:text-indigo-300"
										>
											{item.agentName}
										</span>
									{/if}
								</span>
							</button>
						{/each}
					</div>
				{/if}
			</div>

			<div class="space-y-3 border-t border-slate-200/70 px-4 py-3 dark:border-slate-800">
				<div class="grid grid-cols-2 gap-2">
					<a
						href="/ai/agents"
						class="rounded-xl border border-slate-200 bg-white px-2 py-1.5 text-center text-[11px] font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
					>
						Agen
					</a>
					<a
						href="/ai/reminders"
						class="flex items-center justify-center gap-1 rounded-xl border border-slate-200 bg-white px-2 py-1.5 text-[11px] font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
					>
						Pengingat
						{#if notifications.length > 0}
							<span
								class="rounded-full bg-amber-500 px-1.5 text-[10px] font-semibold tabular-nums text-white"
							>
								{notifications.length}
							</span>
						{/if}
					</a>
				</div>
				{#if quota}
					<div>
						<div class="flex items-baseline justify-between text-[10px] text-slate-500 dark:text-slate-400">
							<span>{t('aiQuotaToday')}</span>
							<span class="tabular-nums">
								{quota.requestsRemaining}/{config?.dailyRequests ?? 0} pesan
							</span>
						</div>
						<div class="mt-1 h-1 overflow-hidden rounded-full bg-slate-200 dark:bg-slate-800">
							<div
								class="h-full rounded-full bg-gradient-to-r from-indigo-500 to-violet-500"
								style="width: {quotaPercent}%"
							></div>
						</div>
						<p class="mt-1 text-[10px] tabular-nums text-slate-400 dark:text-slate-600">
							{numberFormat.format(quota.tokensRemaining)} token tersisa
						</p>
					</div>
				{/if}
				<div class="flex items-center justify-between gap-2">
					<p class="min-w-0 truncate text-[10px] text-slate-400 dark:text-slate-600">
						{providerSummary}
					</p>
					<button
						type="button"
						onclick={openSettings}
						class="shrink-0 rounded-lg px-2 py-1 text-[10px] font-medium text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
					>
						Pengaturan
					</button>
				</div>
				<p class="text-[10px] leading-relaxed text-slate-400 dark:text-slate-600">
					Percakapan disimpan per akun. Jangan kirim rahasia brankas atau kata sandi ke asisten.
				</p>
			</div>
		</aside>

		<section
			class="{threadOpen
				? 'flex'
				: 'hidden lg:flex'} min-w-0 flex-1 flex-col bg-slate-50/60 dark:bg-slate-950"
		>
			<header
				class="flex items-center gap-2 border-b border-slate-200/70 bg-white/80 px-3 py-2.5 backdrop-blur-xl dark:border-slate-800 dark:bg-slate-950/70"
				style="padding-top: max(0.75rem, env(safe-area-inset-top));"
			>
				<button
					type="button"
					onclick={goBack}
					class="grid size-9 shrink-0 place-items-center rounded-xl text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 lg:hidden dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
					aria-label={t('aiBackList')}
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
						<path d="m15 18-6-6 6-6" />
					</svg>
				</button>

				<div class="min-w-0 flex-1">
					{#if renaming && conversation}
						<form
							onsubmit={(event) => {
								event.preventDefault();
								void saveRename();
							}}
						>
							<input
								bind:this={renameEl}
								bind:value={renameDraft}
								maxlength="120"
								disabled={renameSaving}
								class="w-full rounded-lg border border-indigo-300 bg-white px-2 py-1 text-sm font-semibold outline-none focus:ring-2 focus:ring-indigo-100 dark:border-indigo-500/60 dark:bg-slate-900 dark:focus:ring-indigo-500/10"
								aria-label={t('aiConversationTitle')}
								onblur={() => void saveRename()}
							/>
						</form>
					{:else}
						<h2 class="flex items-center gap-1.5 truncate text-sm font-semibold tracking-tight">
							<span class="truncate">{threadTitle}</span>
							{#if conversation}
								<button
									type="button"
									onclick={() => void startRename()}
									class="grid size-6 shrink-0 place-items-center rounded-lg text-slate-400 transition hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
									aria-label={t('aiRenameConversation')}
									title={t('aiRenameConversation')}
								>
									<svg
										xmlns="http://www.w3.org/2000/svg"
										viewBox="0 0 24 24"
										fill="none"
										stroke="currentColor"
										stroke-width="2"
										stroke-linecap="round"
										stroke-linejoin="round"
										class="size-3.5"
										aria-hidden="true"
									>
										<path d="M12 20h9" />
										<path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z" />
									</svg>
								</button>
							{/if}
						</h2>
					{/if}
					<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">
						{conversation?.agentName
							? `Agen · ${conversation.agentName}`
							: selectedId
								? providerSummary
								: 'Percakapan dibuat saat pesan pertama dikirim'}
					</p>
				</div>

				<button
					type="button"
					onclick={openSettings}
					class="grid size-9 shrink-0 place-items-center rounded-xl text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
					aria-label={t('aiSettings')}
					title={t('aiSettings')}
				>
					<svg
						xmlns="http://www.w3.org/2000/svg"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="1.9"
						stroke-linecap="round"
						stroke-linejoin="round"
						class="size-4.5"
						aria-hidden="true"
					>
						<path d="M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z" />
						<path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.55V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1-1.55 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.55-1H3a2 2 0 1 1 0-4h.09a1.7 1.7 0 0 0 1.55-1 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.6a1.7 1.7 0 0 0 1-1.55V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1 1.55 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 19.4 9c.14.64.66 1.12 1.32 1.12H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51.88Z" />
					</svg>
				</button>

				{#if conversation}
					<button
						type="button"
						onclick={() => askDelete(conversation!)}
						class="grid size-9 shrink-0 place-items-center rounded-xl text-slate-400 transition hover:bg-rose-50 hover:text-rose-500 dark:hover:bg-rose-500/10"
						aria-label={t('aiDeleteConversation')}
						title={t('aiDeleteConversation')}
					>
						<svg
							xmlns="http://www.w3.org/2000/svg"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="1.8"
							stroke-linecap="round"
							stroke-linejoin="round"
							class="size-4.5"
							aria-hidden="true"
						>
							<path d="M3 6h18" />
							<path d="M8 6V4h8v2" />
							<path d="M19 6l-1 14H6L5 6" />
							<path d="M10 11v5M14 11v5" />
						</svg>
					</button>
				{/if}
			</header>

			{#if notifications.length > 0}
				<div
					class="border-b border-amber-200/70 bg-amber-50/80 px-3 py-2 dark:border-amber-500/20 dark:bg-amber-500/5"
				>
					<div class="mx-auto max-w-3xl space-y-1.5">
						<div class="flex items-center justify-between gap-2">
							<p class="text-[11px] font-semibold text-amber-700 dark:text-amber-300">
								Pengingat jatuh tempo
							</p>
							<a
								href="/ai/reminders"
								class="text-[11px] font-medium text-amber-700 underline-offset-2 hover:underline dark:text-amber-300"
							>
								Lihat semua
							</a>
						</div>
						{#each notifications.slice(0, 2) as reminder (reminder.id)}
							<div
								class="flex items-start gap-2 rounded-xl border border-amber-200 bg-white/80 px-3 py-2 dark:border-amber-500/25 dark:bg-slate-900/70"
							>
								<div class="min-w-0 flex-1">
									<p class="truncate text-xs font-medium">{reminder.title}</p>
									<p class="mt-0.5 text-[10px] text-slate-500 dark:text-slate-400">
										{formatDateTime(reminder.dueAt)}
										{#if reminder.agentName}
											· {reminder.agentName}
										{/if}
									</p>
								</div>
								<button
									type="button"
									onclick={() => acknowledgeReminder(reminder)}
									disabled={ackingId === reminder.id}
									class="shrink-0 rounded-lg bg-amber-500 px-2.5 py-1 text-[10px] font-semibold text-white transition hover:bg-amber-400 disabled:opacity-60"
								>
									{ackingId === reminder.id ? '…' : 'Baca'}
								</button>
							</div>
						{/each}
						{#if notifications.length > 2}
							<p class="text-[10px] text-amber-700 dark:text-amber-300">
								+{notifications.length - 2} pengingat lain menunggu.
							</p>
						{/if}
					</div>
				</div>
			{/if}

			<div
				bind:this={scrollEl}
				class="min-h-0 flex-1 overflow-y-auto px-4 py-4"
				role="log"
				aria-live="polite"
				aria-label={tf('aiConversationWith', { name: assistantName })}
			>
				{#if messagesLoading}
					<div class="mx-auto max-w-2xl space-y-4">
						{#each Array(4) as _, index}
							<div class="flex {index % 2 === 0 ? 'justify-start' : 'justify-end'}">
								<div
									class="h-16 animate-pulse rounded-2xl bg-slate-200/70 dark:bg-slate-800/70"
									style="width: {index % 2 === 0 ? '70%' : '55%'}"
								></div>
							</div>
						{/each}
					</div>
				{:else if messages.length === 0}
					<div class="mx-auto flex h-full max-w-md flex-col items-center justify-center py-10 text-center">
						<span
							class="grid size-14 place-items-center rounded-3xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-lg shadow-indigo-500/25"
						>
							<svg
								xmlns="http://www.w3.org/2000/svg"
								viewBox="0 0 24 24"
								fill="none"
								stroke="currentColor"
								stroke-width="1.9"
								stroke-linecap="round"
								stroke-linejoin="round"
								class="size-7"
								aria-hidden="true"
							>
								<path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M18.4 5.6l-2.1 2.1M7.7 16.3l-2.1 2.1" />
								<circle cx="12" cy="12" r="3" />
							</svg>
						</span>
						<h2 class="mt-4 text-base font-semibold">{tf('aiHello', { name: assistantName })}</h2>
						<p class="mt-1.5 text-sm leading-relaxed text-slate-500 dark:text-slate-400">
							Tanyakan apa saja. Saya bisa membantu merangkum, menyusun, dan menjelaskan.
							Percakapan ini hanya bisa dibaca oleh akunmu.
						</p>
						<div class="mt-4 flex flex-wrap justify-center gap-2">
							{#each suggestions as suggestion}
								<button
									type="button"
									onclick={() => void useSuggestion(suggestion)}
									class="rounded-full border border-slate-200 bg-white px-3 py-1.5 text-[11px] font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
								>
									{suggestion}
								</button>
							{/each}
						</div>
						<p class="mt-4 text-[10px] leading-relaxed text-slate-400 dark:text-slate-600">
							Jangan pernah mengirim kata sandi, isi brankas, atau data sensitif lainnya.
						</p>
					</div>
				{:else}
					<div class="mx-auto max-w-3xl space-y-1.5">
						{#each messages as message, index (message.id)}
							{@const lastAssistant =
								message.role === 'assistant' && index === messages.length - 1}
							{#if message.role === 'user'}
								<div class="flex justify-end pt-2">
									<div class="max-w-[88%] sm:max-w-[75%]">
										<div
											class="rounded-2xl rounded-br-md bg-gradient-to-br from-indigo-500 to-violet-500 px-3.5 py-2.5 text-[13px] leading-relaxed text-white shadow-sm"
										>
											<p class="whitespace-pre-wrap break-words">{message.content}</p>
										</div>
										<p class="mt-1 pr-1 text-right text-[10px] tabular-nums text-slate-400 dark:text-slate-600">
											{formatTime(message.createdAt)}
										</p>
									</div>
								</div>
							{:else}
								<div class="flex justify-start pt-2">
									<div class="max-w-[92%] sm:max-w-[85%]">
										<div
											class="mb-1 flex items-center gap-1.5 px-1 text-[10px] text-slate-400 dark:text-slate-500"
										>
											<span
												class="grid size-5 place-items-center rounded-lg bg-gradient-to-br from-indigo-500 to-violet-500 text-white"
											>
												<svg
													xmlns="http://www.w3.org/2000/svg"
													viewBox="0 0 24 24"
													fill="none"
													stroke="currentColor"
													stroke-width="2"
													stroke-linecap="round"
													stroke-linejoin="round"
													class="size-3"
													aria-hidden="true"
												>
													<path d="M12 3v3M12 18v3M3 12h3M18 12h3" />
													<circle cx="12" cy="12" r="3" />
												</svg>
											</span>
											<span class="font-medium text-slate-500 dark:text-slate-400">{assistantName}</span>
											{#if message.providerId}
												<span class="truncate">
													· {message.providerId}{#if message.model}
														/ {message.model}
													{/if}
												</span>
											{/if}
										</div>
										<div
											class="rounded-2xl rounded-bl-md border border-slate-200/80 bg-white px-3.5 py-2.5 text-[13px] leading-relaxed text-slate-700 shadow-sm dark:border-slate-800 dark:bg-slate-900 dark:text-slate-200"
										>
											{#if message.content}
												<p class="whitespace-pre-wrap break-words">{message.content}{#if streaming &&
														message.status === 'pending' && lastAssistant}<span
															class="ml-0.5 inline-block h-3.5 w-1.5 animate-pulse rounded-sm bg-slate-400 align-middle dark:bg-slate-500"
														></span>{/if}</p>
											{:else if message.status === 'pending'}
												<span class="flex items-center gap-1 py-0.5" aria-label={t('aiTyping')}>
													<span class="size-1.5 animate-bounce rounded-full bg-slate-400 [animation-delay:-0.3s]"></span>
													<span class="size-1.5 animate-bounce rounded-full bg-slate-400 [animation-delay:-0.15s]"></span>
													<span class="size-1.5 animate-bounce rounded-full bg-slate-400"></span>
												</span>
											{/if}

											{#if message.status === 'failed'}
												<div
													class="mt-2 rounded-xl border border-rose-200/80 bg-rose-50 px-2.5 py-2 text-[11px] text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
												>
													<p>{errorLabel(message.errorCode)}</p>
													{#if lastAssistant && !streaming}
														<button
															type="button"
															onclick={() => void retryMessage(message)}
															class="mt-1.5 rounded-lg bg-rose-600 px-2.5 py-1 text-[11px] font-semibold text-white transition hover:bg-rose-500"
														>
															Coba lagi
														</button>
													{/if}
												</div>
											{:else if message.status === 'complete' && message.promptTokens !== null && message.completionTokens !== null}
												<p class="mt-1.5 text-[10px] tabular-nums text-slate-400 dark:text-slate-600">
													{numberFormat.format(message.promptTokens + message.completionTokens)} token
												</p>
											{/if}
										</div>
									</div>
								</div>
							{/if}
						{/each}
					</div>
				{/if}
			</div>

			<form
				onsubmit={(event) => {
					event.preventDefault();
					void sendMessage();
				}}
				class="border-t border-slate-200/70 bg-white/80 px-3 py-3 backdrop-blur-xl dark:border-slate-800 dark:bg-slate-950/80"
				style="padding-bottom: max(0.75rem, env(safe-area-inset-bottom));"
			>
				<div class="mx-auto max-w-3xl">
					{#if threadError}
						<p
							role="alert"
							class="mb-2 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-[11px] text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
						>
							{threadError}
						</p>
					{/if}
					{#if quotaExhausted}
						<p
							class="mb-2 rounded-xl border border-amber-200 bg-amber-50 px-3 py-2 text-[11px] text-amber-700 dark:border-amber-900/60 dark:bg-amber-500/10 dark:text-amber-300"
						>
							Kuota harian habis. Coba lagi besok.
						</p>
					{/if}
					<div class="flex items-end gap-2">
						<textarea
							bind:this={textareaEl}
							bind:value={draft}
							oninput={resizeComposer}
							onkeydown={onComposerKeydown}
							rows="1"
							maxlength={config?.maxMessageChars ?? 4000}
							disabled={quotaExhausted}
							placeholder={t('aiPlaceholder')}
							aria-label={t('aiInputLabel')}
							class="max-h-40 min-h-10 flex-1 resize-none rounded-2xl border border-slate-200 bg-white px-3.5 py-2.5 text-[13px] leading-relaxed outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 disabled:opacity-60 dark:border-slate-800 dark:bg-slate-900 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
						></textarea>
						{#if streaming}
							<button
								type="button"
								onclick={stopStream}
								class="grid size-10 shrink-0 place-items-center rounded-2xl border border-slate-300 bg-white text-slate-600 shadow-sm transition hover:border-rose-300 hover:text-rose-500 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-rose-500/50 dark:hover:text-rose-300"
								aria-label={t('aiStop')}
								title={t('aiStop')}
							>
								<svg
									xmlns="http://www.w3.org/2000/svg"
									viewBox="0 0 24 24"
									fill="currentColor"
									class="size-4"
									aria-hidden="true"
								>
									<rect x="6" y="6" width="12" height="12" rx="2" />
								</svg>
							</button>
						{:else}
							<button
								type="submit"
								disabled={!draft.trim() || quotaExhausted}
								class="grid size-10 shrink-0 place-items-center rounded-2xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-md shadow-indigo-500/25 transition hover:brightness-110 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
								aria-label={t('aiSend')}
								title="Kirim"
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
									<path d="m22 2-7 20-4-9-9-4Z" />
									<path d="M22 2 11 13" />
								</svg>
							</button>
						{/if}
					</div>
					<div
						class="mt-1.5 flex items-center justify-between px-1 text-[10px] text-slate-400 dark:text-slate-600"
					>
						<span>Enter kirim · Shift+Enter baris baru</span>
						<span
							class="tabular-nums {draft.length > (config?.maxMessageChars ?? 4000) * 0.9
								? 'text-amber-500'
								: ''}"
						>
							{draft.length}/{config?.maxMessageChars ?? 4000}
						</span>
					</div>
				</div>
			</form>
			<AppFooter version={page.data.version} />
		</section>
	</div>
{/if}

{#if settingsOpen}
	<button
		type="button"
		class="fixed inset-0 z-[60] cursor-default bg-slate-950/65 backdrop-blur-sm"
		aria-label="Tutup pengaturan"
		onclick={() => {
			if (!settingsSaving) settingsOpen = false;
		}}
	></button>

	<div class="pointer-events-none fixed inset-0 z-[61] grid place-items-center p-4">
		<div
			class="pointer-events-auto max-h-[90dvh] w-full max-w-lg overflow-y-auto rounded-3xl border border-slate-200/80 bg-white p-5 shadow-2xl dark:border-slate-800 dark:bg-slate-900"
			role="dialog"
			aria-modal="true"
			aria-labelledby="ai-settings-title"
		>
			<form
				onsubmit={(event) => {
					event.preventDefault();
					void saveSettings();
				}}
			>
			<div class="flex items-start justify-between gap-3">
				<div>
					<h2 id="ai-settings-title" class="text-base font-semibold">Pengaturan asisten</h2>
					<p class="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
						Berlaku hanya untuk akunmu.
					</p>
				</div>
				<button
					type="button"
					onclick={() => (settingsOpen = false)}
					disabled={settingsSaving}
					class="grid size-8 shrink-0 place-items-center rounded-xl text-slate-400 transition hover:bg-slate-100 hover:text-slate-700 disabled:opacity-50 dark:hover:bg-slate-800 dark:hover:text-slate-200"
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

			<label class="mt-5 block">
				<span class="text-xs font-medium text-slate-600 dark:text-slate-300">Nama asisten</span>
				<input
					bind:value={settingsDraft.assistantName}
					maxlength="40"
					disabled={settingsSaving}
					class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
				/>
			</label>

			<label class="mt-4 block">
				<span class="text-xs font-medium text-slate-600 dark:text-slate-300">
					Instruksi khusus <span class="font-normal text-slate-400">(opsional)</span>
				</span>
				<textarea
					bind:value={settingsDraft.customInstructions}
					rows="4"
					maxlength="4000"
					disabled={settingsSaving}
					placeholder="Contoh: jawab ringkas dalam bahasa Indonesia dan gunakan poin-poin."
					class="mt-1.5 w-full resize-none rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm leading-relaxed outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
				></textarea>
				<span class="mt-1 block text-right text-[10px] tabular-nums text-slate-400">
					{settingsDraft.customInstructions.length}/4000
				</span>
			</label>

			<label class="mt-2 block">
				<span class="text-xs font-medium text-slate-600 dark:text-slate-300">Zona waktu</span>
				<input
					bind:value={settingsDraft.timezone}
					list="ai-timezones"
					disabled={settingsSaving}
					placeholder="Asia/Jakarta"
					class="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-700 dark:bg-slate-950 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
				/>
				<datalist id="ai-timezones">
					{#each timezoneOptions as timezone}
						<option value={timezone}></option>
					{/each}
				</datalist>
				<span class="mt-1 block text-[10px] text-slate-400">
					Dipakai untuk menghitung awal hari kuota. Gunakan nama IANA, misalnya Asia/Jakarta.
				</span>
			</label>

			{#if config && config.providers.length > 0}
				<div class="mt-5 rounded-2xl border border-slate-200/80 bg-slate-50 p-3 dark:border-slate-800 dark:bg-slate-950/40">
					<p class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
						Provider aktif
					</p>
					<div class="mt-2 space-y-1.5">
						{#each config.providers as provider, index}
							<div class="flex items-center justify-between gap-3 text-xs">
								<span class="truncate text-slate-600 dark:text-slate-300">
									{index + 1}. {provider.label}
									<span class="text-slate-400">· {provider.protocol}</span>
								</span>
								<span class="shrink-0 font-mono text-[10px] text-slate-400">{provider.model}</span>
							</div>
						{/each}
					</div>
					<p class="mt-2 text-[10px] leading-relaxed text-slate-400 dark:text-slate-600">
						Jika provider pertama gagal, permintaan otomatis dicoba ke provider berikutnya.
					</p>
				</div>
			{/if}

			{#if settingsError}
				<p
					role="alert"
					class="mt-4 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/30 dark:text-rose-300"
				>
					{settingsError}
				</p>
			{/if}

			<div class="mt-5 flex gap-2">
				<button
					type="button"
					onclick={() => (settingsOpen = false)}
					disabled={settingsSaving}
					class="flex-1 rounded-xl border border-slate-200 bg-white px-4 py-2.5 text-sm font-semibold text-slate-700 transition hover:bg-slate-50 disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950/40 dark:text-slate-200 dark:hover:bg-slate-800"
				>
					Batal
				</button>
				<button
					type="submit"
					disabled={settingsSaving}
					class="flex-1 rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2.5 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 disabled:opacity-60"
				>
					{settingsSaving ? 'Menyimpan…' : 'Simpan'}
				</button>
			</div>
		</form>
		</div>
	</div>
{/if}

{#if deleteTarget}
	<ConfirmDialog
		title="Hapus percakapan?"
		message="Seluruh pesan pada “{conversationName(deleteTarget)}” akan dihapus permanen."
		confirmLabel="Hapus"
		danger
		busy={deleting}
		error={deleteError}
		onConfirm={() => void confirmDelete()}
		onCancel={() => {
			if (!deleting) deleteTarget = null;
		}}
	/>
{/if}
