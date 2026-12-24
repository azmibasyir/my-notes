<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import { t } from '#lib/i18n.svelte';
	import ChatMembersPanel from '#lib/components/ChatMembersPanel.svelte';
	import ChatNewChatModal from '#lib/components/ChatNewChatModal.svelte';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import AppFooter from '#lib/components/AppFooter.svelte';
	import HeaderControls from '#lib/components/HeaderControls.svelte';
	import type {
		ChatConversationEvent,
		ChatMember,
		ChatMessage,
		ChatPresenceEvent,
		ChatReadEvent,
		ChatReadyEvent,
		ChatUser,
		ConversationDetail,
		ConversationSummary,
		SessionUser
	} from '#lib/types';

	const PAGE_SIZE = 50;
	const timeFormat = new Intl.DateTimeFormat('id-ID', { hour: '2-digit', minute: '2-digit' });
	const shortDate = new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'short' });
	const longDate = new Intl.DateTimeFormat('id-ID', {
		day: 'numeric',
		month: 'short',
		year: 'numeric'
	});

	async function logout() {
		try {
			await api.logout();
		} catch {
			// The session may already be gone; the login page is still the right place.
		}
		await goto('/login', { replaceState: true });
	}

	const me = $derived(page.data.user as SessionUser);

	let users = $state<ChatUser[]>([]);
	let conversations = $state<ConversationSummary[]>([]);
	let messages = $state<ChatMessage[]>([]);
	let selectedId = $state<string | null>(null);
	let detail = $state<ConversationDetail | null>(null);
	let onlineIds = $state<string[]>([]);
	let lastSeen = $state<Record<string, string | null>>({});

	let initialLoading = $state(true);
	let messagesLoading = $state(false);
	let olderLoading = $state(false);
	let hasMore = $state(false);
	let sending = $state(false);
	let error = $state('');
	let threadError = $state('');
	let threadNotice = $state('');
	let draft = $state('');
	let sseState = $state<'connecting' | 'online' | 'offline'>('connecting');

	let newChatOpen = $state(false);
	let membersOpen = $state(false);
	let actionBusy = $state(false);
	let actionError = $state('');
	let hideDirectOpen = $state(false);
	let readByOpen = $state<string | null>(null);

	let scrollEl = $state<HTMLDivElement | undefined>();
	let textareaEl = $state<HTMLTextAreaElement | undefined>();
	let loadToken = 0;
	let openedOnce = false;
	let source: EventSource | null = null;
	let readTimer: ReturnType<typeof setTimeout> | undefined;
	let conversationTimer: ReturnType<typeof setTimeout> | undefined;
	let reconnectTimer: ReturnType<typeof setTimeout> | undefined;
	let pollTimer: ReturnType<typeof setInterval> | undefined;
	let lastReadSent: Record<string, string> = {};

	const groupConversations = $derived(conversations.filter((item) => item.kind === 'group'));
	const directConversations = $derived(conversations.filter((item) => item.kind === 'direct'));
	const unreadTotal = $derived(conversations.reduce((sum, item) => sum + item.unreadCount, 0));
	const selectedSummary = $derived(conversations.find((item) => item.id === selectedId) ?? null);
	const active = $derived(
		detail && detail.id === selectedId ? detail : selectedSummary
	);
	const activeMembers = $derived(detail?.members ?? []);
	const activeTitle = $derived(
		active?.kind === 'group'
			? active.title || 'Grup tanpa nama'
			: active?.directPeer?.displayName || 'Percakapan'
	);
	const activeAvatarId = $derived(
		active?.kind === 'group' ? active.id : active?.directPeer?.id || active?.id || ''
	);
	const activeDirectOnline = $derived(
		active?.directPeer ? onlineIds.includes(active.directPeer.id) : false
	);
	const activeOnlineCount = $derived(
		activeMembers.length > 0
			? activeMembers.filter((member) => onlineIds.includes(member.id)).length
			: active?.onlineCount ?? 0
	);

	$effect(() => {
		document.title = unreadTotal > 0 ? `(${unreadTotal}) Chat · My Notes` : 'Chat · My Notes';
	});

	onMount(() => {
		void bootstrap();
		connectEvents();
		pollTimer = setInterval(() => {
			if (sseState !== 'online') {
				void refreshConversations();
				void catchUp();
			}
		}, 15_000);
		document.addEventListener('visibilitychange', onVisibilityChange);
		window.addEventListener('focus', onFocus);
		return () => {
			source?.close();
			clearTimeout(readTimer);
			clearTimeout(conversationTimer);
			clearTimeout(reconnectTimer);
			clearInterval(pollTimer);
			document.removeEventListener('visibilitychange', onVisibilityChange);
			window.removeEventListener('focus', onFocus);
			document.title = 'My Notes';
		};
	});

	async function bootstrap() {
		initialLoading = true;
		error = '';
		try {
			const [nextUsers, nextConversations] = await Promise.all([
				api.listChatUsers(),
				api.listChatConversations()
			]);
			users = nextUsers;
			conversations = nextConversations;

			const initialOnline = new Set<string>();
			for (const user of nextUsers) if (user.online) initialOnline.add(user.id);
			for (const conversation of nextConversations) {
				if (conversation.directPeer?.online) initialOnline.add(conversation.directPeer.id);
			}
			onlineIds = [...initialOnline];

			const params = new URLSearchParams(window.location.search);
			const requestedConversation = params.get('conversation');
			const requestedWith = params.get('with');
			if (requestedConversation) {
				await selectConversation(requestedConversation, false);
			} else if (requestedWith) {
				const started = await api.startChatDirect(requestedWith);
				await refreshConversations();
				await selectConversation(started.id, true);
			}
		} catch (err) {
			if (err instanceof api.UnauthorizedError) return toLogin();
			error = err instanceof Error ? err.message : 'Gagal memuat chat.';
		} finally {
			initialLoading = false;
		}
	}

	function connectEvents() {
		source?.close();
		sseState = 'connecting';
		const events = new EventSource('/api/chat/events');
		source = events;

		events.onopen = () => {
			sseState = 'online';
			if (openedOnce) {
				refreshConversationsSoon();
				void catchUp();
				if (selectedId) void refreshDetail();
			}
			openedOnce = true;
		};

		events.onerror = () => {
			sseState = 'offline';
			// The browser reconnects on its own; only replace a permanently
			// closed stream (for example a fatal 4xx or a proxy that cut it).
			if (events.readyState === EventSource.CLOSED) {
				clearTimeout(reconnectTimer);
				reconnectTimer = setTimeout(connectEvents, 5_000);
			}
		};

		events.addEventListener('ready', (event) => {
			const data = parseEvent<ChatReadyEvent>(event as MessageEvent);
			if (!data) return;
			sseState = 'online';
			onlineIds = Array.isArray(data.onlineUserIds) ? data.onlineUserIds : [];
			lastSeen = data.lastSeen ?? {};
			refreshConversationsSoon();
			void catchUp();
			if (selectedId) void refreshDetail();
		});

		events.addEventListener('presence', (event) => {
			const data = parseEvent<ChatPresenceEvent>(event as MessageEvent);
			if (!data?.userId) return;
			applyPresence(data.userId, Boolean(data.online));
			lastSeen = {
				...lastSeen,
				[data.userId]: data.lastSeenAt ?? lastSeen[data.userId] ?? null
			};
		});

		events.addEventListener('message', (event) => {
			const message = parseEvent<ChatMessage>(event as MessageEvent);
			if (!message?.id || !message.senderId || !message.conversationId) return;
			handleLiveMessage(message);
		});

		events.addEventListener('read', (event) => {
			const data = parseEvent<ChatReadEvent>(event as MessageEvent);
			if (!data?.conversationId || data.conversationId !== selectedId) return;
			if (!detail || data.userId === me.id) return;
			detail = {
				...detail,
				members: detail.members.map((member) =>
					member.id === data.userId
						? {
								...member,
								lastReadMessageId: data.lastReadMessageId,
								lastReadCreatedAt: data.lastReadCreatedAt,
								lastReadAt: data.readAt
							}
						: member
				)
			};
		});

		events.addEventListener('conversation_upsert', (event) => {
			const data = parseEvent<ChatConversationEvent>(event as MessageEvent);
			if (!data?.conversationId) return;
			refreshConversationsSoon();
			if (data.conversationId === selectedId) void refreshDetail();
		});

		events.addEventListener('conversation_removed', (event) => {
			const data = parseEvent<ChatConversationEvent>(event as MessageEvent);
			if (!data?.conversationId) return;
			conversations = conversations.filter((item) => item.id !== data.conversationId);
			if (data.conversationId === selectedId) {
				clearSelection();
				threadNotice = 'Percakapan ini sudah tidak tersedia.';
			}
			refreshConversationsSoon();
		});

		events.addEventListener('resync', () => {
			refreshConversationsSoon();
			void catchUp();
			if (selectedId) void refreshDetail();
		});

		events.addEventListener('unauthorized', () => {
			events.close();
			void toLogin();
		});
	}

	function handleLiveMessage(message: ChatMessage) {
		if (message.conversationId !== selectedId) {
			refreshConversationsSoon();
			return;
		}

		const stick = isNearBottom();
		// The POST response and the SSE echo can arrive in either order; drop
		// the matching optimistic copy as soon as the stored one shows up.
		const withoutEcho =
			message.senderId === me.id
				? messages.filter(
						(item) => !(item.id.startsWith('local-') && item.body === message.body)
					)
				: messages;
		messages = mergeMessages(withoutEcho, [message]);
		if (stick) void scrollToBottom(true);
		if (message.senderId !== me.id) queueRead(message.conversationId);
		refreshConversationsSoon();
	}

	async function selectConversation(id: string, updateUrl = true) {
		if (selectedId === id && detail) return;
		loadToken += 1;
		selectedId = id;
		detail = null;
		messages = [];
		threadError = '';
		threadNotice = '';
		readByOpen = null;
		hasMore = false;
		draft = '';
		clearTimeout(readTimer);
		if (updateUrl) {
			window.history.replaceState(null, '', `/chat?conversation=${encodeURIComponent(id)}`);
		}
		await loadConversation(id);
	}

	async function loadConversation(id: string) {
		const token = ++loadToken;
		messagesLoading = true;
		threadError = '';
		try {
			const [nextDetail, list] = await Promise.all([
				api.getChatConversation(id),
				api.listChatMessages(id)
			]);
			if (token !== loadToken || selectedId !== id) return;
			applyDetail(nextDetail);
			messages = list;
			hasMore = list.length >= PAGE_SIZE;
			await scrollToBottom();
			queueRead(id);
			await refreshConversations();
		} catch (err) {
			if (token !== loadToken || selectedId !== id) return;
			if (err instanceof api.UnauthorizedError) return toLogin();
			if (err instanceof api.ApiError && err.status === 404) {
				clearSelection();
				threadNotice = 'Percakapan tidak ditemukan atau kamu bukan anggotanya.';
				await refreshConversations();
				return;
			}
			threadError = err instanceof Error ? err.message : 'Gagal memuat pesan.';
		} finally {
			if (token === loadToken) messagesLoading = false;
		}
	}

	async function refreshDetail() {
		const id = selectedId;
		if (!id) return;
		try {
			const next = await api.getChatConversation(id);
			if (selectedId !== id) return;
			applyDetail(next);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) return toLogin();
			if (err instanceof api.ApiError && err.status === 404) {
				clearSelection();
				threadNotice = 'Percakapan ini sudah tidak tersedia.';
				await refreshConversations();
			}
		}
	}

	function applyDetail(next: ConversationDetail) {
		detail = next;
		replaceConversation(next);
		const online = new Set(onlineIds);
		for (const member of next.members) if (member.online) online.add(member.id);
		onlineIds = [...online];
	}

	function goBack() {
		clearSelection();
		window.history.replaceState(null, '', '/chat');
	}

	function clearSelection() {
		loadToken += 1;
		selectedId = null;
		detail = null;
		messages = [];
		hasMore = false;
		threadError = '';
		readByOpen = null;
	}

	async function loadOlder() {
		const conversationId = selectedId;
		if (!conversationId || olderLoading || !hasMore || messages.length === 0) return;

		const before = messages[0].id;
		const container = scrollEl;
		const previousHeight = container?.scrollHeight ?? 0;
		const previousTop = container?.scrollTop ?? 0;
		olderLoading = true;

		try {
			const older = await api.listChatMessages(conversationId, { before, limit: PAGE_SIZE });
			if (selectedId !== conversationId) return;
			messages = mergeMessages(older, messages);
			hasMore = older.length >= PAGE_SIZE;
			await tick();
			if (container) container.scrollTop = previousTop + (container.scrollHeight - previousHeight);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) return toLogin();
			threadError = err instanceof Error ? err.message : 'Gagal memuat pesan lama.';
		} finally {
			olderLoading = false;
		}
	}

	async function sendMessage() {
		const conversationId = selectedId;
		const body = draft.trim();
		if (!conversationId || !body || sending) return;

		const optimistic: ChatMessage = {
			id: `local-${Date.now()}-${Math.random().toString(16).slice(2)}`,
			conversationId,
			senderId: me.id,
			body,
			createdAt: new Date().toISOString()
		};

		messages = mergeMessages(messages, [optimistic]);
		draft = '';
		sending = true;
		threadError = '';
		await scrollToBottom();
		if (textareaEl) textareaEl.style.height = 'auto';

		try {
			const saved = await api.sendChatMessage(conversationId, body);
			messages = mergeMessages(
				messages.filter((message) => message.id !== optimistic.id),
				[saved]
			);
			refreshConversationsSoon();
		} catch (err) {
			messages = messages.filter((message) => message.id !== optimistic.id);
			if (draft.trim() === '') draft = body;
			if (err instanceof api.UnauthorizedError) return toLogin();
			threadError = err instanceof Error ? err.message : 'Pesan gagal dikirim.';
		} finally {
			sending = false;
			await scrollToBottom();
		}
	}

	function onComposerKeydown(event: KeyboardEvent) {
		if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
			event.preventDefault();
			void sendMessage();
		}
	}

	function resizeComposer() {
		if (!textareaEl) return;
		textareaEl.style.height = 'auto';
		textareaEl.style.height = `${Math.min(textareaEl.scrollHeight, 160)}px`;
	}

	function queueRead(conversationId: string) {
		if (document.visibilityState !== 'visible') return;
		const lastMessage = [...messages]
			.reverse()
			.find((message) => !message.id.startsWith('local-'));
		if (!lastMessage || lastReadSent[conversationId] === lastMessage.id) return;

		lastReadSent[conversationId] = lastMessage.id;
		const target = lastMessage;
		clearTimeout(readTimer);
		readTimer = setTimeout(async () => {
			try {
				await api.markChatRead(conversationId, target.id);
				conversations = conversations.map((item) =>
					item.id === conversationId ? { ...item, unreadCount: 0 } : item
				);
				if (detail && detail.id === conversationId) {
					detail = {
						...detail,
						unreadCount: 0,
						members: detail.members.map((member) =>
							member.id === me.id
								? {
										...member,
										lastReadMessageId: target.id,
										lastReadCreatedAt: target.createdAt,
										lastReadAt: new Date().toISOString()
									}
								: member
						)
					};
				}
			} catch (err) {
				delete lastReadSent[conversationId];
				if (err instanceof api.UnauthorizedError) void toLogin();
			}
		}, 400);
	}

	async function refreshConversations() {
		try {
			const next = await api.listChatConversations();
			conversations = next;
			// A direct conversation can reappear after a new message or be
			// removed by the other participant.
			if (selectedId && !next.some((item) => item.id === selectedId) && !detail) {
				clearSelection();
			}
		} catch (err) {
			if (err instanceof api.UnauthorizedError) void toLogin();
		}
	}

	function refreshConversationsSoon() {
		clearTimeout(conversationTimer);
		conversationTimer = setTimeout(() => void refreshConversations(), 300);
	}

	async function catchUp() {
		const conversationId = selectedId;
		if (!conversationId) return;
		let cursor = [...messages]
			.reverse()
			.find((message) => !message.id.startsWith('local-'))?.id;
		const stick = isNearBottom();
		let received = 0;

		try {
			// One page is not enough after a long disconnect; keep paging until
			// the server returns a short page. The cap prevents a runaway loop
			// if the data keeps changing underneath us.
			for (let page = 0; page < 10; page += 1) {
				const list = await api.listChatMessages(
					conversationId,
					cursor ? { after: cursor, limit: PAGE_SIZE } : { limit: PAGE_SIZE }
				);
				if (selectedId !== conversationId) return;
				if (list.length === 0) break;

				messages = mergeMessages(messages, list);
				received += list.length;
				cursor = list[list.length - 1].id;
				if (list.length < PAGE_SIZE) break;
			}

			if (received === 0) return;
			if (stick) void scrollToBottom(true);
			queueRead(conversationId);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) void toLogin();
		}
	}

	async function createGroup(title: string, memberIds: string[]) {
		actionBusy = true;
		actionError = '';
		try {
			const created = await api.createChatGroup({ title, memberIds });
			newChatOpen = false;
			await refreshConversations();
			await selectConversation(created.id, true);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) return toLogin();
			actionError = err instanceof Error ? err.message : 'Gagal membuat grup.';
		} finally {
			actionBusy = false;
		}
	}

	async function startDirect(userId: string) {
		actionBusy = true;
		actionError = '';
		try {
			const started = await api.startChatDirect(userId);
			newChatOpen = false;
			await refreshConversations();
			await selectConversation(started.id, true);
		} catch (err) {
			if (err instanceof api.UnauthorizedError) return toLogin();
			actionError = err instanceof Error ? err.message : 'Gagal memulai chat.';
		} finally {
			actionBusy = false;
		}
	}

	async function renameConversation(title: string): Promise<boolean> {
		if (!detail) return false;
		actionBusy = true;
		actionError = '';
		try {
			const next = await api.updateChatConversation(detail.id, { title });
			applyDetail(next);
			await refreshConversations();
			return true;
		} catch (err) {
			if (err instanceof api.UnauthorizedError) void toLogin();
			else actionError = err instanceof Error ? err.message : 'Gagal mengganti nama grup.';
			return false;
		} finally {
			actionBusy = false;
		}
	}

	async function addMembers(userIds: string[]): Promise<boolean> {
		if (!detail) return false;
		actionBusy = true;
		actionError = '';
		try {
			const next = await api.addChatMembers(detail.id, userIds);
			applyDetail(next);
			await refreshConversations();
			return true;
		} catch (err) {
			if (err instanceof api.UnauthorizedError) void toLogin();
			else actionError = err instanceof Error ? err.message : 'Gagal menambah anggota.';
			return false;
		} finally {
			actionBusy = false;
		}
	}

	async function removeMember(userId: string): Promise<boolean> {
		if (!detail) return false;
		actionBusy = true;
		actionError = '';
		try {
			await api.removeChatMember(detail.id, userId);
			await refreshDetail();
			await refreshConversations();
			return true;
		} catch (err) {
			if (err instanceof api.UnauthorizedError) void toLogin();
			else actionError = err instanceof Error ? err.message : 'Gagal mengeluarkan anggota.';
			return false;
		} finally {
			actionBusy = false;
		}
	}

	async function leaveGroup(): Promise<boolean> {
		if (!detail) return false;
		actionBusy = true;
		actionError = '';
		try {
			await api.removeChatMember(detail.id, me.id);
			membersOpen = false;
			clearSelection();
			await refreshConversations();
			return true;
		} catch (err) {
			if (err instanceof api.UnauthorizedError) void toLogin();
			else actionError = err instanceof Error ? err.message : 'Gagal keluar dari grup.';
			return false;
		} finally {
			actionBusy = false;
		}
	}

	async function deleteGroup(): Promise<boolean> {
		if (!detail) return false;
		actionBusy = true;
		actionError = '';
		try {
			await api.deleteChatConversation(detail.id);
			membersOpen = false;
			clearSelection();
			await refreshConversations();
			return true;
		} catch (err) {
			if (err instanceof api.UnauthorizedError) void toLogin();
			else actionError = err instanceof Error ? err.message : 'Gagal menghapus grup.';
			return false;
		} finally {
			actionBusy = false;
		}
	}

	async function hideDirect() {
		if (!detail || detail.kind !== 'direct') return;
		actionBusy = true;
		actionError = '';
		try {
			await api.deleteChatConversation(detail.id);
			hideDirectOpen = false;
			clearSelection();
			await refreshConversations();
		} catch (err) {
			if (err instanceof api.UnauthorizedError) return toLogin();
			actionError = err instanceof Error ? err.message : 'Gagal menghapus chat.';
		} finally {
			actionBusy = false;
		}
	}

	function replaceConversation(next: ConversationDetail | ConversationSummary) {
		const summary: ConversationSummary = {
			id: next.id,
			kind: next.kind,
			title: next.title,
			createdBy: next.createdBy,
			createdAt: next.createdAt,
			updatedAt: next.updatedAt,
			memberCount: next.memberCount,
			memberIds: next.memberIds,
			onlineCount: next.onlineCount,
			unreadCount: next.unreadCount,
			lastMessage: next.lastMessage,
			directPeer: next.directPeer
		};
		conversations = [
			summary,
			...conversations.filter((item) => item.id !== next.id)
		].sort((a, b) => {
			const aTime = a.lastMessage?.createdAt ?? a.updatedAt;
			const bTime = b.lastMessage?.createdAt ?? b.updatedAt;
			return bTime.localeCompare(aTime);
		});
	}

	function applyPresence(userId: string, online: boolean) {
		if (online) {
			if (!onlineIds.includes(userId)) onlineIds = [...onlineIds, userId];
		} else {
			onlineIds = onlineIds.filter((id) => id !== userId);
		}
		if (detail?.members.some((member) => member.id === userId)) {
			detail = {
				...detail,
				members: detail.members.map((member) =>
					member.id === userId ? { ...member, online } : member
				)
			};
		}
	}

	function onVisibilityChange() {
		if (document.visibilityState === 'visible' && selectedId) queueRead(selectedId);
	}

	function onFocus() {
		if (selectedId) queueRead(selectedId);
	}

	function parseEvent<T>(event: MessageEvent): T | null {
		try {
			return JSON.parse(event.data) as T;
		} catch {
			return null;
		}
	}

	function mergeMessages(...groups: ChatMessage[][]): ChatMessage[] {
		const byId = new Map<string, ChatMessage>();
		for (const group of groups) {
			for (const message of group) byId.set(message.id, message);
		}
		return [...byId.values()].sort((a, b) => {
			const byTime = a.createdAt.localeCompare(b.createdAt);
			return byTime !== 0 ? byTime : a.id.localeCompare(b.id);
		});
	}

	function isNearBottom(): boolean {
		if (!scrollEl) return true;
		return scrollEl.scrollHeight - scrollEl.scrollTop - scrollEl.clientHeight < 120;
	}

	async function scrollToBottom(smooth = false) {
		await tick();
		scrollEl?.scrollTo({ top: scrollEl.scrollHeight, behavior: smooth ? 'smooth' : 'auto' });
	}

	async function toLogin() {
		source?.close();
		const next = window.location.pathname + window.location.search;
		await goto(`/login?next=${encodeURIComponent(next)}`, { replaceState: true });
	}

	function initials(name: string): string {
		const parts = name.trim().split(/\s+/).filter(Boolean);
		if (parts.length === 0) return '?';
		if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
		return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
	}

	const avatarGradients = [
		'from-rose-500 to-orange-500',
		'from-sky-500 to-indigo-500',
		'from-emerald-500 to-teal-500',
		'from-violet-500 to-fuchsia-500',
		'from-amber-500 to-rose-500',
		'from-cyan-500 to-blue-500'
	];

	function avatarGradient(id: string): string {
		let hash = 0;
		for (let index = 0; index < id.length; index += 1) {
			hash = (hash * 31 + id.charCodeAt(index)) >>> 0;
		}
		return avatarGradients[hash % avatarGradients.length];
	}

	function formatTime(iso: string): string {
		const date = new Date(iso);
		return Number.isNaN(date.getTime()) ? '' : timeFormat.format(date);
	}

	function dayKey(iso: string): string {
		const date = new Date(iso);
		return `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`;
	}

	function dateLabel(iso: string): string {
		const date = new Date(iso);
		if (Number.isNaN(date.getTime())) return '';
		const now = new Date();
		if (dayKey(iso) === dayKey(now.toISOString())) return 'Hari ini';
		const yesterday = new Date(now.getTime() - 86_400_000);
		if (dayKey(iso) === dayKey(yesterday.toISOString())) return 'Kemarin';
		return date.getFullYear() === now.getFullYear()
			? shortDate.format(date)
			: longDate.format(date);
	}

	function directStatus(): string {
		const peer = active?.directPeer;
		if (!peer) return 'Percakapan langsung';
		if (activeDirectOnline) return 'Online';
		const seenIso = lastSeen[peer.id] ?? peer.lastSeenAt;
		if (!seenIso) return 'Offline';
		const seen = new Date(seenIso);
		if (Number.isNaN(seen.getTime())) return 'Offline';
		const diff = Date.now() - seen.getTime();
		if (diff < 60_000) return 'Terakhir dilihat baru saja';
		if (diff < 3_600_000) return `Terakhir dilihat ${Math.floor(diff / 60_000)} menit lalu`;
		if (diff < 86_400_000) return `Terakhir dilihat ${Math.floor(diff / 3_600_000)} jam lalu`;
		return `Terakhir dilihat ${shortDate.format(seen)}`;
	}

	function activeSubtitle(): string {
		if (!active) return '';
		if (active.kind === 'group') {
			return `${active.memberCount} anggota · ${activeOnlineCount} online`;
		}
		return directStatus();
	}

	function conversationName(conversation: ConversationSummary): string {
		return conversation.kind === 'group'
			? conversation.title || 'Grup tanpa nama'
			: conversation.directPeer?.displayName || 'Percakapan';
	}

	function preview(conversation: ConversationSummary): string {
		const message = conversation.lastMessage;
		if (!message) return 'Belum ada pesan';
		const body = message.body.length > 60 ? `${message.body.slice(0, 60)}…` : message.body;
		if (message.senderId === me.id) return `Kamu: ${body}`;
		if (conversation.kind === 'group') {
			return `${senderName(message.senderId)}: ${body}`;
		}
		return body;
	}

	function senderName(userId: string): string {
		const member = detail?.members.find((item) => item.id === userId);
		if (member) return member.displayName;
		const user = users.find((item) => item.id === userId);
		return user?.displayName || 'Anggota';
	}

	function memberHasRead(member: ChatMember, message: ChatMessage): boolean {
		if (!member.lastReadCreatedAt || !member.lastReadMessageId) return false;
		if (message.createdAt < member.lastReadCreatedAt) return true;
		if (message.createdAt > member.lastReadCreatedAt) return false;
		return message.id <= member.lastReadMessageId;
	}

	function readersFor(message: ChatMessage): ChatMember[] {
		return activeMembers.filter(
			(member) => member.id !== me.id && memberHasRead(member, message)
		);
	}
