<script lang="ts">
	import { cardStyles } from '#lib/colors';
	import { formatRelative } from '#lib/format';
	import type { Note } from '#lib/types';

	let {
		note,
		onOpen
	}: {
		note: Note;
		onOpen: (note: Note) => void;
	} = $props();
</script>

<button
	type="button"
	onclick={() => onOpen(note)}
	class="group relative flex w-full min-h-36 cursor-pointer flex-col gap-2.5 overflow-hidden rounded-2xl border p-4 text-left shadow-sm transition duration-200 hover:-translate-y-0.5 hover:shadow-md {cardStyles[
		note.color
	]}"
>
	{#if note.pinned}
		<span
			class="absolute right-3.5 top-3.5 text-indigo-500 dark:text-indigo-400"
			title="Disematkan"
		>
			<svg
				xmlns="http://www.w3.org/2000/svg"
				viewBox="0 0 24 24"
				fill="currentColor"
				class="size-3.5 rotate-45"
				aria-hidden="true"
			>
				<path
					d="M16 3a1 1 0 0 1 .7 1.7l-.9.9 2.6 5.2.8.3a1 1 0 0 1 .5 1.5l-1.4 2a1 1 0 0 1-.9.4h-3.6l-2.9 5.4a1 1 0 0 1-1.8 0L12.1 15H8.6a1 1 0 0 1-.9-.4l-1.4-2a1 1 0 0 1 .5-1.5l.8-.3 2.6-5.2-.9-.9A1 1 0 0 1 9.9 3Z"
				/>
			</svg>
		</span>
	{/if}

	<span class="line-clamp-2 pr-6 text-[15px] font-semibold leading-snug tracking-tight">
		{note.title}
	</span>

	{#if note.content}
		<span
			class="line-clamp-5 whitespace-pre-line text-[13px] leading-relaxed text-slate-600 dark:text-slate-300/85"
		>
			{note.content}
		</span>
	{/if}

	<div class="mt-auto flex flex-wrap items-end justify-between gap-2 pt-1">
		<div class="flex flex-wrap items-center gap-1">
			{#each note.tags.slice(0, 3) as tag (tag)}
				<span
					class="rounded-full bg-slate-900/[0.05] px-2 py-0.5 text-[10.5px] font-medium text-slate-500 dark:bg-white/10 dark:text-slate-300"
				>
					#{tag}
				</span>
			{/each}
			{#if note.tags.length > 3}
				<span class="text-[10.5px] font-medium text-slate-400">+{note.tags.length - 3}</span>
			{/if}
		</div>

		<time class="ml-auto text-[10.5px] text-slate-400 dark:text-slate-500" datetime={note.updatedAt}>
			{formatRelative(note.updatedAt)}
		</time>
	</div>
</button>
