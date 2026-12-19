<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TrackRef } from '#lib/player/types.ts';
	import { artistHref } from '#lib/tracks.ts';

	// Nama artis, masing-masing membuka halamannya bila dikenal.
	let { track, class: className = '' }: { track: Pick<TrackRef, 'artist' | 'artists'>; class?: string } = $props();
</script>

<span class={className}>
	{#each track.artists ?? [] as artist, i (i)}{#if i},
		{/if}{#if artist.id}<a href={artistHref(artist.id)} class="relative z-[1] hover:text-text hover:underline">{artist.name}</a
			>{:else}{artist.name}{/if}{:else}{track.artist || t('common.unknownArtist')}{/each}
</span>
