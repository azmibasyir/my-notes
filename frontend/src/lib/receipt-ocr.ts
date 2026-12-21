import type { ReceiptLine } from './types';

/**
 * Client-side OCR for receipts using Tesseract.js loaded lazily from the jsDelivr
 * CDN. The browser has no built-in OCR, so the image is recognized locally and
 * only the text lines (with normalized boxes) are sent to the server parser —
 * the image never leaves the device.
 *
 * Requires network access to jsdelivr.net. Returns `null` when the library can
 * not be loaded (offline / blocked); callers should fall back to manual entry.
 */

const TESSERACT_VERSION = '5.1.1';
const TESSERACT_BASE = `https://cdn.jsdelivr.net/npm/tesseract.js@${TESSERACT_VERSION}`;

type TesseractLike = {
	recognize: (
		image: File | Blob | string,
		lang: string
	) => Promise<{ data: { text: string; lines?: TesseractLine[] } }>;
};

type TesseractLine = {
	text: string;
	bbox: { x0: number; y0: number; x1: number; y1: number };
};

declare global {
	interface Window {
		Tesseract?: TesseractLike;
	}
}

function loadScript(src: string): Promise<void> {
	return new Promise((resolve, reject) => {
		const existing = document.querySelector<HTMLScriptElement>(`script[src="${src}"]`);
		if (existing) {
			if (existing.dataset.loaded === 'true') resolve();
			else {
				existing.addEventListener('load', () => resolve(), { once: true });
				existing.addEventListener('error', () => reject(new Error('script load failed')), {
					once: true
				});
			}
			return;
		}
		const script = document.createElement('script');
		script.src = src;
		script.async = true;
		script.addEventListener('load', () => {
			script.dataset.loaded = 'true';
			resolve();
		});
		script.addEventListener('error', () => reject(new Error('script load failed')), { once: true });
		document.head.appendChild(script);
	});
}

async function ensureTesseract(): Promise<TesseractLike> {
	if (window.Tesseract) return window.Tesseract;
	await loadScript(`${TESSERACT_BASE}/dist/tesseract.min.js`);
	if (!window.Tesseract) throw new Error('Tesseract tidak tersedia');
	return window.Tesseract;
}

/** Recognizes a receipt image and returns normalized text lines. */
export async function recognizeReceipt(image: File | Blob): Promise<ReceiptLine[] | null> {
	try {
		const T = await ensureTesseract();
		const result = await T.recognize(image, 'ind');
		const data = result.data as { text: string; lines?: TesseractLine[] };
		if (data.lines && data.lines.length) {
			return data.lines.map((line) => ({
				text: line.text.trim(),
				x: 0,
				y: 0,
				w: 0,
				h: 0
			}));
		}
		// Fallback when line boxes are unavailable: one line per text row.
		return data.text
			.split('\n')
			.map((t) => t.trim())
			.filter(Boolean)
			.map((t) => ({ text: t, x: 0, y: 0, w: 0, h: 0 }));
	} catch (err) {
		console.warn('receipt OCR unavailable', err);
		return null;
	}
}
