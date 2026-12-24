/**
 * Synthesised pool-race soundscape (no audio assets): countdown beeps, a
 * cheering crowd with applause and whistles, splashing water, and mallard
 * style "kweek-kweek" calls that pan across the lanes.
 *
 * Browsers start an AudioContext suspended until the page has seen a user
 * gesture, so every public method no-ops until `unlock()` succeeds.
 */

const NOISE_SECONDS = 2;

// Onsets of individual quacks inside static/audio/duck-quack.mp3
// (recording: "Duck" by magiaz, Pixabay). Sampling different calls keeps the
// ducks from sounding identical while avoiding a stitched-together edit.
const QUACK_OFFSETS = [0.68, 1.02, 1.42, 1.82, 2.18, 2.64, 3.04, 3.48, 3.8, 4.1, 4.38, 4.72];

function isRunning(ctx: AudioContext): boolean {
	return ctx.state === 'running';
}

function makeNoise(ctx: AudioContext): AudioBuffer {
	const buffer = ctx.createBuffer(1, Math.floor(ctx.sampleRate * NOISE_SECONDS), ctx.sampleRate);
	const data = buffer.getChannelData(0);
	for (let i = 0; i < data.length; i += 1) data[i] = Math.random() * 2 - 1;
	return buffer;
}

function clampPan(value: number): number {
	return Math.max(-1, Math.min(1, value));
}

export class DuckRaceAudio {
	private ctx: AudioContext | null = null;
	private master: GainNode | null = null;
	private noise: AudioBuffer | null = null;
	private duckBuffer: AudioBuffer | null = null;
	private duckLoading = false;
	private muted: boolean;
	private ambience: { gain: GainNode; sources: AudioScheduledSourceNode[] } | null = null;

	constructor(options: { muted?: boolean } = {}) {
		this.muted = options.muted ?? false;
	}

	get isMuted() {
		return this.muted;
	}

	private get ready(): boolean {
		return !!this.ctx && !!this.master && !this.muted && this.ctx.state === 'running';
	}

	setMuted(muted: boolean) {
		this.muted = muted;
		if (this.ctx && this.master) {
			const now = this.ctx.currentTime;
			this.master.gain.cancelScheduledValues(now);
			this.master.gain.setTargetAtTime(muted ? 0 : 0.8, now, 0.05);
		}
	}

	/** Create/resume the context. Must be called from (or shortly after) a gesture. */
	async unlock(): Promise<boolean> {
		const ctx = this.ensure();
		if (!ctx) return false;
		if (isRunning(ctx)) return true;
		try {
			await Promise.race([
				ctx.resume(),
				new Promise((resolve) => setTimeout(resolve, 150))
			]);
		} catch {
			return false;
		}
		return isRunning(ctx);
	}

