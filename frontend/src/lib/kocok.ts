/**
 * Kocok Arisan (guest draw tool) helpers.
 *
 * The tool is stateless: names live only in the component, nothing is stored on
 * the server. Everything here is pure so it can be unit-tested.
 */

/** Same limit as an arisan participant name (see backend/src/routes/arisan). */
export const MAX_NAME_LENGTH = 60;
export const MIN_NAMES = 2;
export const MAX_NAMES = 50;

export interface ParsedNames {
	names: string[];
	duplicates: number;
	tooLong: number;
	tooShort: number;
}

/**
 * Splits the textarea into names (one per line, commas also split), trims each
 * name, drops empty lines, ignores case-insensitive duplicates, and reports
 * names that are longer than `maxLength`.
 */
export function parseNames(raw: string, maxLength = MAX_NAME_LENGTH): ParsedNames {
	const seen = new Set<string>();
	const names: string[] = [];
	let duplicates = 0;
	let tooLong = 0;
	let tooShort = 0;

	for (const part of raw.split(/[\n,]+/)) {
		const name = part.trim();
		if (!name) continue;
		const key = name.toLowerCase();
		if (seen.has(key)) {
			duplicates += 1;
			continue;
		}
		if ([...name].length > maxLength) {
			tooLong += 1;
			continue;
		}
		seen.add(key);
		names.push(name);
	}

	if (names.length < MIN_NAMES) tooShort = MIN_NAMES - names.length;
	return { names, duplicates, tooLong, tooShort };
}

/** Reason the draw cannot start yet, or `null` when it can. */
export function drawBlocker(parsed: ParsedNames): string | null {
	if (parsed.tooLong > 0) {
		return `${parsed.tooLong} nama terlalu panjang (maksimal ${MAX_NAME_LENGTH} karakter).`;
	}
	if (parsed.names.length > MAX_NAMES) {
		return `Maksimal ${MAX_NAMES} peserta. Kurangi namanya dulu.`;
	}
	if (parsed.names.length < MIN_NAMES) {
		return `Butuh minimal ${MIN_NAMES} peserta untuk mengocok.`;
	}
	return null;
}

/**
 * Uniform random index in `[0, count)`. Uses rejection sampling so modulo bias
 * cannot favor the first names.
 */
export function randomIndex(count: number, random: () => number = secureRandom): number {
	if (!Number.isSafeInteger(count) || count <= 0) {
		throw new RangeError('count must be a positive integer');
	}
	const limit = Math.floor(0x1_0000_0000 / count) * count;
	// `random()` returns a number in [0, 1) from the caller (crypto in the browser,
	// a stub in tests). Map it to an unsigned 32-bit integer.
	for (let attempt = 0; attempt < 64; attempt += 1) {
		const value = Math.floor(random() * 0x1_0000_0000) >>> 0;
		if (value < limit) return value % count;
	}
	return Math.floor(count / 2);
}

/** Picks the winner's name. */
export function drawWinner(names: string[], random: () => number = secureRandom): string {
	if (names.length === 0) throw new Error('no names to draw');
	return names[randomIndex(names.length, random)];
}

/** 32-bit random float in [0, 1) backed by the browser CSPRNG. */
export function secureRandom(): number {
	const buffer = new Uint32Array(1);
	if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
		crypto.getRandomValues(buffer);
		return (buffer[0] as number) / 0x1_0000_0000;
	}
	// Fallback for environments without a CSPRNG (e.g. very old browsers).
	return Math.random();
}

/** Stable, unique ids for DuckRace participants (it keys its styles by index). */
export function participantId(index: number): string {
	return `kocok-${index}`;
}
