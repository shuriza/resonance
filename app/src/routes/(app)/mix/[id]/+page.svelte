<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import CollectionHeader from '#lib/components/CollectionHeader.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { contextOf, copyToPlaylist, queueLast } from '#lib/commands.ts';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { blend, pickMixes } from '#lib/mixes.ts';
	import type { QueueContext, TrackRef } from '#lib/player/types.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { history } from '#lib/stores/history.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { fromYouTube, trackKey } from '#lib/tracks.ts';
	import { ytApi } from '#lib/yt/api.ts';

	// Mix satu artis (radio dari lagu pemicunya), atau gabungan beberapa artis favorit (`untukmu`).
	interface Mix {
		title: string;
		subtitle: string;
		context: QueueContext;
		tracks: TrackRef[];
	}

	const mix = new Resource<Mix>();

	async function load(id: string): Promise<Mix> {
		if (id !== 'untukmu') {
			const tracks = (await ytApi.radio(id)).tracks.map(fromYouTube);
			const [first] = tracks;
			const artist = first?.artists?.[0]?.name ?? first?.artist ?? '';
			return {
				title: t('home.mixOf', { artist }),
				subtitle: t('home.mixFrom', { title: first?.title ?? '' }),
				context: contextOf.radio(id, first?.title ?? ''),
				tracks
			};
		}
		await Promise.all([collection.init(), history.init()]);
		const seeds = pickMixes(history.data, collection.liked, Date.now(), 5);
		const radios = await Promise.all(seeds.map((seed) => ytApi.radio(seed.videoId).then((r) => r.tracks.map(fromYouTube))));
		// Lagu yang baru saja didengar tidak perlu diulang di sini.
		const skip = new Set(history.recent.slice(0, 15).map((item) => trackKey(item.track.source)));
		const title = t('home.mixAll');
		return {
			title,
			subtitle: seeds.map((seed) => seed.artist).join(', '),
			context: { key: 'mix:untukmu', title },
			tracks: blend(radios, skip)
		};
	}

	$effect(() => {
		const { id } = page.params;
		void i18n.locale;
		untrack(() => void mix.load(() => load(id!)));
	});

	const active = $derived(!!mix.data && player.isContext(mix.data.context.key));
	const covers = $derived(
		[...new Set((mix.data?.tracks ?? []).filter((track) => !track.video).map((track) => track.artworkUrl))].slice(0, 4)
	);
</script>

<svelte:head><title>{mix.data?.title ?? t('home.mixes')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-6xl px-5 pt-8 pb-12 sm:px-8">
	{#if mix.error}
		<State kind="error" message={mix.error} onRetry={mix.retry} />
	{:else if mix.loading || !mix.data}
		<State kind="loading" message={t('home.mixing')} />
	{:else if !mix.data.tracks.length}
		<State kind="empty" message={t('home.mixEmpty')} />
	{:else}
		{@const data = mix.data}
		<CollectionHeader title={data.title} kind={t('common.mix')} {covers}>
			{#snippet meta()}
				<span>{data.subtitle}</span>
				<span>{t('common.tracks', { n: data.tracks.length })}</span>
			{/snippet}
			{#snippet actions()}
				<button
					type="button"
					class="btn btn-primary"
					onclick={() => (active ? player.toggle() : player.play(data.tracks, 0, data.context))}
				>
					<Icon name={active && player.isPlaying ? 'pause' : 'play'} size={18} />{t(
						active && player.isPlaying ? 'common.pause' : 'common.play'
					)}
				</button>
				<button type="button" class="btn" onclick={() => void copyToPlaylist(data.title, data.tracks)}>
					<Icon name="library" size={18} />{t('playlist.copy')}
				</button>
				<button type="button" class="btn btn-quiet" onclick={() => queueLast(data.tracks)}>
					<Icon name="queue" size={18} />{t('track.addToQueue')}
				</button>
			{/snippet}
		</CollectionHeader>
		<div class="hairline mt-8 mb-3"></div>
		<TrackList tracks={data.tracks} label={data.title} context={data.context} showArtwork />
	{/if}
</div>