</script>

<svelte:head>
	<title>{t('navChat')} · My Notes</title>
</svelte:head>

<div class="flex h-dvh overflow-hidden bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
	<aside
		class="{selectedId ? 'hidden lg:flex' : 'flex'} w-full shrink-0 flex-col border-slate-200/70 bg-white/80 backdrop-blur-xl lg:w-80 lg:border-r dark:border-slate-800 dark:bg-slate-950/70"
	>
		<div
			class="flex items-center gap-2.5 border-b border-slate-200/70 px-4 pb-3 dark:border-slate-800"
			style="padding-top: max(0.9rem, env(safe-area-inset-top));"
		>
			<a
				href="/"
				class="grid size-9 place-items-center rounded-xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-md shadow-indigo-500/25"
				aria-label={t('guestBackNotes')}
				title="Catatan"
			>
				<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="size-4.5" aria-hidden="true">
					<path d="M4 4h11a3 3 0 0 1 3 3v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z" />
					<path d="M18 20a2 2 0 0 0 2-2V7" />
					<path d="M8 8h6M8 12h6M8 16h4" />
				</svg>
			</a>
			<div class="min-w-0 flex-1">
				<h1 class="text-sm font-semibold tracking-tight">{t('navChat')}</h1>
				<p class="text-[11px] text-slate-500 dark:text-slate-400">
					{conversations.length} percakapan · {unreadTotal} belum dibaca
				</p>
			</div>
			<button
				type="button"
				onclick={() => {
					actionError = '';
					newChatOpen = true;
				}}
				class="grid size-9 shrink-0 place-items-center rounded-xl bg-slate-100 text-slate-600 transition hover:bg-indigo-50 hover:text-indigo-600 dark:bg-slate-800 dark:text-slate-300 dark:hover:bg-indigo-500/10 dark:hover:text-indigo-300"
				aria-label={t('chatNew')}
				title={t('chatNew')}
			>
				<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" class="size-4" aria-hidden="true">
					<path d="M12 5v14M5 12h14" />
				</svg>
			</button>
			<HeaderControls onLogout={logout} />
			<span
				class="grid size-9 shrink-0 place-items-center rounded-full bg-gradient-to-br {avatarGradient(
					me.id
				)} text-[11px] font-semibold text-white"
				title={me.displayName}
			>
				{initials(me.displayName)}
			</span>
		</div>

		<div class="flex items-center justify-between px-4 pt-3">
			<p class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">Percakapan</p>
			<span
				class="flex items-center gap-1 text-[10px] font-medium {sseState === 'online'
					? 'text-emerald-500'
					: sseState === 'connecting'
						? 'text-amber-500'
						: 'text-slate-400'}"
				title={sseState === 'online'
					? 'Terhubung langsung'
					: sseState === 'connecting'
						? 'Menghubungkan…'
						: 'Koneksi langsung terputus; memakai polling'}
			>
				<span class="size-1.5 rounded-full {sseState === 'online' ? 'bg-emerald-500' : sseState === 'connecting' ? 'bg-amber-500' : 'bg-slate-400'}"></span>
				{sseState === 'online' ? 'Live' : sseState === 'connecting' ? 'Menyambung' : 'Polling'}
			</span>
		</div>

		<div class="mt-2 min-h-0 flex-1 overflow-y-auto px-2 pb-4">
			{#if initialLoading}
				<div class="space-y-2 px-1 pt-1">
					{#each Array(6) as _}
						<div class="flex animate-pulse items-center gap-3 rounded-xl px-2 py-2.5">
							<div class="size-10 rounded-full bg-slate-200 dark:bg-slate-800"></div>
							<div class="flex-1 space-y-2">
								<div class="h-3 w-1/2 rounded bg-slate-200 dark:bg-slate-800"></div>
								<div class="h-2.5 w-3/4 rounded bg-slate-100 dark:bg-slate-800/70"></div>
							</div>
						</div>
					{/each}
				</div>
			{:else if error}
				<div class="px-3 py-6 text-center">
					<p class="text-sm text-rose-500">{error}</p>
					<button type="button" onclick={() => void bootstrap()} class="mt-3 rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:text-slate-300">
						Coba lagi
					</button>
				</div>
			{:else if conversations.length === 0}
				<div class="px-4 py-10 text-center">
					<p class="text-sm font-medium text-slate-600 dark:text-slate-300">{t('chatEmpty')}</p>
					<p class="mt-1 text-xs leading-relaxed text-slate-400">
						Mulai chat langsung atau buat grup lewat tombol + di atas.
					</p>
					<button
						type="button"
						onclick={() => {
							actionError = '';
							newChatOpen = true;
						}}
						class="mt-4 rounded-xl bg-indigo-500 px-3 py-2 text-xs font-semibold text-white"
					>
						Chat baru
					</button>
				</div>
			{:else}
				{#if threadNotice}
					<p class="mx-2 mb-2 rounded-xl bg-amber-50 px-3 py-2 text-[11px] text-amber-700 dark:bg-amber-500/10 dark:text-amber-300">
						{threadNotice}
					</p>
				{/if}
				{#each [{ key: 'group', label: 'Grup', items: groupConversations }, { key: 'direct', label: 'Langsung', items: directConversations }] as section}
					{#if section.items.length > 0}
						<p class="px-2 pb-1 pt-3 text-[10px] font-semibold uppercase tracking-wider text-slate-400">
							{section.label}
						</p>
						<div class="space-y-0.5">
							{#each section.items as conversation (conversation.id)}
								<button
									type="button"
									onclick={() => void selectConversation(conversation.id)}
									class="flex w-full items-center gap-3 rounded-xl px-2 py-2.5 text-left transition {selectedId ===
									conversation.id
										? 'bg-indigo-50 dark:bg-indigo-500/10'
										: 'hover:bg-slate-100/80 dark:hover:bg-slate-800/60'}"
									aria-current={selectedId === conversation.id ? 'true' : undefined}
								>
									<span class="relative shrink-0">
										<span class="grid size-10 place-items-center rounded-full bg-gradient-to-br {avatarGradient(
											conversation.kind === 'group'
												? conversation.id
												: conversation.directPeer?.id || conversation.id
										)} text-xs font-semibold text-white">
											{initials(conversationName(conversation))}
										</span>
										{#if conversation.kind === 'group' && conversation.memberIds.some((id) => onlineIds.includes(id))}
											<span class="absolute -bottom-0.5 -right-0.5 size-3 rounded-full border-2 border-white bg-emerald-500 dark:border-slate-950" aria-label={t('chatOnline')}></span>
										{:else if conversation.kind === 'direct' && conversation.directPeer && onlineIds.includes(conversation.directPeer.id)}
											<span class="absolute -bottom-0.5 -right-0.5 size-3 rounded-full border-2 border-white bg-emerald-500 dark:border-slate-950" aria-label="Online"></span>
										{/if}
									</span>
									<span class="min-w-0 flex-1">
										<span class="flex items-baseline gap-2">
											<span class="truncate text-[13px] font-semibold">{conversationName(conversation)}</span>
											<span class="ml-auto shrink-0 text-[10px] tabular-nums text-slate-400">
												{conversation.lastMessage ? formatTime(conversation.lastMessage.createdAt) : ''}
											</span>
										</span>
										<span class="mt-0.5 flex items-center gap-2">
											<span class="truncate text-[11px] {conversation.unreadCount > 0 ? 'font-medium text-slate-700 dark:text-slate-200' : 'text-slate-400 dark:text-slate-500'}">
												{preview(conversation)}
											</span>
											{#if conversation.unreadCount > 0}
												<span class="ml-auto grid min-w-5 shrink-0 place-items-center rounded-full bg-indigo-500 px-1.5 py-0.5 text-[10px] font-semibold text-white">
													{conversation.unreadCount}
												</span>
											{/if}
										</span>
									</span>
								</button>
							{/each}
						</div>
					{/if}
				{/each}
			{/if}
		</div>

		<p class="border-t border-slate-200/70 px-4 py-3 text-[10px] leading-relaxed text-slate-400 dark:border-slate-800 dark:text-slate-600">
			Pesan tersimpan sebagai teks biasa di server lokal. Siapa pun yang bisa membaca database bisa
			membacanya.
		</p>
	</aside>

	<section class="{selectedId ? 'flex' : 'hidden lg:flex'} min-w-0 flex-1 flex-col bg-slate-50/60 dark:bg-slate-950">
		{#if selectedId}
			<header
				class="flex items-center gap-3 border-b border-slate-200/70 bg-white/80 px-4 py-3 backdrop-blur-xl dark:border-slate-800 dark:bg-slate-950/70"
				style="padding-top: max(0.75rem, env(safe-area-inset-top));"
			>
				<button
					type="button"
					onclick={goBack}
					class="grid size-9 shrink-0 place-items-center rounded-xl text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 lg:hidden dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
					aria-label={t('chatBackList')}
				>
					<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="size-4.5" aria-hidden="true">
						<path d="m15 18-6-6 6-6" />
					</svg>
				</button>
				<span class="relative shrink-0">
					<span class="grid size-10 place-items-center rounded-full bg-gradient-to-br {avatarGradient(
						activeAvatarId || selectedId
					)} text-xs font-semibold text-white">
						{initials(activeTitle)}
					</span>
					{#if active?.kind === 'direct' && activeDirectOnline}
						<span class="absolute -bottom-0.5 -right-0.5 size-3 rounded-full border-2 border-white bg-emerald-500 dark:border-slate-950"></span>
					{/if}
				</span>
				<div class="min-w-0 flex-1">
					<p class="truncate text-sm font-semibold">{activeTitle}</p>
					<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">{activeSubtitle()}</p>
				</div>
				{#if active?.kind === 'group'}
					<button
						type="button"
						onclick={() => {
							actionError = '';
							membersOpen = true;
						}}
						class="shrink-0 rounded-lg border border-slate-200 px-2.5 py-1.5 text-[11px] font-medium text-slate-500 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:text-slate-400 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
					>
						Anggota
					</button>
				{:else}
					<button
						type="button"
						onclick={() => {
							actionError = '';
							hideDirectOpen = true;
						}}
						class="grid size-9 shrink-0 place-items-center rounded-xl text-slate-400 transition hover:bg-rose-50 hover:text-rose-500 dark:hover:bg-rose-500/10"
						aria-label="Hapus chat dari daftar"
						title="Hapus dari daftar"
					>
						<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" class="size-4.5" aria-hidden="true">
							<path d="M3 6h18" />
							<path d="M8 6V4h8v2" />
							<path d="M19 6l-1 14H6L5 6" />
							<path d="M10 11v5M14 11v5" />
						</svg>
					</button>
				{/if}
			</header>

			<div
				bind:this={scrollEl}
				class="min-h-0 flex-1 overflow-y-auto px-4 py-4"
				role="log"
				aria-live="polite"
				aria-label="Percakapan dengan {activeTitle}"
			>
				{#if messagesLoading}
					<div class="mx-auto max-w-2xl space-y-3">
						{#each Array(5) as _, index}
							<div class="flex {index % 2 === 0 ? 'justify-start' : 'justify-end'}">
								<div class="h-12 w-2/3 animate-pulse rounded-2xl bg-slate-200/70 dark:bg-slate-800/70"></div>
							</div>
						{/each}
					</div>
				{:else if threadError}
					<div class="mx-auto max-w-md py-10 text-center">
						<p class="text-sm text-rose-500">{threadError}</p>
						<button
							type="button"
							onclick={() => selectedId && void loadConversation(selectedId)}
							class="mt-3 rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:text-slate-300"
						>
							Muat ulang
						</button>
					</div>
				{:else if messages.length === 0}
					<div class="mx-auto max-w-sm py-12 text-center">
						<span class="mx-auto grid size-12 place-items-center rounded-2xl bg-indigo-50 text-indigo-500 dark:bg-indigo-500/10 dark:text-indigo-300">
							<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" class="size-6" aria-hidden="true">
								<path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2Z" />
							</svg>
						</span>
						<p class="mt-3 text-sm font-medium">
							{active?.kind === 'group' ? 'Mulai percakapan di grup ini' : `Mulai percakapan dengan ${activeTitle}`}
						</p>
						<p class="mt-1 text-xs leading-relaxed text-slate-400">
							{active?.kind === 'group'
								? `Pesan bisa dilihat oleh ${active.memberCount ?? 0} anggota grup.`
								: `Pesan hanya bisa dilihat oleh kamu dan ${activeTitle}.`}
						</p>
					</div>
				{:else}
					<div class="mx-auto max-w-3xl">
						{#if hasMore}
							<div class="mb-4 text-center">
								<button
									type="button"
									onclick={() => void loadOlder()}
									disabled={olderLoading}
									class="rounded-full border border-slate-200 bg-white px-3 py-1 text-[11px] font-medium text-slate-500 transition hover:border-indigo-200 hover:text-indigo-600 disabled:opacity-60 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400"
								>
									{olderLoading ? 'Memuat…' : 'Muat pesan lama'}
								</button>
							</div>
						{/if}

						{#each messages as message, index (message.id)}
							{@const previous = index > 0 ? messages[index - 1] : null}
							{@const mine = message.senderId === me.id}
							{@const readers = mine ? readersFor(message) : []}
							{@const showSender =
								!mine &&
								active?.kind === 'group' &&
								(!previous || previous.senderId !== message.senderId)}
							{#if !previous || dayKey(previous.createdAt) !== dayKey(message.createdAt)}
								<div class="my-4 flex items-center gap-3">
									<span class="h-px flex-1 bg-slate-200/80 dark:bg-slate-800"></span>
									<span class="text-[10px] font-medium text-slate-400">{dateLabel(message.createdAt)}</span>
									<span class="h-px flex-1 bg-slate-200/80 dark:bg-slate-800"></span>
								</div>
							{/if}
							<div class="mb-1.5 flex {mine ? 'justify-end' : 'justify-start'}">
								<div class="max-w-[85%] sm:max-w-[70%]">
									{#if showSender}
										<p class="mb-1 px-1 text-[10px] font-semibold text-slate-500 dark:text-slate-400">
											{senderName(message.senderId)}
										</p>
									{/if}
									<div
										class="rounded-2xl px-3.5 py-2 text-[13px] leading-relaxed shadow-sm {mine
											? 'rounded-br-md bg-gradient-to-br from-indigo-500 to-violet-500 text-white'
											: 'rounded-bl-md border border-slate-200/80 bg-white text-slate-700 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-200'}"
									>
										<p class="whitespace-pre-wrap break-words">{message.body}</p>
										<p class="mt-1 text-right text-[10px] tabular-nums {mine ? 'text-white/70' : 'text-slate-400 dark:text-slate-500'}">
											{formatTime(message.createdAt)}
											{#if mine}
												{#if readers.length > 0}
													· <button
														type="button"
														onclick={() =>
															(readByOpen = readByOpen === message.id ? null : message.id)}
														class="underline decoration-white/40 underline-offset-2 hover:decoration-white"
													>
														{active?.kind === 'group' ? `Dibaca ${readers.length}` : 'Dibaca'}
													</button>
												{:else}
													· Terkirim
												{/if}
											{/if}
										</p>
										{#if mine && readByOpen === message.id && readers.length > 0}
											<div class="mt-1.5 rounded-lg bg-white/10 px-2 py-1 text-[10px] text-white/85">
												<p class="font-semibold">{t('chatReadBy')}</p>
												<p class="mt-0.5">{readers.map((reader) => reader.displayName).join(', ')}</p>
											</div>
										{/if}
									</div>
								</div>
							</div>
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
				<div class="mx-auto flex max-w-3xl items-end gap-2">
					<textarea
						bind:this={textareaEl}
						bind:value={draft}
						oninput={resizeComposer}
						onkeydown={onComposerKeydown}
						rows="1"
						maxlength="4000"
						placeholder={t('chatMessagePlaceholder')}
						aria-label="Tulis pesan"
						class="max-h-40 min-h-10 flex-1 resize-none rounded-2xl border border-slate-200 bg-white px-3.5 py-2.5 text-[13px] leading-relaxed outline-none transition placeholder:text-slate-400 focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100 dark:border-slate-800 dark:bg-slate-900 dark:focus:border-indigo-500/60 dark:focus:ring-indigo-500/10"
					></textarea>
					<button
						type="submit"
						disabled={!draft.trim() || sending}
						class="grid size-10 shrink-0 place-items-center rounded-2xl bg-gradient-to-br from-indigo-500 to-violet-500 text-white shadow-md shadow-indigo-500/25 transition hover:brightness-110 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
						aria-label="Kirim pesan"
						title="Kirim pesan"
					>
						{#if sending}
							<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" class="size-4 animate-spin" aria-hidden="true">
								<path d="M21 12a9 9 0 1 1-6.2-8.56" />
							</svg>
						{:else}
							<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="size-4.5" aria-hidden="true">
								<path d="m22 2-7 20-4-9-9-4Z" />
								<path d="M22 2 11 13" />
							</svg>
						{/if}
					</button>
				</div>
				<div class="mx-auto mt-1.5 flex max-w-3xl items-center justify-between px-1 text-[10px] text-slate-400">
					<span>{t('chatEnterHint')}</span>
					<span class="tabular-nums {draft.length > 3600 ? 'text-amber-500' : ''}">{draft.length}/4000</span>
				</div>
			</form>
		{:else}
			<div class="grid flex-1 place-items-center px-6">
				<div class="max-w-sm text-center">
					<span class="mx-auto grid size-14 place-items-center rounded-3xl bg-white text-indigo-500 shadow-sm dark:bg-slate-900 dark:text-indigo-300">
						<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" class="size-7" aria-hidden="true">
							<path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2Z" />
							<path d="M8 9h8M8 13h5" />
						</svg>
					</span>
					<h2 class="mt-4 text-base font-semibold">{t('chatPickConversation')}</h2>
					<p class="mt-1.5 text-sm leading-relaxed text-slate-500 dark:text-slate-400">
						Pilih grup atau akun di samping, atau mulai chat baru. Titik hijau berarti akun sedang online.
					</p>
					{#if threadNotice}
						<p class="mt-3 text-xs text-amber-600 dark:text-amber-300">{threadNotice}</p>
					{/if}
					<p class="mt-4 text-[10px] leading-relaxed text-slate-400 dark:text-slate-600">
						Pesan tersimpan sebagai teks biasa di SQLite. Halaman ini tidak memuat enkripsi end-to-end.
					</p>
				</div>
			</div>
		{/if}
	</section>
	<AppFooter version={page.data.version} />
</div>

{#if newChatOpen}
	<ChatNewChatModal
		{users}
		busy={actionBusy}
		error={actionError}
		onCreateGroup={createGroup}
		onStartDirect={startDirect}
		onClose={() => {
			if (!actionBusy) newChatOpen = false;
		}}
	/>
{/if}

{#if membersOpen && detail && detail.kind === 'group'}
	<ChatMembersPanel
		conversation={detail}
		meId={me.id}
		{users}
		busy={actionBusy}
		error={actionError}
		onClose={() => {
			if (!actionBusy) membersOpen = false;
		}}
		onRename={renameConversation}
		onAddMembers={addMembers}
		onRemoveMember={removeMember}
		onLeave={leaveGroup}
		onDelete={deleteGroup}
	/>
{/if}

{#if hideDirectOpen}
	<ConfirmDialog
		title="Hapus chat dari daftar?"
		message={t('chatHideMessage')}
		confirmLabel="Hapus dari daftar"
		danger={true}
		busy={actionBusy}
		error={actionError}
		onConfirm={() => void hideDirect()}
		onCancel={() => {
			if (!actionBusy) hideDirectOpen = false;
		}}
	/>
{/if}
