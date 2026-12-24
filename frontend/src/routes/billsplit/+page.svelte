<script lang="ts">
	import { onMount, tick } from 'svelte';
	import LanguageSwitch from '#lib/components/LanguageSwitch.svelte';
	import AppFooter from '#lib/components/AppFooter.svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as api from '#lib/api';
	import { t } from '#lib/i18n.svelte';
	import { formatRupiah } from '#lib/format';
	import { recognizeReceipt } from '#lib/receipt-ocr';
	import type { Bill, BillItem, BillParticipant, SplitSummary } from '#lib/types';

	/* ---------------- list state ---------------- */
	const isGuest = $derived(!page.data.user);
	let bills = $state<Bill[]>([]);
	let loading = $state(true);
	let error = $state('');

	/* ---------------- editor state ---------------- */
	type Screen = 'list' | 'edit' | 'assign' | 'result';
	let screen = $state<Screen>('list');
	let editing = $state<Bill | null>(null);
	let split = $state<SplitSummary | null>(null);
	let saving = $state(false);
	let scanning = $state(false);
	let scanError = $state('');
	let useAi = $state(true);
	/** Scan quality: shrink the photo before upload (max side px, JPEG quality). */
	type ScanQuality = 'small' | 'balanced' | 'sharp';
	const SCAN_QUALITY: Record<ScanQuality, { label: string; maxSide: number; quality: number }> = {
		small: { label: 'Kecil (880px)', maxSide: 880, quality: 0.65 },
		balanced: { label: 'Seimbang (1280px)', maxSide: 1280, quality: 0.72 },
		sharp: { label: 'Tajam (1800px)', maxSide: 1800, quality: 0.82 }
	};
	let scanQuality = $state<ScanQuality>('balanced');
	let shareToken = $state('');
	let shareError = $state('');
	/** Row (item/peserta) yang baru ditambahkan: dipakai untuk flash highlight. */
	let flashRow = $state('');
	/** Tombol tambah yang baru diklik: dipakai untuk animasi denyut. */
	let pulseButton = $state<'item' | 'peserta' | ''>('');

	/* ---------------- OCR prompt settings ---------------- */
	let promptOpen = $state(false);
	let promptSettings = $state<import('#lib/api').OcrPromptSettings | null>(null);
	let promptDraft = $state('');
	let promptNote = $state('');
	let promptLoading = $state(false);
	let promptSaving = $state(false);
	let promptError = $state('');
	let promptNotice = $state('');
	let promptBusyId = $state('');

	async function openPromptSettings() {
		promptOpen = !promptOpen;
		if (!promptOpen) return;
		promptError = '';
		promptNotice = '';
		promptLoading = true;
		try {
			promptSettings = await api.getOcrSettings();
			promptDraft = promptSettings.prompt ?? promptSettings.defaultPrompt;
			promptNote = '';
		} catch (err) {
			promptError = err instanceof Error ? err.message : 'Gagal memuat pengaturan OCR.';
		} finally {
			promptLoading = false;
		}
	}

	function useDefaultAsDraft() {
		if (!promptSettings) return;
		promptDraft = promptSettings.defaultPrompt;
	}

	async function savePromptVersion() {
		if (!promptDraft.trim()) {
			promptError = 'Prompt tidak boleh kosong.';
			return;
		}
		promptSaving = true;
		promptError = '';
		promptNotice = '';
		try {
			promptSettings = await api.saveOcrSettings(promptDraft, promptNote);
			promptNote = '';
			promptNotice = `Versi ${promptSettings.activeVersion} tersimpan & aktif.`;
		} catch (err) {
			promptError = err instanceof Error ? err.message : 'Gagal menyimpan prompt.';
		} finally {
			promptSaving = false;
		}
	}

	async function activatePromptVersion(id: string) {
		promptBusyId = id;
		promptError = '';
		promptNotice = '';
		try {
			promptSettings = await api.activateOcrVersion(id);
			await openPromptReload();
			promptNotice = `Versi ${promptSettings?.activeVersion} aktif.`;
		} catch (err) {
			promptError = err instanceof Error ? err.message : 'Gagal mengaktifkan versi.';
		} finally {
			promptBusyId = '';
		}
	}

	async function openPromptReload() {
		if (!promptSettings) return;
		try {
			const fresh = await api.getOcrSettings();
			promptSettings = fresh;
			if (fresh.prompt) promptDraft = fresh.prompt;
		} catch {
			// keep previous state
		}
	}

	async function deletePromptVersion(id: string) {
		if (!confirm('Hapus versi prompt ini?')) return;
		promptBusyId = id;
		promptError = '';
		promptNotice = '';
		try {
			promptSettings = await api.deleteOcrVersion(id);
		} catch (err) {
			promptError = err instanceof Error ? err.message : 'Gagal menghapus versi.';
		} finally {
			promptBusyId = '';
		}
	}

	async function resetPrompt() {
		if (!confirm('Hapus semua versi prompt dan kembali ke prompt bawaan?')) return;
		promptError = '';
		promptNotice = '';
		try {
			promptSettings = await api.resetOcrSettings();
			promptDraft = promptSettings.defaultPrompt;
			promptNotice = 'Kembali ke prompt bawaan.';
		} catch (err) {
			promptError = err instanceof Error ? err.message : 'Gagal reset prompt.';
		}
	}

	const palette = ['#e8542f', '#1f7a4d', '#2f6fe8', '#a35bd6', '#c98a12', '#0e7490', '#be185d', '#4d7c0f'];

	let idCounter = 0;
	function nextId(prefix: string) {
		idCounter += 1;
		return `${prefix}-${Date.now().toString(36)}-${idCounter}`;
	}

	function emptyBill(): Bill {
		return {
			id: '',
			merchant: '',
			note: '',
			items: [],
			participants: [],
			fees: { servicePct: 0, taxPct: 0, extraFee: 0, reportedTotal: null },
			taxIncluded: true,
			createdAt: '',
			updatedAt: ''
		};
	}

	onMount(() => {
		const saved = localStorage.getItem('billsplit.scanQuality');
		if (saved === 'small' || saved === 'balanced' || saved === 'sharp') scanQuality = saved;
		void load();
	});

	async function load() {
		loading = true;
		error = '';
		try {
			bills = await api.listBills();
		} catch (err) {
			if (err instanceof api.UnauthorizedError) {
				void goto('/login?next=%2Fbillsplit', { replaceState: true });
				return;
			}
			error = err instanceof Error ? err.message : 'Gagal memuat bill.';
		} finally {
			loading = false;
		}
	}

	/** Decodes the file into an image element (works for HEIC in Safari too). */
	function loadImageElement(file: File): Promise<HTMLImageElement> {
		return new Promise((resolve, reject) => {
			const url = URL.createObjectURL(file);
			const img = new Image();
			img.onload = () => {
				URL.revokeObjectURL(url);
				resolve(img);
			};
			img.onerror = () => {
				URL.revokeObjectURL(url);
				reject(new Error('Gagal membaca file gambar.'));
			};
			img.src = url;
		});
	}

	/**
	 * Shrinks the receipt photo (max 1280px side, JPEG 0.72) so the base64 JSON
	 * stays well under the adapter-node body limit; falls back to the original
	 * file when decoding fails.
	 */
	async function fileToBase64(file: File): Promise<{ data: string; mime: string }> {
		const original = await new Promise<string>((resolve, reject) => {
			const reader = new FileReader();
			reader.onload = () => {
				const result = String(reader.result ?? '');
				resolve(result.includes(',') ? result.slice(result.indexOf(',') + 1) : result);
			};
			reader.onerror = () => reject(new Error('Gagal membaca file gambar.'));
			reader.readAsDataURL(file);
		});
		try {
			const img = await loadImageElement(file);
			const preset = SCAN_QUALITY[scanQuality];
			const maxSide = preset.maxSide;
			const scale = Math.min(1, maxSide / Math.max(img.naturalWidth, img.naturalHeight));
			const width = Math.max(1, Math.round(img.naturalWidth * scale));
			const height = Math.max(1, Math.round(img.naturalHeight * scale));
			const canvas = document.createElement('canvas');
			canvas.width = width;
			canvas.height = height;
			const ctx = canvas.getContext('2d');
			if (!ctx) return { data: original, mime: file.type || 'image/jpeg' };
			ctx.drawImage(img, 0, 0, width, height);
			const dataUrl = canvas.toDataURL('image/jpeg', SCAN_QUALITY[scanQuality].quality);
			const resized = dataUrl.slice(dataUrl.indexOf(',') + 1);
			return resized.length < original.length
				? { data: resized, mime: 'image/jpeg' }
				: { data: original, mime: file.type || 'image/jpeg' };
		} catch {
			return { data: original, mime: file.type || 'image/jpeg' };
		}
	}

	async function scanReceipt(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (!file) return;
		scanning = true;
		scanError = '';
		try {
			// Prefer the configured OCR provider (separate OCR_* config); fall back
			// to on-device Tesseract.js when the provider is not configured.
			const status = await api.getOcrStatus();
			let parsed;
			if (status.enabled) {
				const { data, mime } = await fileToBase64(file);
				if (data.length > 8_000_000) {
					scanError = 'Foto terlalu besar (lebih dari ±6 MB setelah kompres). Coba foto ulang atau isi manual.';
					return;
				}
				parsed = await api.ocrImage(data, mime);
			} else {
				const lines = await recognizeReceipt(file);
				if (!lines) {
					scanError = 'OCR belum dikonfigurasi (OCR_ENABLED/OCR_API_KEY) dan OCR perangkat tidak tersedia — isi item manual dulu ya.';
					return;
				}
				parsed = await api.parseReceipt(lines, useAi);
			}
			const bill = emptyBill();
			bill.merchant = parsed.merchant ?? '';
			bill.items = parsed.items.map((it) => ({
				id: nextId('it'),
				name: it.name,
				qty: it.qty,
				unitPrice: it.unitPrice,
				note: it.note ?? null,
				assigned: []
			}));
			bill.fees = {
				servicePct: parsed.servicePct ?? 0,
				taxPct: parsed.taxPct ?? 0,
				extraFee: 0,
				reportedTotal: parsed.reportedTotal ?? null
			};
			editing = bill;
			split = null;
			screen = 'edit';
			if (parsed.warning) scanError = parsed.warning;
		} catch (err) {
			scanError = err instanceof Error ? err.message : 'Gagal membaca struk.';
		} finally {
			scanning = false;
		}
	}

	function startNew() {
		editing = emptyBill();
		split = null;
		screen = 'edit';
	}

	function openBill(b: Bill) {
		// `bills` is a $state proxy; structuredClone() cannot clone a proxy, so
		// detach through $state.snapshot before cloning.
		editing = structuredClone($state.snapshot(b));
		split = null;
		screen = 'edit';
	}

	/* ---------------- item editing ---------------- */
	/**
	 * Setelah baris baru masuk DOM: scroll ke tengah, fokus ke input nama, dan
	 * flash highlight ~1,5 dtk supaya user langsung lihat perubahannya.
	 */
	async function revealNewRow(inputPlaceholder: string) {
		await tick();
		const row = document.getElementById(flashRow);
		if (!row) return;
		row.scrollIntoView({ behavior: 'smooth', block: 'center' });
		const input = row.querySelector<HTMLInputElement>(`input[placeholder="${inputPlaceholder}"]`);
		input?.focus({ preventScroll: true });
	}

	function markNewRow(id: string) {
		flashRow = id;
		// Hapus class flash setelah animasi selesai supaya bisa dipicu ulang.
		setTimeout(() => {
			if (flashRow === id) flashRow = '';
		}, 1500);
	}

	async function addItem() {
		if (!editing) return;
		const id = nextId('it');
		editing.items.push({ id, name: '', qty: 1, unitPrice: 0, note: null, assigned: [] });
		markNewRow(id);
		pulseButton = 'item';
		setTimeout(() => {
			if (pulseButton === 'item') pulseButton = '';
		}, 400);
		await revealNewRow(t('invoiceFormItemName'));
	}

	function removeItem(id: string) {
		if (!editing) return;
		editing.items = editing.items.filter((i) => i.id !== id);
	}

	async function addParticipant() {
		if (!editing) return;
		const idx = editing.participants.length;
		const id = nextId('p');
		editing.participants.push({
			id,
			name: '',
			color: palette[idx % palette.length],
			isPayer: idx === 0,
			paid: false
		});
		markNewRow(id);
		pulseButton = 'peserta';
		setTimeout(() => {
			if (pulseButton === 'peserta') pulseButton = '';
		}, 400);
		await revealNewRow(t('arisanParticipantPlaceholder'));
	}

	function removeParticipant(id: string) {
		if (!editing) return;
		editing.participants = editing.participants.filter((p) => p.id !== id);
		editing.items.forEach((it) => (it.assigned = it.assigned.filter((a) => a !== id)));
		if (!editing.participants.some((p) => p.isPayer) && editing.participants.length) {
			editing.participants[0].isPayer = true;
		}
	}

	function setPayer(id: string) {
		if (!editing) return;
		editing.participants.forEach((p) => (p.isPayer = p.id === id));
	}

	function payload(b: Bill) {
		return {
			merchant: b.merchant,
			note: b.note,
			items: b.items.map((i) => ({
				id: i.id,
				name: i.name,
				qty: i.qty,
				unitPrice: i.unitPrice,
				note: i.note,
				assigned: i.assigned
			})),
			participants: b.participants.map((p) => ({
				id: p.id,
				name: p.name,
				color: p.color,
				isPayer: p.isPayer,
				paid: p.paid
			})),
			fees: b.fees,
			taxIncluded: b.taxIncluded
		};
	}

	async function save() {
		if (!editing) return;
		saving = true;
		error = '';
		try {
			const res = editing.id
				? await api.updateBill(editing.id, payload(editing))
				: await api.createBill(payload(editing));
			const { split: summary, ...bill } = res;
			editing = { ...bill, ...editing, id: bill.id } as Bill;
			split = summary;
			await load();
			screen = 'result';
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menyimpan bill.';
		} finally {
			saving = false;
		}
	}

	async function openResult(b: Bill) {
		try {
			const res = await api.getBill(b.id);
			const { split: summary, ...bill } = res;
			editing = structuredClone($state.snapshot(bill));
			split = summary;
			screen = 'result';
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal memuat hasil.';
		}
	}

	async function removeBill(b: Bill) {
		if (!confirm(`Hapus bill "${b.merchant}"?`)) return;
		try {
			await api.deleteBill(b.id);
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Gagal menghapus bill.';
		}
	}

	function initials(name: string) {
		return name
			.split(' ')
			.filter(Boolean)
			.map((w) => w[0])
			.join('')
			.slice(0, 2)
			.toUpperCase();
	}

	function shareOf(pid: string): number {
		if (!split) return 0;
		return split.shares.find((s) => s.participantId === pid)?.total ?? 0;
	}

	function itemsOf(pid: string): BillItem[] {
		if (!editing) return [];
		return editing.items.filter((i) => i.assigned.includes(pid));
	}

	function toggleAssign(item: BillItem, pid: string) {
		if (item.assigned.includes(pid)) {
			item.assigned = item.assigned.filter((a) => a !== pid);
		} else {
			item.assigned = [...item.assigned, pid];
		}
	}

	function assignAll(item: BillItem) {
		if (!editing) return;
		item.assigned = editing.participants.map((p) => p.id);
	}

	function clearAssign(item: BillItem) {
		item.assigned = [];
	}

	function assignedAll(item: BillItem) {
		return editing !== null && editing.participants.length > 0 && editing.participants.every((p) => item.assigned.includes(p.id));
	}

	/** Subtotal (sebelum service/pajak) milik satu peserta — untuk pratinjau di layar bagi. */
	function subtotalOf(pid: string): number {
		if (!editing) return 0;
		let sum = 0;
		for (const it of editing.items) {
			if (it.assigned.includes(pid) && it.assigned.length > 0) {
				sum += (it.qty * it.unitPrice) / it.assigned.length;
			}
		}
		return Math.round(sum);
	}

	function unassignedCount(): number {
		if (!editing) return 0;
		return editing.items.filter((it) => it.assigned.length === 0 && it.qty * it.unitPrice > 0).length;
	}

	/**
	 * Perkiraan total yang akan dihitung server (cermin dari compute_split):
	 * eksklusif → subtotal + service + pajak + biaya lain;
	 * inklusif → jumlah harga item (harga sudah final).
	 * Total struk tertulis (reportedTotal) TIDAK dipakai, jadi menghapus/menambah
	 * item langsung mengubah angka ini.
	 */
	function previewTotal(): { subtotal: number; service: number; tax: number; other: number; total: number } {
		if (!editing) return { subtotal: 0, service: 0, tax: 0, other: 0, total: 0 };
		const subtotal = editing.items.reduce((s, it) => s + Math.max(0, it.qty) * Math.max(0, it.unitPrice), 0);
		if (editing.taxIncluded) {
			const combined = editing.fees.servicePct + editing.fees.taxPct;
			const base = combined > 0 && combined < 100 ? subtotal / (1 + combined / 100) : subtotal;
			return {
				subtotal,
				service: Math.round((base * editing.fees.servicePct) / 100),
				tax: Math.round((base * editing.fees.taxPct) / 100),
				other: 0,
				total: subtotal
			};
		}
		const service = Math.round((subtotal * editing.fees.servicePct) / 100);
		const tax = Math.round((subtotal * editing.fees.taxPct) / 100);
		const other = Math.max(0, editing.fees.extraFee || 0);
		return { subtotal, service, tax, other, total: subtotal + service + tax + other };
	}

	/** Selisih total struk tertulis vs total hitungan (kalau ada) — peringatan item kurang/lebih. */
	function receiptGap(): number | null {
		if (!editing || editing.fees.reportedTotal === null || editing.fees.reportedTotal === undefined) return null;
		const gap = previewTotal().total - editing.fees.reportedTotal;
		return gap === 0 ? null : gap;
	}

	function breakdown(s: { subtotal: number; service: number; tax: number; other: number }): string {
		const parts = [`${formatRupiah(s.subtotal)} item`];
		if (s.service) parts.push(`${formatRupiah(s.service)} service`);
		if (s.tax) parts.push(`${formatRupiah(s.tax)} PB`);
		if (s.other) parts.push(`${formatRupiah(s.other)} biaya lain`);
		return parts.join(' + ');
	}

	/** Pesan selisih: gap = total hitungan − total struk tertulis. */
	function itemGapText(gap: number): string {
		if (gap < 0) {
			return `Kurang ${formatRupiah(-gap)} dari total struk — sepertinya ada item/biaya yang belum masuk.`;
		}
		return `Lebih ${formatRupiah(gap)} dari total struk — cek harga item atau diskon.`;
	}

	function goAssign() {
		if (!editing) return;
		// Buang id peserta yang sudah dihapus dari assignment item.
		const ids = new Set(editing.participants.map((p) => p.id));
		editing.items.forEach((it) => (it.assigned = it.assigned.filter((a) => ids.has(a))));
		screen = 'assign';
	}

	function waLink(p: BillParticipant) {
		if (!editing || !split) return '#';
		const mine = itemsOf(p.id)
			.map((i) => `${i.qty}x ${i.name}`)
			.join(', ');
		const msg = `Hai ${p.name} \u{1F374} ${editing.merchant}\nBagianmu: ${formatRupiah(shareOf(p.id))}${mine ? `\n${mine}` : ''}`;
		return `https://wa.me/?text=${encodeURIComponent(msg)}`;
	}
	async function shareLink() {
		if (!editing || !editing.id) return;
		shareError = '';
		try {
			shareToken = await api.createShareToken(editing.id);
		} catch (err) {
			shareError = err instanceof Error ? err.message : 'Gagal membuat link.';
		}
	}

	async function copyShareLink() {
		const url = `${location.origin}/bagi/${shareToken}`;
		try {
			await navigator.clipboard.writeText(url);
			shareError = 'Link disalin!';
		} catch {
			shareError = url;
		}
	}

