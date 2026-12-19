<script lang="ts">
	import { resolve } from '$app/paths';
	import Carousel from './Carousel.svelte';
	import CompactTrack from './CompactTrack.svelte';
	import ItemCard from './ItemCard.svelte';
	import { playlistHref, artistHref, fromYouTube } from '#lib/tracks.ts';
	import type { YtMore, YtShelf } from '#lib/yt/api.ts';

	let { shelf, heading = 2, href }: { shelf: YtShelf; heading?: 2 | 3; /** Pengganti halaman "lihat semua" milik rak. */ href?: string } =
		$props();

	const ROWS = 4;

	/** Rak berisi lagu audio ditampilkan empat baris per kolom; rak lain berupa kartu bersampul besar. */
	const songs = $derived(shelf.items.flatMap((item) => (item.type === 'track' && !item.video ? [fromYouTube(item)] : [])));
	const columns = $derived(
		songs.length === shelf.items.length && songs.length >= ROWS
			? Array.from({ length: Math.ceil(songs.length / ROWS) }, (_, i) => songs.slice(i * ROWS, (i + 1) * ROWS))
			: null
	);

	function seeAll(more: YtMore | null | undefined): string | null {
		if (!more) return null;
		const { id, params } = more;
		if (id.startsWith('VL')) return playlistHref(id.slice(2));
		if (id === 'FEmusic_moods_and_genres_category' && params) return resolve('/(app)/genre/[params]', { params });
		if (id === 'FEmusic_moods_and_genres') return resolve('/(app)/cari');
		if (id.startsWith('UC') && !params) return artistHref(id);
		const page = resolve('/(app)/lihat/[id]', { id });
		return `${page}?${new URLSearchParams({ ...(params && { params }), judul: shelf.title })}`;
	}
</script>

<Carousel title={shelf.title} subtitle={shelf.subtitle} href={href ?? seeAll(shelf.more)} {heading}>
	{#if columns}
		{#each columns as column, i (i)}
			<ul class="w-[min(20rem,82vw)] flex-none">
				{#each column as track, row (row)}
					<li><CompactTrack {track} /></li>
				{/each}
			</ul>
		{/each}
	{:else}
		{#each shelf.items as item, i (`${item.type}:${item.id}:${i}`)}
			<ItemCard {item} />
		{/each}
	{/if}
</Carousel>
