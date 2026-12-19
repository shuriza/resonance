<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import type { AlbumSummary } from '#lib/api/client.ts';
	import { catalogApi } from '#lib/api/endpoints.ts';
	import Artwork from '#lib/components/Artwork.svelte';
	import Brand from '#lib/components/Brand.svelte';
	import Carousel from '#lib/components/Carousel.svelte';
	import CompactTrack from '#lib/components/CompactTrack.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import MediaCard from '#lib/components/MediaCard.svelte';
	import MorePages from '#lib/components/MorePages.svelte';
	import Shelf from '#lib/components/Shelf.svelte';
	import State from '#lib/components/State.svelte';
	import { libraryHref } from '#lib/components/shell/nav.ts';
	import { playPage } from '#lib/commands.ts';
	import { hasAccounts } from '#lib/features.ts';
	import { greetingKey, formatLongDate } from '#lib/format.ts';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { pickMixes } from '#lib/mixes.ts';
	import { Pages } from '#lib/pages.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { characters } from '#lib/stores/characters.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { history } from '#lib/stores/history.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { albumHref, artistHref, playlistHref } from '#lib/tracks.ts';
	import { ytApi, type YtHome, type YtShelf } from '#lib/yt/api.ts';

	const home = new Resource<YtHome>();
	const shelves = new Pages<YtShelf>();
	const releases = new Resource<AlbumSummary[]>();
	let mood = $state<string | null>(null);

	$effect(() => {
		const params = mood ?? undefined;
		void [settings.region, i18n.locale];
		untrack(() => void home.load(() => ytApi.home(params)));
	});

	$effect(() => {
		const data = home.data;
		if (!data) return;
		untrack(() =>
			shelves.start(data.shelves, data.next, async (next) => {
				const more = await ytApi.home(undefined, next);
				return { items: more.shelves, next: more.next };
			})
		);
	});

	$effect(() => {
		void hasAccounts.then((available) => {
			if (available) void releases.load(() => catalogApi.newReleases(20));
		});
	});

	let now = $state(new Date());
	onMount(() => {
		const clock = setInterval(() => (now = new Date()), 30_000);
		return () => clearInterval(clock);
	});
	const ready = $derived(collection.ready && history.ready);

	interface Tile {
		key: string;
		href: string;
		title: string;
		image?: string;
		round?: boolean;
	}

	/** Pintasan ke koleksi sendiri, yang terakhir disentuh di depan. */
	const tiles = $derived.by(() => {
		const own = collection.playlists.map((playlist) => ({
			key: `lokal:${playlist.id}`,
			href: resolve('/(app)/pustaka/playlist/[id]', { id: playlist.id }),
			title: playlist.title,
			image: playlist.tracks[0]?.artworkUrl,
			at: playlist.updatedAt
		}));
		const links = { album: albumHref, playlist: playlistHref, artist: artistHref };
		const keys = { album: 'album', playlist: 'playlist', artist: 'artis' };
		const saved = collection.saved.map((item) => ({
			key: `${keys[item.type]}:${item.id}`,
			href: links[item.type](item.id),
			title: item.title,
			image: item.image,
			round: item.type === 'artist',
			at: item.at
		}));
		const list: Tile[] = [...own, ...saved].sort((a, b) => b.at - a.at);
		return list.slice(0, collection.liked.length ? 5 : 6);
	});
	const recent = $derived(history.recent.slice(0, 16).map((item) => item.track));
	const mixes = $derived(pickMixes(history.data, collection.liked, now.getTime()));
	const firstVisit = $derived(ready && !tiles.length && !collection.liked.length && !recent.length);
	const ROWS = 4;
</script>

