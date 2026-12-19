<script lang="ts">
	import Artwork from './Artwork.svelte';
	import ExplicitBadge from './ExplicitBadge.svelte';
	import Menu, { type MenuItem } from './Menu.svelte';
	import Spectrum from './Spectrum.svelte';
	import { playTrack, trackMenu } from '#lib/commands.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TrackRef } from '#lib/player/types.ts';
	import { player } from '#lib/stores/player.svelte.ts';

	// Baris lagu ringkas untuk rak, beranda, dan panel. Seluruh barisnya memutar lagu; menu di ujungnya.
	let {
		track,
		onPlay = () => playTrack(track),
		extra
	}: { track: TrackRef; onPlay?: () => void; extra?: MenuItem[] } = $props();

	const current = $derived(player.isCurrent(track.source));
</script>

<div class="group relative flex items-center gap-3 py-1.5 pl-2 hover:bg-surface-2 {current ? 'bg-surface-2' : ''}">
	<div class="relative w-12 flex-none">
		<Artwork src={track.artworkUrl} seed={track.title} size={48} corner={5} />
		{#if current}
			<span class="absolute inset-0 grid place-items-center bg-[var(--scrim)]">
				{#if player.isPlaying}<Spectrum active bars={4} />{:else}<span class="diamond"></span>{/if}
			</span>
		{/if}
	</div>
	<div class="min-w-0 flex-1">
		<button
			type="button"
			class="block max-w-full truncate text-left font-medium after:absolute after:inset-0 {current ? 'text-accent' : ''}"
			aria-label={current && player.isPlaying ? t('common.pause') : t('track.playTrack', { title: `${track.title}, ${track.artist}` })}
			onclick={onPlay}
		>
			{track.title}
		</button>
		<p class="flex items-center gap-1.5 text-sm text-dim">
			{#if track.explicit}<ExplicitBadge />{/if}
			<span class="truncate">{track.artist || t('common.unknownArtist')}</span>
		</p>
	</div>
	<div class="relative z-[1]">
		<Menu label={t('track.actionsFor', { title: track.title })} items={() => trackMenu(track, extra)} />
	</div>
</div>
