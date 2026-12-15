export type ViewKey = 'all' | 'pinned' | 'archived';

export type NoteColor = 'default' | 'amber' | 'rose' | 'emerald' | 'sky' | 'violet';

export interface Note {
	id: string;
	title: string;
	content: string;
	color: NoteColor;
	pinned: boolean;
	archived: boolean;
	tags: string[];
	createdAt: string;
	updatedAt: string;
}

/** Payload for POST /api/notes and PATCH /api/notes/:id. */
export interface NotePatch {
	title?: string;
	content?: string;
	color?: NoteColor;
	pinned?: boolean;
	archived?: boolean;
	tags?: string[];
}

export interface TagCount {
	name: string;
	count: number;
}

export interface Stats {
	total: number;
	pinned: number;
	archived: number;
	tags: TagCount[];
}

export interface SessionUser {
	id: string;
	username: string;
	displayName: string;
	isOwner: boolean;
	expiresAt: string;
}

/** Owner-only account record from /api/users. */
export interface UserSummary {
	id: string;
	username: string;
	displayName: string;
	isOwner: boolean;
	createdAt: string;
	lastSeenAt: string | null;
	disabledAt: string | null;
}

export interface CreateUserInput {
	username: string;
	displayName: string;
	password: string;
}

export interface UserPatch {
	displayName?: string;
	disabled?: boolean;
}

/** Public login settings from GET /api/auth/config. */
export interface AuthConfig {
	turnstileEnabled: boolean;
	turnstileSiteKey: string | null;
	/** Action name the widget must send; the API checks it per token. */
	turnstileAction: string | null;
}

/** Build metadata from GET /api/version. */
export interface AppVersion {
	version: string;
	commit: string;
	commitDate: string | null;
}

export type ArisanCadence = 'weekly' | 'biweekly' | 'monthly';

export interface ArisanGroup {
	id: string;
	name: string;
	amount: number;
	cadence: ArisanCadence;
	nextDrawAt: string;
	cycle: number;
	raceDurationSeconds: number;
	participantCount: number;
	winnerCount: number;
}

export interface ArisanList {
	groups: ArisanGroup[];
}

export interface ArisanParticipant {
	id: string;
	name: string;
	createdAt: string;
	wonAt: string | null;
}

export interface ArisanDraw {
	id: string;
	participantId: string;
	participantName: string;
	drawnAt: string;
	cycle: number;
}

export interface ArisanState {
	group: ArisanGroup;
	participants: ArisanParticipant[];
	draws: ArisanDraw[];
}

export interface ArisanDrawResult extends ArisanState {
	winner: ArisanParticipant;
	draw: ArisanDraw;
}

export interface ArisanSettingsPatch {
	name?: string;
	amount?: number;
	cadence?: ArisanCadence;
	nextDrawAt?: string;
	raceDurationSeconds?: number;
}

export type VaultKind = 'credential' | 'account';

export interface VaultItem {
	id: string;
	kind: VaultKind;
	title: string;
	username: string;
	secret: string;
	bankName: string;
	holderName: string;
	notes: string;
	createdAt: string;
	updatedAt: string;
}

export interface VaultList {
	items: VaultItem[];
}

export interface VaultStatus {
	unlocked: boolean;
	expiresAt: string | null;
}

/** Payload for POST /api/vault and PATCH /api/vault/:id. */
export interface VaultItemInput {
	kind?: VaultKind;
	title?: string;
	username?: string;
	secret?: string;
	bankName?: string;
	holderName?: string;
	notes?: string;
}

/** Active account from GET /api/chat/users. */
export interface ChatUser {
	id: string;
	username: string;
	displayName: string;
	online: boolean;
}

export type ConversationKind = 'direct' | 'group';

export interface ChatMessage {
	id: string;
	conversationId: string;
	senderId: string;
	body: string;
	createdAt: string;
}

export interface ChatMember {
	id: string;
	username: string;
	displayName: string;
	online: boolean;
	lastSeenAt: string | null;
	joinedAt: string;
	lastReadMessageId: string | null;
	lastReadCreatedAt: string | null;
	lastReadAt: string | null;
}

