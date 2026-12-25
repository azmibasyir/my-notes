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

export type Role = 'owner' | 'admin' | 'member' | 'guest';

export interface SessionUser {
	id: string;
	username: string;
	displayName: string;
	isOwner: boolean;
	role: Role;
	permissions: string[];
	expiresAt: string;
}

/** One role and its permissions from GET /api/roles. */
export interface RoleSummary {
	name: Role;
	permissions: string[];
}

/** Owner-only account record from /api/users. */
export interface UserSummary {
	id: string;
	username: string;
	displayName: string;
	isOwner: boolean;
	role: Role;
	createdAt: string;
	lastSeenAt: string | null;
	disabledAt: string | null;
}

export interface CreateUserInput {
	username: string;
	displayName: string;
	password: string;
	role?: Role;
}

export interface UserPatch {
	displayName?: string;
	disabled?: boolean;
	role?: Role;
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

// ---------------------------------------------------------------------------
// Invoice (Go invoice service, /api/invoices via proxy)
// ---------------------------------------------------------------------------

export type InvoiceStatus =
	| 'Draft'
	| 'Unpaid'
	| 'PartiallyPaid'
	| 'Paid'
	| 'Overdue'
	| 'Cancelled';

export interface InvoiceItem {
	id?: number;
	position: number;
	name: string;
	description: string;
	quantity: number;
	unit_price: number;
	discount: number;
	line_total: number;
	tax_amount: number;
}

export interface InvoicePayment {
	id: number;
	amount: number;
	paid_at: string;
	method: string;
	note: string;
	createdAt: string;
}

export interface Invoice {
	id: number;
	number: string | null;
	status: InvoiceStatus;
	customer_name: string;
	customer_email: string;
	customer_phone: string;
	customer_address: string;
	invoice_date: string;
	due_date: string;
	subtotal: number;
	discount_total: number;
	tax_total: number;
	grand_total: number;
	paid_total: number;
	tax_code: string;
	tax_percent: number; // basis points (1100 = 11%)
	pph_code: string;
	pph_percent: number; // basis points
	currency: string;
	notes: string;
	cancel_reason?: string;
	/** Tanda tangan penerbit (data URL gambar), kosong bila belum ditandatangani. */
	signature?: string;
	/** Baris "Kota, tanggal" di atas tanda tangan (mis. "Jakarta, 20 Agustus 2027"). */
	signature_caption?: string;
	/** Tampilkan NPWP penerbit di cetakan. */
	show_npwp: boolean;
	/** Terisi bila invoice dihapus (soft delete); null/undefined = aktif. */
	deleted_at?: string;
	created_at: string;
	updated_at: string;
	items?: InvoiceItem[];
	payments?: InvoicePayment[];
	amount_due: number;
	amount_received: number;
}

export interface InvoiceInputItem {
	name: string;
	description: string;
	quantity: number;
	unit_price: number;
	discount: number;
}

export interface InvoiceInput {
	/** No. invoice kustom (opsional). Kosong = otomatis saat finalize. */
	number?: string;
	customer_name: string;
	customer_email: string;
	customer_phone: string;
	customer_address: string;
	invoice_date: string;
	due_date: string;
	tax_code: string;
	pph_code: string;
	notes: string;
	items: InvoiceInputItem[];
}

export interface PaymentInput {
	amount: number;
	paid_at: string;
	method: string;
	note: string;
}

export interface TaxOption {
	code: string;
	label: string;
	percent: number; // basis points
}

export interface TaxCatalogue {
	ppn: TaxOption[];
	pph: TaxOption[];
}

export type InvoiceStats = Record<InvoiceStatus, number>;

export interface InvoiceList {
	items: Invoice[];
	total: number;
}

/** Issuer (penerbit) profile per user, used on printed invoices. */
export interface IssuerProfile {
	name: string;
	npwp: string;
	city: string;
	address: string;
	phone: string;
	email: string;
	updated_at?: string;
}

export interface IssuerProfileInput {
	name: string;
	npwp: string;
	city: string;
	address: string;
	phone: string;
	email: string;
}

/** Saved customer (invoice service, per invoice owner). */
export interface Customer {
	id: number;
	name: string;
	email: string;
	phone: string;
	address: string;
	notes: string;
	created_at: string;
	updated_at: string;
}

export interface CustomerInput {
	name: string;
	email?: string;
	phone?: string;
	address?: string;
	notes?: string;
}

export interface CustomerList {
	items: Customer[];
	total: number;
}

export interface InvoiceListParams {
	status?: InvoiceStatus | '';
	q?: string;
	/** Filter nomor invoice (substring, case-insensitive). */
	number?: string;
	/** Filter nama customer (substring, case-insensitive). */
	customer?: string;
	/** Filter invoice_date >= YYYY-MM-DD. */
	date_from?: string;
	/** Filter invoice_date <= YYYY-MM-DD. */
	date_to?: string;
	/** Filter due_date >= YYYY-MM-DD. */
	due_from?: string;
	/** Filter due_date <= YYYY-MM-DD. */
	due_to?: string;
	/** Filter total tepat (grand_total = amount). */
	amount?: number;
	/** true = hanya invoice yang sudah dihapus (soft delete). */
	deleted?: boolean;
	/** Kolom urutan: number|customer_name|invoice_date|due_date|grand_total|status|paid_total. */
	sort?: string;
	/** arah urutan: asc|desc. */
	order?: 'asc' | 'desc';
	limit?: number;
	offset?: number;
}

// ---------------------------------------------------------------------------
// Kontrakan (Go kontrakan service via /api/kontrakan proxy)
// ---------------------------------------------------------------------------

export interface KontrakanProperty {
	id: number;
	name: string;
	address: string;
	notes: string;
	created_at: string;
	updated_at: string;
	rooms?: KontrakanRoom[];
}

export interface KontrakanRoom {
	id: number;
	property_id: number;
	name: string;
	floor: string;
	type: string;
	monthly_rent: number;
	deposit_amount: number;
	status: 'vacant' | 'occupied' | 'maintenance';
	notes: string;
	active_contract?: KontrakanContract;
}

export interface KontrakanTenant {
	id: number;
	full_name: string;
	phone: string;
	id_number: string;
	email: string;
	emergency_contact: string;
	notes: string;
	created_at: string;
}

export interface KontrakanContract {
	id: number;
	room_id: number;
	tenant_id: number;
	start_date: string;
	end_date: string;
	monthly_rent: number;
	deposit_amount: number;
	deposit_paid: number;
	billing_day: number;
	status: 'active' | 'ended' | 'cancelled';
	ended_at: string;
	notes: string;
	room_name?: string;
	property_id?: number;
	property_name?: string;
	tenant_name?: string;
	tenant_phone?: string;
}

export interface KontrakanExpense {
	id: number;
	property_id: number;
	date: string;
	category: string;
	amount: number;
	description: string;
	created_by: string;
	created_at: string;
}

export interface KontrakanBillingResult {
	contract_id: number;
	tenant_name: string;
	room_name: string;
	period: string;
	invoice_id?: number;
	number?: string;
	status: 'created' | 'skipped_exists' | 'failed';
	error?: string;
}

export interface KontrakanInvoiceStatus {
	invoice_id: number;
	number?: string;
	status: string;
	due_date: string;
	grand_total: number;
	paid_total: number;
	amount_due: number;
	contract_id: number;
	period: string;
	room_name: string;
	property_name: string;
	tenant_name: string;
	tenant_phone: string;
}

export interface KontrakanDashboard {
	period: string;
	properties: number;
	rooms: number;
	rooms_vacant: number;
	rooms_occupied: number;
	rooms_maintenance: number;
	active_contracts: number;
	expiring_soon: KontrakanContract[];
	billed: number;
	paid: number;
	outstanding: number;
	overdue_count: number;
	overdue: KontrakanInvoiceStatus[];
	unpaid: KontrakanInvoiceStatus[];
	expenses: number;
}

export interface KontrakanReport {
	from: string;
	to: string;
	income: number;
	paid: number;
	receivable: number;
	expenses: number;
	net: number;
	by_property: {
		property_id: number;
		property_name: string;
		income: number;
		paid: number;
		expenses: number;
		net: number;
	}[];
	rows: {
		period: string;
		property_name: string;
		primary: string;
		kind: string;
		amount: number;
		status?: string;
	}[];
}

/* ---------------- BagiBill ---------------- */

export interface BillItem {
	id: string;
	name: string;
	qty: number;
	/** Harga satuan sebelum service/pajak (sesuai struk). */
	unitPrice: number;
	note?: string | null;
	/** Participant ids; item dibagi rata ke semua peserta di sini. */
	assigned: string[];
}

export interface BillParticipant {
	id: string;
	name: string;
	color?: string | null;
	/** Yang bayar duluan: menanggung sisa pembulatan. */
	isPayer: boolean;
	paid: boolean;
}

export interface BillFees {
	servicePct: number;
	taxPct: number;
	/** Biaya lain di luar service & pajak (mis. biaya layanan); hanya mode eksklusif. */
	extraFee: number;
	/** Total struk tertulis dari foto struk — referensi tampilan saja, bukan dasar total. */
	reportedTotal: number | null;
}

export interface Bill {
	id: string;
	merchant: string;
	note: string;
	items: BillItem[];
	participants: BillParticipant[];
	fees: BillFees;
	taxIncluded: boolean;
	createdAt: string;
	updatedAt: string;
}

export interface BillInput {
	merchant: string;
	note?: string;
	items: BillItem[];
	participants: BillParticipant[];
	fees: BillFees;
	taxIncluded: boolean;
}

export interface SplitShare {
	participantId: string;
	total: number;
}

export interface SplitSummary {
	subtotal: number;
	service: number;
	tax: number;
	/** Biaya lain (mode eksklusif); 0 di mode inklusif. */
	other: number;
	total: number;
	shares: SplitShare[];
	unassigned: string[];
}

export interface BillWithSplit extends Bill {
	split: SplitSummary;
}

export interface ReceiptLine {
	text: string;
	x: number;
	y: number;
	w: number;
	h: number;
}

export interface ReceiptItem {
	name: string;
	qty: number;
	unitPrice: number;
	note?: string;
}

export interface ParsedReceipt {
	merchant?: string;
	items: ReceiptItem[];
	subtotal?: number;
	servicePct?: number;
	taxPct?: number;
	reportedTotal?: number;
	aiUsed: boolean;
	warning?: string;
}

export interface PublicShare {
	token: string;
	merchant: string;
	note: string;
	taxIncluded: boolean;
	items: BillItem[];
	participants: BillParticipant[];
	fees: BillFees;
	split: SplitSummary;
	createdAt: string;
}
