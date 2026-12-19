<script lang="ts">
	import { untrack } from 'svelte';
	import { albumHref, trackKey } from '#lib/tracks.ts';
	import ArtistLinks from './ArtistLinks.svelte';
	import Artwork from './Artwork.svelte';
	import ExplicitBadge from './ExplicitBadge.svelte';
	import Icon from './Icon.svelte';
	import Menu, { type MenuItem } from './Menu.svelte';
	import Spectrum from './Spectrum.svelte';
	import { toggleLike, trackMenu } from '#lib/commands.ts';
	import { formatDuration } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { QueueContext, TrackRef } from '#lib/player/types.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';

	let {
		tracks,
		label,
		context = null,
		showAlbum = true,
		showArtwork = false,
		detail,
		onPlay,
		onMove,
		extra
	}: {
		tracks: TrackRef[];
		/** Nama aksesibel daftar, misalnya judul album. */
		label: string;
		/** Halaman asal daftar ini, untuk antrean dan penanda yang sedang diputar. */
		context?: QueueContext | null;
		showAlbum?: boolean;
		showArtwork?: boolean;
		/** Keterangan tambahan di kolom album, misalnya jumlah putar. */
		detail?: (track: TrackRef, index: number) => string | null | undefined;
		onPlay?: (index: number) => void;
		/** Mengaktifkan pengurutan: seret pegangannya, atau lewat menu. */
		onMove?: (from: number, to: number) => void;
		extra?: (track: TrackRef, index: number) => MenuItem[];
	} = $props();

	const ROW = 56;
	const OVERSCAN = 10;
	/** Daftar panjang hanya menggambar baris yang terlihat. */
	const virtual = $derived(tracks.length > 80);

	let list: HTMLElement | undefined = $state();
	let range = $state({ start: 0, end: 40 });

	$effect(() => {
		if (!virtual || !list) return;
		const total = tracks.length;
		const node = list;
		const measure = () => {
			const top = node.getBoundingClientRect().top;
			const start = Math.max(0, Math.floor(-top / ROW) - OVERSCAN);
			const end = Math.min(total, Math.ceil((innerHeight - top) / ROW) + OVERSCAN);
			if (start !== range.start || end !== range.end) range = { start, end: Math.max(end, start + 1) };
		};
		untrack(measure);
		window.addEventListener('scroll', measure, { capture: true, passive: true });
		window.addEventListener('resize', measure);
		return () => {
			window.removeEventListener('scroll', measure, { capture: true });
			window.removeEventListener('resize', measure);
		};
	});

	const offset = $derived(virtual ? Math.min(range.start, Math.max(0, tracks.length - 1)) : 0);
	const visible = $derived(virtual ? tracks.slice(offset, range.end) : tracks);

	function play(index: number) {
		const track = tracks[index];
		const here = !context || player.isContext(context.key);
		if (here && player.isCurrent(track.source)) player.toggle();
		else if (onPlay) onPlay(index);
		else player.play(tracks, index, context);
	}

	function menu(track: TrackRef, index: number): MenuItem[] {
		const items: MenuItem[] = [];
		if (onMove && index > 0)
			items.push({ label: t('queue.moveUp', { title: track.title }), icon: 'arrowUp', onSelect: () => onMove(index, index - 1) });
		if (onMove && index < tracks.length - 1)
			items.push({ label: t('queue.moveDown', { title: track.title }), icon: 'arrowDown', onSelect: () => onMove(index, index + 1) });
		return trackMenu(track, [...items, ...(extra?.(track, index) ?? [])]);
	}

	let dragged = $state<number | null>(null);
	/** Baris tempat lagu akan mendarat. */
	let target = $state<number | null>(null);

	function onDragOver(event: DragEvent) {
		if (dragged === null || !list) return;
		event.preventDefault();
		const top = list.getBoundingClientRect().top;
		target = Math.max(0, Math.min(tracks.length - 1, Math.floor((event.clientY - top) / ROW)));
	}

	function resetDrag() {
		dragged = null;
		target = null;
	}

	function drop(event: DragEvent) {
		if (dragged === null) return;
		event.preventDefault();
		if (target !== null && dragged !== target) onMove?.(dragged, target);
		resetDrag();
	}
</script>

