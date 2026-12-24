import { localeTag, t } from './i18n.svelte';
import type { Invoice, InvoiceStatus, TaxOption } from './types';

export const STATUS_LABELS: Record<InvoiceStatus, string> = {
	Draft: 'Draft',
	Unpaid: 'Unpaid',
	PartiallyPaid: 'Partially Paid',
	Paid: 'Paid',
	Overdue: 'Overdue',
	Cancelled: 'Cancelled'
};

/** Tailwind classes for the status badge, matching the app's slate/indigo palette. */
export const STATUS_CLASSES: Record<InvoiceStatus, string> = {
	Draft: 'bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300',
	Unpaid: 'bg-amber-50 text-amber-700 dark:bg-amber-500/10 dark:text-amber-300',
	PartiallyPaid: 'bg-indigo-50 text-indigo-700 dark:bg-indigo-500/10 dark:text-indigo-300',
	Paid: 'bg-emerald-50 text-emerald-700 dark:bg-emerald-500/10 dark:text-emerald-300',
	Overdue: 'bg-rose-50 text-rose-700 dark:bg-rose-500/10 dark:text-rose-300',
	Cancelled: 'bg-slate-100 text-slate-400 line-through dark:bg-slate-800 dark:text-slate-500'
};

export const STATUS_LABEL_KEYS: Record<InvoiceStatus, string> = {
	Draft: 'statusDraft',
	Unpaid: 'statusUnpaid',
	PartiallyPaid: 'statusPartiallyPaid',
	Paid: 'statusPaid',
	Overdue: 'statusOverdue',
	Cancelled: 'statusCancelled'
};

/** Translated status label for the current locale. */
export function statusLabel(status: InvoiceStatus): string {
	return t(STATUS_LABEL_KEYS[status] ?? '') || STATUS_LABELS[status] || status;
}

export function invoiceStatus(inv: Pick<Invoice, 'status'>): InvoiceStatus {
	return inv.status;
}

/** "19 Des 2026" from an ISO date (YYYY-MM-DD), parsed as local date to avoid TZ drift. */
export function formatDate(iso: string): string {
	if (!iso) return '—';
	const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso);
	const date = m ? new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])) : new Date(iso);
	if (Number.isNaN(date.getTime())) return iso;
	return date.toLocaleDateString(localeTag(), { day: 'numeric', month: 'short', year: 'numeric' });
}

export function todayISO(): string {
	const d = new Date();
	const pad = (n: number) => String(n).padStart(2, '0');
	return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function addDaysISO(iso: string, days: number): string {
	const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso);
	const base = m ? new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])) : new Date(iso);
	base.setDate(base.getDate() + days);
	const pad = (n: number) => String(n).padStart(2, '0');
	return `${base.getFullYear()}-${pad(base.getMonth() + 1)}-${pad(base.getDate())}`;
}

/** Mirrors the Go service's half-up rounding for basis-point rates. */
export function ppnAmount(subtotal: number, basisPoints: number): number {
	return Math.round((subtotal * basisPoints) / 10000);
}

export interface TotalsPreview {
	subtotal: number;
	discountTotal: number;
	taxTotal: number;
	grandTotal: number;
	pphTotal: number;
	amountReceived: number;
}

export function previewTotals(
	items: { quantity: number; unit_price: number; discount: number }[],
	ppn: TaxOption | undefined,
	pph: TaxOption | undefined
): TotalsPreview {
	let subtotal = 0;
	let discountTotal = 0;
	for (const it of items) {
		const qty = Math.max(0, Number(it.quantity) || 0);
		const price = Math.max(0, Number(it.unit_price) || 0);
		const disc = Math.max(0, Number(it.discount) || 0);
		subtotal += qty * price - disc;
		discountTotal += disc;
	}
	const taxTotal = ppnAmount(subtotal, ppn?.percent ?? 0);
	const grandTotal = subtotal + taxTotal;
	const pphTotal = ppnAmount(subtotal, pph?.percent ?? 0);
	return {
		subtotal,
		discountTotal,
		taxTotal,
		grandTotal,
		pphTotal,
		amountReceived: grandTotal - pphTotal
	};
}

export function formatPercentBasis(basis: number): string {
	const pct = basis / 100;
	return Number.isInteger(pct) ? `${pct}%` : `${pct.toFixed(2).replace('.', ',')}%`;
}
