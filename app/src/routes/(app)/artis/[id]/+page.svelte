<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import Expandable from '#lib/components/Expandable.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import Shelf from '#lib/components/Shelf.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { contextOf, playPage, queueLast, share, toggleSaved } from '#lib/commands.ts';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { artistHref, fromYouTube, imageSrc, playlistHref, videoIdOf } from '#lib/tracks.ts';
	import { ytApi, type YtArtist } from '#lib/yt/api.ts';

	const artist = new Resource<YtArtist>();

	$effect(() => {
		const { id } = page.params;
		void i18n.locale;
		untrack(() => void artist.load(() => ytApi.artist(id!)));
	});

	const tracks = $derived((artist.data?.topTracks ?? []).map(fromYouTube));
	const plays = $derived((artist.data?.topTracks ?? []).map((track) => track.plays));
	const context = $derived(artist.data && contextOf.artist(artist.data.id, artist.data.name));
	const active = $derived(!!context && player.isContext(context.key));
	const saved = $derived(!!artist.data && collection.isSaved(artist.data.id));
	/** Radio dimulai dari lagu terpopulernya. */
	const seed = $derived(videoIdOf(tracks[0]));
</script>

<svelte:head><title>{artist.data?.name ?? t('common.artist')} · {t('app.name')}</title></svelte:head>

{#if artist.error}
	<div class="px-5 pt-8 sm:px-8"><State kind="error" message={artist.error} onRetry={artist.retry} /></div>
{:else if artist.loading || !artist.data}
	<div class="px-5 pt-8 sm:px-8"><State kind="loading" /></div>
{:else if context}
	{@const data = artist.data}
	<header class="relative isolate flex min-h-[18rem] flex-col justify-end overflow-hidden px-5 pt-24 pb-6 sm:px-8 md:min-h-[24rem]">
		{#if data.image}
			<img
				src={imageSrc(data.image, 1440, 600)}
				alt=""
				width="1440"
				height="600"
				fetchpriority="high"
				referrerpolicy="no-referrer"
				class="absolute inset-0 -z-10 h-full w-full object-cover object-[50%_25%]"
			/>
			<div class="tirai absolute inset-0 -z-10"></div>
		{/if}
		<div class="mx-auto w-full max-w-6xl">
			<h1 class="font-display text-4xl leading-tight font-bold break-words lg:text-7xl">{data.name}</h1>
			{#if data.detail}<p class="mt-1">{data.detail}</p>{/if}
		</div>
	</header>
	<div class="mx-auto max-w-6xl px-5 pb-12 sm:px-8">
		<div class="flex flex-wrap items-center gap-2 py-5">
			<button
				type="button"
				class="btn btn-primary"
				disabled={!tracks.length}
				onclick={() => (active ? player.toggle() : player.play(tracks, 0, context))}
			>
				<Icon name={active && player.isPlaying ? 'pause' : 'play'} size={18} />{t(
					active && player.isPlaying ? 'common.pause' : 'common.play'
				)}
			</button>
			{#if seed}
				<button type="button" class="btn" onclick={() => playPage('radio', seed)}>
					<Icon name="radio" size={18} />{t('track.startRadio')}
				</button>
			{/if}
			<button
				type="button"
				class="btn"
				aria-pressed={saved}
				onclick={() =>
					void toggleSaved({ type: 'artist', id: data.id, title: data.name, subtitle: t('common.artist'), image: data.image ?? undefined })}
			>
				<Icon name={saved ? 'bookmarkFill' : 'bookmark'} size={18} />{t(saved ? 'common.saved' : 'common.save')}
			</button>
			<Menu
				label={t('track.actionsFor', { title: data.name })}
				items={() => [
					{ label: t('track.addToQueue'), icon: 'queue', onSelect: () => queueLast(tracks) },
					{ label: t('common.share'), icon: 'share', onSelect: () => void share(data.name, artistHref(data.id)) }
				]}
			/>
		</div>
		{#if tracks.length}
			<section class="mt-4">
				<h2 class="section-title mb-3">{t('artist.topTracks')}</h2>
				<TrackList {tracks} label={t('artist.topTracks')} {context} showArtwork detail={(_, i) => plays[i]} />
				{#if data.topTracksId}
					<a href={playlistHref(data.topTracksId)} class="btn btn-quiet mt-2 px-3 text-sm">{t('artist.allTracks')}</a>
				{/if}
			</section>
		{/if}
		<div class="mt-12 space-y-12">
			{#each data.shelves as shelf, i (i)}<Shelf {shelf} />{/each}
		</div>
		{#if data.description}
			<section class="mt-12">
				<h2 class="section-title mb-3">{t('artist.about')}</h2>
				<Expandable text={data.description} lines={5} />
			</section>
		{/if}
	</div>
{/if}

<style>
	/* Nama artis selalu di atas bagian yang pekat, apa pun fotonya. */
	.tirai {
		background: linear-gradient(
			to bottom,
			color-mix(in srgb, var(--bg) 30%, transparent) 0%,
			color-mix(in srgb, var(--bg) 55%, transparent) 45%,
			color-mix(in srgb, var(--bg) 90%, transparent) 72%,
			var(--bg) 100%
		);
	}
</style>
