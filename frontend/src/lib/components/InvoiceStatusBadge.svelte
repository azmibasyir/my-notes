<script lang="ts">
	import { STATUS_CLASSES, STATUS_LABELS } from '#lib/invoice';
	import type { InvoiceStatus } from '#lib/types';

	let { status }: { status: InvoiceStatus } = $props();
</script>

<span
	class="inline-flex items-center gap-1 whitespace-nowrap rounded-full px-2.5 py-0.5 text-xs font-semibold {STATUS_CLASSES[
		status
	] ?? ''}"
>
	{STATUS_LABELS[status] ?? status}
</span>
