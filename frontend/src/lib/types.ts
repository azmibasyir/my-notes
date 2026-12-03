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
	username: string;
	expiresAt: string;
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
