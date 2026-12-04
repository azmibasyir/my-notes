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
