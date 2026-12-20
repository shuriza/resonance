<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import type { SearchResults } from '#lib/api/client.ts';
	import { searchApi } from '#lib/api/endpoints.ts';
	import Artwork from '#lib/components/Artwork.svelte';
	import CardGrid from '#lib/components/CardGrid.svelte';
	import CompactTrack from '#lib/components/CompactTrack.svelte';
	import GenreGrid from '#lib/components/GenreGrid.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import MediaCard from '#lib/components/MediaCard.svelte';
	import MorePages from '#lib/components/MorePages.svelte';
	import SearchBox from '#lib/components/SearchBox.svelte';
	import SearchSources from '#lib/components/SearchSources.svelte';
	import Shelf from '#lib/components/Shelf.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { playPage, playTrack } from '#lib/commands.ts';
	import { hasAccounts } from '#lib/features.ts';
	import { i18n, t, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import { Pages } from '#lib/pages.svelte.ts';
	import { isTauri } from '#lib/platform.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { searches } from '#lib/stores/searches.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { albumHref, artistHref, fromNada, fromYouTube, playlistHref, trackHref } from '#lib/tracks.ts';
	import { ytApi, type SearchFilter, type YtGenreGroup, type YtItem, type YtSearch, type YtTrack } from '#lib/yt/api.ts';

	const FILTERS: { id: SearchFilter; label: MessageKey }[] = [
		{ id: 'songs', label: 'search.tracks' },
		{ id: 'videos', label: 'search.videos' },
		{ id: 'albums', label: 'search.albums' },
		{ id: 'artists', label: 'search.artists' },
		{ id: 'playlists', label: 'search.playlists' }
	];

	const results = new Resource<YtSearch>();
	const pages = new Pages<YtItem>();
	const local = new Resource<SearchResults>();
	const genres = new Resource<YtGenreGroup[]>();

	// Kueri dan saringan disimpan di URL supaya tombol kembali mengembalikan hasil sebelumnya.
	const query = $derived(page.url.searchParams.get('q')?.trim() ?? '');
	const filter = $derived(FILTERS.find(({ id }) => id === page.url.searchParams.get('jenis'))?.id);

	function address(q: string, kind?: SearchFilter): string {
		const params = new URLSearchParams({ ...(q && { q }), ...(q && kind && { jenis: kind }) });
		const base = resolve('/(app)/cari');
		return params.size ? `${base}?${params}` : base;
	}

	const open = (q: string, kind?: SearchFilter) => void goto(address(q, kind), { reset: false, replace: !q });

	const itemsOf = (data: YtSearch): YtItem[] => [
		...data.tracks.map((item) => ({ type: 'track' as const, ...item })),
		...data.videos.map((item) => ({ type: 'track' as const, ...item })),
		...data.albums.map((item) => ({ type: 'album' as const, ...item })),
		...data.artists.map((item) => ({ type: 'artist' as const, ...item })),
		...data.playlists.map((item) => ({ type: 'playlist' as const, ...item }))
	];

	$effect(() => {
		const [q, kind] = [query, filter];
		void [settings.region, i18n.locale];
		if (!q) return;
		untrack(() => {
			void results.load(() => ytApi.search(q, kind));
			if (!kind)
				void hasAccounts.then((available) => {
					if (available) void local.load(() => searchApi.search(q, 6));
				});
		});
	});

	$effect(() => {
		const data = results.data;
		if (!data) return;
		untrack(() => {
			const [q, kind] = [query, filter];
			pages.start(itemsOf(data), kind ? data.next : null, async (next) => {
				const more = await ytApi.search(q, kind, next);
				return { items: itemsOf(more), next: more.next };
			});
		});
	});

	$effect(() => {
		void [settings.region, i18n.locale];
		if (!query) untrack(() => void genres.load(() => ytApi.genres()));
	});

	const top = $derived(results.data?.top);
	const topHref = $derived.by(() => {
		if (!top) return '';
		const { item } = top;
		return { track: trackHref, album: albumHref, playlist: playlistHref, artist: artistHref }[item.type](item.id);
	});
	const songs = $derived.by((): YtTrack[] => {
		const data = results.data;
		if (!data) return [];
		return data.top?.item.type === 'artist' && data.top.tracks.length ? data.top.tracks : data.tracks;
	});
	const empty = $derived(results.data && !top && !pages.items.length);
	const nada = $derived(
		local.data && (local.data.tracks.length || local.data.albums.length || local.data.artists.length) ? local.data : null
	);
	const tracks = $derived(pages.items.flatMap((item) => (item.type === 'track' ? [fromYouTube(item)] : [])));
</script>

<svelte:head><title>{query ? `${query} · ` : ''}{t('nav.search')} · {t('app.name')}</title></svelte:head>

{#snippet section(title: MessageKey, kind: SearchFilter, items: YtItem[])}
	{#if items.length}<Shelf shelf={{ title: t(title), items }} href={address(query, kind)} />{/if}
{/snippet}

<div class="mx-auto max-w-[88rem] px-5 pt-6 pb-12 sm:px-8">
	<h1 class="sr-only">{t('nav.search')}</h1>
	{#if !isTauri}
		<div class="mb-4"><SearchSources source="youtube" {query} /></div>
	{/if}
	<SearchBox value={query} onSearch={(q) => open(q, filter)} />

	{#if query}
		<div class="mt-4 flex flex-wrap gap-2" role="group" aria-label={t('search.filter')}>
			<button type="button" class="chip" aria-pressed={!filter} onclick={() => open(query)}>{t('search.all')}</button>
			{#each FILTERS as item (item.id)}
				<button type="button" class="chip" aria-pressed={filter === item.id} onclick={() => open(query, item.id)}>{t(item.label)}</button>
			{/each}
		</div>
	{/if}

	{#if !query}
		{#if searches.items.length}
			<section class="mt-8">
				<div class="mb-3 flex items-center justify-between gap-4">
					<h2 class="section-title">{t('search.recent')}</h2>
					<button type="button" class="btn btn-quiet min-h-9 px-3 text-sm" onclick={() => searches.clear()}>
						{t('search.clearRecent')}
					</button>
				</div>
				<ul class="flex flex-wrap gap-2">
					{#each searches.items as item (item)}
						<li class="flex items-center border border-line bg-surface">
							<button type="button" class="min-h-11 max-w-64 truncate pl-4 hover:underline" onclick={() => open(item)}>{item}</button>
							<button
								type="button"
								class="icon-btn"
								aria-label={t('search.removeRecent', { query: item })}
								onclick={() => searches.remove(item)}
							>
								<Icon name="close" size={16} />
							</button>
						</li>
					{/each}
				</ul>
			</section>
		{/if}
		<div class="mt-10 space-y-10">
			{#if genres.error}
				<State kind="error" message={genres.error} onRetry={genres.retry} />
			{:else if !genres.data}
				<State kind="loading" />
			{:else}
				{#each genres.data as group (group.title)}<GenreGrid {group} />{/each}
			{/if}
		</div>
	{:else if results.error}
		<State kind="error" message={results.error} onRetry={results.retry} />
	{:else if results.loading || !results.data}
		<State kind="loading" message={t('search.searching')} />
	{:else if empty && !nada}
		<State kind="empty" icon="search" message={t('search.noResults', { q: query })} />
	{:else if filter}
		<div class="mt-8">
			{#if filter === 'songs'}
				<TrackList {tracks} label={t('search.tracks')} showArtwork onPlay={(i) => playTrack(tracks[i])} />
			{:else}
				<CardGrid items={pages.items} />
			{/if}
			<MorePages {pages} />
		</div>
	{:else}
		<div class="mt-8 space-y-10">
			<!-- Hasil teratas sebagai kartu besar, lagu di sampingnya. -->
			<div class="grid gap-8 lg:grid-cols-[minmax(0,24rem)_1fr]">
				{#if top}
					{@const { item } = top}
					{@const name = item.type === 'artist' ? item.name : item.title}
					{@const artists = item.type === 'track' || item.type === 'album' ? item.artists.map((a) => a.name).join(', ') : ''}
					<section>
						<h2 class="section-title mb-3">{t('search.top')}</h2>
						<div class="relative flex flex-col gap-4 bg-surface p-5 hover:bg-surface-2">
							<Artwork
								src={item.image}
								seed={name}
								size={128}
								wide={item.type === 'track' && item.video}
								corner={item.type === 'artist' ? 0 : 12}
								eager
								class="{item.type === 'track' && item.video ? 'w-52' : 'w-32'} {item.type === 'artist' ? 'rounded-full' : ''}"
							/>
							<div class="min-w-0">
								<a href={topHref} class="line-clamp-2 font-display text-3xl leading-tight font-bold after:absolute after:inset-0">{name}</a>
								<p class="mt-1 truncate text-dim">
									{[
										t(item.type === 'track' ? (item.video ? 'common.video' : 'common.track') : `common.${item.type}`),
										artists,
										'detail' in item ? item.detail : ''
									]
										.filter(Boolean)
										.join(' • ')}
								</p>
							</div>
							<button
								type="button"
								class="btn btn-primary absolute right-5 bottom-5 z-[1] h-12 w-12 p-0"
								aria-label={t('track.playTrack', { title: name })}
								onclick={() => (item.type === 'track' ? playTrack(fromYouTube(item)) : playPage(item.type, item.id))}
							>
								<Icon name="play" />
							</button>
						</div>
					</section>
				{/if}
				{#if songs.length}
					<section class="min-w-0">
						<h2 class="section-title mb-3">{t('search.tracks')}</h2>
						<ul>
							{#each songs.slice(0, 5) as song (song.id)}<li><CompactTrack track={fromYouTube(song)} /></li>{/each}
						</ul>
						<a href={address(query, 'songs')} class="btn btn-quiet mt-1 px-3 text-sm">{t('search.allTracks')}</a>
					</section>
				{/if}
			</div>

			{#if nada}
				<section>
					<h2 class="section-title mb-3">{t('search.fromNada')}</h2>
					{#if nada.tracks.length}
						<TrackList tracks={nada.tracks.map(fromNada)} label={t('search.fromNada')} showArtwork />
					{/if}
					{#if nada.albums.length}
						<div class="scroll-x mt-6">
							{#each nada.albums as album (album.id)}
								<MediaCard
									href={albumHref(album.id)}
									title={album.title}
									subtitle={album.artist.name}
									cover={album.coverUrl}
									active={player.isContext(`album:${album.id}`)}
									playing={player.isPlaying}
									onPlay={() => playPage('album', album.id)}
								/>
							{/each}
						</div>
					{/if}
				</section>
			{/if}

			{@render section(
				'search.artists',
				'artists',
				results.data.artists.map((item) => ({ type: 'artist', ...item }))
			)}
			{@render section(
				'search.albums',
				'albums',
				results.data.albums.map((item) => ({ type: 'album', ...item }))
			)}
			{@render section(
				'search.videos',
				'videos',
				results.data.videos.map((item) => ({ type: 'track', ...item }))
			)}
			{@render section(
				'search.playlists',
				'playlists',
				results.data.playlists.map((item) => ({ type: 'playlist', ...item }))
			)}
		</div>
	{/if}
</div>
