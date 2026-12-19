<script lang="ts">
	import Artwork from '../Artwork.svelte';
	import Controls from './Controls.svelte';
	import LikeButton from './LikeButton.svelte';
	import Progress from './Progress.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { lyrics } from '#lib/stores/lyrics.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';

	// Isi jendela Picture-in-Picture.
	lyrics.use();

	const track = $derived(player.track);
	const lines = $derived(lyrics.sheet?.lines ?? []);
	const shown = $derived(lines.length ? lines.slice(Math.max(0, lyrics.active), Math.max(0, lyrics.active) + 2) : []);
</script>

<main class="flex h-dvh flex-col justify-center gap-3 bg-bg p-4 text-text">
	{#if track}
		<div class="flex items-center gap-3">
			<Artwork src={track.artworkUrl} seed={track.title} size={72} corner={8} class="w-[4.5rem] flex-none" />
			<div class="min-w-0 flex-1">
				<h1 class="truncate font-semibold">{track.title}</h1>
				<p class="truncate text-sm text-dim">{track.artist || t('common.unknownArtist')}</p>
			</div>
			<LikeButton />
		</div>
		<div class="min-h-14 font-display text-lg leading-snug font-medium">
			{#each shown as line, i (line.timeMs + line.text)}
				<p class="truncate {i === 0 && lyrics.active >= 0 ? 'text-text' : 'text-dim'}">{line.text || '•••'}</p>
			{/each}
		</div>
		<Progress large />
		<Controls />
	{:else}
		<p class="text-dim">{t('player.nothing')}</p>
	{/if}
</main>
