<script lang="ts">
	import { onMount } from 'svelte';
	import { formatRupiah } from '#lib/format';
	import type { ArisanParticipant } from '#lib/types';
	import { DuckRaceAudio } from '#lib/duck-sound';
	import { t, tf } from '#lib/i18n.svelte';
	import DuckSprite from './DuckSprite.svelte';

	let {
		participants,
		winnerId,
		pot,
		durationSeconds,
		onClose
	}: {
		participants: ArisanParticipant[];
		winnerId: string;
		pot: number;
		durationSeconds: number;
		onClose: () => void;
	} = $props();

	const winner = $derived(
		participants.find((participant) => participant.id === winnerId) ?? participants[0]
	);

	const totalMs = $derived(Math.max(5, Math.min(120, Math.round(durationSeconds))) * 1000);
	const winnerIndex = $derived(
		Math.max(
			0,
			participants.findIndex((participant) => participant.id === winnerId)
		)
	);

	const DUCK_COLORS = [
		{ body: '#facc15', accent: '#eab308' },
		{ body: '#fb923c', accent: '#ea580c' },
		{ body: '#f472b6', accent: '#db2777' },
		{ body: '#4ade80', accent: '#16a34a' },
		{ body: '#38bdf8', accent: '#0284c7' },
		{ body: '#a78bfa', accent: '#7c3aed' },
		{ body: '#f87171', accent: '#dc2626' },
		{ body: '#2dd4bf', accent: '#0d9488' }
	] as const;
	const ACCESSORIES = [
		'goggles',
		'cap',
		'sunglasses',
		'flower',
		'bowtie',
		'crown',
		'bandana'
	] as const;
	const DUCK_VARIANTS = ['rubber', 'cartoon', 'flat', 'glossy'] as const;

	const duckStyles = $derived(
		participants.map((_, index) => ({
			...DUCK_COLORS[index % DUCK_COLORS.length],
			accessory: ACCESSORIES[index % ACCESSORIES.length],
			variant: DUCK_VARIANTS[index % DUCK_VARIANTS.length]
		}))
	);
	const winnerStyle = $derived(duckStyles[winnerIndex] ?? duckStyles[0]);

	let phase = $state<'countdown' | 'racing' | 'finished'>('countdown');
	let countdown = $state(3);
	let progress = $state<number[]>([]);
	let leaderId = $state<string | null>(null);
	let remainingSeconds = $state(0);
	let progressRatio = $state(0);
	let surgeFlags = $state<boolean[]>([]);
	let ticker = $state<string | null>(null);
	let muted = $state(false);
	let soundBlocked = $state(false);
	let audio: DuckRaceAudio | null = null;
	let quackTimer: ReturnType<typeof setTimeout> | undefined;
	let confetti = $state<
		{ left: number; delay: number; duration: number; color: string; rotate: number }[]
	>([]);
	let bubbles = $state<
		{ left: number; delay: number; duration: number; size: number; drift: number }[]
	>([]);

	const standings = $derived.by(() => {
		const order = participants.map((_, index) => index);
		order.sort((a, b) => (progress[b] ?? 0) - (progress[a] ?? 0));
		return order;
	});
	const ranks = $derived.by(() => {
		const result: number[] = [];
		standings.forEach((index, position) => {
			result[index] = position + 1;
		});
		return result;
	});
	const leader = $derived(participants[standings[0]] ?? null);
	const leaderStyle = $derived(duckStyles[standings[0]] ?? winnerStyle);
	const gapPercent = $derived.by(() => {
		const first = progress[standings[0]] ?? 0;
		const second = progress[standings[1]] ?? 0;
		return Math.max(0, Math.round((first - second) * 100));
	});

	let raf = 0;
	let interval: ReturnType<typeof setInterval> | undefined;
	let goTimer: ReturnType<typeof setTimeout> | undefined;
	let tickerTimer: ReturnType<typeof setTimeout> | undefined;
	let finishTimes: number[] = [];
	let rallies: { start: number; end: number; amp: number }[][] = [];
	let raceLeader = -1;
	let lastCrowdAt = 0;

	const SOUND_KEY = 'my-notes-duck-sound';

	function scheduleQuacks() {
		clearTimeout(quackTimer);
		if (!audio || participants.length === 0) return;
		quackTimer = setTimeout(
			() => {
				if (phase !== 'racing') return;
				const index = Math.floor(Math.random() * participants.length);
				const pan = (progress[index] ?? 0) * 1.6 - 0.8;
				audio?.quack(pan, 0.9 + Math.random() * 0.25);
				// Sometimes another duck answers from a different lane.
				if (participants.length > 1 && Math.random() < 0.35) {
					const other =
						(index + 1 + Math.floor(Math.random() * (participants.length - 1))) %
						participants.length;
					setTimeout(
						() => {
							if (phase === 'racing') {
								audio?.quack(
									(progress[other] ?? 0) * 1.6 - 0.8,
									0.9 + Math.random() * 0.25
								);
							}
						},
						240 + Math.random() * 260
					);
				}
				scheduleQuacks();
			},
			450 + Math.random() * 700
		);
	}

	async function toggleSound() {
		if (!muted && soundBlocked) {
			const ok = await audio?.unlock();
			soundBlocked = !ok;
			return;
		}
		muted = !muted;
		try {
			localStorage.setItem(SOUND_KEY, muted ? 'off' : 'on');
		} catch {
			/* storage can be unavailable */
		}
		audio?.setMuted(muted);
		if (!muted) {
			const ok = await audio?.unlock();
			if (ok) soundBlocked = false;
		}
	}

	onMount(() => {
		try {
			muted = localStorage.getItem(SOUND_KEY) === 'off';
		} catch {
			/* storage can be unavailable */
		}
		audio = new DuckRaceAudio({ muted });
		void audio.unlock().then((ok) => {
			soundBlocked = !ok;
		});
		const resumeAudio = () => {
			void audio?.unlock().then((ok) => {
				if (ok) {
					soundBlocked = false;
					window.removeEventListener('pointerdown', resumeAudio);
				}
			});
		};
		window.addEventListener('pointerdown', resumeAudio);

		remainingSeconds = Math.round(totalMs / 1000);
		progress = participants.map(() => 0);
		surgeFlags = participants.map(() => false);
		bubbles = Array.from({ length: 20 }, () => ({
			left: Math.random() * 100,
			delay: Math.random() * 7,
			duration: 4 + Math.random() * 5,
			size: 3 + Math.random() * 6,
			drift: (Math.random() - 0.5) * 24
		}));
		confetti = Array.from({ length: 44 }, () => ({
			left: Math.random() * 100,
			delay: Math.random() * 0.6,
			duration: 1.6 + Math.random() * 1.8,
			color: ['#6366f1', '#8b5cf6', '#f59e0b', '#10b981', '#38bdf8', '#fb7185', '#fde047'][
				Math.floor(Math.random() * 7)
			],
			rotate: (Math.random() - 0.5) * 360
		}));

		const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
		if (reduced) {
			progress = participants.map((_, index) => (index === winnerIndex ? 1 : 0.9));
			phase = 'finished';
			leaderId = participants[winnerIndex]?.id ?? null;
			remainingSeconds = 0;
			progressRatio = 1;
			audio?.finish();
			return () => {
				window.removeEventListener('pointerdown', resumeAudio);
				audio?.dispose();
				audio = null;
			};
		}

		// Keep the pack close enough that rally windows can actually take the lead.
		finishTimes = participants.map((_, index) =>
			index === winnerIndex ? totalMs : totalMs * (1.02 + Math.random() * 0.04)
		);
		// Other ducks get several sprint windows so the lead changes hands.
		rallies = participants.map((_, index) => {
			if (index === winnerIndex) return [];
			const windows: { start: number; end: number; amp: number }[] = [];
			const count = 2 + Math.floor(Math.random() * 2);
			for (let k = 0; k < count; k += 1) {
				const start = (0.12 + Math.random() * 0.68) * totalMs;
				const end = start + (0.05 + Math.random() * 0.05) * totalMs;
				windows.push({ start, end, amp: 0.03 + Math.random() * 0.025 });
			}
			// A closing kick keeps the last stretch tight.
			const kickStart = (0.78 + Math.random() * 0.1) * totalMs;
			windows.push({
				start: kickStart,
				end: kickStart + (0.04 + Math.random() * 0.05) * totalMs,
				amp: 0.022 + Math.random() * 0.018
			});
			return windows;
		});

		audio.tick(false);
		interval = setInterval(() => {
			countdown -= 1;
			if (countdown > 0) {
				audio?.tick(false);
				return;
			}

			if (interval) clearInterval(interval);
			interval = undefined;
			goTimer = setTimeout(startRace, 650);
		}, 800);

		return () => {
			if (interval) clearInterval(interval);
			clearTimeout(goTimer);
			clearTimeout(tickerTimer);
			clearTimeout(quackTimer);
			cancelAnimationFrame(raf);
			window.removeEventListener('pointerdown', resumeAudio);
			audio?.dispose();
			audio = null;
		};
	});

	function clearTicker() {
		clearTimeout(tickerTimer);
		ticker = null;
	}

	function announce(index: number, previous: number) {
		if (previous < 0 || index === previous) return;
		ticker = tf('duckOvertake', { a: participants[index].name, b: participants[previous].name });
		const passPan = (progress[index] ?? 0) * 1.6 - 0.8;
		audio?.overtake(passPan);
		audio?.quack(passPan, 1.04);
		const nowMs = performance.now();
		if (nowMs - lastCrowdAt > 2600) {
			lastCrowdAt = nowMs;
			audio?.cheer(0.5);
		}
		clearTimeout(tickerTimer);
		tickerTimer = setTimeout(() => {
			ticker = null;
		}, 2000);
	}

	function skip() {
		if (interval) clearInterval(interval);
		clearTimeout(goTimer);
		cancelAnimationFrame(raf);
		clearTicker();
		clearTimeout(quackTimer);
		audio?.finish();
		progress = participants.map((_, index) =>
			index === winnerIndex ? 1 : Math.max(progress[index] ?? 0, 0.92)
		);
		surgeFlags = participants.map(() => false);
		progressRatio = 1;
		remainingSeconds = 0;
		leaderId = participants[winnerIndex]?.id ?? null;
		phase = 'finished';
	}

	function startRace() {
		phase = 'racing';
		raceLeader = -1;
		audio?.startRace();
		scheduleQuacks();
		const started = performance.now();

		const frame = (time: number) => {
			const elapsed = time - started;

			const next = participants.map((_, index) => {
				const base = Math.min(1, elapsed / finishTimes[index]);
				// Keep the wobble pinned at the start and finish lines.
				const envelope = Math.sin(Math.PI * base);
				let boost = 0;
				for (const rally of rallies[index]) {
					if (elapsed > rally.start && elapsed < rally.end) {
						const local = (elapsed - rally.start) / (rally.end - rally.start);
						boost += Math.sin(Math.PI * local) * rally.amp;
					}
				}
				const wobble =
					0.02 * Math.sin(elapsed / (520 + (index % 5) * 90) + index * 1.73);
				const raw = base + envelope * (wobble + boost);
				const capped = Math.min(elapsed >= totalMs ? 1 : 0.995, raw);
				return Math.max(progress[index] ?? 0, Math.max(0, capped));
			});
			progress = next;

			surgeFlags = participants.map((_, index) =>
				rallies[index].some((rally) => elapsed > rally.start && elapsed < rally.end)
			);

			// Hysteresis keeps the leader from flickering on near-ties.
			let top = 0;
			for (let i = 1; i < next.length; i += 1) {
				if (next[i] > next[top]) top = i;
			}
			if (raceLeader < 0) {
				raceLeader = top;
				leaderId = participants[top]?.id ?? null;
			} else if (next[top] > next[raceLeader] + 0.01) {
				announce(top, raceLeader);
				raceLeader = top;
				leaderId = participants[top]?.id ?? null;
			}

			progressRatio = Math.min(1, elapsed / totalMs);
			const secs = Math.max(0, Math.ceil((totalMs - elapsed) / 1000));
			if (secs !== remainingSeconds) remainingSeconds = secs;

			if (elapsed >= totalMs) {
				progress = participants.map((_, index) =>
					index === winnerIndex ? 1 : (progress[index] ?? 0)
				);
				surgeFlags = participants.map(() => false);
				progressRatio = 1;
				remainingSeconds = 0;
				leaderId = participants[winnerIndex]?.id ?? null;
				clearTicker();
				clearTimeout(quackTimer);
				audio?.finish();
				phase = 'finished';
				return;
			}
			raf = requestAnimationFrame(frame);
		};

		raf = requestAnimationFrame(frame);
	}

	function rankChipClass(rank: number) {
		if (rank === 1) return 'bg-amber-300 text-amber-950 shadow-sm';
		if (rank === 2) return 'bg-slate-200 text-slate-700';
		if (rank === 3) return 'bg-orange-300 text-orange-950';
		return 'bg-white/80 text-slate-500 dark:bg-slate-700/80 dark:text-slate-300';
	}