</script>

<svelte:head>
	<title>{t('navBillsplit')} · My Notes</title>
</svelte:head>

<div class="min-h-dvh bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
	<!-- Header app: tombol kembali ke Catatan + title, tersedia di semua layar. -->
	<header
		class="sticky top-0 z-20 border-b border-slate-200/70 bg-slate-50/85 backdrop-blur-md dark:border-slate-800/80 dark:bg-slate-950/80 text-slate-900 dark:text-slate-100"
		style="padding-top: env(safe-area-inset-top);"
	>
		<div class="mx-auto flex w-full max-w-2xl items-center gap-3 px-4 py-3">
			<a
				href={isGuest ? '/tamu' : '/'}
				class="grid size-10 shrink-0 place-items-center rounded-xl border border-slate-200/80 bg-white/90 text-slate-500 transition hover:text-slate-900 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-400 dark:hover:text-slate-100"
				aria-label={isGuest ? t('guestBackHub') : t('guestBackNotes')}
				title={isGuest ? t('guestBackHub') : t('guestBackNotes')}
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
					stroke-linecap="round"
					stroke-linejoin="round"
					class="size-4.5"
					aria-hidden="true"
				>
					<path d="m12 19-7-7 7-7" />
					<path d="M19 12H5" />
				</svg>
			</a>
			<div class="min-w-0 flex-1">
				<h1 class="truncate text-base font-bold tracking-tight">{t('navBillsplit')}</h1>
				<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">{t('billsplitTagline')}</p>
			</div>
			<LanguageSwitch />
			{#if isGuest}
				<a
					href="/login?next=%2Fbillsplit"
					class="inline-flex shrink-0 items-center justify-center rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-sm font-semibold text-slate-700 transition hover:border-indigo-200 hover:text-indigo-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:border-indigo-500/40 dark:hover:text-indigo-300"
				>
					Masuk
				</a>
			{/if}
		</div>
	</header>

	<!-- ============================== LIST ============================== -->
	{#if screen === 'list'}
		<div class="mx-auto w-full max-w-2xl px-4 py-6">
		{#if isGuest}
			<p class="mt-3 rounded-xl border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-800 dark:border-amber-900/60 dark:bg-amber-950/30 dark:text-amber-300">
				Kamu masuk sebagai <strong>tamu</strong> — bill tersimpan di perangkat ini dan jumlahnya dibatasi.
				<a href="/login?next=%2Fbillsplit" class="font-semibold underline">Masuk</a> untuk menyimpan lebih banyak.
			</p>
		{/if}

		<div class="mt-4 flex flex-col gap-2 sm:flex-row sm:items-center">
			{#if !isGuest}
				<label
					class="flex-1 cursor-pointer rounded-2xl bg-slate-900 py-3 text-center text-sm font-semibold text-white dark:bg-slate-100 dark:text-slate-900"
				>
					{scanning ? 'Membaca struk…' : '📸 Scan Struk (foto)'}
					<input
						type="file"
						accept="image/*"
						class="hidden"
						disabled={scanning}
						onchange={scanReceipt}
					/>
				</label>
			{/if}
			<button
				type="button"
				class="rounded-2xl border border-slate-200 px-4 py-3 text-sm font-semibold"
				onclick={startNew}
			>
				Isi manual
			</button>
		</div>
		{#if scanError}
			<p class="mt-2 text-xs text-rose-600 dark:text-rose-400">{scanError}</p>
		{/if}
		{#if !isGuest}
			<label class="mt-2 flex items-center gap-2 text-xs text-slate-500">
				<input type="checkbox" bind:checked={useAi} />
				Gunakan AI untuk merapikan hasil scan (bila tersedia)
			</label>
			<label class="mt-2 flex items-center gap-2 text-xs text-slate-500">
				<span>Kualitas scan</span>
				<select
					class="rounded-lg border border-slate-200 bg-white px-2 py-1 text-xs dark:border-slate-700 dark:bg-slate-900"
					bind:value={scanQuality}
					onchange={() => localStorage.setItem('billsplit.scanQuality', scanQuality)}
				>
					{#each Object.entries(SCAN_QUALITY) as [value, preset] (value)}
						<option {value}>{preset.label}</option>
					{/each}
				</select>
			</label>
			<button
				type="button"
				class="mt-2 text-xs font-semibold text-indigo-600"
				onclick={openPromptSettings}
				aria-expanded={promptOpen}
			>
				{promptOpen ? '▾ Tutup prompt OCR' : '▸ Atur prompt OCR (versi)'}
			</button>
		{/if}

		{#if promptOpen}
			<div class="mt-2 rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-700 dark:bg-slate-900">
				{#if promptLoading}
					<p class="text-sm text-slate-500">{t('loading')}</p>
				{:else if promptSettings}
					<p class="text-xs text-slate-500 dark:text-slate-400">
						Prompt aktif dipakai untuk <strong>Scan Struk</strong> (vision OCR). Setiap simpan membuat versi baru,
						sehingga kamu bisa kembali ke versi lama kapan saja.
					</p>
					<div class="mt-2 flex items-center justify-between gap-2 text-xs">
						<span class="text-slate-500">
							{promptSettings.activeVersion
								? `Aktif: versi ${promptSettings.activeVersion}`
								: 'Aktif: prompt bawaan (belum ada versi)'}
						</span>
						<button type="button" class="font-semibold text-indigo-600" onclick={useDefaultAsDraft}>
							Muat prompt bawaan
						</button>
					</div>
					<textarea
						class="mt-2 min-h-40 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 font-mono text-xs leading-relaxed dark:border-slate-700 dark:bg-slate-950"
						bind:value={promptDraft}
						maxlength={promptSettings.maxChars}
						aria-label="Isi prompt OCR"
					></textarea>
					<div class="mt-1 flex justify-between text-[11px] text-slate-400">
						<span>Placeholder image tidak perlu ditulis; gambar dikirim attachment.</span>
						<span>{promptDraft.length}/{promptSettings.maxChars}</span>
					</div>
					<input
						class="mt-2 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
						placeholder="Catatan perubahan (opsional), mis. tambahkan aturan diskon"
						bind:value={promptNote}
						maxlength="200"
						aria-label="Catatan versi prompt"
					/>
					<div class="mt-2 flex flex-wrap gap-2">
						<button
							type="button"
							class="rounded-xl bg-indigo-600 px-3 py-2 text-xs font-semibold text-white disabled:opacity-50"
							disabled={promptSaving}
							onclick={savePromptVersion}
						>
							{promptSaving ? 'Menyimpan…' : 'Simpan sebagai versi baru & aktifkan'}
						</button>
						{#if promptSettings.versions.length}
							<button
								type="button"
								class="rounded-xl border border-slate-200 px-3 py-2 text-xs font-semibold text-rose-600 dark:border-slate-700"
								onclick={resetPrompt}
							>
								Reset ke bawaan
							</button>
						{/if}
					</div>
					{#if promptError}
						<p class="mt-2 rounded-xl bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:bg-rose-500/10 dark:text-rose-300">{promptError}</p>
					{/if}
					{#if promptNotice}
						<p class="mt-2 rounded-xl bg-emerald-50 px-3 py-2 text-xs text-emerald-700 dark:bg-emerald-500/10 dark:text-emerald-300">{promptNotice}</p>
					{/if}

					<div class="mt-4">
						<p class="mb-1 text-xs font-semibold uppercase tracking-wide text-slate-500">Riwayat versi</p>
						{#if promptSettings.versions.length === 0}
							<p class="text-xs text-slate-400">Belum ada versi tersimpan.</p>
						{:else}
							<ul class="space-y-1.5">
								{#each promptSettings.versions as v (v.id)}
									<li class="rounded-xl border border-slate-200 px-3 py-2 dark:border-slate-700">
										<div class="flex items-center justify-between gap-2">
											<span class="text-xs font-semibold">
												v{v.version}
												{#if v.active}<span class="ml-1 rounded-full bg-emerald-50 px-1.5 text-[10px] text-emerald-700 dark:bg-emerald-500/10 dark:text-emerald-300">aktif</span>{/if}
												<span class="ml-1 font-normal text-slate-400">{new Date(v.createdAt).toLocaleString('id-ID')}</span>
											</span>
											<span class="flex gap-1.5">
												{#if !v.active}
													<button
														type="button"
														class="rounded-lg px-2 py-1 text-[11px] font-semibold text-indigo-600 disabled:opacity-50"
														disabled={promptBusyId === v.id}
														onclick={() => activatePromptVersion(v.id)}
													>
														Aktifkan
													</button>
													<button
														type="button"
														class="rounded-lg px-2 py-1 text-[11px] font-semibold text-rose-600 disabled:opacity-50"
														disabled={promptBusyId === v.id}
														onclick={() => deletePromptVersion(v.id)}
													>
														Hapus
													</button>
												{/if}
											</span>
										</div>
										{#if v.note}<p class="mt-0.5 text-[11px] text-slate-500">{v.note}</p>{/if}
										<details class="mt-1">
											<summary class="cursor-pointer text-[11px] font-medium text-slate-500">Lihat isi prompt</summary>
											<pre class="mt-1 max-h-48 overflow-auto whitespace-pre-wrap rounded-lg bg-slate-50 p-2 font-mono text-[11px] dark:bg-slate-800/60">{v.prompt}</pre>
										</details>
									</li>
								{/each}
							</ul>
						{/if}
					</div>
				{/if}
			</div>
		{/if}
		{#if error}
			<p class="mt-4 rounded-xl bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:bg-rose-900/30 dark:text-rose-300">{error}</p>
		{/if}

		{#if loading}
			<p class="mt-8 text-sm text-slate-500">{t('loading')}</p>
		{:else if bills.length === 0}
			<div class="mt-10 rounded-2xl border border-dashed border-slate-300 p-8 text-center dark:border-slate-700">
				<p class="text-4xl">🧾</p>
				<p class="mt-2 font-semibold">{t('billsplitEmpty')}</p>
				<p class="mt-1 text-sm text-slate-500">Buat bill baru dari struk restoran, lalu bagi per orang.</p>
				<button type="button" class="mt-4 rounded-xl bg-indigo-600 px-4 py-2 text-sm font-semibold text-white" onclick={startNew}>
					Buat sekarang
				</button>
			</div>
		{:else}
			<ul class="mt-6 space-y-2">
				{#each bills as b (b.id)}
					<li class="flex items-center gap-3 rounded-2xl border border-slate-200 bg-white px-4 py-3 dark:border-slate-700 dark:bg-slate-900">
						<button type="button" class="flex-1 text-left" onclick={() => openBill(b)}>
							<span class="block text-sm font-semibold">{b.merchant || 'Tanpa nama'}</span>
							<span class="block text-xs text-slate-500">
								{b.items.length} item · {b.participants.length} orang · kontribusi
							</span>
						</button>
						<button
							type="button"
							class="rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs font-medium text-slate-600 dark:border-slate-700 dark:text-slate-300"
							onclick={() => openResult(b)}
						>
							Hasil
						</button>
						<button
							type="button"
							class="rounded-lg px-2.5 py-1.5 text-xs font-medium text-rose-600"
							onclick={() => removeBill(b)}
						>
							Hapus
						</button>
					</li>
				{/each}
			</ul>
		{/if}
	</div>
	{/if}

	<!-- ============================== EDIT ============================== -->
	{#if screen === 'edit' && editing}
	<div class="mx-auto w-full max-w-2xl px-4 py-6">
		<div class="flex items-center gap-2">
			<button type="button" class="size-9 rounded-full border border-slate-200 text-sm dark:border-slate-700" onclick={() => (screen = 'list')}>‹</button>
			<h2 class="flex-1 text-lg font-bold">{editing.id ? 'Edit Bill' : 'Bill Baru'}</h2>
		</div>

		<div class="mt-4 space-y-3">
			<span class="block text-xs font-semibold uppercase tracking-wide text-slate-500">Nama resto</span>
			<input
				class="w-full rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-sm dark:border-slate-700 dark:bg-slate-900"
				placeholder="Ajwad Resto Kebayoran"
				bind:value={editing.merchant}
			/>

			<div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
				<div>
					<span class="block text-xs font-semibold uppercase tracking-wide text-slate-500">Service %</span>
					<input
						type="number"
						min="0"
						max="100"
						class="w-full rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-sm dark:border-slate-700 dark:bg-slate-900"
						bind:value={editing.fees.servicePct}
					/>
				</div>
				<div>
					<span class="block text-xs font-semibold uppercase tracking-wide text-slate-500">PB %</span>
					<input
						type="number"
						min="0"
						max="100"
						class="w-full rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-sm dark:border-slate-700 dark:bg-slate-900"
						bind:value={editing.fees.taxPct}
					/>
				</div>
				<div>
					<span class="block text-xs font-semibold uppercase tracking-wide text-slate-500">Biaya lain (Rp)</span>
					<input
						type="number"
						min="0"
						class="w-full rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-sm dark:border-slate-700 dark:bg-slate-900"
						placeholder="0"
						bind:value={editing.fees.extraFee}
					/>
				</div>
				<div>
					<span class="block text-xs font-semibold uppercase tracking-wide text-slate-500">Total struk</span>
					<input
						type="number"
						min="0"
						class="w-full rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-sm dark:border-slate-700 dark:bg-slate-900"
						placeholder="opsional"
						bind:value={editing.fees.reportedTotal}
					/>
				</div>
			</div>
			<p class="text-[11px] text-slate-500">
				Total struk (dari foto) hanya pembanding — <strong>total dihitung dari item + service + PB + biaya lain</strong>. Kalau ada item yang belum masuk atau kamu hapus, total ikut turun.
			</p>

			<label class="flex items-start gap-2 text-sm">
				<input type="checkbox" class="mt-0.5" bind:checked={editing.taxIncluded} />
				<span>
					Harga item sudah termasuk service &amp; pajak
					<span class="block text-xs text-slate-500">
						Centang bila harga di struk sudah final (tidak ditambah service/pajak lagi). Kosongkan bila harga item masih sebelum service/pajak.
					</span>
				</span>
			</label>
		</div>

		<div class="mt-4 rounded-2xl border border-slate-200 bg-white px-4 py-3 dark:border-slate-700 dark:bg-slate-900">
			<div class="flex items-center justify-between gap-3">
				<span class="text-xs font-semibold uppercase tracking-wide text-slate-500">Total (perkiraan)</span>
				<span class="text-lg font-bold">{formatRupiah(previewTotal().total)}</span>
			</div>
			<p class="mt-1 text-[11px] text-slate-500">{breakdown(previewTotal())}</p>
			{#if receiptGap() !== null && receiptGap() !== undefined}
				{@const gap = receiptGap() as number}
				<p class="mt-1.5 rounded-lg bg-amber-50 px-2 py-1.5 text-[11px] text-amber-700 dark:bg-amber-500/10 dark:text-amber-300">
					{itemGapText(gap)}
				</p>
			{/if}
		</div>

		<div class="mt-5">
			<div class="flex items-center justify-between">
				<h3 class="text-sm font-bold">{t('invoiceFormItem')}</h3>
				<button
					type="button"
					class="flex items-center gap-1 rounded-lg border border-dashed border-indigo-400 bg-indigo-50 px-2.5 py-1.5 text-xs font-semibold text-indigo-700 transition active:scale-95 dark:border-indigo-500/50 dark:bg-indigo-500/10 dark:text-indigo-300 {pulseButton === 'item' ? 'billsplit-pulse' : ''}"
					onclick={addItem}
				>
					<span class="text-sm leading-none">+</span> Tambah item
				</button>
			</div>
			<div class="mt-2 space-y-2">
				{#each editing.items as it (it.id)}
					<div
						id={it.id}
						class="rounded-2xl border border-slate-200 bg-white p-3 transition dark:border-slate-700 dark:bg-slate-900 {flashRow === it.id ? 'billsplit-flash' : ''}"
					>
						<div class="flex gap-2">
							<input
								class="min-w-0 flex-1 rounded-lg border border-slate-200 px-2.5 py-2 text-sm dark:border-slate-700 dark:bg-slate-800"
								placeholder={t('invoiceFormItemName')}
								bind:value={it.name}
							/>
							<input
								type="number"
								min="1"
								class="w-16 rounded-lg border border-slate-200 px-2 py-2 text-sm dark:border-slate-700 dark:bg-slate-800"
								bind:value={it.qty}
							/>
							<input
								type="number"
								min="0"
								class="w-28 rounded-lg border border-slate-200 px-2 py-2 text-sm dark:border-slate-700 dark:bg-slate-800"
								bind:value={it.unitPrice}
							/>
							<button type="button" class="px-1 text-rose-500" aria-label={t('delete') + ' ' + t('invoiceItem')} onclick={() => removeItem(it.id)}>✕</button>
						</div>
						<div class="mt-2 flex items-center justify-between text-xs text-slate-500">
							<span>{it.qty} × {formatRupiah(it.unitPrice)} = {formatRupiah(it.qty * it.unitPrice)}</span>
							<span>{it.assigned.length ? `${it.assigned.length} orang` : 'belum dibagi'}</span>
						</div>
					</div>
				{/each}
			</div>
		</div>

		<div class="mt-5">
			<div class="flex items-center justify-between">
				<h3 class="text-sm font-bold">{t('arisanParticipants')}</h3>
				<button
					type="button"
					class="flex items-center gap-1 rounded-lg border border-dashed border-indigo-400 bg-indigo-50 px-2.5 py-1.5 text-xs font-semibold text-indigo-700 transition active:scale-95 dark:border-indigo-500/50 dark:bg-indigo-500/10 dark:text-indigo-300 {pulseButton === 'peserta' ? 'billsplit-pulse' : ''}"
					onclick={addParticipant}
				>
					<span class="text-sm leading-none">+</span> Tambah peserta
				</button>
			</div>
			<div class="mt-2 space-y-2">
				{#each editing.participants as p (p.id)}
					<div
						id={p.id}
						class="flex items-center gap-2 rounded-xl px-1 py-1 transition {flashRow === p.id ? 'billsplit-flash' : ''}"
					>
						<span class="size-8 shrink-0 rounded-full text-center text-xs font-bold leading-8 text-white" style="background:{p.color ?? '#64748b'}">
							{initials(p.name) || '?'}
						</span>
						<input
							class="min-w-0 flex-1 rounded-lg border border-slate-200 px-2.5 py-2 text-sm dark:border-slate-700 dark:bg-slate-800"
							placeholder={t('arisanParticipantPlaceholder')}
							bind:value={p.name}
						/>
						<button
							type="button"
							class="rounded-lg px-2 py-1 text-xs font-semibold {p.isPayer ? 'bg-emerald-100 text-emerald-700' : 'text-slate-500'}"
							onclick={() => setPayer(p.id)}
						>
							{p.isPayer ? 'yang bayar' : 'jadikan bayar'}
						</button>
						<button type="button" class="px-1 text-rose-500" aria-label={t('delete') + ' ' + t('arisanParticipants')} onclick={() => removeParticipant(p.id)}>✕</button>
					</div>
				{/each}
			</div>
		</div>

		{#if error}
			<p class="mt-4 rounded-xl bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:bg-rose-900/30 dark:text-rose-300">{error}</p>
		{/if}

		<div class="mt-6 flex flex-col gap-2 sm:flex-row">
			<button type="button" class="flex-1 rounded-xl border border-slate-200 py-3 text-sm font-semibold" onclick={() => (screen = 'list')}>{t('cancel')}</button>
			<button type="button" class="flex-1 rounded-xl border border-indigo-200 py-3 text-sm font-semibold text-indigo-700 dark:border-indigo-500/40 dark:text-indigo-300" disabled={saving} onclick={save}>
				{saving ? 'Menyimpan…' : 'Simpan'}
			</button>
			<button type="button" class="flex-1 rounded-xl bg-indigo-600 py-3 text-sm font-semibold text-white" onclick={goAssign}>
				Bagi item ke peserta →
			</button>
		</div>
	</div>
	{/if}

	<!-- ============================== ASSIGN ============================== -->
	{#if screen === 'assign' && editing}
	<div class="mx-auto w-full max-w-2xl px-4 py-6">
		<div class="flex items-center gap-2">
			<button type="button" class="size-9 rounded-full border border-slate-200 text-sm dark:border-slate-700" onclick={() => (screen = 'edit')}>‹</button>
			<div class="flex-1">
				<h2 class="text-lg font-bold">{t('billsplitSplitItems')}</h2>
				<p class="text-xs text-slate-500">
					{editing.merchant || 'Bill'} · ketuk nama peserta untuk menugaskan item. Item yang dipilih &gt;1 orang dibagi rata.
				</p>
			</div>
		</div>

		{#if editing.participants.length === 0}
			<div class="mt-4 rounded-2xl border border-dashed border-slate-300 p-4 text-sm text-slate-500 dark:border-slate-700">
				Tambahkan peserta dulu di tab sebelumnya.
				<button type="button" class="ml-1 font-semibold text-indigo-600 underline" onclick={() => (screen = 'edit')}>{t('invoiceFormBack')}</button>
			</div>
		{:else}
			<div class="mt-4 flex flex-wrap gap-2">
				{#each editing.participants as p (p.id)}
					<span class="inline-flex items-center gap-1 rounded-full px-2 py-1 text-xs font-semibold text-white" style="background:{p.color ?? '#64748b'}">
						{initials(p.name) || '?'} {p.name || 'Tanpa nama'}
						<span class="font-normal opacity-80">· {formatRupiah(subtotalOf(p.id))}</span>
					</span>
				{/each}
			</div>

			<div class="mt-4 space-y-3">
				{#each editing.items as it (it.id)}
					<div class="rounded-2xl border border-slate-200 bg-white p-3 dark:border-slate-700 dark:bg-slate-900">
						<div class="flex items-start justify-between gap-2">
							<div class="min-w-0">
								<p class="text-sm font-semibold">{it.name || 'Tanpa nama item'}</p>
								<p class="text-xs text-slate-500">{it.qty} × {formatRupiah(it.unitPrice)} = {formatRupiah(it.qty * it.unitPrice)}</p>
							</div>
							<div class="flex shrink-0 gap-1">
								<button type="button" class="rounded-lg border border-slate-200 px-2 py-1 text-[11px] font-semibold dark:border-slate-700" onclick={() => assignAll(it)}>
									Semua
								</button>
								{#if it.assigned.length}
									<button type="button" class="rounded-lg px-2 py-1 text-[11px] font-semibold text-slate-500" onclick={() => clearAssign(it)}>
										Kosongkan
									</button>
								{/if}
							</div>
						</div>
						<div class="mt-2 flex flex-wrap gap-1.5">
							{#each editing.participants as p (p.id)}
								{@const on = it.assigned.includes(p.id)}
								<button
									type="button"
									aria-pressed={on}
									aria-label={`${on ? 'Lepas' : 'Tugaskan'} ${p.name || 'peserta'} dari ${it.name || 'item'}`}
									class="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-semibold transition {on
										? 'border-transparent text-white'
										: 'border-slate-200 text-slate-600 hover:border-slate-400 dark:border-slate-700 dark:text-slate-300'}"
									style={on ? `background:${p.color ?? '#64748b'}` : ''}
									onclick={() => toggleAssign(it, p.id)}
								>
									<span class="size-1.5 rounded-full" style="background:{on ? '#fff' : (p.color ?? '#64748b')}"></span>
									{p.name || 'Tanpa nama'}
								</button>
							{/each}
						</div>
						{#if it.assigned.length === 0}
							<p class="mt-1.5 text-[11px] text-amber-600 dark:text-amber-300">Belum ditugaskan — tidak dihitung ke siapa pun.</p>
						{:else if it.assigned.length > 1}
							<p class="mt-1.5 text-[11px] text-slate-500">{formatRupiah(Math.round((it.qty * it.unitPrice) / it.assigned.length))} per orang</p>
						{/if}
					</div>
				{/each}
			</div>

			{#if unassignedCount() > 0}
				<p class="mt-4 rounded-xl bg-amber-50 px-3 py-2 text-xs text-amber-700 dark:bg-amber-500/10 dark:text-amber-300">
					{unassignedCount()} item belum ditugaskan. Tetap bisa disimpan; item itu tidak masuk perhitungan siapa pun.
				</p>
			{/if}

			<div class="mt-4 rounded-2xl border border-slate-200 p-3 dark:border-slate-800">
				<p class="text-xs font-semibold uppercase tracking-wide text-slate-500">Yang bayar duluan</p>
				<p class="mb-2 text-[11px] text-slate-500">Selisih pembulatan (biasanya Rp 1) ditanggung orang ini.</p>
				<div class="flex flex-wrap gap-1.5">
					{#each editing.participants as p (p.id)}
						<button
							type="button"
							class="rounded-full border px-2.5 py-1 text-xs font-semibold {p.isPayer
								? 'border-emerald-500 bg-emerald-50 text-emerald-700 dark:bg-emerald-500/10 dark:text-emerald-300'
								: 'border-slate-200 text-slate-600 dark:border-slate-700 dark:text-slate-300'}"
							onclick={() => setPayer(p.id)}
						>
							{p.name || 'Tanpa nama'}{p.isPayer ? ' · bayar' : ''}
						</button>
					{/each}
				</div>
			</div>

			<div class="mt-6 flex flex-col gap-2 sm:flex-row">
				<button type="button" class="flex-1 rounded-xl border border-slate-200 py-3 text-sm font-semibold" onclick={() => (screen = 'edit')}>← Kembali</button>
				<button type="button" class="flex-1 rounded-xl bg-indigo-600 py-3 text-sm font-semibold text-white" disabled={saving} onclick={save}>
					{saving ? 'Menyimpan…' : 'Simpan & Lihat Hasil →'}
				</button>
			</div>
		{/if}
	</div>
	{/if}

	<!-- ============================== RESULT ============================== -->
	{#if screen === 'result' && editing && split}
	<div class="mx-auto w-full max-w-2xl px-4 py-6">
		<div class="flex items-center gap-2">
			<button type="button" class="size-9 rounded-full border border-slate-200 text-sm dark:border-slate-700" onclick={() => (screen = 'edit')}>‹</button>
			<div class="flex-1">
				<h2 class="text-lg font-bold">{editing.merchant}</h2>
				<p class="text-xs text-slate-500">
					{breakdown(split)}
				</p>
			</div>
		</div>

		<div class="mt-4 rounded-2xl bg-slate-900 px-4 py-3 text-white dark:bg-slate-800">
			<div class="flex items-center justify-between">
				<span class="text-sm text-slate-300">TOTAL <span class="text-[11px] font-normal text-slate-400">item + service + PB{editing.taxIncluded ? '' : ' + biaya lain'}</span></span>
				<span class="text-xl font-bold">{formatRupiah(split.total)}</span>
			</div>
			{#if editing.fees.reportedTotal !== null && editing.fees.reportedTotal !== undefined && editing.fees.reportedTotal !== split.total}
				<p class="mt-1 text-[11px] text-amber-300">
					Total struk tertulis {formatRupiah(editing.fees.reportedTotal)} — {itemGapText(split.total - editing.fees.reportedTotal)}
				</p>
			{/if}
			{#if split.unassigned.length}
				<button type="button" class="mt-1 text-xs text-amber-300 underline" onclick={goAssign}>
					{split.unassigned.length} item belum ditugaskan — bagi sekarang
				</button>
			{/if}
		</div>

		<div class="mt-4 space-y-3">
			{#each editing.participants as p (p.id)}
				<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-700 dark:bg-slate-900">
					<div class="flex items-center gap-3">
						<span class="size-10 shrink-0 rounded-full text-center text-sm font-bold leading-10 text-white" style="background:{p.color ?? '#64748b'}">
							{initials(p.name) || '?'}
						</span>
						<div class="min-w-0 flex-1">
							<p class="text-sm font-semibold">
								{p.name || 'Tanpa nama'}
								{#if p.isPayer}<span class="text-xs font-normal text-slate-500"> · yang bayar</span>{/if}
							</p>
							<p class="text-xs text-slate-500">{itemsOf(p.id).map((i) => `${i.qty}× ${i.name}`).join(', ') || '—'}</p>
						</div>
						<p class="shrink-0 text-sm font-bold">{formatRupiah(shareOf(p.id))}</p>
					</div>
					<div class="mt-3 flex gap-2">
						<a
							href={waLink(p)}
							target="_blank"
							rel="noreferrer"
							class="flex-1 rounded-lg bg-emerald-600 py-2 text-center text-xs font-semibold text-white"
						>
							Bagikan WA
						</a>
						<button type="button" class="flex-1 rounded-lg border border-slate-200 py-2 text-xs font-semibold" onclick={() => (p.paid = !p.paid)}>
							{p.paid ? '✓ Lunas' : 'Tandai lunas'}
						</button>
					</div>
				</div>
			{/each}
		</div>


		<div class="mt-5 rounded-2xl border border-dashed border-slate-300 p-4 dark:border-slate-700">
			<div class="flex items-center justify-between gap-2">
				<div>
					<p class="text-sm font-semibold">Bagikan ke tamu</p>
					<p class="text-xs text-slate-500">Teman bisa lihat bagiannya tanpa install/akun.</p>
				</div>
				<button type="button" class="rounded-xl bg-slate-900 px-3 py-2 text-xs font-semibold text-white dark:bg-slate-100 dark:text-slate-900" onclick={shareLink}>
					Buat link
				</button>
			</div>
			{#if shareToken}
				<div class="mt-3 flex items-center gap-2 rounded-xl bg-slate-100 px-3 py-2 text-xs dark:bg-slate-800">
					<code class="min-w-0 flex-1 truncate">/bagi/{shareToken}</code>
					<button type="button" class="rounded-lg border border-slate-300 px-2 py-1 font-semibold dark:border-slate-600" onclick={copyShareLink}>Copy</button>
				</div>
			{/if}
			{#if shareError}
				<p class="mt-2 text-xs text-slate-500">{shareError}</p>
			{/if}
		</div>

		<div class="mt-6 flex flex-col gap-2 sm:flex-row">
			<button type="button" class="flex-1 rounded-xl border border-slate-200 py-3 text-sm font-semibold" onclick={() => (screen = 'edit')}>← Ubah</button>
			<button type="button" class="flex-1 rounded-xl border border-indigo-200 py-3 text-sm font-semibold text-indigo-700 dark:border-indigo-500/40 dark:text-indigo-300" onclick={goAssign}>Bagi item</button>
			<button type="button" class="flex-1 rounded-xl bg-indigo-600 py-3 text-sm font-semibold text-white" onclick={() => (screen = 'list')}>Selesai</button>
		</div>
	</div>
	{/if}
	<AppFooter version={page.data.version} />
</div>
