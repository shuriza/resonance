<script lang="ts">
	import Artwork from '../Artwork.svelte';
	import Icon from '../Icon.svelte';
	import Spectrum from '../Spectrum.svelte';
	import Controls from './Controls.svelte';
	import Devices from './Devices.svelte';
	import LikeButton from './LikeButton.svelte';
	import Progress from './Progress.svelte';
	import TrackTitle from './TrackTitle.svelte';
	import VolumeControl from './VolumeControl.svelte';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { sleep } from '#lib/stores/sleep.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	const track = $derived(player.track);
	const wide = $derived(ui.showsYouTubeVideo && !!track?.video);
	const running = $derived(player.isPlaying || player.isBusy);
	const fill = $derived(player.snapshot.durationMs ? Math.min(100, (player.snapshot.positionMs / player.snapshot.durationMs) * 100) : 0);
	const sleepLabel = $derived(
		sleep.afterTrack ? t('sleep.endOfTrackShort') : t('common.minutes', { n: Math.max(1, Math.ceil(sleep.remainingMs / 60_000)) })
	);
</script>

{#snippet cover(height: number, corner: number)}
	<button
		type="button"
		class="relative flex-none"
		style="height: {height}px; width: {wide ? Math.round((height * 16) / 9) : height}px"
		aria-label={t('player.expand')}
		disabled={!track}
		onclick={() => ui.openNowPlaying()}
	>
		<Artwork src={player.artworkUrl} seed={track?.title ?? t('app.name')} size={wide ? 100 : height} {wide} {corner} />
	</button>
{/snippet}

<section aria-label={t('player.nowPlaying')} class="relative border-t border-line bg-surface">
	<!-- Ponsel: pemutar mini dengan garis progres tipis di atas. -->
	<div class="md:hidden">
		<div class="h-0.5 bg-line" aria-hidden="true"><div class="h-full bg-accent" style="width: {fill}%"></div></div>
		<div class="relative flex items-center gap-3 py-1.5 pr-1 pl-2">
			{@render cover(48, 5)}
			<div class="min-w-0 flex-1">
				<button
					type="button"
					class="block max-w-full truncate text-left text-sm font-semibold after:absolute after:inset-y-0 after:right-24 after:left-0"
					disabled={!track}
					onclick={() => ui.openNowPlaying()}
				>
					<span class="sr-only">{t('player.expand')}: </span>{track?.title ?? t('player.nothing')}
				</button>
				{#if player.snapshot.error}
					<p class="truncate text-xs text-danger" role="alert">{errorText(player.snapshot.error)}</p>
				{:else}
					<p class="truncate text-xs text-dim">
						{#if player.snapshot.playbackSource === 'audius'}Audius · {/if}
						{track ? track.artist || t('common.unknownArtist') : t('player.nothingHint')}
					</p>
				{/if}
			</div>
			<button
				type="button"
				class="icon-btn relative text-text"
				aria-label={running ? t('common.pause') : t('common.play')}
				disabled={!track}
				onclick={() => player.toggle()}
			>
				<Icon name={running ? 'pause' : 'play'} size={22} />
			</button>
			<button type="button" class="icon-btn relative" aria-label={t('player.next')} disabled={!track} onclick={() => player.next()}>
				<Icon name="next" />
			</button>
		</div>
	</div>

	<!-- Tablet dan desktop: tiga kolom. -->
	<div class="hidden h-[5.5rem] grid-cols-[minmax(0,1fr)_minmax(0,1.3fr)_minmax(0,1fr)] items-center gap-4 px-4 md:grid">
		<div class="flex min-w-0 items-center gap-3">
			{@render cover(56, 7)}
			<div class="flex min-w-0 items-center gap-2">
				<TrackTitle />
				{#if track}<Spectrum active={player.isPlaying} bars={4} class="flex-none max-lg:hidden" />{/if}
			</div>
			{#if track}<LikeButton size={18} />{/if}
		</div>
		<div class="flex flex-col items-center gap-1">
			<Controls />
			<Progress />
		</div>
		<div class="flex items-center justify-end">
			{#if sleep.active}
				<button type="button" class="btn btn-quiet min-h-9 gap-1.5 px-2 text-sm max-lg:hidden" onclick={() => (ui.optionsOpen = true)}>
					<Icon name="moon" size={16} /><span class="sr-only">{t('sleep.title')}: </span>{sleepLabel}
				</button>
			{/if}
			<button
				type="button"
				class="icon-btn toggle"
				aria-pressed={ui.panelOpen && ui.tab === 'lyrics'}
				aria-label={t('player.lyrics')}
				onclick={() => ui.toggleTab('lyrics')}
			>
				<Icon name="lyrics" />
			</button>
			<button
				type="button"
				class="icon-btn toggle"
				aria-pressed={ui.panelOpen && ui.tab === 'queue'}
				aria-label={t('player.queue')}
				onclick={() => ui.toggleTab('queue')}
			>
				<Icon name="queue" />
			</button>
			<Devices />
			<button
				type="button"
				class="icon-btn"
				aria-label={t('player.options')}
				aria-haspopup="dialog"
				onclick={() => (ui.optionsOpen = true)}
			>
				<Icon name="more" />
			</button>
			<VolumeControl class="max-lg:hidden" />
			<button type="button" class="icon-btn" aria-label={t('player.expand')} disabled={!track} onclick={() => ui.openNowPlaying()}>
				<Icon name="expand" size={18} />
			</button>
		</div>
	</div>
</section>
