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
	Bill,
	BillInput,
	BillWithSplit,
	ChatMessage,
	ChatUser,
	ConversationDetail,
	ConversationSummary,
	CreateUserInput,
	Invoice,
	InvoiceInput,
	InvoiceList,
	InvoiceListParams,
	InvoicePayment,
	InvoiceStats,
	KontrakanBillingResult,
	KontrakanContract,
	KontrakanDashboard,
	KontrakanExpense,
	KontrakanInvoiceStatus,
	KontrakanProperty,
	KontrakanReport,
	KontrakanRoom,
	KontrakanTenant,
	PaymentInput,
	ParsedReceipt,
	PublicShare,
	IssuerProfile,
	IssuerProfileInput,
	Customer,
	CustomerInput,
	CustomerList,
	RoleSummary,
	TaxCatalogue,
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

export async function listRoles(): Promise<RoleSummary[]> {
	const data = await request<{ roles: RoleSummary[] }>('/roles');
	return data.roles;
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

// ---------------------------------------------------------------------------
// Invoice (proxied to the Go invoice service)
// ---------------------------------------------------------------------------

export async function listInvoices(params: InvoiceListParams = {}): Promise<InvoiceList> {
	const search = new URLSearchParams();
	if (params.status) search.set('status', params.status);
	if (params.q) search.set('q', params.q);
	if (params.number) search.set('number', params.number);
	if (params.customer) search.set('customer', params.customer);
	if (params.date_from) search.set('date_from', params.date_from);
	if (params.date_to) search.set('date_to', params.date_to);
	if (params.due_from) search.set('due_from', params.due_from);
	if (params.due_to) search.set('due_to', params.due_to);
	if (params.amount !== undefined) search.set('amount', String(params.amount));
	if (params.deleted) search.set('deleted', 'true');
	if (params.sort) search.set('sort', params.sort);
	if (params.order) search.set('order', params.order);
	if (params.limit !== undefined) search.set('limit', String(params.limit));
	if (params.offset !== undefined) search.set('offset', String(params.offset));
	const query = search.toString();
	return request<InvoiceList>(`/invoices${query ? `?${query}` : ''}`);
}

export async function getInvoice(id: number | string): Promise<Invoice> {
	const data = await request<{ invoice: Invoice }>(`/invoices/${encodeURIComponent(String(id))}`);
	return data.invoice;
}

export async function createInvoice(input: InvoiceInput): Promise<Invoice> {
	const data = await request<{ invoice: Invoice }>('/invoices', {
		method: 'POST',
		body: JSON.stringify(input)
	});
	return data.invoice;
}

export async function updateInvoice(id: number | string, input: InvoiceInput): Promise<Invoice> {
	const data = await request<{ invoice: Invoice }>(`/invoices/${encodeURIComponent(String(id))}`, {
		method: 'PUT',
		body: JSON.stringify(input)
	});
	return data.invoice;
}

export async function deleteInvoice(id: number | string): Promise<void> {
	await request<void>(`/invoices/${encodeURIComponent(String(id))}`, { method: 'DELETE' });
}

export interface BulkDeleteResult {
	deleted: number[];
	failed: { id: number; code: string; message: string }[];
}

export async function bulkDeleteInvoices(ids: number[]): Promise<BulkDeleteResult> {
	return request<BulkDeleteResult>('/invoices/delete-many', {
		method: 'POST',
		body: JSON.stringify({ ids })
	});
}

export async function duplicateInvoice(id: number | string): Promise<Invoice> {
	const data = await request<{ invoice: Invoice }>(
		`/invoices/${encodeURIComponent(String(id))}/duplicate`,
		{ method: 'POST' }
	);
	return data.invoice;
}

export async function restoreInvoice(id: number | string): Promise<Invoice> {
	const data = await request<{ invoice: Invoice }>(
		`/invoices/${encodeURIComponent(String(id))}/restore`,
		{ method: 'POST' }
	);
	return data.invoice;
}

export async function finalizeInvoice(
	id: number | string,
	idempotencyKey?: string
): Promise<{ invoice: Invoice; replayed: boolean }> {
	const headers: Record<string, string> = {};
	if (idempotencyKey) headers['Idempotency-Key'] = idempotencyKey;
	return request<{ invoice: Invoice; replayed: boolean }>(
		`/invoices/${encodeURIComponent(String(id))}/finalize`,
		{ method: 'POST', headers }
	);
}

export async function revertInvoiceToDraft(id: number | string): Promise<Invoice> {
	const data = await request<{ invoice: Invoice }>(
		`/invoices/${encodeURIComponent(String(id))}/revert-to-draft`,
		{ method: 'POST' }
	);
	return data.invoice;
}

export async function cancelInvoice(id: number | string, reason: string): Promise<Invoice> {
	const data = await request<{ invoice: Invoice }>(
		`/invoices/${encodeURIComponent(String(id))}/cancel`,
		{ method: 'POST', body: JSON.stringify({ reason }) }
	);
	return data.invoice;
}

export async function addInvoicePayment(
	id: number | string,
	input: PaymentInput,
	idempotencyKey?: string
): Promise<{ invoice: Invoice; payment: InvoicePayment; replayed: boolean }> {
	const headers: Record<string, string> = {};
	if (idempotencyKey) headers['Idempotency-Key'] = idempotencyKey;
	return request<{ invoice: Invoice; payment: InvoicePayment; replayed: boolean }>(
		`/invoices/${encodeURIComponent(String(id))}/payments`,
		{ method: 'POST', headers, body: JSON.stringify(input) }
	);
}

export async function listInvoicePayments(
	id: number | string
): Promise<{ items: InvoicePayment[]; total: number }> {
	return request<{ items: InvoicePayment[]; total: number }>(
		`/invoices/${encodeURIComponent(String(id))}/payments`
	);
}

/* ---------------- Invoice customers ---------------- */

export async function listCustomers(q = '', limit = 50, offset = 0): Promise<CustomerList> {
	const search = new URLSearchParams();
	if (q) search.set('q', q);
	if (limit !== 50) search.set('limit', String(limit));
	if (offset) search.set('offset', String(offset));
	const query = search.toString();
	return request<CustomerList>(`/customers${query ? `?${query}` : ''}`);
}

export async function getCustomer(id: number): Promise<Customer> {
	const data = await request<{ customer: Customer }>(`/customers/${id}`);
	return data.customer;
}

export async function createCustomer(input: CustomerInput): Promise<Customer> {
	const data = await request<{ customer: Customer }>('/customers', {
		method: 'POST',
		body: JSON.stringify(input)
	});
	return data.customer;
}

export async function updateCustomer(id: number, input: CustomerInput): Promise<Customer> {
	const data = await request<{ customer: Customer }>(`/customers/${id}`, {
		method: 'PUT',
		body: JSON.stringify(input)
	});
	return data.customer;
}

export async function deleteCustomer(id: number): Promise<void> {
	await request<void>(`/customers/${id}`, { method: 'DELETE' });
}

export async function setInvoiceSignature(
	id: number | string,
	block: { signature: string; signature_caption: string; show_npwp: boolean }
): Promise<Invoice> {
	const data = await request<{ invoice: Invoice }>(
		`/invoices/${encodeURIComponent(String(id))}/signature`,
		{ method: 'PUT', body: JSON.stringify(block) }
	);
	return data.invoice;
}

export async function getIssuerProfile(): Promise<IssuerProfile> {
	const data = await request<{ profile: IssuerProfile }>('/issuer-profile');
	return data.profile;
}

export async function saveIssuerProfile(input: IssuerProfileInput): Promise<IssuerProfile> {
	const data = await request<{ profile: IssuerProfile }>('/issuer-profile', {
		method: 'PUT',
		body: JSON.stringify(input)
	});
	return data.profile;
}

export async function getInvoiceStats(): Promise<InvoiceStats> {
	return request<InvoiceStats>('/invoices/stats');
}

export async function getNextInvoiceNumber(): Promise<string> {
	const data = await request<{ number: string }>('/invoices/next-number');
	return data.number;
}

export async function getInvoiceTaxes(): Promise<TaxCatalogue> {
	return request<TaxCatalogue>('/invoices/taxes');
}

/** Generate a UUID for Idempotency-Key headers (crypto.randomUUID when available). */
export function newIdempotencyKey(): string {
	const c = (globalThis as { crypto?: Crypto }).crypto;
	if (c && typeof c.randomUUID === 'function') return c.randomUUID();
	return `idem-${Date.now()}-${Math.random().toString(36).slice(2)}`;
}

// ---------------------------------------------------------------------------
// Kontrakan (proxied to the Go kontrakan service)
// ---------------------------------------------------------------------------

async function kontrakan<T>(path: string, init: RequestInit = {}): Promise<T> {
	const headers = new Headers(init.headers);
	if (init.body !== undefined) headers.set('content-type', 'application/json');
	const response = await fetch(`/api/kontrakan${path}`, { ...init, headers });
	const body = await response.json().catch(() => null);
	if (!response.ok) {
		const message =
			body && typeof body.error === 'string'
				? body.error
				: body?.error?.message ?? `Permintaan gagal (${response.status}).`;
		throw response.status === 401
			? new UnauthorizedError(message)
			: new ApiError(message, response.status);
	}
	return body as T;
}

export async function listProperties(): Promise<KontrakanProperty[]> {
	return (await kontrakan<{ items: KontrakanProperty[] }>('/properties')).items ?? [];
}

export async function createProperty(input: { name: string; address: string; notes: string }): Promise<number> {
	return (await kontrakan<{ id: number }>('/properties', { method: 'POST', body: JSON.stringify(input) })).id;
}

export async function updateProperty(id: number, input: { name: string; address: string; notes: string }): Promise<void> {
	await kontrakan<void>(`/properties/${id}`, { method: 'PUT', body: JSON.stringify(input) });
}

export async function deleteProperty(id: number): Promise<void> {
	await kontrakan<void>(`/properties/${id}`, { method: 'DELETE' });
}

export async function listRooms(propertyId?: number): Promise<KontrakanRoom[]> {
	const q = propertyId ? `?property_id=${propertyId}` : '';
	return (await kontrakan<{ items: KontrakanRoom[] }>(`/rooms${q}`)).items ?? [];
}

export interface KontrakanRoomInput {
	property_id: number;
	name: string;
	floor: string;
	type: string;
	monthly_rent: number;
	deposit_amount: number;
	status: string;
	notes: string;
}

export async function createRoom(input: KontrakanRoomInput): Promise<number> {
	return (await kontrakan<{ id: number }>('/rooms', { method: 'POST', body: JSON.stringify(input) })).id;
}

export async function updateRoom(id: number, input: KontrakanRoomInput): Promise<void> {
	await kontrakan<void>(`/rooms/${id}`, { method: 'PUT', body: JSON.stringify(input) });
}

export async function deleteRoom(id: number): Promise<void> {
	await kontrakan<void>(`/rooms/${id}`, { method: 'DELETE' });
}

export async function setRoomStatus(id: number, status: string): Promise<void> {
	await kontrakan<void>(`/rooms/${id}/status`, { method: 'POST', body: JSON.stringify({ status }) });
}

export async function listTenants(): Promise<KontrakanTenant[]> {
	return (await kontrakan<{ items: KontrakanTenant[] }>('/tenants')).items ?? [];
}

export interface KontrakanTenantInput {
	full_name: string;
	phone: string;
	id_number: string;
	email: string;
	emergency_contact: string;
	notes: string;
}

export async function createTenant(input: KontrakanTenantInput): Promise<number> {
	return (await kontrakan<{ id: number }>('/tenants', { method: 'POST', body: JSON.stringify(input) })).id;
}

export async function updateTenant(id: number, input: KontrakanTenantInput): Promise<void> {
	await kontrakan<void>(`/tenants/${id}`, { method: 'PUT', body: JSON.stringify(input) });
}

export async function deleteTenant(id: number): Promise<void> {
	await kontrakan<void>(`/tenants/${id}`, { method: 'DELETE' });
}

export async function listContracts(status?: string): Promise<KontrakanContract[]> {
	const q = status ? `?status=${encodeURIComponent(status)}` : '';
	return (await kontrakan<{ items: KontrakanContract[] }>(`/contracts${q}`)).items ?? [];
}

export interface KontrakanContractInput {
	room_id?: number;
	tenant_id?: number;
	start_date: string;
	end_date: string;
	monthly_rent: number;
	deposit_amount: number;
	deposit_paid: number;
	billing_day: number;
	notes: string;
}

export async function createContract(input: KontrakanContractInput): Promise<number> {
	return (await kontrakan<{ id: number }>('/contracts', { method: 'POST', body: JSON.stringify(input) })).id;
}

export async function endContract(id: number): Promise<void> {
	await kontrakan<void>(`/contracts/${id}/end`, { method: 'POST' });
}

export async function renewContract(id: number, input: KontrakanContractInput): Promise<number> {
	return (await kontrakan<{ id: number }>(`/contracts/${id}/renew`, { method: 'POST', body: JSON.stringify(input) })).id;
}

export async function listExpenses(params: { from?: string; to?: string; property_id?: number } = {}): Promise<KontrakanExpense[]> {
	const search = new URLSearchParams();
	if (params.from) search.set('from', params.from);
	if (params.to) search.set('to', params.to);
	if (params.property_id) search.set('property_id', String(params.property_id));
	const q = search.toString();
	return (await kontrakan<{ items: KontrakanExpense[] }>(`/expenses${q ? `?${q}` : ''}`)).items ?? [];
}

export async function createExpense(input: {
	property_id: number;
	date: string;
	category: string;
	amount: number;
	description: string;
}): Promise<number> {
	return (await kontrakan<{ id: number }>('/expenses', { method: 'POST', body: JSON.stringify(input) })).id;
}

export async function deleteExpense(id: number): Promise<void> {
	await kontrakan<void>(`/expenses/${id}`, { method: 'DELETE' });
}

export async function generateBilling(period?: string): Promise<KontrakanBillingResult[]> {
	return (await kontrakan<{ results: KontrakanBillingResult[] }>('/billing/generate', {
		method: 'POST',
		body: JSON.stringify({ period: period ?? '' })
	})).results ?? [];
}

export async function billingStatus(period?: string): Promise<KontrakanInvoiceStatus[]> {
	const q = period ? `?period=${encodeURIComponent(period)}` : '';
	return (await kontrakan<{ items: KontrakanInvoiceStatus[] }>(`/billing/status${q}`)).items ?? [];
}

export async function getKontrakanDashboard(): Promise<KontrakanDashboard> {
	return kontrakan<KontrakanDashboard>('/dashboard');
}

export async function getKontrakanReport(from?: string, to?: string): Promise<KontrakanReport> {
	const search = new URLSearchParams();
	if (from) search.set('from', from);
	if (to) search.set('to', to);
	const q = search.toString();
	return kontrakan<KontrakanReport>(`/reports/monthly${q ? `?${q}` : ''}`);
}

/* ---------------- BagiBill ---------------- */

export async function listBills(): Promise<Bill[]> {
	const data = await request<{ bills: Bill[] }>('/billsplit/bills');
	return data.bills ?? [];
}

export async function getBill(id: string): Promise<BillWithSplit> {
	return request<BillWithSplit>(`/billsplit/bills/${encodeURIComponent(id)}`);
}

export async function createBill(input: BillInput): Promise<BillWithSplit> {
	return request<BillWithSplit>('/billsplit/bills', {
		method: 'POST',
		body: JSON.stringify(input)
	});
}

export async function updateBill(id: string, input: BillInput): Promise<BillWithSplit> {
	return request<BillWithSplit>(`/billsplit/bills/${encodeURIComponent(id)}`, {
		method: 'PATCH',
		body: JSON.stringify(input)
	});
}

export async function deleteBill(id: string): Promise<void> {
	await request<void>(`/billsplit/bills/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export async function parseReceipt(
	lines: { text: string; x: number; y: number; w: number; h: number }[],
	useAi = true
): Promise<ParsedReceipt> {
	const data = await request<{ receipt: ParsedReceipt }>('/billsplit/receipt/parse', {
		method: 'POST',
		body: JSON.stringify({ lines, useAi })
	});
	return data.receipt;
}

export async function createShareToken(billId: string): Promise<string> {
	const data = await request<{ token: string }>(
		`/billsplit/bills/${encodeURIComponent(billId)}/share`,
		{ method: 'POST' }
	);
	return data.token;
}

export async function getPublicShare(token: string): Promise<PublicShare> {
	return request<PublicShare>(`/billsplit/share/${encodeURIComponent(token)}`);
}

export interface OcrStatus {
	enabled: boolean;
	model: string;
	customPrompt?: boolean;
	promptVersion?: number | null;
}

export async function getOcrStatus(): Promise<OcrStatus> {
	return request<OcrStatus>('/billsplit/ocr/status');
}

export interface OcrPromptVersion {
	id: string;
	version: number;
	prompt: string;
	note: string;
	active: boolean;
	createdAt: string;
}

export interface OcrPromptSettings {
	prompt: string | null;
	activeVersion: number | null;
	defaultPrompt: string;
	maxChars: number;
	versions: OcrPromptVersion[];
}

export async function getOcrSettings(): Promise<OcrPromptSettings> {
	return request<OcrPromptSettings>('/billsplit/ocr/settings');
}

/** Saves the prompt as a new version and activates it. */
export async function saveOcrSettings(prompt: string, note: string): Promise<OcrPromptSettings> {
	return request<OcrPromptSettings>('/billsplit/ocr/settings', {
		method: 'PUT',
		body: JSON.stringify({ prompt, note })
	});
}

export async function activateOcrVersion(id: string): Promise<OcrPromptSettings> {
	return request<OcrPromptSettings>(
		`/billsplit/ocr/settings/versions/${encodeURIComponent(id)}/activate`,
		{ method: 'POST' }
	);
}

export async function deleteOcrVersion(id: string): Promise<OcrPromptSettings> {
	return request<OcrPromptSettings>(`/billsplit/ocr/settings/versions/${encodeURIComponent(id)}`, {
		method: 'DELETE'
	});
}

export async function resetOcrSettings(): Promise<OcrPromptSettings> {
	return request<OcrPromptSettings>('/billsplit/ocr/settings', { method: 'DELETE' });
}

/** Sends a base64 image (no data: prefix) to the configured OCR provider. */
export async function ocrImage(image: string, mime: string): Promise<ParsedReceipt> {
	return request<ParsedReceipt>('/billsplit/ocr/image', {
		method: 'POST',
		body: JSON.stringify({ image, mime })
	});
}

export async function recognizeReceiptImage(image: string, mime: string): Promise<ParsedReceipt> {
	return ocrImage(image, mime);
}