	private ensure(): AudioContext | null {
		if (this.ctx) return this.ctx;
		if (typeof window === 'undefined') return null;

		const Ctor =
			window.AudioContext ??
			(window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
		if (!Ctor) return null;

		try {
			const ctx = new Ctor();
			// Master -> compressor keeps big cheer + fanfare peaks from clipping.
			const master = ctx.createGain();
			master.gain.value = this.muted ? 0 : 0.8;
			const compressor = ctx.createDynamicsCompressor();
			compressor.threshold.value = -14;
			compressor.knee.value = 18;
			compressor.ratio.value = 4;
			compressor.attack.value = 0.003;
			compressor.release.value = 0.25;
			master.connect(compressor).connect(ctx.destination);

			this.ctx = ctx;
			this.master = master;
			this.noise = makeNoise(ctx);
			void this.loadDuckSample();
			return ctx;
		} catch {
			return null;
		}
	}

	/** Decode the real duck recording once; quacks fall back to synthesis until ready. */
	private async loadDuckSample() {
		if (this.duckBuffer || this.duckLoading || !this.ctx) return;
		this.duckLoading = true;
		try {
			const response = await fetch('/audio/duck-quack.mp3');
			if (!response.ok) return;
			const data = await response.arrayBuffer();
			this.duckBuffer = await this.ctx.decodeAudioData(data);
		} catch {
			/* fall back to the synthesised quack */
		} finally {
			this.duckLoading = false;
		}
	}

	/** One countdown blip. */
	tick(go = false) {
		const ctx = this.ctx;
		if (!ctx || !this.ready) return;

		const now = ctx.currentTime;
		const osc = ctx.createOscillator();
		const gain = ctx.createGain();
		osc.type = 'sine';
		osc.frequency.value = go ? 1046.5 : 660;
		gain.gain.setValueAtTime(0.0001, now);
		gain.gain.exponentialRampToValueAtTime(go ? 0.18 : 0.1, now + 0.012);
		gain.gain.exponentialRampToValueAtTime(0.0001, now + (go ? 0.38 : 0.13));
		osc.connect(gain).connect(this.master!);
		osc.start(now);
		osc.stop(now + (go ? 0.45 : 0.2));
	}

	/**
	 * A festive crowd cheer: three voice bands spread across the stereo field,
	 * plus applause, whistles, and (for big moments) an air horn.
	 * Strength roughly 0.4 (small) to 1.8 (finish).
	 */
	cheer(strength = 1) {
		const ctx = this.ctx;
		if (!ctx || !this.noise || !this.ready) return;

		const now = ctx.currentTime;
		const boost = Math.min(2, Math.max(0.4, strength));
		const duration = 1.6 + boost * 0.5;

		this.noiseLayer(now + 0.02, 520 + Math.random() * 180, 0.7, 0.1 * boost, -0.55, duration, 0.1);
		this.noiseLayer(now, 950 + Math.random() * 350, 0.8, 0.12 * boost, 0.15, duration, 0.14);
		this.noiseLayer(
			now + 0.04,
			1700 + Math.random() * 500,
			1.1,
			0.07 * boost,
			0.6,
			duration * 0.9,
			0.12
		);

		const claps = Math.min(32, Math.round(10 + 12 * boost));
		for (let i = 0; i < claps; i += 1) {
			this.clap(
				now + 0.04 + Math.random() * Math.min(1.8, duration - 0.4),
				Math.random() * 1.7 - 0.85,
				0.02 + Math.random() * 0.025
			);
		}

		const whistles = boost > 0.9 ? 3 : 1;
		for (let i = 0; i < whistles; i += 1) {
			this.whistle(
				now + 0.12 + Math.random() * 1.2,
				0.035 + Math.random() * 0.025
			);
		}

		if (boost >= 1.5) this.airHorn();
	}

	private noiseLayer(
		at: number,
		frequency: number,
		q: number,
		peak: number,
		pan: number,
		duration: number,
		attack: number
	) {
		const ctx = this.ctx!;
		const src = ctx.createBufferSource();
		src.buffer = this.noise;
		src.loop = true;

		const filter = ctx.createBiquadFilter();
		filter.type = 'bandpass';
		filter.frequency.value = frequency;
		filter.Q.value = q;

		const gain = ctx.createGain();
		gain.gain.setValueAtTime(0.0001, at);
		gain.gain.exponentialRampToValueAtTime(peak, at + attack);
		for (let t = attack + 0.14; t < duration - 0.5; t += 0.2) {
			gain.gain.linearRampToValueAtTime(peak * (0.55 + Math.random() * 0.7), at + t);
		}
		gain.gain.exponentialRampToValueAtTime(0.0001, at + duration);

		const panner = ctx.createStereoPanner();
		panner.pan.value = clampPan(pan);

		src.connect(filter).connect(gain).connect(panner).connect(this.master!);
		src.start(at);
		src.stop(at + duration + 0.05);
	}

	private clap(at: number, pan: number, peak: number) {
		const ctx = this.ctx;
		if (!ctx || !this.noise) return;

		const src = ctx.createBufferSource();
		src.buffer = this.noise;
		src.loop = true;

		const band = ctx.createBiquadFilter();
		band.type = 'bandpass';
		band.frequency.value = 1800 + Math.random() * 1800;
		band.Q.value = 1.4;
		const high = ctx.createBiquadFilter();
		high.type = 'highpass';
		high.frequency.value = 900;

		const gain = ctx.createGain();
		gain.gain.setValueAtTime(0.0001, at);
		gain.gain.exponentialRampToValueAtTime(peak, at + 0.004);
		gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.09);

		const panner = ctx.createStereoPanner();
		panner.pan.value = clampPan(pan);

		src.connect(band).connect(high).connect(gain).connect(panner).connect(this.master!);
		src.start(at, Math.random() * 1.5);
		src.stop(at + 0.12);
	}