</script>

<div class="fixed inset-0 z-[60] flex items-center justify-center bg-slate-950/75 p-3 backdrop-blur-sm sm:p-6">
	<div
		class="flex h-[92dvh] w-full max-w-3xl flex-col overflow-hidden rounded-3xl border border-slate-700/60 bg-slate-900 shadow-2xl sm:h-[88dvh]"
	>
		<header class="flex items-center justify-between gap-3 px-4 py-3">
			<div class="min-w-0">
				<p class="truncate text-sm font-semibold text-white">
					Duck race · {Math.round(totalMs / 1000)} {t('duckUnitsSeconds')}
				</p>
				<p class="truncate text-[11px] text-slate-400">
					{phase === 'countdown'
						? t('duckGettingReady')
						: phase === 'racing'
							? t('duckSwimming')
							: t('duckDone') + '!'}
				</p>
			</div>
			<div class="flex shrink-0 items-center gap-2">
				<button
					type="button"
					onclick={toggleSound}
					class="grid size-8 place-items-center rounded-full bg-slate-800 text-sm transition hover:bg-slate-700 {soundBlocked && !muted
						? 'animate-pulse ring-1 ring-amber-300/60'
						: ''}"
					aria-pressed={!muted && !soundBlocked}
					aria-label={muted ? 'Nyalakan suara' : 'Matikan suara'}
					title={soundBlocked
						? 'Klik untuk mengaktifkan suara'
						: muted
							? 'Nyalakan suara'
							: 'Matikan suara'}
				>
					{#if muted || soundBlocked}🔇{:else}🔊{/if}
				</button>
				<span class="rounded-full bg-slate-800 px-2.5 py-1 text-[11px] text-slate-300">
					{participants.length} bebek
				</span>
				<span
					class="grid min-w-14 place-items-center rounded-xl bg-slate-800 px-2.5 py-1.5 text-sm font-bold tabular-nums text-amber-300"
					aria-label={t('duckTimeLeft')}
				>
					{remainingSeconds}s
				</span>
			</div>
		</header>

		<div class="h-1 w-full bg-slate-800">
			<div
				class="h-full bg-gradient-to-r from-amber-400 via-orange-400 to-rose-400 transition-[width] duration-100 ease-linear"
				style="width: {Math.round(progressRatio * 100)}%"
			></div>
		</div>

		<div class="relative flex min-h-0 flex-1 flex-col p-3 sm:p-4">
			<div
				class="mb-2.5 flex items-center justify-between gap-3 rounded-2xl bg-sky-950/60 px-3 py-2 text-[11.5px] ring-1 ring-white/10"
			>
				<span class="flex min-w-0 items-center gap-1.5 truncate text-sky-100/80">
					{#if phase === 'countdown'}
						<span class="text-sky-200/70">{t('duckReady')}</span>
					{:else if ticker}
						<span class="animate-pulse text-amber-200" aria-hidden="true">⚡</span>
						<span class="truncate font-semibold text-amber-200">{ticker}</span>
					{:else if phase === 'racing' && leader}
						<span
							class="size-2 shrink-0 rounded-full ring-1 ring-white/40"
							style="background: {leaderStyle.body}"
						></span>
						<span class="font-semibold text-amber-200">{leader.name}</span>
						<span class="shrink-0 text-sky-200/70">
							memimpin{gapPercent > 0 ? ` · +${gapPercent}%` : ' · head-to-head'}
						</span>
					{:else}
						<span class="mr-1" aria-hidden="true">🏁</span>
						<span class="font-semibold text-emerald-300">{winner?.name ?? '—'}</span>
						<span class="text-sky-200/70">{t('duckFinishFirst')}</span>
					{/if}
				</span>
				<span class="flex shrink-0 items-center gap-2 tabular-nums text-sky-200/70">
					{remainingSeconds} dtk
					{#if phase !== 'finished'}
						<button
							type="button"
							onclick={skip}
							class="rounded-md bg-white/10 px-2 py-0.5 text-[10.5px] font-semibold text-sky-100 transition hover:bg-white/20"
						>
							Lewati
						</button>
					{/if}
				</span>
			</div>

			<div class="min-h-0 flex-1 overflow-y-auto pr-1">
				<div class="pool-deck flex min-h-full flex-col rounded-2xl p-3 sm:p-4">
					<div class="flex flex-1 items-stretch gap-2">
						<div class="flex w-[7.9rem] shrink-0 flex-col gap-2 sm:w-40">
							{#each participants as participant, index (participant.id)}
								{@const style = duckStyles[index]}
								{@const isLeader = phase === 'racing' && leaderId === participant.id}
								<div
									class="flex h-16 items-center gap-1.5 rounded-xl bg-white/90 px-2 shadow-sm ring-1 ring-white/70 backdrop-blur sm:h-20 dark:bg-slate-800/95 dark:ring-slate-700 {isLeader
										? 'ring-2 ring-amber-300'
										: ''}"
								>
									<span
										class="grid size-5 shrink-0 place-items-center rounded-md text-[10px] font-bold tabular-nums {phase ===
										'countdown'
											? 'bg-white/80 text-slate-500 dark:bg-slate-700/80 dark:text-slate-300'
											: rankChipClass(ranks[index] ?? index + 1)}"
										title={phase === 'countdown' ? `Lintasan ${index + 1}` : `Posisi ${ranks[index]}`}
									>
										{phase === 'countdown' ? index + 1 : (ranks[index] ?? index + 1)}
									</span>
									<span class="min-w-0 flex-1">
										<span class="flex items-center gap-1">
											<span
												class="size-2 shrink-0 rounded-full ring-1 ring-black/10"
												style="background: {style.body}"
											></span>
											<span
												class="truncate text-[10.5px] font-semibold leading-tight text-slate-700 dark:text-slate-100"
												title={participant.name}
											>
												{participant.name}
											</span>
										</span>
										<span class="block text-[9px] tabular-nums text-slate-500 dark:text-slate-400">
											{Math.round((progress[index] ?? 0) * 100)}%
										</span>
									</span>
								</div>
							{/each}
						</div>

						<div class="pool-water relative flex-1 overflow-hidden rounded-xl">
							<div class="water-caustics" aria-hidden="true"></div>
							<div class="water-shimmer" aria-hidden="true"></div>
							<div class="pond-life" aria-hidden="true">
								<span class="koi koi-1"></span>
								<span class="koi koi-2"></span>
								<span class="lily lily-1"></span>
								<span class="lily lily-2"></span>
								<span class="lily lily-3"></span>
							</div>
							<div class="bubble-field" aria-hidden="true">
								{#each bubbles as bubble}
									<span
										class="bubble"
										style="left: {bubble.left}%; --delay: {bubble.delay}s; --duration: {bubble.duration}s; --size: {bubble.size}px; --drift: {bubble.drift}px;"
									></span>
								{/each}
							</div>

							<div class="relative z-10 flex flex-col gap-2">
								{#each participants as participant, index (participant.id)}
									{@const position = progress[index] ?? 0}
									{@const style = duckStyles[index]}
									{@const isLeader = phase === 'racing' && leaderId === participant.id}
									<div
										class="lane relative h-16 sm:h-20 {isLeader ? 'lane-leader' : ''}"
										aria-hidden="true"
									>
										<span class="start-edge"></span>
										{#each [25, 50, 75] as marker}
											<span class="lane-marker" style="left: {marker}%"></span>
										{/each}

										<span
											class="duck-wrap"
											style="left: {position * 100}%; transform: translate(-{position * 100}%, -50%);"
										>
											{#if phase === 'racing'}
												<span class="duck-wake"></span>
												<span class="splash"><i></i><i></i><i></i></span>
											{/if}
											<span class="duck-sprite {surgeFlags[index] ? 'duck-surge' : ''}">
												<DuckSprite
													body={style.body}
													accent={style.accent}
													accessory={style.accessory}
													variant={style.variant}
													width={40}
												/>
											</span>
											{#if phase === 'racing' && surgeFlags[index]}
												<span class="speed-lines"><i></i><i></i><i></i></span>
											{/if}
										</span>
									</div>
								{/each}
							</div>

							<div class="finish-wall" aria-hidden="true"></div>
						</div>
					</div>

					<svg class="bank-tuft tuft-a" viewBox="0 0 44 22" aria-hidden="true">
						<path d="M3 22 C5 14 3 7 1 3 C8 9 10 15 11 22 Z" fill="#4ade80" />
						<path d="M10 22 C11 12 14 6 19 1 C18 9 17 15 18 22 Z" fill="#65a30d" />
						<path d="M18 22 C22 14 26 8 31 4 C28 11 26 16 26 22 Z" fill="#22c55e" />
						<path d="M26 22 C29 15 34 11 39 8 C35 14 33 18 33 22 Z" fill="#3f6212" />
					</svg>
					<svg class="bank-tuft tuft-b" viewBox="0 0 44 22" aria-hidden="true">
						<path d="M4 22 C5 15 4 9 2 5 C9 10 11 16 12 22 Z" fill="#22c55e" />
						<path d="M11 22 C12 13 15 7 20 2 C19 10 18 16 19 22 Z" fill="#4ade80" />
						<path d="M19 22 C23 15 27 9 32 5 C29 12 27 17 27 22 Z" fill="#65a30d" />
						<path d="M28 22 C31 16 35 12 40 10 C36 15 34 19 34 22 Z" fill="#3f6212" />
					</svg>
					<svg class="bank-tuft tuft-c" viewBox="0 0 44 22" aria-hidden="true">
						<path d="M3 22 C5 14 3 7 1 3 C8 9 10 15 11 22 Z" fill="#65a30d" />
						<path d="M10 22 C11 12 14 6 19 1 C18 9 17 15 18 22 Z" fill="#4ade80" />
						<path d="M18 22 C22 14 26 8 31 4 C28 11 26 16 26 22 Z" fill="#22c55e" />
						<path d="M26 22 C29 15 34 11 39 8 C35 14 33 18 33 22 Z" fill="#3f6212" />
					</svg>
				</div>
			</div>

			{#if phase === 'countdown'}
				<div class="absolute inset-0 z-20 grid place-items-center bg-sky-950/30 backdrop-blur-[1px]">
					<div class="relative grid place-items-center">
						<span class="countdown-ring" aria-hidden="true"></span>
						{#key countdown}
							<span class="countdown-number text-7xl font-black text-white drop-shadow-lg sm:text-8xl">
								{countdown > 0 ? countdown : 'GO!'}
							</span>
						{/key}
					</div>
				</div>
			{/if}

			{#if phase === 'finished'}
				<div
					class="absolute inset-0 z-30 grid place-items-center overflow-hidden bg-slate-950/65 p-4 backdrop-blur-[3px]"
				>
					<div class="victory-rays" aria-hidden="true"></div>
					<div class="pointer-events-none absolute inset-0">
						{#each confetti as piece}
							<span
								class="confetti-piece"
								style="left: {piece.left}%; --delay: {piece.delay}s; --duration: {piece.duration}s; --color: {piece.color}; --rotate: {piece.rotate}deg;"
							></span>
						{/each}
					</div>

					<div
						class="finish-card relative w-full max-w-xs rounded-3xl bg-white p-6 text-center shadow-2xl dark:bg-slate-900"
					>
						<div class="relative mx-auto grid size-24 place-items-center">
							<div
								class="absolute inset-0 rounded-full bg-gradient-to-b from-sky-300 to-sky-600 shadow-lg shadow-sky-900/40"
							></div>
							<span class="winner-ripple absolute inset-2 rounded-full" aria-hidden="true"></span>
							<span class="relative z-10">
								<DuckSprite
									body={winnerStyle.body}
									accent={winnerStyle.accent}
									accessory={winnerStyle.accessory}
									variant={winnerStyle.variant}
									width={88}
								/>
							</span>
							<span class="trophy-pop absolute -right-1 -top-2 text-3xl" aria-hidden="true">🏆</span>
						</div>
						<p class="mt-4 text-[11px] font-semibold uppercase tracking-[0.18em] text-indigo-500">
							Pemenang undian
						</p>
						<p class="mt-1 text-2xl font-bold tracking-tight text-slate-900 dark:text-white">
							{winner?.name ?? '—'}
						</p>
						{#if pot > 0}
							<p
								class="mt-2 rounded-xl bg-emerald-50 px-3 py-2 text-sm font-semibold text-emerald-700 dark:bg-emerald-500/10 dark:text-emerald-300"
							>
								{formatRupiah(pot)}
							</p>
						{/if}
						<p class="mt-2 text-[11px] text-slate-400 dark:text-slate-500">
							Balapan {Math.round(totalMs / 1000)} detik · {participants.length} bebek
						</p>
						<button
							type="button"
							onclick={onClose}
							class="mt-5 w-full rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2.5 text-sm font-semibold text-white shadow-lg shadow-indigo-500/25 transition hover:brightness-110 active:scale-[0.99]"
						>
							Selesai
						</button>
					</div>

					<p class="sr-only" aria-live="polite">Pemenang: {winner?.name ?? '—'}</p>
				</div>
			{/if}
		</div>
	</div>
</div>

<style>
	.pool-deck {
		position: relative;
		background-color: #4d7c0f;
		background-image:
			radial-gradient(circle at 18% 24%, rgba(250, 250, 210, 0.32) 0 1.4px, transparent 2px),
			radial-gradient(circle at 72% 66%, rgba(253, 224, 71, 0.3) 0 1.4px, transparent 2px),
			radial-gradient(circle at 42% 84%, rgba(255, 255, 255, 0.16) 0 1px, transparent 1.6px),
			repeating-linear-gradient(96deg, rgba(190, 242, 100, 0.16) 0 1px, transparent 1px 5px),
			repeating-linear-gradient(112deg, rgba(255, 255, 255, 0.06) 0 1px, transparent 1px 6px),
			repeating-linear-gradient(64deg, rgba(0, 0, 0, 0.09) 0 1px, transparent 1px 7px),
			linear-gradient(180deg, #65a30d 0%, #4d7c0f 48%, #3f6212 100%);
		background-size:
			92px 74px,
			138px 96px,
			58px 46px,
			auto,
			auto,
			auto,
			auto;
		box-shadow:
			inset 0 0 0 1px rgba(20, 83, 45, 0.55),
			inset 0 6px 14px -6px rgba(20, 83, 45, 0.6),
			0 18px 40px -24px rgba(20, 83, 45, 0.7);
	}

	:global(.dark) .pool-deck {
		background-color: #1a2e05;
		background-image:
			radial-gradient(circle at 18% 24%, rgba(190, 242, 100, 0.22) 0 1.4px, transparent 2px),
			radial-gradient(circle at 72% 66%, rgba(253, 224, 71, 0.2) 0 1.4px, transparent 2px),
			radial-gradient(circle at 42% 84%, rgba(255, 255, 255, 0.1) 0 1px, transparent 1.6px),
			repeating-linear-gradient(96deg, rgba(190, 242, 100, 0.1) 0 1px, transparent 1px 5px),
			repeating-linear-gradient(112deg, rgba(255, 255, 255, 0.05) 0 1px, transparent 1px 6px),
			repeating-linear-gradient(64deg, rgba(0, 0, 0, 0.16) 0 1px, transparent 1px 7px),
			linear-gradient(180deg, #3f6212 0%, #2a4308 52%, #1a2e05 100%);
	}

	.bank-tuft {
		position: absolute;
		top: 0;
		z-index: 6;
		width: 54px;
		height: 27px;
		pointer-events: none;
		filter: drop-shadow(0 2px 2px rgba(20, 83, 45, 0.35));
	}

	.tuft-a {
		left: calc(7.9rem + 1.5rem);
	}

	.tuft-b {
		right: 1.25rem;
	}

	.tuft-c {
		left: 58%;
		width: 46px;
		height: 23px;
		opacity: 0.95;
	}

	@media (min-width: 640px) {
		.tuft-a {
			left: calc(10rem + 1.75rem);
		}
	}

	.pool-water {
		background:
			radial-gradient(ellipse at 22% 0%, rgba(190, 242, 100, 0.24), transparent 52%),
			radial-gradient(ellipse at 82% 100%, rgba(13, 148, 136, 0.4), transparent 58%),
			linear-gradient(180deg, #2dd4bf 0%, #0e7490 46%, #134e4a 100%);
		box-shadow:
			inset 0 0 34px rgba(6, 78, 59, 0.55),
			0 0 0 3px rgba(120, 53, 15, 0.26);
	}

	.water-caustics {
		position: absolute;
		inset: -25%;
		z-index: 0;
		pointer-events: none;
		opacity: 0.5;
		background-image:
			radial-gradient(ellipse at 30% 35%, rgba(255, 255, 255, 0.3), transparent 62%),
			radial-gradient(ellipse at 72% 68%, rgba(236, 254, 255, 0.2), transparent 58%);
		background-size:
			190px 130px,
			260px 170px;
		mix-blend-mode: soft-light;
		animation: caustic-drift 22s linear infinite;
	}

	@keyframes caustic-drift {
		from {
			background-position:
				0 0,
				0 0;
		}
		to {
			background-position:
				190px 65px,
				-130px 85px;
		}
	}

	.water-shimmer {
		position: absolute;
		inset: 0;
		z-index: 0;
		pointer-events: none;
		opacity: 0.35;
		background-image:
			repeating-linear-gradient(
				0deg,
				transparent 0 22px,
				rgba(255, 255, 255, 0.13) 22px 24px
			),
			repeating-linear-gradient(
				0deg,
				transparent 0 37px,
				rgba(190, 242, 100, 0.1) 37px 39px
			);
		animation: water-drift 14s linear infinite;
	}

	@keyframes water-drift {
		from {
			background-position:
				0 0,
				0 0;
		}
		to {
			background-position:
				0 96px,
				0 -78px;
		}
	}

	.pond-life {
		position: absolute;
		inset: 0;
		z-index: 1;
		overflow: hidden;
		pointer-events: none;
		border-radius: 0.75rem;
	}

	.koi {
		position: absolute;
		left: -14%;
		width: 30px;
		height: 13px;
		border-radius: 58% 42% 46% 54%;
		background: radial-gradient(circle at 34% 38%, #fed7aa, #f97316 72%);
		opacity: 0.38;
		animation: koi-swim 26s linear infinite;
	}

	.koi::before {
		content: '';
		position: absolute;
		left: -8px;
		top: 1px;
		width: 11px;
		height: 11px;
		background: inherit;
		clip-path: polygon(100% 50%, 0 0, 0 100%);
		border-radius: 2px;
	}

	.koi::after {
		content: '';
		position: absolute;
		left: 9px;
		top: -4px;
		width: 4px;
		height: 9px;
		border-radius: 50% 50% 0 0;
		background: #fb923c;
		opacity: 0.75;
	}

	.koi-1 {
		top: 27%;
		animation-duration: 24s;
	}

	.koi-2 {
		top: 69%;
		width: 24px;
		height: 11px;
		opacity: 0.3;
		animation-duration: 33s;
		animation-delay: -12s;
	}

	@keyframes koi-swim {
		0% {
			left: -14%;
			transform: translateY(0);
		}
		25% {
			transform: translateY(-4px);
		}
		50% {
			left: 108%;
			transform: translateY(2px);
		}
		51% {
			left: -14%;
			transform: translateY(0);
		}
		100% {
			left: 108%;
			transform: translateY(0);
		}
	}

	.lily {
		position: absolute;
		border-radius: 50%;
		background: radial-gradient(circle at 34% 28%, #86efac 0 18%, #4ade80 46%, #15803d 88%);
		box-shadow:
			inset 0 1px 0 rgba(255, 255, 255, 0.4),
			0 2px 6px rgba(6, 78, 59, 0.35);
		-webkit-mask-image: conic-gradient(from 205deg, #000 0 302deg, transparent 302deg 360deg);
		mask-image: conic-gradient(from 205deg, #000 0 302deg, transparent 302deg 360deg);
		animation: lily-bob 5.5s ease-in-out infinite;
	}

	.lily-1 {
		width: 44px;
		height: 32px;
		left: 4%;
		top: 5%;
	}

	.lily-2 {
		width: 30px;
		height: 22px;
		right: 7%;
		top: 11%;
		animation-delay: -2.2s;
	}

	.lily-3 {
		width: 38px;
		height: 27px;
		left: 13%;
		bottom: 5%;
		animation-delay: -3.6s;
		opacity: 0.9;
	}

	@keyframes lily-bob {
		0%,
		100% {
			transform: translateY(0) rotate(-5deg);
		}
		50% {
			transform: translateY(-2px) rotate(5deg);
		}
	}

	.bubble-field {
		position: absolute;
		inset: 0;
		z-index: 0;
		overflow: hidden;
		pointer-events: none;
		border-radius: 0.75rem;
	}

	.bubble {
		position: absolute;
		bottom: -10px;
		width: var(--size);
		height: var(--size);
		border-radius: 9999px;
		background: rgba(209, 250, 229, 0.45);
		box-shadow: inset 0 0 2px rgba(255, 255, 255, 0.85);
		animation: bubble-rise var(--duration) ease-in var(--delay) infinite;
	}

	@keyframes bubble-rise {
		0% {
			transform: translate(0, 0) scale(0.8);
			opacity: 0;
		}
		15% {
			opacity: 0.7;
		}
		100% {
			transform: translate(var(--drift), -70vh) scale(1.1);
			opacity: 0;
		}
	}

	.lane {
		isolation: isolate;
		transition: background-color 0.3s ease;
	}

	.lane:nth-child(odd) {
		background: rgba(255, 255, 255, 0.05);
	}

	.lane.lane-leader {
		background: linear-gradient(90deg, rgba(253, 224, 71, 0.22), rgba(253, 224, 71, 0.03));
		box-shadow: inset 0 0 0 1px rgba(253, 224, 71, 0.28);
	}

	.lane::after {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		height: 3px;
		z-index: 1;
		border-radius: 9999px;
		background: repeating-linear-gradient(
			90deg,
			rgba(236, 254, 255, 0.5) 0 9px,
			rgba(236, 254, 255, 0) 9px 22px
		);
		opacity: 0.55;
		filter: blur(0.3px);
	}

	.lane:last-child::after {
		display: none;
	}

	.start-edge {
		position: absolute;
		left: 0;
		top: 0;
		bottom: 0;
		width: 6px;
		z-index: 1;
		border-radius: 3px;
		background: linear-gradient(90deg, #92400e, #d97706 46%, #78350f);
		box-shadow: 0 0 0 1px rgba(120, 53, 15, 0.35);
		opacity: 0.9;
	}

	.lane-marker {
		position: absolute;
		top: 6px;
		bottom: 8px;
		width: 1px;
		background: rgba(236, 254, 255, 0.16);
	}

	.finish-wall {
		position: absolute;
		top: 0;
		right: 0;
		bottom: 0;
		width: 11px;
		z-index: 2;
		border-radius: 3px;
		box-shadow:
			inset 0 0 0 2px rgba(120, 53, 15, 0.6),
			-6px 0 12px -4px rgba(6, 78, 59, 0.6);
		background-color: #0f172a;
		background-image:
			linear-gradient(45deg, #fff 25%, transparent 25%, transparent 75%, #fff 75%),
			linear-gradient(45deg, #fff 25%, #0f172a 25%, #0f172a 75%, #fff 75%);
		background-size: 10px 10px;
		background-position:
			0 0,
			5px 5px;
		box-shadow: -6px 0 12px -4px rgba(2, 44, 84, 0.5);
		opacity: 0.9;
	}

	.duck-wrap {
		position: absolute;
		top: 50%;
		z-index: 10;
		display: inline-flex;
		align-items: flex-end;
		will-change: left, transform;
		filter: drop-shadow(0 3px 4px rgba(2, 44, 84, 0.35));
	}

	.duck-sprite {
		display: inline-flex;
		animation: duck-swim 1.05s ease-in-out infinite;
		transform-origin: 50% 70%;
	}

	.duck-sprite :global(svg) {
		width: 60px;
		height: auto;
	}

	@media (min-width: 640px) {
		.duck-sprite :global(svg) {
			width: 80px;
		}
	}

	.duck-sprite.duck-surge {
		animation-duration: 0.5s;
	}

	@keyframes duck-swim {
		0%,
		100% {
			transform: translateY(0) rotate(-3deg);
		}
		30% {
			transform: translateY(-3px) rotate(2deg);
		}
		65% {
			transform: translateY(1px) rotate(-1deg);
		}
	}

	.duck-wake {
		position: absolute;
		right: 78%;
		top: 58%;
		width: 2.6rem;
		height: 0.55rem;
		transform: translateY(-50%);
		border-radius: 9999px;
		background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.75));
		filter: blur(1.5px);
		opacity: 0.8;
		animation: wake-pulse 1.1s ease-in-out infinite;
	}

	@keyframes wake-pulse {
		0%,
		100% {
			transform: translateY(-50%) scaleX(0.85);
			opacity: 0.55;
		}
		50% {
			transform: translateY(-50%) scaleX(1.08);
			opacity: 0.85;
		}
	}

	.splash i {
		position: absolute;
		right: 92%;
		bottom: 30%;
		width: 5px;
		height: 5px;
		border-radius: 9999px;
		background: rgba(255, 255, 255, 0.9);
		animation: splash-drop 0.9s ease-out infinite;
	}

	.splash i:nth-child(2) {
		right: 100%;
		animation-delay: 0.3s;
	}

	.splash i:nth-child(3) {
		right: 108%;
		bottom: 45%;
		animation-delay: 0.6s;
	}

	@keyframes splash-drop {
		0% {
			transform: translate(0, 0) scale(0.6);
			opacity: 0.9;
		}
		60% {
			opacity: 0.7;
		}
		100% {
			transform: translate(-18px, -14px) scale(0.2);
			opacity: 0;
		}
	}

	.speed-lines {
		position: absolute;
		right: 92%;
		top: 45%;
		display: flex;
		flex-direction: column;
		gap: 3px;
	}

	.speed-lines i {
		display: block;
		width: 14px;
		height: 2px;
		border-radius: 9999px;
		background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.9));
		animation: speed-line 0.5s ease-out infinite;
	}

	.speed-lines i:nth-child(2) {
		width: 22px;
		animation-delay: 0.12s;
	}

	.speed-lines i:nth-child(3) {
		width: 10px;
		animation-delay: 0.24s;
	}

	@keyframes speed-line {
		0% {
			transform: translateX(6px) scaleX(0.6);
			opacity: 0;
		}
		40% {
			opacity: 0.9;
		}
		100% {
			transform: translateX(-10px) scaleX(1);
			opacity: 0;
		}
	}

	.winner-ripple {
		border: 2px solid rgba(255, 255, 255, 0.55);
		animation: winner-ripple 1.6s ease-out infinite;
	}

	@keyframes winner-ripple {
		0% {
			transform: scale(0.9);
			opacity: 0.8;
		}
		100% {
			transform: scale(1.55);
			opacity: 0;
		}
	}

	.countdown-ring {
		position: absolute;
		width: 9rem;
		height: 9rem;
		border-radius: 9999px;
		border: 3px solid rgba(255, 255, 255, 0.55);
		animation: countdown-pulse 0.8s ease-out infinite;
	}

	.countdown-number {
		position: relative;
		animation: countdown-pop 0.8s ease-out both;
	}

	@keyframes countdown-pulse {
		0% {
			transform: scale(0.7);
			opacity: 0.9;
		}
		100% {
			transform: scale(1.35);
			opacity: 0;
		}
	}

	@keyframes countdown-pop {
		0% {
			transform: scale(1.7);
			opacity: 0;
		}
		30% {
			transform: scale(1);
			opacity: 1;
		}
		100% {
			transform: scale(0.92);
			opacity: 0.95;
		}
	}

	.victory-rays {
		position: absolute;
		width: 42rem;
		height: 42rem;
		border-radius: 9999px;
		background: repeating-conic-gradient(
			from 0deg,
			rgba(253, 224, 71, 0.22) 0deg 9deg,
			transparent 9deg 22deg
		);
		animation: rays-spin 24s linear infinite;
		mask-image: radial-gradient(circle, black 0 35%, transparent 72%);
		-webkit-mask-image: radial-gradient(circle, black 0 35%, transparent 72%);
	}

	@keyframes rays-spin {
		to {
			transform: rotate(360deg);
		}
	}

	.trophy-pop {
		animation: trophy-pop 0.7s cubic-bezier(0.22, 1.4, 0.4, 1) both;
	}

	@keyframes trophy-pop {
		0% {
			transform: scale(0.2) rotate(-20deg);
			opacity: 0;
		}
		70% {
			transform: scale(1.08) rotate(4deg);
		}
		100% {
			transform: scale(1) rotate(0deg);
			opacity: 1;
		}
	}

	.finish-card {
		animation: card-rise 0.55s cubic-bezier(0.22, 1.2, 0.36, 1) both;
	}

	@keyframes card-rise {
		from {
			transform: translateY(24px) scale(0.94);
			opacity: 0;
		}
		to {
			transform: translateY(0) scale(1);
			opacity: 1;
		}
	}

	.confetti-piece {
		position: absolute;
		top: -12px;
		width: 8px;
		height: 12px;
		border-radius: 2px;
		background: var(--color);
		transform: rotate(var(--rotate));
		animation: confetti-fall var(--duration) ease-in var(--delay) forwards;
	}

	@keyframes confetti-fall {
		0% {
			transform: translateY(-20px) rotate(0deg);
			opacity: 1;
		}
		100% {
			transform: translateY(78vh) rotate(540deg);
			opacity: 0.85;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.water-caustics,
		.water-shimmer,
		.koi,
		.lily,
		.bubble,
		.duck-sprite,
		.duck-wake,
		.splash i,
		.speed-lines i,
		.winner-ripple,
		.countdown-ring,
		.countdown-number,
		.victory-rays,
		.trophy-pop,
		.finish-card,
		.confetti-piece {
			animation: none;
		}
	}
</style>
