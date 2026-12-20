<script lang="ts">
	import Icon from '../Icon.svelte';
	import LikeButton from './LikeButton.svelte';
	import PlayerTabs from './PlayerTabs.svelte';
	import TrackTitle from './TrackTitle.svelte';
	import VideoDock from './VideoDock.svelte';
	import Artwork from '../Artwork.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TrackRef } from '#lib/player/types.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { stage } from '#lib/stores/stage.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	let { dockTrack }: { dockTrack: TrackRef | null } = $props();

	// Fokus musik menyisakan area video di kanan saat antrean atau lirik ditutup.
	const track = $derived(player.track);
	const context = $derived(player.queue.context?.title);
	const panelAction = $derived(dockTrack ? (ui.panelOpen ? 'player.collapsePanel' : 'player.expandPanel') : 'player.closePanel');
</script>

{#if ui.panelOpen || dockTrack}
	<aside
		aria-label={t('player.nowPlaying')}
		class="hidden flex-none flex-col border-l border-line bg-surface md:flex {dockTrack
			? 'w-60 lg:w-72 xl:w-[23rem]'
			: 'w-[23rem] max-xl:fixed max-xl:top-0 max-xl:right-0 max-xl:bottom-[5.5rem] max-xl:z-30'}"
		class:self-start={dockTrack && !ui.panelOpen}
	>
		<div class="flex flex-none items-center gap-1 py-1 pr-1 pl-4">
			<p class="min-w-0 flex-1 truncate text-sm font-semibold" title={context}>{context ?? t('player.nowPlaying')}</p>
			<button type="button" class="icon-btn" aria-label={t('player.expand')} disabled={!track} onclick={() => ui.openNowPlaying()}>
				<Icon name="expand" size={18} />
			</button>
			<button
				type="button"
				class="icon-btn"
				aria-label={t(panelAction)}
				aria-expanded={dockTrack ? ui.panelOpen : undefined}
				onclick={() => ui.setPanel(!ui.panelOpen)}
			>
				<Icon name={dockTrack ? (ui.panelOpen ? 'chevronUp' : 'chevronDown') : 'close'} />
			</button>
		</div>
		{#if track}
			<div class="flex-none">
				{#if dockTrack}
					<VideoDock track={dockTrack} />
				{:else if ui.showsYouTubeVideo && !ui.videoInNowPlayingOnly}
					<div class={track.video ? 'aspect-video w-full' : 'mx-auto h-56 w-56'} {@attach stage.slot('panel')}></div>
				{:else}
					<Artwork src={player.artworkUrl} seed={track.title} alt={track.album ?? track.title} size={224} corner={16} class="mx-auto w-56" />
				{/if}
				{#if ui.panelOpen}
					<div class="flex items-center gap-2 py-2 pr-1 pl-4">
						<div class="min-w-0 flex-1"><TrackTitle level="h2" /></div>
						<LikeButton />
					</div>
				{/if}
			</div>
		{/if}
		<PlayerTabs collapsed={!ui.panelOpen} />
	</aside>
{/if}
