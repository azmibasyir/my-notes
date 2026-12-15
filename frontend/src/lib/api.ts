import type {
	AiAgent,
	AiAgentInput,
	AiConfig,
	AiConversation,
	AiConversationDetail,
	AiMessage,
	AiReminder,
	AiReminderInput,
	AiSettings,
	AiUsageReport,
	ArisanDrawResult,
	ArisanGroup,
	ArisanList,
	ArisanParticipant,
	ArisanSettingsPatch,
	ArisanState,
	AuthConfig,
	ChatMessage,
	ChatUser,
	ConversationDetail,
	ConversationSummary,
	CreateUserInput,
	Note,
	NotePatch,
	SessionUser,
	Stats,
	UserPatch,
	UserSummary,
	VaultItem,
	VaultItemInput,
	VaultList,
	VaultStatus
} from './types';

/** Thrown on HTTP 401 so callers can send the user back to the login page. */
export class UnauthorizedError extends Error {
	constructor(message: string) {
		super(message);
		this.name = 'UnauthorizedError';
	}
}

/** Non-401 HTTP failure with the status code preserved for callers. */
export class ApiError extends Error {
	status: number;

	constructor(message: string, status: number) {
		super(message);
		this.name = 'ApiError';
		this.status = status;
	}
}

export interface ListParams {
	q?: string;
	tag?: string | null;
	archived?: boolean;
	pinned?: boolean;
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
	const headers = new Headers(init.headers);
	if (init.body !== undefined) headers.set('content-type', 'application/json');

	const response = await fetch(`/api${path}`, { ...init, headers });

	if (response.status === 204) return undefined as T;

	const body = await response.json().catch(() => null);
	if (!response.ok) {
		const message =
			body && typeof body.error === 'string'
				? body.error
				: `Permintaan gagal (${response.status}).`;
		throw response.status === 401
			? new UnauthorizedError(message)
			: new ApiError(message, response.status);
	}
	return body as T;
}

export async function listNotes(params: ListParams = {}): Promise<Note[]> {
	const search = new URLSearchParams();
	if (params.q) search.set('q', params.q);
	if (params.tag) search.set('tag', params.tag);
	if (params.archived) search.set('archived', 'true');
	if (params.pinned) search.set('pinned', 'true');

	const query = search.toString();
	const data = await request<{ notes: Note[] }>(`/notes${query ? `?${query}` : ''}`);
	return data.notes;
}

export async function getStats(): Promise<Stats> {
	return request<Stats>('/stats');
}

export async function createNote(input: NotePatch): Promise<Note> {
	return request<Note>('/notes', { method: 'POST', body: JSON.stringify(input) });
}

export async function updateNote(id: string, patch: NotePatch): Promise<Note> {
	return request<Note>(`/notes/${encodeURIComponent(id)}`, {
		method: 'PATCH',
		body: JSON.stringify(patch)
	});
}

