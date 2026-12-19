<script lang="ts">
	import { imageSrc } from '#lib/tracks.ts';

	let {
		src,
		alt = '',
		seed = '',
		size = 320,
		wide = false,
		corner = 10,
		class: className = '',
		eager = false
	}: {
		src?: string | null;
		alt?: string;
		/** Teks untuk pola pengganti saat sampul tidak ada (biasanya judul). */
		seed?: string;
		/** Lebar tampilan dalam piksel, untuk memilih ukuran gambar. */
		size?: number;
		/** Gambar video 16:9, bukan sampul persegi. */
		wide?: boolean;
		/** Ukuran potongan sudut dalam piksel; 0 untuk sudut biasa. */
		corner?: number;
		class?: string;
		eager?: boolean;
	} = $props();

	const pixels = $derived(Math.round(size * Math.min(2, globalThis.devicePixelRatio || 1)));
	const first = $derived(imageSrc(src, pixels, wide ? Math.round((pixels * 9) / 16) : pixels));
	let replacement = $state<string | null>(null);
	let failed = $state(false);
	const resolved = $derived(replacement ?? first);
	$effect(() => {
		void first;
		failed = false;
		replacement = null;
	});

	/** Video lama tidak punya gambar besar; YouTube membalasnya dengan gambar abu-abu selebar 120 piksel. */
	function checkSize(event: Event) {
		const image = event.currentTarget as HTMLImageElement;
		if (image.naturalWidth <= 120 && first?.includes('/hq720.')) replacement = first.replace('/hq720.', '/mqdefault.');
	}

	function hash(text: string): number {
		let h = 2166136261;
		for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
		return h >>> 0;
	}

	// Pengganti yang jelas terlihat sebagai pengganti: gelombang frekuensi dari judul dan huruf awal.
	const placeholder = $derived.by(() => {
		let h = hash(seed || 'nada');
		const points: string[] = [];
		for (let i = 0; i <= 16; i++) {
			h = Math.imul(h ^ (h >>> 15), 2246822507) >>> 0;
			const amp = 8 + (h % 26);
			points.push(`${i * 6.25},${50 + (i % 2 === 0 ? -amp : amp)}`);
		}
		const initial = (seed.trim()[0] ?? 'N').toUpperCase();
		return { points: points.join(' '), initial };
	});
</script>

<div
	class="relative overflow-hidden bg-surface-2 {wide ? 'aspect-video' : 'aspect-square'} {className}"
	style={corner
		? `clip-path: polygon(${corner}px 0, 100% 0, 100% calc(100% - ${corner}px), calc(100% - ${corner}px) 100%, 0 100%, 0 ${corner}px)`
		: undefined}
>
	{#if resolved && !failed}
		<img
			src={resolved}
			{alt}
			width={size}
			height={wide ? Math.round((size * 9) / 16) : size}
			loading={eager ? 'eager' : 'lazy'}
			fetchpriority={eager ? 'high' : undefined}
			decoding="async"
			referrerpolicy="no-referrer"
			class="h-full w-full object-cover"
			onload={checkSize}
			onerror={() => (failed = true)}
		/>
	{:else}
		<svg
			viewBox="0 0 100 100"
			preserveAspectRatio="xMidYMid slice"
			class="h-full w-full"
			role={alt ? 'img' : undefined}
			aria-label={alt || undefined}
			aria-hidden={alt ? undefined : 'true'}
		>
			<polyline points={placeholder.points} fill="none" stroke="var(--line-strong)" stroke-width="1.5" stroke-linejoin="miter" />
			<!-- Garis tepi sewarna latar memotong gelombang di belakang huruf agar tetap terbaca. -->
			<text
				x="50"
				y="61"
				text-anchor="middle"
				font-family="Chakra Petch, sans-serif"
				font-weight="600"
				font-size="32"
				fill="var(--dim)"
				stroke="var(--surface-2)"
				stroke-width="14"
				paint-order="stroke"
			>
				{placeholder.initial}
			</text>
		</svg>
	{/if}
</div>
