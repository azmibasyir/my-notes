<script lang="ts">
	type DuckVariant = 'rubber' | 'cartoon' | 'flat' | 'glossy';

	let {
		body = '#facc15',
		accent = '#eab308',
		accessory = 'goggles',
		variant = 'rubber',
		width = 40
	}: {
		body?: string;
		accent?: string;
		accessory?: string;
		variant?: DuckVariant;
		width?: number;
	} = $props();

	const uid = $props.id();

	const outlined = $derived(variant === 'cartoon');
	const glossy = $derived(variant === 'glossy');
	const rubber = $derived(variant === 'rubber');
</script>

<svg
	viewBox="0 0 72 56"
	width={width}
	height={Math.round((width * 56) / 72)}
	aria-hidden="true"
>
	<defs>
		{#if glossy || rubber}
			<radialGradient id="{uid}-shine" cx="0.34" cy="0.2" r="0.9">
				<stop
					offset="0"
					stop-color="#ffffff"
					stop-opacity={glossy ? 0.78 : 0.32}
				/>
				<stop
					offset="0.5"
					stop-color="#ffffff"
					stop-opacity={glossy ? 0.18 : 0.08}
				/>
				<stop offset="1" stop-color="#ffffff" stop-opacity="0" />
			</radialGradient>
		{/if}
		{#if glossy}
			<linearGradient id="{uid}-depth" x1="0" y1="0" x2="0" y2="1">
				<stop offset="0.5" stop-color="#000000" stop-opacity="0" />
				<stop offset="1" stop-color="#000000" stop-opacity="0.3" />
			</linearGradient>
		{/if}
	</defs>

	<!-- Water ring around the body -->
	<ellipse cx="36" cy="47" rx="24" ry="5.5" fill="#ffffff" opacity="0.28" />
	<ellipse cx="36" cy="46" rx="16" ry="3.5" fill="#ffffff" opacity="0.3" />

	<g
		stroke={outlined ? '#0f172a' : 'none'}
		stroke-width={outlined ? 1 : 0}
		stroke-linejoin="round"
		stroke-linecap="round"
	>
		<!-- Tail -->
		<path d="M15 33 L2 24 L8 38 Z" fill={accent} />

		<!-- Body -->
		<ellipse cx="34" cy="38" rx="21" ry="12.5" fill={body} />
		{#if glossy || rubber}
			<ellipse cx="34" cy="38" rx="21" ry="12.5" fill="url(#{uid}-shine)" />
		{/if}
		{#if glossy}
			<ellipse cx="34" cy="38" rx="21" ry="12.5" fill="url(#{uid}-depth)" />
		{:else if rubber}
			<ellipse
				cx="27"
				cy="33"
				rx="11"
				ry="4.6"
				fill="#ffffff"
				opacity="0.16"
				transform="rotate(-14 27 33)"
			/>
		{/if}

		<!-- Wing -->
		<ellipse cx="31" cy="38" rx="10" ry="6.5" fill={accent} transform="rotate(-10 31 38)" />
		{#if glossy}
			<ellipse
				cx="31"
				cy="38"
				rx="10"
				ry="6.5"
				fill="#ffffff"
				opacity="0.24"
				transform="rotate(-10 31 38)"
			/>
		{/if}
		<path
			d="M24 36 Q30 33 37 36"
			stroke="#ffffff"
			stroke-opacity={glossy ? 0.55 : 0.35}
			stroke-width="1.5"
			fill="none"
			stroke-linecap="round"
		/>

		<!-- Neck + head -->
		<path d="M45 35 Q47 27 51 22 L60 26 Q56 34 54 39 Z" fill={body} />
		<circle cx="52" cy="20" r="11" fill={body} />
		{#if glossy || rubber}
			<circle cx="52" cy="20" r="11" fill="url(#{uid}-shine)" />
		{/if}
		{#if glossy}
			<circle cx="52" cy="20" r="11" fill="url(#{uid}-depth)" />
		{:else if rubber}
			<circle cx="49.5" cy="16.5" r="6.5" fill="#ffffff" opacity="0.14" />
		{/if}

		<!-- Beak -->
		<path
			d="M61 19 Q72 20.5 63 27 Q59 26 58.5 22 Z"
			fill="#fb923c"
			stroke={outlined ? '#0f172a' : '#ea580c'}
			stroke-width={outlined ? 1 : 0.8}
			stroke-linejoin="round"
		/>
		<line
			x1="61"
			y1="22"
			x2="68"
			y2="23"
			stroke={outlined ? '#0f172a' : '#ea580c'}
			stroke-width="0.9"
			opacity="0.6"
		/>
		{#if glossy}
			<path
				d="M62 20.4 Q66 20.8 68 21.8"
				stroke="#ffffff"
				stroke-width="0.7"
				stroke-linecap="round"
				opacity="0.7"
				fill="none"
			/>
		{/if}

		<!-- Eye -->
		{#if outlined}
			<circle cx="55" cy="17" r="2.6" fill="#ffffff" stroke="#0f172a" stroke-width="0.7" />
			<circle cx="55.8" cy="17.2" r="1.25" fill="#0f172a" />
			<circle cx="56.3" cy="16.6" r="0.4" fill="#ffffff" />
		{:else}
			<circle cx="55" cy="17" r="2.2" fill="#0f172a" />
			<circle cx="55.8" cy="16.3" r="0.75" fill="#ffffff" />
		{/if}

		{#if accessory === 'goggles'}
			<path d="M41 16.5 H63" stroke="#0ea5e9" stroke-width="2.4" opacity="0.85" />
			<circle cx="49.5" cy="17.5" r="4" fill="#e0f2fe" stroke="#0284c7" stroke-width="2" />
			<circle cx="58.5" cy="18" r="3.4" fill="#e0f2fe" stroke="#0284c7" stroke-width="2" />
			<path d="M47.5 16 L49.5 15" stroke="#ffffff" stroke-width="1.2" />
		{:else if accessory === 'cap'}
			<path
				d="M41.5 15 A10.5 8 0 0 1 62.5 15 L62.5 16.5 L41.5 16.5 Z"
				fill="#1e293b"
				stroke="#0f172a"
				stroke-opacity="0.45"
				stroke-width="0.8"
			/>
			<path
				d="M61.5 15.5 Q72 17 70.5 21.5 L59 18.5 Z"
				fill={accent}
				stroke="#0f172a"
				stroke-opacity="0.3"
				stroke-width="0.8"
			/>
			<circle cx="52" cy="8.6" r="1.5" fill="#ffffff" opacity="0.8" />
		{:else if accessory === 'sunglasses'}
			<path d="M41 16.5 H63" stroke="#0f172a" stroke-width="2" />
			<rect x="46" y="14.5" width="7.5" height="5.5" rx="2.5" fill="#0f172a" />
			<rect x="55.5" y="14.5" width="7" height="5.5" rx="2.5" fill="#0f172a" />
			<path d="M48 15.6 L50 15" stroke="#ffffff" stroke-width="1" opacity="0.7" />
		{:else if accessory === 'flower'}
			{#each [0, 72, 144, 216, 288] as angle}
				<circle
					cx={44 + 4 * Math.cos((angle * Math.PI) / 180)}
					cy={11 + 4 * Math.sin((angle * Math.PI) / 180)}
					r="2.9"
					fill="#fb7185"
					stroke="#ffffff"
					stroke-opacity="0.35"
					stroke-width="0.6"
				/>
			{/each}
			<circle cx="44" cy="11" r="2.1" fill="#fde047" />
		{:else if accessory === 'bowtie'}
			<path d="M50 29 L44 25 V33 Z" fill="#0f172a" />
			<path d="M50 29 L56 25 V33 Z" fill="#0f172a" />
			<circle cx="50" cy="29" r="1.6" fill="#f8fafc" stroke="#0f172a" stroke-width="0.6" />
		{:else if accessory === 'crown'}
			<path
				d="M42 11 L45 5 L48.5 9 L51.5 3 L54.5 9 L58 5 L60 11 Z"
				fill="#fbbf24"
				stroke="#d97706"
				stroke-width="0.8"
				stroke-linejoin="round"
			/>
			<circle cx="51.5" cy="7.5" r="1.1" fill="#f472b6" />
		{:else if accessory === 'bandana'}
			<path d="M44 27 Q52 32 60 27 L58 32 Q52 36 46 32 Z" fill="#0f172a" />
			<path d="M45 30 L40 34 L43 35 L46 32 Z" fill="#0f172a" />
			<path
				d="M46 29 Q52 33 58 29"
				stroke="#ffffff"
				stroke-opacity="0.3"
				stroke-width="0.9"
				fill="none"
			/>
		{/if}
	</g>
</svg>
