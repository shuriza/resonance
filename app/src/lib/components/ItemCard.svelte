<script lang="ts">
	import MediaCard from './MediaCard.svelte';
	import { playPage, playTrack } from '#lib/commands.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { albumHref, artistHref, fromYouTube, playlistHref, trackHref } from '#lib/tracks.ts';
	import type { YtItem } from '#lib/yt/api.ts';

	// Kartu untuk item apa pun dari rak YouTube Music.
	let { item }: { item: YtItem } = $props();

	const names = $derived(item.type === 'album' || item.type === 'track' ? item.artists.map((artist) => artist.name).join(', ') : '');
	const context = $derived({ album: `album:${item.id}`, playlist: `playlist:${item.id}`, artist: `artis:${item.id}`, track: '' }[item.type]);
	const active = $derived(
		item.type === 'track' ? player.isCurrent({ kind: 'youtube', videoId: item.id }) : player.isContext(context)
	);
</script>

{#if item.type === 'track'}
	<MediaCard
		href={trackHref(item.id)}
		title={item.title}
		subtitle={[names, item.plays].filter(Boolean).join(' • ')}
		cover={item.image}
		wide={item.video}
		{active}
		playing={player.isPlaying}
		onPlay={() => playTrack(fromYouTube(item))}
	/>
{:else if item.type === 'album'}
	<MediaCard
		href={albumHref(item.id)}
		title={item.title}
		subtitle={[names, item.detail].filter(Boolean).join(' • ')}
		cover={item.image}
		{active}
		playing={player.isPlaying}
		onPlay={() => playPage('album', item.id)}
	/>
{:else if item.type === 'playlist'}
	<MediaCard
		href={playlistHref(item.id)}
		title={item.title}
		subtitle={item.detail}
		cover={item.image}
		{active}
		playing={player.isPlaying}
		onPlay={() => playPage('playlist', item.id)}
	/>
{:else}
	<MediaCard
		href={artistHref(item.id)}
		title={item.name}
		subtitle={item.detail}
		cover={item.image}
		round
		{active}
		playing={player.isPlaying}
		onPlay={() => playPage('artist', item.id)}
	/>
{/if}
