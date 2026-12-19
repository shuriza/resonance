<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import CharacterArt from '#lib/components/CharacterArt.svelte';
	import Brand from '#lib/components/Brand.svelte';
	import { i18n, setLocale, t } from '#lib/i18n/index.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';
	import { characters } from '#lib/stores/characters.svelte.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	$effect(() => {
		if (auth.signedIn) void goto(resolve('/(app)'), { replace: true });
	});

	// Garis gelombang dari dua frekuensi berlapis. Tanpa karakter aktif ia menjadi titik fokus layar;
	// dengan karakter, hanya sorotnya yang melintas sekali di atas gambar.
	const wave = Array.from({ length: 121 }, (_, i) => {
		const x = i * 10;
		const y = 200 + Math.sin(i * 0.22) * 70 * Math.cos(i * 0.051) + Math.sin(i * 0.61) * 26;
		return `${x},${y.toFixed(1)}`;
	}).join(' ');
</script>

<div class="grid min-h-dvh lg:grid-cols-[1.1fr_1fr]">
	<header class="relative isolate hidden flex-col justify-between overflow-hidden border-r border-line p-12 lg:flex">
		<CharacterArt />
		<a href={resolve('/(app)')} class="self-start"><Brand /></a>
		<svg viewBox="0 0 1200 400" class="absolute inset-x-0 top-1/2 w-full -translate-y-1/2" preserveAspectRatio="none" aria-hidden="true">
			{#if !characters.active}<polyline
					points={wave}
					fill="none"
					stroke="var(--line-strong)"
					stroke-width="1.5"
					vector-effect="non-scaling-stroke"
				/>{/if}
			<polyline
				points={wave}
				fill="none"
				stroke="var(--accent)"
				stroke-width="2"
				vector-effect="non-scaling-stroke"
				class="trace"
				pathLength="1"
			/>
		</svg>
		<p class="max-w-md text-lg text-dim">{t('app.tagline')}</p>
	</header>
	<main class="relative flex flex-col justify-center px-6 py-10 sm:px-12">
		<button
			type="button"
			class="btn btn-quiet absolute top-4 right-4 text-sm"
			lang={i18n.locale === 'id' ? 'en' : 'id'}
			onclick={() => setLocale(i18n.locale === 'id' ? 'en' : 'id')}
		>
			{i18n.locale === 'id' ? 'English' : 'Bahasa Indonesia'}
		</button>
		<a href={resolve('/(app)')} class="mb-8 self-start lg:hidden"><Brand /></a>
		<div class="w-full max-w-sm">
			{@render children()}
		</div>
	</main>
</div>

<style>
	/* Sorot berjalan sekali di sepanjang gelombang saat layar dibuka. */
	.trace {
		stroke-dasharray: 0.12 1;
		stroke-dashoffset: 0.12;
		animation: trace 2.6s ease-in-out 1 forwards;
	}
	@keyframes trace {
		to {
			stroke-dashoffset: -1;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.trace {
			display: none;
		}
	}
</style>
