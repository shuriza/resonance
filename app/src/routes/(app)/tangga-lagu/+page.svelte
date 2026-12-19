<script lang="ts">
	import { untrack } from 'svelte';
	import Artwork from '#lib/components/Artwork.svelte';
	import Carousel from '#lib/components/Carousel.svelte';
	import GenreGrid from '#lib/components/GenreGrid.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import ItemCard from '#lib/components/ItemCard.svelte';
	import Shelf from '#lib/components/Shelf.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { contextOf } from '#lib/commands.ts';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { artistHref, fromYouTube, playlistHref } from '#lib/tracks.ts';
	import { ytApi, type YtCharts, type YtGenreGroup, type YtItem, type YtPlaylist } from '#lib/yt/api.ts';

	const charts = new Resource<YtCharts>();
	const chart = new Resource<YtPlaylist>();
	const genres = new Resource<YtGenreGroup[]>();
	const SHOWN = 20;

	let country = $state(settings.region);

	$effect(() => {
		const code = country;
		void i18n.locale;
		untrack(
			() =>
				void charts.load(async () => {
					const page = await ytApi.charts(code);
					const first = page.shelves.flatMap((shelf) => shelf.items).find((item) => item.type === 'playlist');
					if (first) void chart.load(() => ytApi.playlist(first.id));
					return page;
				})
		);
	});
	$effect(() => {
		void i18n.locale;
		untrack(() => void genres.load(() => ytApi.genres()));
	});

	const names = $derived(new Intl.DisplayNames([i18n.locale], { type: 'region' }));
	const countries = $derived(
		(charts.data?.countries ?? [country])
			.map((code) => ({ code, name: code === 'ZZ' ? t('charts.world') : (names.of(code) ?? code) }))
			.sort((a, b) => Number(b.code === 'ZZ') - Number(a.code === 'ZZ') || a.name.localeCompare(b.name))
	);
	const shelves = $derived(charts.data?.shelves ?? []);
	const artists = $derived(
		shelves.flatMap((shelf) => shelf.items).filter((item): item is Extract<YtItem, { type: 'artist' }> => item.type === 'artist')
	);
	/** Tangga lagu pertama ditampilkan sebagai daftar, sisanya sebagai kartu. */
	const playlists = $derived(
		shelves
			.map((shelf) => ({ ...shelf, items: shelf.items.filter((item) => item.type === 'playlist' && item.id !== chart.data?.id) }))
			.filter((shelf) => shelf.items.length)
	);
	const tracks = $derived((chart.data?.tracks ?? []).map(fromYouTube));
	const context = $derived(chart.data && contextOf.playlist(chart.data.id, chart.data.title));
	const genreGroup = $derived(genres.data?.at(-1));
</script>

<svelte:head><title>{t('nav.charts')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-[88rem] px-5 pt-8 pb-12 sm:px-8">
	<div class="flex flex-wrap items-end justify-between gap-4">
		<h1 class="font-display text-3xl font-semibold">{t('nav.charts')}</h1>
		<div>
			<label for="negara" class="label">{t('charts.country')}</label>
			<select id="negara" class="field min-w-52" bind:value={country}>
				{#each countries as item (item.code)}<option value={item.code}>{item.name}</option>{/each}
			</select>
		</div>
	</div>

	{#if charts.error}
		<State kind="error" message={charts.error} onRetry={charts.retry} />
	{:else if charts.loading || !charts.data}
		<State kind="loading" />
	{:else}
		<div class="mt-8 space-y-12">
			<div class="grid gap-10 2xl:grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)]">
				<section class="min-w-0">
					{#if chart.error}
						<State kind="error" message={chart.error} onRetry={chart.retry} />
					{:else if chart.data && context}
						<div class="mb-3 flex flex-wrap items-center justify-between gap-3">
							<h2 class="section-title">{chart.data.title}</h2>
							<div class="flex gap-2">
								<button type="button" class="btn btn-primary" onclick={() => player.play(tracks, 0, context)}>
									<Icon name="play" size={18} />{t('common.play')}
								</button>
								<a href={playlistHref(chart.data.id)} class="btn btn-quiet">{t('common.seeAll')}</a>
							</div>
						</div>
						<TrackList tracks={tracks.slice(0, SHOWN)} label={chart.data.title} {context} onPlay={(i) => player.play(tracks, i, context)} />
					{:else}
						<State kind="loading" />
					{/if}
				</section>
				{#if artists.length}
					<section class="min-w-0">
						<h2 class="section-title mb-3">{t('charts.artists')}</h2>
						<ol class="grid gap-x-6 sm:grid-cols-2">
							{#each artists.slice(0, SHOWN) as artist (artist.id)}
								<li>
									<a href={artistHref(artist.id)} class="flex h-14 items-center gap-3 px-2 hover:bg-surface-2">
										<span class="tabular w-6 flex-none text-right font-display text-sm text-dim">{artist.rank}</span>
										<span class="w-4 flex-none">
											{#if artist.trend === 'up'}
												<Icon name="arrowUp" size={14} class="text-success" /><span class="sr-only">{t('charts.up')}</span>
											{:else if artist.trend === 'down'}
												<Icon name="arrowDown" size={14} class="text-danger" /><span class="sr-only">{t('charts.down')}</span>
											{/if}
										</span>
										<Artwork src={artist.image} seed={artist.name} size={40} corner={0} class="w-10 flex-none rounded-full" />
										<span class="min-w-0">
											<span class="block truncate font-medium">{artist.name}</span>
											<span class="block truncate text-sm text-dim">{artist.detail}</span>
										</span>
									</a>
								</li>
							{/each}
						</ol>
					</section>
				{/if}
			</div>
			{#each playlists as shelf (shelf.title)}
				<Carousel title={shelf.title}>
					{#each shelf.items as item, i (i)}<ItemCard {item} />{/each}
				</Carousel>
			{/each}
			{#if genreGroup}<GenreGrid group={{ ...genreGroup, title: t('charts.genres') }} />{/if}
		</div>
	{/if}
</div>
