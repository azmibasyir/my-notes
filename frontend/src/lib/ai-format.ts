import type { AiReminderRecurrence } from './types';

const recurrenceLabels: Record<AiReminderRecurrence, string> = {
	none: 'Sekali',
	daily: 'Harian',
	weekly: 'Mingguan',
	monthly: 'Bulanan'
};

export function recurrenceLabel(recurrence: AiReminderRecurrence): string {
	return recurrenceLabels[recurrence];
}

/** Converts an API timestamp to the value format a datetime-local input wants. */
export function toDateTimeLocal(iso: string): string {
	const date = new Date(iso);
	if (Number.isNaN(date.getTime())) return '';
	const pad = (value: number) => String(value).padStart(2, '0');
	return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** Interprets a datetime-local value in the browser timezone and returns UTC. */
export function fromDateTimeLocal(value: string): string | null {
	const date = new Date(value);
	if (Number.isNaN(date.getTime())) return null;
	return date.toISOString();
}

export function formatDateTime(iso: string): string {
	const date = new Date(iso);
	if (Number.isNaN(date.getTime())) return iso;
	return new Intl.DateTimeFormat('id-ID', {
		dateStyle: 'medium',
		timeStyle: 'short'
	}).format(date);
}

export function isSameLocalDay(a: Date, b: Date): boolean {
	return (
		a.getFullYear() === b.getFullYear() &&
		a.getMonth() === b.getMonth() &&
		a.getDate() === b.getDate()
	);
}