	private whistle(at: number, peak: number) {
		const ctx = this.ctx;
		if (!ctx) return;

		const osc = ctx.createOscillator();
		osc.type = 'sine';
		const start = 820 + Math.random() * 500;
		osc.frequency.setValueAtTime(start, at);
		osc.frequency.exponentialRampToValueAtTime(start * (1.35 + Math.random() * 0.35), at + 0.22);
		osc.frequency.exponentialRampToValueAtTime(start * 1.1, at + 0.3);

		const gain = ctx.createGain();
		gain.gain.setValueAtTime(0.0001, at);
		gain.gain.exponentialRampToValueAtTime(peak, at + 0.03);
		gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.32);

		const panner = ctx.createStereoPanner();
		panner.pan.value = Math.random() * 1.4 - 0.7;

		osc.connect(gain).connect(panner).connect(this.master!);
		osc.start(at);
		osc.stop(at + 0.34);
	}

	private airHorn() {
		if (!this.ctx || !this.master || !this.ready) return;
		const ctx = this.ctx;
		const at = ctx.currentTime + 0.03;

		const out = ctx.createGain();
		out.gain.setValueAtTime(0.0001, at);
		out.gain.exponentialRampToValueAtTime(0.1, at + 0.03);
		out.gain.setValueAtTime(0.1, at + 0.45);
		out.gain.exponentialRampToValueAtTime(0.0001, at + 0.7);

		const low = ctx.createBiquadFilter();
		low.type = 'lowpass';
		low.frequency.value = 1600;

		low.connect(out).connect(this.master);
		[196, 246.94, 293.66].forEach((frequency, index) => {
			const osc = ctx.createOscillator();
			osc.type = 'sawtooth';
			osc.frequency.value = frequency;
			osc.detune.value = (index - 1) * 7;
			const gain = ctx.createGain();
			gain.gain.value = 0.33;
			osc.connect(gain).connect(low);
			osc.start(at);
			osc.stop(at + 0.72);
		});
	}

	/**
	 * A quick "whoosh" for an overtake: band-passed noise sweeping upward,
	 * panned to the passing lane. Pan -1 (left) to 1 (right).
	 */
	overtake(pan = 0) {
		const ctx = this.ctx;
		if (!ctx || !this.master || !this.noise || !this.ready) return;

		const now = ctx.currentTime;
		const panner = ctx.createStereoPanner();
		panner.pan.value = clampPan(pan);
		panner.connect(this.master);

		const src = ctx.createBufferSource();
		src.buffer = this.noise;
		src.loop = true;

		const filter = ctx.createBiquadFilter();
		filter.type = 'bandpass';
		filter.Q.value = 1.2;
		filter.frequency.setValueAtTime(420, now);
		filter.frequency.exponentialRampToValueAtTime(2400, now + 0.22);

		const gain = ctx.createGain();
		gain.gain.setValueAtTime(0.0001, now);
		gain.gain.exponentialRampToValueAtTime(0.16, now + 0.07);
		gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.34);

		src.connect(filter).connect(gain).connect(panner);
		src.start(now, Math.random() * 1.4);
		src.stop(now + 0.36);
	}

	/** A duck call: two or three "kweek" syllables. Pan -1 (left) to 1 (right). */
	quack(pan = 0, pitch = 1) {
		const ctx = this.ctx;
		if (!ctx || !this.ready) return;

		const now = ctx.currentTime;
		this.quackAt(now, pan, pitch);
		const gap = 0.27 + Math.random() * 0.06;
		this.quackAt(now + gap, pan * 0.92, pitch * (0.9 + Math.random() * 0.08));
		if (Math.random() < 0.45) {
			this.quackAt(now + gap * 2, pan * 0.85, pitch * (0.94 + Math.random() * 0.1));
		}
	}

	private quackAt(at: number, pan: number, pitch: number) {
		const ctx = this.ctx;
		if (!ctx || !this.master) return;
		if (this.duckBuffer) {
			this.sampleQuackAt(at, pan, pitch);
			return;
		}
		if (!this.noise) return;

		const panner = ctx.createStereoPanner();
		panner.pan.value = clampPan(pan);
		panner.connect(this.master);

		// "k" consonant: a tiny high noise burst before the vowel.
		const click = ctx.createBufferSource();
		click.buffer = this.noise;
		click.loop = true;
		const clickFilter = ctx.createBiquadFilter();
		clickFilter.type = 'bandpass';
		clickFilter.frequency.value = 2800;
		clickFilter.Q.value = 1;
		const clickGain = ctx.createGain();
		clickGain.gain.setValueAtTime(0.0001, at);
		clickGain.gain.exponentialRampToValueAtTime(0.05, at + 0.005);
		clickGain.gain.exponentialRampToValueAtTime(0.0001, at + 0.05);
		click.connect(clickFilter).connect(clickGain).connect(this.master);
		click.start(at, Math.random() * 1.5);
		click.stop(at + 0.06);

		// Glottal source: pitch rises into the "kw" and falls through "eek".
		const osc = ctx.createOscillator();
		osc.type = 'sawtooth';
		const base = 470 * pitch;
		osc.frequency.setValueAtTime(base * 0.78, at);
		osc.frequency.linearRampToValueAtTime(base * 1.18, at + 0.04);
		osc.frequency.exponentialRampToValueAtTime(base * 1.05, at + 0.1);
		osc.frequency.exponentialRampToValueAtTime(base * 0.62, at + 0.24);

		// Raspy vibrato gives the quack its rough edge.
		const vibrato = ctx.createOscillator();
		vibrato.type = 'sine';
		vibrato.frequency.value = 30 + Math.random() * 12;
		const vibratoDepth = ctx.createGain();
		vibratoDepth.gain.value = 18;
		vibrato.connect(vibratoDepth).connect(osc.frequency);

		const env = ctx.createGain();
		env.gain.setValueAtTime(0.0001, at);
		env.gain.exponentialRampToValueAtTime(0.3, at + 0.012);
		env.gain.exponentialRampToValueAtTime(0.16, at + 0.08);
		env.gain.exponentialRampToValueAtTime(0.12, at + 0.15);
		env.gain.exponentialRampToValueAtTime(0.0001, at + 0.24);

		// Nasal formants: ~950 / 1900 / 3000 Hz shaped by the fundamental.
		const formants: [number, number, number][] = [
			[950, 3.4, 0.5],
			[1900, 4.5, 0.34],
			[3000, 6, 0.18]
		];
		for (const [frequency, q, level] of formants) {
			const filter = ctx.createBiquadFilter();
			filter.type = 'bandpass';
			filter.frequency.value = frequency * pitch;
			filter.Q.value = q;
			const mix = ctx.createGain();
			mix.gain.value = level;
			osc.connect(filter).connect(mix).connect(env);
		}

		env.connect(panner);
		osc.start(at);
		osc.stop(at + 0.26);
		vibrato.start(at);
		vibrato.stop(at + 0.26);
	}

	private sampleQuackAt(at: number, pan: number, pitch: number) {
		const ctx = this.ctx;
		const buffer = this.duckBuffer;
		if (!ctx || !buffer || !this.master) return;

		const offset = QUACK_OFFSETS[Math.floor(Math.random() * QUACK_OFFSETS.length)];
		const length = Math.min(0.32, buffer.duration - offset - 0.02);
		if (length <= 0.05) return;

		const rate = pitch * (0.96 + Math.random() * 0.08);
		const outputLength = length / rate;

		const src = ctx.createBufferSource();
		src.buffer = buffer;
		src.playbackRate.value = rate;

		const gain = ctx.createGain();
		gain.gain.setValueAtTime(0.0001, at);
		gain.gain.exponentialRampToValueAtTime(0.45, at + 0.012);
		gain.gain.setValueAtTime(0.45, at + Math.max(0.02, outputLength - 0.045));
		gain.gain.exponentialRampToValueAtTime(0.0001, at + outputLength);

		const panner = ctx.createStereoPanner();
		panner.pan.value = clampPan(pan);

		src.connect(gain).connect(panner).connect(this.master);
		src.start(at, offset, length);
	}

	/** Start of the race: GO tone, big cheer, water ambience, duck chorus. */
	startRace() {
		this.tick(true);
		this.cheer(1.1);
		this.startAmbience();
		this.quack(-0.6, 1.05);
		setTimeout(() => this.quack(0.1, 0.98), 170);
		setTimeout(() => this.quack(0.7, 1.08), 360);
	}

	/** Finish: fade the water, cheer twice, play a little fanfare and quacks. */
	finish() {
		this.stopAmbience(0.5);
		this.cheer(1.8);
		setTimeout(() => this.cheer(1.1), 480);
		this.fanfare();
		this.quack(-0.4, 1.03);
		setTimeout(() => this.quack(0.45, 0.95), 230);
	}

	private fanfare() {
		if (!this.ctx || !this.master || !this.ready) return;
		const ctx = this.ctx;
		const start = ctx.currentTime + 0.05;
		[523.25, 659.25, 783.99, 1046.5].forEach((freq, index) => {
			const at = start + index * 0.11;
			const osc = ctx.createOscillator();
			osc.type = 'triangle';
			osc.frequency.value = freq;
			const gain = ctx.createGain();
			gain.gain.setValueAtTime(0.0001, at);
			gain.gain.exponentialRampToValueAtTime(0.1, at + 0.015);
			gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.35);
			osc.connect(gain).connect(this.master!);
			osc.start(at);
			osc.stop(at + 0.4);
		});
	}

	private startAmbience() {
		const ctx = this.ctx;
		if (!ctx || !this.noise || !this.ready || this.ambience) return;

		const now = ctx.currentTime;
		const src = ctx.createBufferSource();
		src.buffer = this.noise;
		src.loop = true;

		const low = ctx.createBiquadFilter();
		low.type = 'lowpass';
		low.frequency.value = 850;
		const high = ctx.createBiquadFilter();
		high.type = 'highpass';
		high.frequency.value = 180;

		const gain = ctx.createGain();
		gain.gain.setValueAtTime(0.0001, now);
		gain.gain.linearRampToValueAtTime(0.035, now + 0.8);

		const lfo = ctx.createOscillator();
		lfo.frequency.value = 0.6;
		const lfoGain = ctx.createGain();
		lfoGain.gain.value = 0.01;
		lfo.connect(lfoGain).connect(gain.gain);

		src.connect(high).connect(low).connect(gain).connect(this.master!);
		src.start(now);
		lfo.start(now);

		this.ambience = { gain, sources: [src, lfo] };
	}

	private stopAmbience(fade = 0.3) {
		if (!this.ctx || !this.ambience) return;
		const now = this.ctx.currentTime;
		const { gain, sources } = this.ambience;
		this.ambience = null;

		gain.gain.cancelScheduledValues(now);
		gain.gain.setValueAtTime(gain.gain.value, now);
		gain.gain.exponentialRampToValueAtTime(0.0001, now + fade);
		sources.forEach((source) => {
			try {
				source.stop(now + fade + 0.05);
			} catch {
				/* already stopped */
			}
		});
	}

	dispose() {
		this.stopAmbience(0.15);
		const ctx = this.ctx;
		this.ctx = null;
		this.master = null;
		this.noise = null;
		this.duckBuffer = null;
		this.ambience = null;
		if (ctx && ctx.state !== 'closed') {
			setTimeout(() => {
				void ctx.close().catch(() => {});
			}, 200);
		}
	}
}