export interface DirectPeer {
	id: string;
	username: string;
	displayName: string;
	online: boolean;
	lastSeenAt: string | null;
}

export interface ConversationSummary {
	id: string;
	kind: ConversationKind;
	title: string;
	createdBy: string;
	createdAt: string;
	updatedAt: string;
	memberCount: number;
	memberIds: string[];
	onlineCount: number;
	unreadCount: number;
	lastMessage: ChatMessage | null;
	directPeer: DirectPeer | null;
}

export interface ConversationDetail extends ConversationSummary {
	members: ChatMember[];
}

/** Live SSE payloads from GET /api/chat/events. */
export interface ChatReadyEvent {
	onlineUserIds: string[];
	lastSeen: Record<string, string>;
}

export interface ChatPresenceEvent {
	userId: string;
	online: boolean;
	lastSeenAt: string | null;
}

export interface ChatReadEvent {
	conversationId: string;
	userId: string;
	lastReadMessageId: string;
	lastReadCreatedAt: string;
	readAt: string;
}

export interface ChatConversationEvent {
	conversationId: string;
}

// ---------------------------------------------------------------------------
// AI assistant
// ---------------------------------------------------------------------------

export interface AiProviderInfo {
	id: string;
	label: string;
	model: string;
	protocol: 'openai' | 'anthropic';
}

export interface AiQuotaInfo {
	requestsUsed: number;
	tokensUsed: number;
	requestsRemaining: number;
	tokensRemaining: number;
}

/** GET /api/ai/config. Provider keys are never part of this payload. */
export interface AiConfig {
	enabled: boolean;
	assistantName: string;
	providers: AiProviderInfo[];
	maxMessageChars: number;
	contextMessages: number;
	dailyRequests: number;
	dailyTokens: number;
	quota: AiQuotaInfo | null;
}

export interface AiSettings {
	assistantName: string;
	customInstructions: string;
	timezone: string;
}

export interface AiConversation {
	id: string;
	title: string;
	agentId: string | null;
	agentName: string | null;
	createdAt: string;
	updatedAt: string;
	archivedAt: string | null;
	lastMessage: string | null;
	lastMessageRole: 'user' | 'assistant' | null;
}

export type AiMessageStatus = 'pending' | 'complete' | 'failed';

export interface AiMessage {
	id: string;
	role: 'user' | 'assistant';
	content: string;
	status: AiMessageStatus;
	errorCode: string | null;
	providerId: string | null;
	model: string | null;
	promptTokens: number | null;
	completionTokens: number | null;
	createdAt: string;
}

export interface AiConversationDetail {
	conversation: AiConversation;
	messages: AiMessage[];
}

/** A reusable prompt preset; conversations can remember which one they use. */
export interface AiAgent {
	id: string;
	name: string;
	description: string;
	instructions: string;
	enabled: boolean;
	createdAt: string;
	updatedAt: string;
}

export interface AiAgentInput {
	name: string;
	description?: string;
	instructions: string;
}

export type AiReminderRecurrence = 'none' | 'daily' | 'weekly' | 'monthly';
export type AiReminderStatus = 'active' | 'done' | 'dismissed';

export interface AiReminder {
	id: string;
	title: string;
	notes: string;
	dueAt: string;
	recurrence: AiReminderRecurrence;
	status: AiReminderStatus;
	agentId: string | null;
	agentName: string | null;
	lastDeliveredAt: string | null;
	acknowledgedAt: string | null;
	createdAt: string;
	updatedAt: string;
}

export interface AiReminderInput {
	title: string;
	notes?: string;
	dueAt: string;
	recurrence?: AiReminderRecurrence;
	agentId?: string | null;
}

export interface AiUsageRow {
	providerId: string | null;
	model: string | null;
	day: string | null;
	currency: string | null;
	successCount: number;
	failedCount: number;
	abortedCount: number;
	promptTokens: number;
	completionTokens: number;
	costMicros: number | null;
	avgLatencyMs: number | null;
}

/** Aggregated, owner-only cost/usage report; never contains messages. */
export interface AiUsageReport {
	from: string;
	to: string;
	groupBy: 'provider' | 'model' | 'day';
	rows: AiUsageRow[];
}
