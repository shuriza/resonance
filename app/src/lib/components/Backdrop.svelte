<script lang="ts" module>
	/** `utama`: karakter tampil jelas, teks di sisi kiri (beranda, Sedang diputar).
	 * `redup`: halaman berisi daftar, gambar hanya menjadi suasana. */
	export type BackdropMode = 'utama' | 'redup';
</script>

<script lang="ts">
	import { fade } from 'svelte/transition';
	import { ms } from '#lib/motion.ts';
	import type { CharacterScene } from '#lib/stores/characters.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';

	let {
		scene,
		mode = 'redup',
		dim = 0,
		preview = false
	}: { scene: CharacterScene | null; mode?: BackdropMode; dim?: number; preview?: boolean } = $props();

	const animated = $derived(mode === 'utama' && settings.sceneMotion);

	// Gambar bergeser beberapa piksel mengikuti kursor, seperti layar karakter di game.
	let shift = $state({ x: 0, y: 0 });
	$effect(() => {
		if (!animated || preview) return;
		if (!matchMedia('(hover: hover) and (prefers-reduced-motion: no-preference)').matches) return;
		const move = (event: PointerEvent) => {
			shift = { x: (0.5 - event.clientX / innerWidth) * 14, y: (0.5 - event.clientY / innerHeight) * 8 };
		};
		window.addEventListener('pointermove', move, { passive: true });
		return () => window.removeEventListener('pointermove', move);
	});
</script>

{#if scene}
	<div
		class="latar {mode}"
		class:preview
		class:portrait={scene.ratio < 1}
		aria-hidden="true"
		style="--fx: {scene.focus.x}; --fy: {scene.focus.y}; --rasio: {scene.ratio}; --redup: {dim}; --gx: {animated
			? shift.x
			: 0}px; --gy: {animated ? shift.y : 0}px"
	>
		{#key scene.image}
			<div class="lapis" class:animated in:fade={{ duration: animated ? ms(260) : 0 }}>
				<img class="ambien" src={scene.thumb} alt="" width="480" height={Math.round(480 / scene.ratio)} />
				<img
					class="gambar"
					src={scene.image}
					alt=""
					width="1600"
					height={Math.round(1600 / scene.ratio)}
					decoding="async"
					fetchpriority={mode === 'utama' && !preview ? 'high' : undefined}
				/>
			</div>
		{/key}
		<div class="tirai"></div>
		<div class="peredup"></div>
	</div>
{/if}

<style>
	.latar,
	.lapis,
	.tirai,
	.peredup {
		position: absolute;
		inset: 0;
	}
	.latar {
		z-index: -1;
		overflow: hidden;
		pointer-events: none;
		container-type: size;
		background: var(--bg);
	}
	img {
		position: absolute;
		max-width: none;
	}
	/* Versi kecil yang dikaburkan mengisi sisi yang tidak tertutup gambar utama. */
	.ambien {
		inset: -12%;
		width: 124%;
		height: 124%;
		object-fit: cover;
		filter: blur(44px) saturate(1.1);
		opacity: 0.6;
	}

	/* Ukuran dan letak dihitung dari titik fokus: di ponsel wajah ada di tengah paruh atas, di layar
	   lebar di sepertiga kanan. `max` dan `clamp` menjaga tepi gambar tidak masuk ke layar. */
	.gambar {
		--w: max(64cqh * var(--rasio), 104cqw);
		--h: calc(var(--w) / var(--rasio));
		width: var(--w);
		height: var(--h);
		left: clamp(102cqw - var(--w), 50cqw - var(--fx) * var(--w), -2cqw);
		top: min(26cqh - var(--fy) * var(--h), 0px);
		mask-image: linear-gradient(to bottom, #000 70%, transparent);
		transform: translate3d(var(--gx), var(--gy), 0);
		transition: transform 420ms cubic-bezier(0.2, 0.7, 0.2, 1);
	}
	.tirai {
		background: linear-gradient(
			to bottom,
			color-mix(in srgb, var(--bg) 72%, transparent) 0%,
			color-mix(in srgb, var(--bg) 72%, transparent) 8%,
			color-mix(in srgb, var(--bg) 12%, transparent) 16%,
			color-mix(in srgb, var(--bg) 30%, transparent) 34%,
			color-mix(in srgb, var(--bg) 90%, transparent) 54%,
			color-mix(in srgb, var(--bg) 94%, transparent) 100%
		);
	}

	@media (min-width: 768px) {
		.gambar {
			--w: max(106cqh * var(--rasio), 56cqw);
			left: max(72cqw - var(--fx) * var(--w), 101cqw - var(--w));
			top: clamp(103cqh - var(--h), 40cqh - var(--fy) * var(--h), -3cqh);
			mask-image: linear-gradient(to right, transparent, #000 24%);
		}
		.tirai {
			background:
				linear-gradient(
					to right,
					color-mix(in srgb, var(--bg) 92%, transparent) 0%,
					color-mix(in srgb, var(--bg) 88%, transparent) 48%,
					color-mix(in srgb, var(--bg) 22%, transparent) 74%,
					color-mix(in srgb, var(--bg) 0%, transparent) 100%
				),
				linear-gradient(to bottom, transparent 58%, color-mix(in srgb, var(--bg) 88%, transparent) 88%);
		}
	}

	/* Batas terendah agar teks redup tetap 4,5:1 di atas bagian gambar paling terang (malam) atau
	   paling gelap (siang). */
	.peredup {
		--batas: 0.84;
		background: var(--bg);
		opacity: calc(var(--redup) * var(--batas));
	}
	:global([data-theme='light']) .peredup {
		--batas: 0.88;
	}
	.redup .peredup {
		opacity: var(--batas);
	}

	.preview .gambar {
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: calc(var(--fx) * 100%) calc(var(--fy) * 65%);
		mask-image: none;
	}
	.preview.portrait .gambar {
		object-position: center top;
	}
	.preview .tirai {
		background: linear-gradient(to bottom, transparent 42%, color-mix(in srgb, var(--bg) 94%, transparent) 100%);
	}
	.animated {
		transform-origin: 68% 40%;
		animation: enter-scene 740ms ease-out;
	}
	@keyframes enter-scene {
		from {
			transform: scale(1.035);
		}
		to {
			transform: scale(1);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.animated {
			animation: none;
		}
		.gambar {
			transform: none;
			transition: none;
		}
	}
</style>