export async function deleteNote(id: string): Promise<void> {
	await request<void>(`/notes/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export async function getAuthConfig(): Promise<AuthConfig> {
	return request<AuthConfig>('/auth/config');
}

export async function login(
	username: string,
	password: string,
	remember: boolean,
	turnstileToken?: string
): Promise<SessionUser> {
	const body: Record<string, unknown> = { username, password, remember };
	if (turnstileToken) body.turnstileToken = turnstileToken;

	return request<SessionUser>('/auth/login', {
		method: 'POST',
		body: JSON.stringify(body)
	});
}

export async function logout(): Promise<void> {
	await request<void>('/auth/logout', { method: 'POST' });
}

export async function getSession(): Promise<SessionUser> {
	return request<SessionUser>('/auth/me');
}

export async function listUsers(): Promise<UserSummary[]> {
	const data = await request<{ users: UserSummary[] }>('/users');
	return data.users;
}

export async function createUser(input: CreateUserInput): Promise<UserSummary> {
	return request<UserSummary>('/users', {
		method: 'POST',
		body: JSON.stringify(input)
	});
}

export async function updateUser(id: string, patch: UserPatch): Promise<UserSummary> {
	return request<UserSummary>(`/users/${encodeURIComponent(id)}`, {
		method: 'PATCH',
		body: JSON.stringify(patch)
	});
}

export async function resetUserPassword(id: string, password: string): Promise<void> {
	await request<void>(`/users/${encodeURIComponent(id)}/password`, {
		method: 'POST',
		body: JSON.stringify({ password })
	});
}

export async function listArisan(): Promise<ArisanList> {
	return request<ArisanList>('/arisan');
}

export async function getArisan(id: string): Promise<ArisanState> {
	return request<ArisanState>(`/arisan/${encodeURIComponent(id)}`);
}

export async function createArisan(name: string): Promise<ArisanGroup> {
	return request<ArisanGroup>('/arisan', {
		method: 'POST',
		body: JSON.stringify({ name })
	});
}

export async function deleteArisan(id: string): Promise<void> {
	await request<void>(`/arisan/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export async function saveArisanSettings(
	id: string,
	patch: ArisanSettingsPatch
): Promise<ArisanGroup> {
	return request<ArisanGroup>(`/arisan/${encodeURIComponent(id)}/settings`, {
		method: 'PUT',
		body: JSON.stringify(patch)
	});
}

export async function addArisanParticipant(
	groupId: string,
	name: string
): Promise<ArisanParticipant> {
	return request<ArisanParticipant>(`/arisan/${encodeURIComponent(groupId)}/participants`, {
		method: 'POST',
		body: JSON.stringify({ name })
	});
}

export async function removeArisanParticipant(groupId: string, id: string): Promise<void> {
	await request<void>(
		`/arisan/${encodeURIComponent(groupId)}/participants/${encodeURIComponent(id)}`,
		{ method: 'DELETE' }
	);
}

export async function drawArisan(groupId: string): Promise<ArisanDrawResult> {
	return request<ArisanDrawResult>(`/arisan/${encodeURIComponent(groupId)}/draw`, {
		method: 'POST'
	});
}

export async function resetLatestArisanDraw(groupId: string): Promise<ArisanState> {
	return request<ArisanState>(
		`/arisan/${encodeURIComponent(groupId)}/draws/latest/reset`,
		{ method: 'POST' }
	);
}

export async function resetArisanCycle(groupId: string): Promise<ArisanState> {
	return request<ArisanState>(`/arisan/${encodeURIComponent(groupId)}/reset`, {
		method: 'POST'
	});
}

export async function getVaultStatus(): Promise<VaultStatus> {
	return request<VaultStatus>('/vault/status');
}

export async function unlockVault(password: string): Promise<VaultStatus> {
	return request<VaultStatus>('/vault/unlock', {
		method: 'POST',
		body: JSON.stringify({ password })
	});
}

export async function lockVault(): Promise<void> {
	await request<void>('/vault/lock', { method: 'POST' });
}

export async function listVault(): Promise<VaultItem[]> {
	const data = await request<VaultList>('/vault');
	return data.items;
}

export async function createVaultItem(input: VaultItemInput): Promise<VaultItem> {
	return request<VaultItem>('/vault', { method: 'POST', body: JSON.stringify(input) });
}

export async function updateVaultItem(id: string, patch: VaultItemInput): Promise<VaultItem> {
	return request<VaultItem>(`/vault/${encodeURIComponent(id)}`, {
		method: 'PATCH',
		body: JSON.stringify(patch)
	});
}

export async function deleteVaultItem(id: string): Promise<void> {
	await request<void>(`/vault/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export async function listChatUsers(): Promise<ChatUser[]> {
	const data = await request<{ users: ChatUser[] }>('/chat/users');
	return data.users;
}

export async function listChatConversations(): Promise<ConversationSummary[]> {
	const data = await request<{ conversations: ConversationSummary[] }>('/chat/conversations');
	return data.conversations;
}

export async function getChatConversation(id: string): Promise<ConversationDetail> {
	const data = await request<{ conversation: ConversationDetail }>(
		`/chat/conversations/${encodeURIComponent(id)}`
	);
	return data.conversation;
}

export async function createChatGroup(input: {
	title: string;
	memberIds: string[];
}): Promise<ConversationDetail> {
	const data = await request<{ conversation: ConversationDetail }>('/chat/conversations', {
		method: 'POST',
		body: JSON.stringify(input)
	});
	return data.conversation;
}

export async function startChatDirect(userId: string): Promise<ConversationDetail> {
	const data = await request<{ conversation: ConversationDetail }>('/chat/conversations/direct', {
		method: 'POST',
		body: JSON.stringify({ userId })
	});
	return data.conversation;
}

export async function updateChatConversation(
	id: string,
	input: { title: string }
): Promise<ConversationDetail> {
	const data = await request<{ conversation: ConversationDetail }>(
		`/chat/conversations/${encodeURIComponent(id)}`,
		{ method: 'PATCH', body: JSON.stringify(input) }
	);
	return data.conversation;
}

export async function deleteChatConversation(id: string): Promise<void> {
	await request<void>(`/chat/conversations/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export interface ChatMessagesParams {
	before?: string;
	after?: string;
	limit?: number;
}

export async function listChatMessages(
	conversationId: string,
	params: ChatMessagesParams = {}
): Promise<ChatMessage[]> {
	const search = new URLSearchParams();
	if (params.before) search.set('before', params.before);
	if (params.after) search.set('after', params.after);
	if (params.limit) search.set('limit', String(params.limit));
	const query = search.toString();
	const suffix = query ? `?${query}` : '';

	const data = await request<{ messages: ChatMessage[] }>(
		`/chat/conversations/${encodeURIComponent(conversationId)}/messages${suffix}`
	);
	return data.messages;
}

export async function sendChatMessage(conversationId: string, body: string): Promise<ChatMessage> {
	return request<ChatMessage>(
		`/chat/conversations/${encodeURIComponent(conversationId)}/messages`,
		{ method: 'POST', body: JSON.stringify({ body }) }
	);
}

export async function markChatRead(
	conversationId: string,
	upToMessageId: string
): Promise<void> {
	await request<void>(`/chat/conversations/${encodeURIComponent(conversationId)}/read`, {
		method: 'POST',
		body: JSON.stringify({ upToMessageId })
	});
}

export async function addChatMembers(
	conversationId: string,
	userIds: string[]
): Promise<ConversationDetail> {
	const data = await request<{ conversation: ConversationDetail }>(
		`/chat/conversations/${encodeURIComponent(conversationId)}/members`,
		{ method: 'POST', body: JSON.stringify({ userIds }) }
	);
	return data.conversation;
}

export async function removeChatMember(
	conversationId: string,
	userId: string
): Promise<void> {
	await request<void>(
		`/chat/conversations/${encodeURIComponent(conversationId)}/members/${encodeURIComponent(userId)}`,
		{ method: 'DELETE' }
	);
}

// ---------------------------------------------------------------------------
// AI assistant
// ---------------------------------------------------------------------------

export async function getAiConfig(): Promise<AiConfig> {
	return request<AiConfig>('/ai/config');
}

export async function getAiSettings(): Promise<AiSettings> {
	return request<AiSettings>('/ai/settings');
}

export async function updateAiSettings(patch: Partial<AiSettings>): Promise<AiSettings> {
	return request<AiSettings>('/ai/settings', {
		method: 'PATCH',
		body: JSON.stringify(patch)
	});
}

export async function listAiConversations(): Promise<AiConversation[]> {
	const data = await request<{ conversations: AiConversation[] }>('/ai/conversations');
	return data.conversations;
}

export async function getAiConversation(id: string): Promise<AiConversationDetail> {
	return request<AiConversationDetail>(`/ai/conversations/${encodeURIComponent(id)}`);
}

export async function createAiConversation(
	title = '',
	agentId?: string
): Promise<AiConversation> {
	return request<AiConversation>('/ai/conversations', {
		method: 'POST',
		body: JSON.stringify(agentId ? { title, agentId } : { title })
	});
}

export async function updateAiConversation(
	id: string,
	patch: { title?: string; archived?: boolean }
): Promise<AiConversation> {
	return request<AiConversation>(`/ai/conversations/${encodeURIComponent(id)}`, {
		method: 'PATCH',
		body: JSON.stringify(patch)
	});
}

export async function deleteAiConversation(id: string): Promise<void> {
	await request<void>(`/ai/conversations/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export async function listAiAgents(): Promise<AiAgent[]> {
	const data = await request<{ agents: AiAgent[] }>('/ai/agents');
	return data.agents;
}

export async function getAiAgent(id: string): Promise<AiAgent> {
	return request<AiAgent>(`/ai/agents/${encodeURIComponent(id)}`);
}

export async function createAiAgent(input: AiAgentInput): Promise<AiAgent> {
	return request<AiAgent>('/ai/agents', { method: 'POST', body: JSON.stringify(input) });
}

export async function updateAiAgent(
	id: string,
	patch: Partial<AiAgentInput> & { enabled?: boolean }
): Promise<AiAgent> {
	return request<AiAgent>(`/ai/agents/${encodeURIComponent(id)}`, {
		method: 'PATCH',
		body: JSON.stringify(patch)
	});
}

export async function deleteAiAgent(id: string): Promise<void> {
	await request<void>(`/ai/agents/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export interface AiReminderListParams {
	status?: 'active' | 'done' | 'dismissed';
	agentId?: string | null;
	dueBefore?: string;
}

export async function listAiReminders(params: AiReminderListParams = {}): Promise<AiReminder[]> {
	const search = new URLSearchParams();
	if (params.status) search.set('status', params.status);
	if (params.agentId) search.set('agentId', params.agentId);
	if (params.dueBefore) search.set('dueBefore', params.dueBefore);
	const query = search.toString();
	const data = await request<{ reminders: AiReminder[] }>(
		`/ai/reminders${query ? `?${query}` : ''}`
	);
	return data.reminders;
}

export async function createAiReminder(input: AiReminderInput): Promise<AiReminder> {
	return request<AiReminder>('/ai/reminders', {
		method: 'POST',
		body: JSON.stringify(input)
	});
}

export async function updateAiReminder(
	id: string,
	patch: Partial<AiReminderInput>
): Promise<AiReminder> {
	return request<AiReminder>(`/ai/reminders/${encodeURIComponent(id)}`, {
		method: 'PATCH',
		body: JSON.stringify(patch)
	});
}

export async function ackAiReminder(id: string): Promise<AiReminder> {
	return request<AiReminder>(`/ai/reminders/${encodeURIComponent(id)}/ack`, { method: 'POST' });
}

export async function completeAiReminder(id: string): Promise<AiReminder> {
	return request<AiReminder>(`/ai/reminders/${encodeURIComponent(id)}/done`, { method: 'POST' });
}

export async function deleteAiReminder(id: string): Promise<void> {
	await request<void>(`/ai/reminders/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

/** Due, unacknowledged reminders used by the banner and the sidebar badge. */
export async function getAiNotifications(): Promise<AiReminder[]> {
	const data = await request<{ reminders: AiReminder[] }>('/ai/notifications');
	return data.reminders;
}

export async function getAiUsageAll(): Promise<AiUsageReport> {
	return request<AiUsageReport>('/ai/usage/all');
}

export interface AiStreamMeta {
	userMessageId: string;
	assistantMessageId: string;
	providerId: string;
	model: string;
}

export interface AiStreamHandlers {
	onMeta?: (meta: AiStreamMeta) => void;
	onDelta?: (text: string) => void;
	onDone?: (message: AiMessage) => void;
	onError?: (code: string) => void;
}

/** Parses an SSE body from the AI endpoints and dispatches typed events. */
async function streamAi(
	path: string,
	payload: Record<string, unknown> | undefined,
	handlers: AiStreamHandlers,
	signal?: AbortSignal
): Promise<void> {
	const headers = new Headers({ accept: 'text/event-stream' });
	if (payload !== undefined) headers.set('content-type', 'application/json');

	let response: Response;
	try {
		response = await fetch(`/api${path}`, {
			method: 'POST',
			headers,
			body: payload === undefined ? undefined : JSON.stringify(payload),
			signal
		});
	} catch (error) {
		if (signal?.aborted) return;
		throw new ApiError(
			error instanceof Error ? error.message : 'Tidak dapat terhubung ke server API.',
			0
		);
	}

	if (!response.ok) {
		const body = await response.json().catch(() => null);
		const message =
			body && typeof body.error === 'string'
				? body.error
				: `Permintaan gagal (${response.status}).`;
		throw response.status === 401
			? new UnauthorizedError(message)
			: new ApiError(message, response.status);
	}

	if (!response.body) throw new ApiError('Server tidak mengirim stream.', 0);

	const reader = response.body.getReader();
	const decoder = new TextDecoder();
	let buffer = '';
	let finished = false;

	const dispatch = (block: string): boolean => {
		let event = 'message';
		const data: string[] = [];
		for (const line of block.split(/\r?\n/)) {
			if (line.startsWith('event:')) event = line.slice(6).trim();
			else if (line.startsWith('data:')) data.push(line.slice(5).replace(/^ /, ''));
		}
		if (data.length === 0) return true;

		let parsed: unknown;
		try {
			parsed = JSON.parse(data.join('\n'));
		} catch {
			return true;
		}

		if (event === 'meta') {
			handlers.onMeta?.(parsed as AiStreamMeta);
		} else if (event === 'delta') {
			const text = (parsed as { text?: unknown }).text;
			if (typeof text === 'string') handlers.onDelta?.(text);
		} else if (event === 'done') {
			const message = (parsed as { message?: AiMessage }).message;
			if (message) handlers.onDone?.(message);
			return false;
		} else if (event === 'error') {
			const code = (parsed as { code?: unknown }).code;
			handlers.onError?.(typeof code === 'string' ? code : 'provider_error');
			return false;
		}
		return true;
	};

	try {
		while (!finished) {
			const { done, value } = await reader.read();
			if (done) break;
			buffer += decoder.decode(value, { stream: true });

			let separator = buffer.match(/\r?\n\r?\n/);
			while (separator && separator.index !== undefined) {
				const block = buffer.slice(0, separator.index);
				buffer = buffer.slice(separator.index + separator[0].length);
				if (!dispatch(block)) {
					finished = true;
					break;
				}
				separator = buffer.match(/\r?\n\r?\n/);
			}
		}
		if (!finished && buffer.trim()) dispatch(buffer);
	} catch (error) {
		if (signal?.aborted) return;
		throw error;
	} finally {
		reader.releaseLock();
	}
}

export function sendAiMessage(
	conversationId: string,
	content: string,
	handlers: AiStreamHandlers,
	signal?: AbortSignal
): Promise<void> {
	return streamAi(
		`/ai/conversations/${encodeURIComponent(conversationId)}/messages`,
		{ content },
		handlers,
		signal
	);
}

export function retryAiMessage(
	conversationId: string,
	messageId: string,
	handlers: AiStreamHandlers,
	signal?: AbortSignal
): Promise<void> {
	return streamAi(
		`/ai/conversations/${encodeURIComponent(conversationId)}/messages/${encodeURIComponent(messageId)}/retry`,
		undefined,
		handlers,
		signal
	);
}
