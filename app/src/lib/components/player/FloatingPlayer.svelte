<script lang="ts">
	import { fade } from 'svelte/transition';
	import Artwork from '../Artwork.svelte';
	import Icon from '../Icon.svelte';
	import { ms } from '#lib/motion.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { stage } from '#lib/stores/stage.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	// Pemutar kecil yang melayang di atas halaman dan menempel ke sudut terdekat saat dilepas. Di halaman
	// tanpa bilah pemutar (layar masuk) ia muncul sendiri supaya videonya tetap terlihat.
	let { forced = false, canExpand = true }: { forced?: boolean; canExpand?: boolean } = $props();

	type Corner = 'kanan-bawah' | 'kiri-bawah' | 'kiri-atas' | 'kanan-atas';
	const CORNERS: Corner[] = ['kanan-bawah', 'kiri-bawah', 'kiri-atas', 'kanan-atas'];

	let corner = $state<Corner>('kanan-bawah');
	let box: HTMLElement | undefined = $state();
	let drag = $state<{ x: number; y: number } | null>(null);
	let origin = { x: 0, y: 0 };

	const track = $derived(player.track);
	const running = $derived(player.isPlaying || player.isBusy);

	function onPointerDown(event: PointerEvent) {
		if ((event.target as HTMLElement).closest('button')) return;
		(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
		origin = { x: event.clientX, y: event.clientY };
		drag = { x: 0, y: 0 };
	}

	function onPointerMove(event: PointerEvent) {
		if (drag) drag = { x: event.clientX - origin.x, y: event.clientY - origin.y };
	}

	function onPointerUp() {
		if (!drag || !box) return;
		const rect = box.getBoundingClientRect();
		const right = rect.left + rect.width / 2 > innerWidth / 2;
		const bottom = rect.top + rect.height / 2 > innerHeight / 2;
		corner = `${right ? 'kanan' : 'kiri'}-${bottom ? 'bawah' : 'atas'}`;
		drag = null;
	}
</script>

{#if track && (ui.floating || forced) && !ui.nowPlayingOpen}
	<section
		bind:this={box}
		aria-label={t('options.floating')}
		class="melayang {corner} fixed z-[44] border border-line-strong bg-surface"
		style={drag ? `translate: ${drag.x}px ${drag.y}px` : undefined}
		transition:fade={{ duration: ms(120) }}
	>
		<div
			class="flex cursor-grab touch-none items-center active:cursor-grabbing"
			role="presentation"
			onpointerdown={onPointerDown}
			onpointermove={onPointerMove}
			onpointerup={onPointerUp}
			onpointercancel={onPointerUp}
		>
			<Icon name="drag" size={16} class="ml-2 flex-none text-dim" />
			<p class="min-w-0 flex-1 truncate px-2 text-sm font-semibold">{track.title}</p>
			<button
				type="button"
				class="icon-btn h-11 w-9"
				aria-label={t('options.moveCorner')}
				onclick={() => (corner = CORNERS[(CORNERS.indexOf(corner) + 1) % CORNERS.length])}
			>
				<Icon name="corners" size={16} />
			</button>
			{#if !forced}
				<button type="button" class="icon-btn h-11 w-9" aria-label={t('options.closeFloating')} onclick={() => (ui.floating = false)}>
					<Icon name="close" size={16} />
				</button>
			{:else if canExpand}
				<button type="button" class="icon-btn h-11 w-9" aria-label={t('player.expand')} onclick={() => ui.openNowPlaying()}>
					<Icon name="expand" size={16} />
				</button>
			{/if}
		</div>
		{#if track.source.kind === 'youtube'}
			<div class="h-[200px] {track.video ? 'w-[min(22.25rem,calc(100vw_-_2.125rem))]' : 'w-60'}" {@attach stage.slot('float')}></div>
		{:else}
			<Artwork src={track.artworkUrl} seed={track.title} size={240} corner={0} class="w-[15rem]" />
		{/if}
		<div class="flex items-center justify-center">
			<button type="button" class="icon-btn" aria-label={t('player.previous')} onclick={() => player.previous()}>
				<Icon name="prev" />
			</button>
			<button
				type="button"
				class="icon-btn text-text"
				aria-label={running ? t('common.pause') : t('common.play')}
				onclick={() => player.toggle()}
			>
				<Icon name={running ? 'pause' : 'play'} size={22} />
			</button>
			<button type="button" class="icon-btn" aria-label={t('player.next')} onclick={() => player.next()}><Icon name="next" /></button>
		</div>
	</section>
{/if}

<style>
	.melayang {
		--tepi: 1rem;
		/* Tinggi bilah pemutar, dan navigasi bawah di ponsel. */
		--kaki: calc(8rem + env(safe-area-inset-bottom));
	}
	@media (min-width: 768px) {
		.melayang {
			--kaki: 6.5rem;
		}
	}
	.kanan-bawah,
	.kanan-atas {
		right: var(--tepi);
	}
	.kiri-bawah,
	.kiri-atas {
		left: var(--tepi);
	}
	.kanan-bawah,
	.kiri-bawah {
		bottom: var(--kaki);
	}
	.kanan-atas,
	.kiri-atas {
		top: calc(var(--tepi) + env(safe-area-inset-top));
	}
</style>
