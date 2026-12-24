<script lang="ts">
	import { RangeCalendar } from 'bits-ui';
	import { CalendarDate, type DateValue } from '@internationalized/date';
	import { t } from '#lib/i18n.svelte';

	let {
		value = $bindable<{ from?: string; to?: string }>({}),
		label = 'Pilih rentang tanggal',
		onchange
	}: {
		value?: { from?: string; to?: string };
		label?: string;
		onchange?: () => void;
	} = $props();

	let open = $state(false);
	let range = $state<{ start: CalendarDate; end: CalendarDate } | undefined>(undefined);

	const parse = (iso?: string): CalendarDate | undefined => {
		if (!iso) return undefined;
		const [y, m, d] = iso.split('-').map(Number);
		if (!y || !m || !d) return undefined;
		return new CalendarDate(y, m, d);
	};
	const unparse = (v: DateValue | undefined) =>
		v ? `${v.year}-${String(v.month).padStart(2, '0')}-${String(v.day).padStart(2, '0')}` : undefined;

	// Sinkronkan dari prop hanya saat berubah dari luar (reset / filter).
	let lastExternal = '';
	$effect(() => {
		const key = `${value.from ?? ''}|${value.to ?? ''}`;
		if (key === lastExternal) return;
		lastExternal = key;
		const start = parse(value.from);
		const end = parse(value.to);
		if (start && end) range = { start, end };
		else if (!start && !end) range = undefined;
		// satu sisi saja (sedang memilih) → biarkan state kalender berjalan
	});

	const text = $derived.by(() => {
		if (!value.from && !value.to) return t('invoiceDateAll');
		const f = value.from ? value.from.split('-').reverse().join('/') : '';
		const toText = value.to ? value.to.split('-').reverse().join('/') : '';
		if (f && toText) return `${f} - ${toText}`;
		return f ? `≥ ${f}` : `≤ ${toText}`;
	});
</script>

<div class="relative">
	<button
		type="button"
		class="flex w-full items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2 py-1 text-left text-xs text-slate-700 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200"
		aria-label={label}
		aria-expanded={open}
		aria-haspopup="dialog"
		onclick={() => (open = !open)}
	>
		<span class="truncate">{text}</span>
		{#if value.from || value.to}
			<span
				class="ml-auto shrink-0 text-slate-400 hover:text-slate-700 dark:hover:text-slate-200"
				role="button"
				tabindex="0"
				aria-label={t('invoiceDateClear')}
				onclick={(e) => {
					e.stopPropagation();
					value = {};
					range = undefined;
					open = false;
					onchange?.();
				}}
				onkeydown={(e) => {
					if (e.key === 'Enter' || e.key === ' ') {
						e.preventDefault();
						e.stopPropagation();
						value = {};
						range = undefined;
						open = false;
						onchange?.();
					}
				}}
			>
				✕
			</span>
		{/if}
	</button>

	{#if open}
		<div
			class="absolute left-0 top-full z-50 mt-1.5 rounded-2xl border border-slate-200 bg-white p-3 shadow-xl dark:border-slate-700 dark:bg-slate-900"
			role="dialog"
			aria-label={label}
		>
			<RangeCalendar.Root
				bind:value={range}
				onValueChange={(r) => {
					if (!r?.start) {
						value = {};
						onchange?.();
						return;
					}
					const start = unparse(r.start);
					const end = unparse(r.end);
					if (start && end && start !== end) value = { from: start, to: end };
					else if (start) value = { from: start };
					onchange?.();
				}}
				locale="id-ID"
				weekStartsOn={1}
			>
				{#snippet children({ months, weekdays })}
					<div class="mb-2 flex items-center justify-between gap-2">
						<RangeCalendar.PrevButton
							class="grid h-7 w-7 place-items-center rounded-lg border border-slate-200 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
							aria-label={t('invoicePrev')}
						>
							‹
						</RangeCalendar.PrevButton>
						<RangeCalendar.Heading class="text-xs font-bold" />
						<RangeCalendar.NextButton
							class="grid h-7 w-7 place-items-center rounded-lg border border-slate-200 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
							aria-label={t('invoiceNext')}
						>
							›
						</RangeCalendar.NextButton>
					</div>
					<table class="border-collapse">
						<thead>
							<tr>
								{#each weekdays as wd}
									<th class="p-1 text-[10px] font-semibold text-slate-400">{wd}</th>
								{/each}
							</tr>
						</thead>
						<tbody>
							{#each months as month}
								{#each month.weeks as week}
									<tr>
										{#each week as day}
											<RangeCalendar.Cell class="p-0.5 text-center" date={day} month={month.value}>
												<RangeCalendar.Day
													class="grid h-7 w-7 cursor-pointer place-items-center rounded-lg border-none bg-transparent text-xs text-slate-700 hover:bg-slate-100 data-[outside-month]:opacity-40 data-[selected]:bg-indigo-500 data-[selected]:text-white data-[range-middle]:rounded-none data-[range-middle]:bg-indigo-100 data-[range-middle]:text-indigo-700 data-[disabled]:cursor-not-allowed data-[disabled]:opacity-30 dark:text-slate-200 dark:hover:bg-slate-800 dark:data-[range-middle]:bg-indigo-500/25 dark:data-[range-middle]:text-indigo-200"
												/>
											</RangeCalendar.Cell>
										{/each}
									</tr>
								{/each}
							{/each}
						</tbody>
					</table>
				{/snippet}
			</RangeCalendar.Root>
			<div class="mt-2 flex justify-end gap-2">
				<button
					type="button"
					class="rounded-lg border border-slate-200 px-2.5 py-1 text-xs font-semibold text-slate-600 hover:bg-slate-50 dark:border-slate-700 dark:text-slate-300"
					onclick={() => {
						value = {};
						range = undefined;
						onchange?.();
					}}
				>
					Reset
				</button>
				<button
					type="button"
					class="rounded-lg bg-indigo-500 px-2.5 py-1 text-xs font-semibold text-white hover:bg-indigo-400"
					onclick={() => (open = false)}
				>
					Terapkan
				</button>
			</div>
		</div>
	{/if}
</div>
