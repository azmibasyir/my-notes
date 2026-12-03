import type { NoteColor } from './types';

export const colorOptions: { value: NoteColor; label: string; swatch: string }[] = [
	{ value: 'default', label: 'Netral', swatch: '#e2e8f0' },
	{ value: 'amber', label: 'Kuning', swatch: '#fbbf24' },
	{ value: 'rose', label: 'Merah muda', swatch: '#fb7185' },
	{ value: 'emerald', label: 'Hijau', swatch: '#34d399' },
	{ value: 'sky', label: 'Biru', swatch: '#38bdf8' },
	{ value: 'violet', label: 'Ungu', swatch: '#a78bfa' }
];

/** Card surface per accent. Full class strings so Tailwind can still find them. */
export const cardStyles: Record<NoteColor, string> = {
	default:
		'border-slate-200/90 bg-white hover:border-slate-300 dark:border-slate-800 dark:bg-slate-900/70 dark:hover:border-slate-700',
	amber:
		'border-amber-200/90 bg-amber-50 hover:border-amber-300 dark:border-amber-900/60 dark:bg-amber-950/25 dark:hover:border-amber-800',
	rose: 'border-rose-200/90 bg-rose-50 hover:border-rose-300 dark:border-rose-900/60 dark:bg-rose-950/25 dark:hover:border-rose-800',
	emerald:
		'border-emerald-200/90 bg-emerald-50 hover:border-emerald-300 dark:border-emerald-900/60 dark:bg-emerald-950/25 dark:hover:border-emerald-800',
	sky: 'border-sky-200/90 bg-sky-50 hover:border-sky-300 dark:border-sky-900/60 dark:bg-sky-950/25 dark:hover:border-sky-800',
	violet:
		'border-violet-200/90 bg-violet-50 hover:border-violet-300 dark:border-violet-900/60 dark:bg-violet-950/25 dark:hover:border-violet-800'
};

/** Thin accent strip drawn on top of a note card. */
export const accentStyles: Record<NoteColor, string> = {
	default: 'bg-slate-300/70 dark:bg-slate-700',
	amber: 'bg-amber-300 dark:bg-amber-700',
	rose: 'bg-rose-300 dark:bg-rose-700',
	emerald: 'bg-emerald-300 dark:bg-emerald-700',
	sky: 'bg-sky-300 dark:bg-sky-700',
	violet: 'bg-violet-300 dark:bg-violet-700'
};