<svelte:head><title>{t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-[88rem] px-5 pb-12 sm:px-8">
	<div class="relative z-10 pt-4 md:hidden"><Brand /></div>
	<!-- Dengan karakter aktif, sisi kanan bagian ini sengaja kosong supaya gambarnya terlihat. -->
	<div
		class="relative flex flex-col {characters.active
			? 'min-h-[min(32rem,74dvh)] justify-end pt-[30dvh] pb-6 md:justify-center md:pt-8 md:pb-16'
			: 'pt-8 pb-2'}"
	>
		<div class={characters.active ? 'md:max-w-[54%]' : 'max-w-3xl'}>
			<p class="text-dim">{formatLongDate(now)}</p>
			<h1 class="mt-1 font-display text-3xl font-semibold lg:text-5xl lg:leading-tight">{t(greetingKey(now))}</h1>

			{#if firstVisit}
				<p class="mt-3 max-w-prose text-dim">{t('home.firstVisit')}</p>
				<div class="mt-5 flex flex-wrap gap-3">
					<a href={resolve('/(app)/impor')} class="btn btn-primary"><Icon name="link" size={18} />{t('import.title')}</a>
					<a href={resolve('/(app)/cari')} class="btn"><Icon name="search" size={18} />{t('home.searchFirst')}</a>
				</div>
			{:else if tiles.length || collection.liked.length}
				<ul class="mt-6 grid gap-2 sm:grid-cols-2">
					{#if collection.liked.length}
						<li>
							<a href={libraryHref('favorit')} class="flex h-14 items-center gap-3 bg-surface pr-3 font-semibold hover:bg-surface-2">
								<span class="grid h-14 w-14 flex-none place-items-center bg-surface-3 text-accent"><Icon name="heartFill" /></span>
								<span class="min-w-0 flex-1 truncate">{t('library.liked')}</span>
								{#if player.isContext('suka')}<span class="diamond" aria-hidden="true"></span>{/if}
							</a>
						</li>
					{/if}
					{#each tiles as tile (tile.key)}
						<li>
							<a href={tile.href} class="flex h-14 items-center gap-3 bg-surface pr-3 font-semibold hover:bg-surface-2">
								<Artwork src={tile.image} seed={tile.title} size={56} corner={0} class="w-14 flex-none" />
								<span class="min-w-0 flex-1 truncate">{tile.title}</span>
								{#if player.isContext(tile.key)}<span class="diamond" aria-hidden="true"></span>{/if}
							</a>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</div>

	<div class="space-y-12 pt-6">
		{#if recent.length}
			<Carousel title={t('home.recent')} href={libraryHref('riwayat')}>
				{#each Array.from({ length: Math.ceil(recent.length / ROWS) }, (_, i) => i) as column (column)}
					<ul class="w-[min(20rem,82vw)] flex-none">
						{#each recent.slice(column * ROWS, (column + 1) * ROWS) as track, i (i)}<li><CompactTrack {track} /></li>{/each}
					</ul>
				{/each}
			</Carousel>
		{/if}

		{#if mixes.length}
			<Carousel title={t('home.mixes')} subtitle={t('home.mixesHint')}>
				{#if mixes.length > 1}
					<MediaCard
						href={resolve('/(app)/mix/[id]', { id: 'untukmu' })}
						title={t('home.mixAll')}
						subtitle={mixes
							.slice(0, 4)
							.map((mix) => mix.artist)
							.join(', ')}
						cover={mixes[0].seed.artworkUrl}
						active={player.isContext('mix:untukmu')}
					/>
				{/if}
				{#each mixes as mix (mix.videoId)}
					<MediaCard
						href={resolve('/(app)/mix/[id]', { id: mix.videoId })}
						title={t('home.mixOf', { artist: mix.artist })}
						subtitle={t('home.mixFrom', { title: mix.seed.title })}
						cover={mix.seed.artworkUrl}
						active={player.isContext(`radio:${mix.videoId}`)}
						playing={player.isPlaying}
						onPlay={() => playPage('radio', mix.videoId)}
					/>
				{/each}
			</Carousel>
		{/if}

		<section aria-labelledby="youtube-shelves" class="space-y-8">
			<h2 id="youtube-shelves" class="section-title">{t('home.fromYouTube')}</h2>
			{#if home.data?.chips.length}
				<div class="scroll-x gap-2" role="group" aria-label={t('home.moods')}>
					<button type="button" class="chip" aria-pressed={mood === null} onclick={() => (mood = null)}>{t('search.all')}</button>
					{#each home.data.chips as chip (chip.params)}
						<button type="button" class="chip" aria-pressed={mood === chip.params} onclick={() => (mood = chip.params)}>
							{chip.title}
						</button>
					{/each}
				</div>
			{/if}
			{#if home.error}
				<State kind="error" message={home.error} onRetry={home.retry} />
			{:else if home.loading}
				<State kind="loading" message={t('home.loadingShelves')} />
			{:else}
				{#each shelves.items as shelf, i (i)}<Shelf {shelf} heading={3} />{/each}
				<MorePages pages={shelves} />
			{/if}
		</section>

		{#if releases.data?.length}
			<Carousel title={t('home.nadaReleases')}>
				{#each releases.data as album (album.id)}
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
			</Carousel>
		{/if}
	</div>
</div>
