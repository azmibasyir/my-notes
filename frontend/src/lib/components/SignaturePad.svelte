<script lang="ts">
	/**
	 * Signature capture: draw with mouse/touch on a canvas or upload a picture.
	 * Emits the result as a PNG/JPEG data URL through `onsave`.
	 */
	let {
		initial = '',
		busy = false,
		onsave,
		oncancel
	}: {
		initial?: string;
		busy?: boolean;
		onsave: (dataUrl: string) => void | Promise<void>;
		oncancel?: () => void;
	} = $props();

	let canvas: HTMLCanvasElement | undefined = $state();
	let hasInk = $state(false);
	let preview = $state('');
	let mode = $state<'draw' | 'upload'>('draw');
	$effect(() => {
		if (initial && !hasInk) preview = initial;
	});
	let uploadError = $state('');
	let drawing = $state(false);

	const WIDTH = 640;
	const HEIGHT = 240;

	function resetCanvas() {
		const c = canvas;
		if (!c) return;
		const ctx = c.getContext('2d');
		if (!ctx) return;
		ctx.clearRect(0, 0, c.width, c.height);
		hasInk = false;
		preview = '';
	}

	function pointFrom(event: PointerEvent) {
		const c = canvas;
		if (!c) return { x: 0, y: 0 };
		const rect = c.getBoundingClientRect();
		return {
			x: ((event.clientX - rect.left) / rect.width) * c.width,
			y: ((event.clientY - rect.top) / rect.height) * c.height
		};
	}

	function startDraw(event: PointerEvent) {
		if (mode !== 'draw') return;
		const c = canvas;
		if (!c) return;
		event.preventDefault();
		c.setPointerCapture(event.pointerId);
		const ctx = c.getContext('2d');
		if (!ctx) return;
		drawing = true;
		const p = pointFrom(event);
		ctx.beginPath();
		ctx.strokeStyle = '#0f172a';
		ctx.lineWidth = 3;
		ctx.lineCap = 'round';
		ctx.lineJoin = 'round';
		ctx.moveTo(p.x, p.y);
		hasInk = true;
	}

	function moveDraw(event: PointerEvent) {
		if (!drawing) return;
		const c = canvas;
		const ctx = c?.getContext('2d');
		if (!c || !ctx) return;
		event.preventDefault();
		const p = pointFrom(event);
		ctx.lineTo(p.x, p.y);
		ctx.stroke();
	}

	function endDraw(event: PointerEvent) {
		if (!drawing) return;
		drawing = false;
		canvas?.releasePointerCapture?.(event.pointerId);
	}

	function exportCanvas(): string {
		const c = canvas;
		if (!c) return '';
		// white background so the signature is visible on the printed invoice
		const out = document.createElement('canvas');
		out.width = c.width;
		out.height = c.height;
		const ctx = out.getContext('2d');
		if (!ctx) return '';
		ctx.fillStyle = '#ffffff';
		ctx.fillRect(0, 0, out.width, out.height);
		ctx.drawImage(c, 0, 0);
		return out.toDataURL('image/png');
	}

	function clear() {
		resetCanvas();
		uploadError = '';
	}

	async function onFile(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (!file) return;
		uploadError = '';
		if (!file.type.startsWith('image/')) {
			uploadError = 'File harus berupa gambar.';
			return;
		}
		try {
			const img = await loadImage(file);
			const maxW = 640;
			const scale = Math.min(1, maxW / Math.max(img.naturalWidth, img.naturalHeight));
			const w = Math.max(1, Math.round(img.naturalWidth * scale));
			const h = Math.max(1, Math.round(img.naturalHeight * scale));
			const c = document.createElement('canvas');
			c.width = w;
			c.height = h;
			const ctx = c.getContext('2d');
			if (!ctx) return;
			// Keep transparency for PNG signatures; white behind JPEG.
			ctx.drawImage(img, 0, 0, w, h);
			preview = c.toDataURL('image/png');
			hasInk = true;
		} catch {
			uploadError = 'Gagal membaca gambar.';
		}
	}

	function loadImage(file: File): Promise<HTMLImageElement> {
		return new Promise((resolve, reject) => {
			const url = URL.createObjectURL(file);
			const img = new Image();
			img.onload = () => {
				URL.revokeObjectURL(url);
				resolve(img);
			};
			img.onerror = () => {
				URL.revokeObjectURL(url);
				reject(new Error('bad image'));
			};
			img.src = url;
		});
	}

	async function save() {
		if (mode === 'draw') {
			if (!hasInk) return;
			await onsave(exportCanvas());
		} else if (preview) {
			await onsave(preview);
		}
	}
</script>

<div class="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
	<div class="mb-3 flex flex-wrap items-center justify-between gap-2">
		<h3 class="text-sm font-semibold">Tanda tangan</h3>
		<div class="flex gap-1 rounded-lg bg-slate-100 p-1 text-xs dark:bg-slate-800">
			<button
				type="button"
				class="rounded-md px-2 py-1 font-medium {mode === 'draw' ? 'bg-white shadow dark:bg-slate-700' : 'text-slate-500'}"
				onclick={() => (mode = 'draw')}
			>
				Gambar langsung
			</button>
			<button
				type="button"
				class="rounded-md px-2 py-1 font-medium {mode === 'upload' ? 'bg-white shadow dark:bg-slate-700' : 'text-slate-500'}"
				onclick={() => (mode = 'upload')}
			>
				Upload gambar
			</button>
		</div>
	</div>

	{#if preview}
		<img src={preview} alt="Pratinjau tanda tangan" class="mb-2 h-24 w-auto rounded-lg border border-slate-200 bg-white" />
	{/if}

	{#if mode === 'draw'}
		<canvas
			bind:this={canvas}
			width={WIDTH}
			height={HEIGHT}
			class="h-40 w-full touch-none cursor-crosshair rounded-xl border border-dashed border-slate-300 bg-white"
			onpointerdown={startDraw}
			onpointermove={moveDraw}
			onpointerup={endDraw}
			onpointercancel={endDraw}
			aria-label="Area tanda tangan"
		></canvas>
		<p class="mt-1 text-[11px] text-slate-500">Gambar tanda tangan dengan mouse atau jari di layar.</p>
	{:else}
		<input
			type="file"
			accept="image/*"
			class="block w-full text-sm"
			onchange={onFile}
		/>
		{#if uploadError}
			<p class="mt-1 text-xs text-rose-600" role="alert">{uploadError}</p>
		{/if}
		<p class="mt-1 text-[11px] text-slate-500">PNG dengan transparan paling rapi untuk cetak.</p>
	{/if}

	<div class="mt-3 flex flex-wrap gap-2">
		<button
			type="button"
			disabled={busy || !hasInk}
			onclick={() => void save()}
			class="rounded-xl bg-gradient-to-r from-indigo-500 to-violet-500 px-4 py-2 text-sm font-semibold text-white disabled:opacity-60"
		>
			{busy ? 'Menyimpan…' : 'Simpan tanda tangan'}
		</button>
		<button
			type="button"
			onclick={clear}
			class="rounded-xl border border-slate-200 px-3 py-2 text-sm font-medium text-slate-600 dark:border-slate-700 dark:text-slate-300"
		>
			Hapus coretan
		</button>
		{#if oncancel}
			<button
				type="button"
				onclick={oncancel}
				class="rounded-xl px-3 py-2 text-sm font-medium text-slate-500"
			>
				Batal
			</button>
		{/if}
	</div>
</div>