{#snippet row(track: TrackRef, index: number)}
	{@const current = player.isCurrent(track.source)}
	{@const liked = collection.isLiked(track.source)}
	<li
		class="row group relative h-14 px-2 hover:bg-surface-2 {current ? 'bg-surface-2' : ''}"
		class:with-album={showAlbum || detail}
		class:opacity-40={dragged === index}
		aria-current={current ? 'true' : undefined}
		aria-setsize={virtual ? tracks.length : undefined}
		aria-posinset={virtual ? index + 1 : undefined}
	>
		{#if target === index && dragged !== null && dragged !== index}
			<span class="absolute inset-x-0 h-0.5 bg-accent {target > dragged ? 'bottom-0' : 'top-0'}" aria-hidden="true"></span>
		{/if}
		<div class="tabular relative flex items-center justify-center text-sm text-dim">
			{#if onMove}
				<span
					class="absolute -left-1 z-[1] hidden h-11 w-6 cursor-grab place-items-center bg-surface-2 opacity-0 group-hover:opacity-100 pointer-fine:grid"
					draggable="true"
					role="presentation"
					title={t('playlist.dragHint')}
					ondragstart={(event) => {
						dragged = index;
						event.dataTransfer?.setData('text/plain', track.title);
					}}
					ondragend={resetDrag}
				>
					<Icon name="drag" size={16} />
				</span>
			{/if}
			{#if current}
				{#if player.isPlaying}<Spectrum active bars={4} />{:else}<span class="diamond"></span>{/if}
				<span class="sr-only">{t('track.nowPlaying')}</span>
			{:else if showArtwork}
				<Artwork src={track.artworkUrl} seed={track.title} size={40} corner={4} class="w-10" />
			{:else}
				<span class="group-hover:invisible">{index + 1}</span>
				<Icon name="play" size={16} class="invisible absolute group-hover:visible" />
			{/if}
		</div>
		<div class="min-w-0">
			<button
				type="button"
				class="block max-w-full truncate text-left font-medium after:absolute after:inset-0 {current ? 'text-accent' : ''}"
				aria-label={current && player.isPlaying ? t('common.pause') : t('track.playTrack', { title: track.title })}
				onclick={() => play(index)}
			>
				{track.title}
			</button>
			<div class="flex min-w-0 items-center gap-1.5 text-sm leading-6 text-dim">
				{#if track.explicit}<ExplicitBadge />{/if}
				<ArtistLinks {track} class="truncate" />
			</div>
		</div>
		{#if showAlbum || detail}
			<div class="hidden min-w-0 truncate text-sm leading-6 text-dim md:block">
				{#if detail}
					{detail(track, index) ?? ''}
				{:else if track.albumId}
					<a href={albumHref(track.albumId)} class="relative z-[1] hover:text-text hover:underline">{track.album}</a>
				{:else}
					{track.album ?? ''}
				{/if}
			</div>
		{/if}
		<button
			type="button"
			class="icon-btn relative z-[1] {liked ? 'text-text' : ''}"
			aria-pressed={liked}
			aria-label={t(liked ? 'track.unlikeTitle' : 'track.likeTitle', { title: track.title })}
			onclick={() => void toggleLike(track)}
		>
			<Icon name={liked ? 'heartFill' : 'heart'} size={18} />
		</button>
		<div class="duration tabular text-right font-display text-sm text-dim">
			{track.durationMs ? formatDuration(track.durationMs) : ''}
		</div>
		<div class="relative z-[1]">
			<Menu label={t('track.actionsFor', { title: track.title })} items={() => menu(track, index)} />
		</div>
	</li>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div bind:this={list} style={virtual ? `height: ${tracks.length * ROW}px` : undefined} ondragover={onDragOver} ondrop={drop}>
	<ol aria-label={label} style={virtual ? `transform: translateY(${offset * ROW}px)` : undefined}>
		{#each visible as track, i (`${trackKey(track.source)}:${offset + i}`)}
			{@render row(track, offset + i)}
		{/each}
	</ol>
</div>

<style>
	/* Ponsel: nomor/sampul, judul, suka, menu. Durasi muncul mulai 640 px, album mulai 768 px. */
	.row {
		display: grid;
		align-items: center;
		column-gap: 0.75rem;
		grid-template-columns: 2.5rem minmax(0, 1fr) auto auto;
	}
	.row .duration {
		display: none;
	}
	@media (min-width: 640px) {
		.row {
			grid-template-columns: 2.5rem minmax(0, 1fr) auto 3.25rem auto;
		}
		.row .duration {
			display: block;
		}
	}
	@media (min-width: 768px) {
		.row.with-album {
			grid-template-columns: 2.5rem minmax(0, 1fr) minmax(0, 0.8fr) auto 3.25rem auto;
		}
	}
</style>
