<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import ArtistLinks from '#lib/components/ArtistLinks.svelte';
	import CollectionHeader from '#lib/components/CollectionHeader.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { contextOf, playTrack, toggleLike, trackMenu } from '#lib/commands.ts';
	import { formatDuration } from '#lib/format.ts';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { albumHref, fromYouTube } from '#lib/tracks.ts';
	import { ytApi, type YtRadio } from '#lib/yt/api.ts';

	// Tujuan tautan yang dibagikan: satu lagu, dengan lagu serupa di bawahnya.
	const radio = new Resource<YtRadio>();

	$effect(() => {
		const { id } = page.params;
		void i18n.locale;
		untrack(() => void radio.load(() => ytApi.radio(id!)));
	});

	const tracks = $derived((radio.data?.tracks ?? []).map(fromYouTube));
	const track = $derived(tracks[0]);
	const playing = $derived(!!track && player.isCurrent(track.source) && player.isPlaying);
	const liked = $derived(!!track && collection.isLiked(track.source));
</script>

<svelte:head><title>{track ? `${track.title} · ${track.artist}` : t('common.track')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-6xl px-5 pt-8 pb-12 sm:px-8">
	{#if radio.error}
		<State kind="error" message={radio.error} onRetry={radio.retry} />
	{:else if radio.loading || !radio.data}
		<State kind="loading" />
	{:else if !track}
		<State kind="empty" message={t('errors.not_found')} />
	{:else}
		<CollectionHeader title={track.title} kind={t(track.video ? 'common.video' : 'common.track')} covers={[track.artworkUrl]}>
			{#snippet meta()}
				<ArtistLinks {track} class="font-semibold text-text" />
				{#if track.album}
					{#if track.albumId}
						<a href={albumHref(track.albumId)} class="hover:text-text hover:underline">{track.album}</a>
					{:else}
						<span>{track.album}</span>
					{/if}
				{/if}
				{#if track.durationMs}<span class="tabular">{formatDuration(track.durationMs)}</span>{/if}
			{/snippet}
			{#snippet actions()}
				<button type="button" class="btn btn-primary" onclick={() => playTrack(track)}>
					<Icon name={playing ? 'pause' : 'play'} size={18} />{t(playing ? 'common.pause' : 'common.play')}
				</button>
				<button type="button" class="btn" aria-pressed={liked} onclick={() => void toggleLike(track)}>
					<Icon name={liked ? 'heartFill' : 'heart'} size={18} />{t(liked ? 'track.unlike' : 'track.like')}
				</button>
				<Menu label={t('track.actionsFor', { title: track.title })} items={() => trackMenu(track)} />
			{/snippet}
		</CollectionHeader>
		{#if tracks.length > 1}
			<section class="mt-12">
				<h2 class="section-title mb-3">{t('radio.similar')}</h2>
				<TrackList
					tracks={tracks.slice(1)}
					label={t('radio.similar')}
					showArtwork
					onPlay={(i) => player.play(tracks, i + 1, contextOf.radio(page.params.id!, track.title))}
				/>
			</section>
		{/if}
	{/if}
</div>
