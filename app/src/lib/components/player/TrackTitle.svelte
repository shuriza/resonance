<script lang="ts">
	import { page } from '$app/state';
	import ArtistLinks from '../ArtistLinks.svelte';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { albumHref, trackHref, videoIdOf } from '#lib/tracks.ts';

	// Judul dan artis lagu aktif, atau sebab lagunya tidak berbunyi.
	let { size = 'base', level = 'p' }: { size?: 'sm' | 'base' | 'xl'; level?: 'p' | 'h2' } = $props();

	const track = $derived(player.track);
	const href = $derived.by(() => {
		if (track?.albumId) return albumHref(track.albumId);
		const id = videoIdOf(track);
		return id ? trackHref(id) : null;
	});
	const error = $derived(player.snapshot.status === 'error' || player.snapshot.error ? errorText(player.snapshot.error) : null);
	const titleClass = $derived(
		{ sm: 'text-sm font-semibold', base: 'font-semibold', xl: 'font-display text-2xl leading-tight font-bold md:text-3xl' }[size]
	);
</script>

<div class="min-w-0">
	<svelte:element this={level} class="{titleClass} {size === 'xl' ? 'line-clamp-2 break-words' : 'truncate'}">
		{#if !track}
			{t('player.nothing')}
		{:else if href && href !== page.url.pathname}
			<a {href} class="hover:underline">{track.title}</a>
		{:else}
			{track.title}
		{/if}
	</svelte:element>
	<p class="truncate {size === 'sm' ? 'text-xs' : size === 'xl' ? 'mt-1' : 'text-sm'} {error ? 'text-danger' : 'text-dim'}" role={error ? 'alert' : undefined}>
		{#if error}
			{error}
		{:else if track}
			{#if player.snapshot.playbackSource === 'audius' || track.source.kind === 'audius'}Audius · {/if}<ArtistLinks {track} />
		{:else}
			{t('player.nothingHint')}
		{/if}
	</p>
</div>
