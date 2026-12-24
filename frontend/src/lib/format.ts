import { i18n, localeTag } from './i18n.svelte';

/** Format numbers/currency for the current locale. */
function nf(value: number): string {
	return new Intl.NumberFormat(localeTag(), { style: 'currency', currency: 'IDR', maximumFractionDigits: 0 }).format(value);
}

/** Human friendly timestamp for note cards ("Baru saja", "3 jam lalu", ...). */
export function formatRelative(iso: string): string {
	const date = new Date(iso);
	if (Number.isNaN(date.getTime())) return '';

	const en = i18n.locale === 'en';
	const minutes = Math.round((Date.now() - date.getTime()) / 60_000);
	if (minutes < 1) return en ? 'Just now' : 'Baru saja';
	if (minutes < 60) return en ? `${minutes} min ago` : `${minutes} menit lalu`;

	const hours = Math.round(minutes / 60);
	if (hours < 24) return en ? `${hours} hr ago` : `${hours} jam lalu`;

	const days = Math.round(hours / 24);
	if (days < 7) return en ? `${days} day(s) ago` : `${days} hari lalu`;

	return date.toLocaleDateString(localeTag(), {
		day: 'numeric',
		month: 'short',
		year: date.getFullYear() === new Date().getFullYear() ? undefined : 'numeric'
	});
}

export function formatRupiah(value: number): string {
	return nf(value);
}

/** Full date and time for arisan schedules ("Senin, 5 Januari 2026 pukul 19.00"). */
export function formatDateTime(iso: string): string {
	const date = new Date(iso);
	if (Number.isNaN(date.getTime())) return '';
	return date.toLocaleString(localeTag(), {
		weekday: 'long',
		day: 'numeric',
		month: 'long',
		year: 'numeric',
		hour: '2-digit',
		minute: '2-digit'
	});
}

/** Short date used in the draw history. */
export function formatShortDateTime(iso: string): string {
	const date = new Date(iso);
	if (Number.isNaN(date.getTime())) return '';
	return date.toLocaleString(localeTag(), {
		day: 'numeric',
		month: 'short',
		year: 'numeric',
		hour: '2-digit',
		minute: '2-digit'
	});
}

export function countdownLabel(iso: string, nowMs: number = Date.now()): string {
	const target = new Date(iso).getTime();
	if (Number.isNaN(target)) return '';

	const en = i18n.locale === 'en';
	const diff = target - nowMs;
	if (diff <= 0) return en ? 'Due' : 'Jatuh tempo';

	const minutes = Math.ceil(diff / 60_000);
	if (minutes < 60) return en ? `in ${minutes} min` : `${minutes} menit lagi`;

	const hours = Math.floor(minutes / 60);
	if (hours < 24) return en ? `in ${hours} hr ${minutes % 60} min` : `${hours} jam ${minutes % 60} menit lagi`;

	const days = Math.floor(hours / 24);
	return en ? `in ${days} day(s) ${hours % 24} hr` : `${days} hari ${hours % 24} jam lagi`;
}
