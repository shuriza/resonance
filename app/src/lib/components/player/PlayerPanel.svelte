<script lang="ts">
	import Icon from '../Icon.svelte';
	import LikeButton from './LikeButton.svelte';
	import PlayerTabs from './PlayerTabs.svelte';
	import TrackTitle from './TrackTitle.svelte';
	import Artwork from '../Artwork.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { stage } from '#lib/stores/stage.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	// Panel "Sedang diputar" di kanan. Menempel di samping halaman pada layar lebar, melayang di atasnya
	// pada layar sedang.
	const track = $derived(player.track);
	const context = $derived(player.queue.context?.title);
</script>

{#if ui.panelOpen}
	<aside
		aria-label={t('player.nowPlaying')}
		class="hidden w-[23rem] flex-none flex-col border-l border-line bg-surface max-xl:fixed max-xl:top-0 max-xl:right-0 max-xl:bottom-[5.5rem] max-xl:z-30 md:flex"
	>
		<div class="flex flex-none items-center gap-1 py-1 pr-1 pl-4">
			<p class="min-w-0 flex-1 truncate text-sm font-semibold" title={context}>{context ?? t('player.nowPlaying')}</p>
			<button type="button" class="icon-btn" aria-label={t('player.expand')} disabled={!track} onclick={() => ui.openNowPlaying()}>
				<Icon name="expand" size={18} />
			</button>
			<button type="button" class="icon-btn" aria-label={t('player.closePanel')} onclick={() => ui.setPanel(false)}>
				<Icon name="close" />
			</button>
		</div>
		{#if track}
			<div class="flex-none">
				{#if track.source.kind === 'youtube' && !settings.musicFocus}
					<div class={track.video ? 'aspect-video w-full' : 'mx-auto h-56 w-56'} {@attach stage.slot('panel')}></div>
				{:else}
					<Artwork src={track.artworkUrl} seed={track.title} size={224} corner={16} class="mx-auto w-56" />
				{/if}
				<div class="flex items-center gap-2 py-2 pr-1 pl-4">
					<div class="min-w-0 flex-1"><TrackTitle level="h2" /></div>
					<LikeButton />
				</div>
			</div>
		{/if}
		<PlayerTabs />
	</aside>
{/if}
