<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import type { Artist } from '#lib/api/client.ts';
	import { catalogApi } from '#lib/api/endpoints.ts';
	import Artwork from '#lib/components/Artwork.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import MediaCard from '#lib/components/MediaCard.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { contextOf, playPage, toggleSaved } from '#lib/commands.ts';
	import { year } from '#lib/format.ts';
	import { t, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';
	import { fromNada } from '#lib/tracks.ts';

	const artist = new Resource<Artist>();

	$effect(() => {
		const id = page.params.id!;
		untrack(() => void artist.load(() => catalogApi.artist(id)));
	});
</script>

<svelte:head><title>{artist.data?.name ?? t('common.artist')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-6xl px-5 pt-8 pb-12 sm:px-8">
	{#if artist.error}
		<State kind="error" message={artist.error} onRetry={artist.retry} />
	{:else if !artist.data}
		<State kind="loading" />
	{:else}
		{@const data = artist.data}
		{@const tracks = data.topTracks.map(fromNada)}
		{@const context = contextOf.artist(data.id, data.name)}
		{@const saved = collection.isSaved(data.id)}
		<header class="flex flex-wrap items-center gap-6">
			<Artwork
				src={data.avatarUrl ?? data.albums[0]?.coverUrl}
				seed={data.name}
				alt={data.name}
				corner={0}
				eager
				class="w-32 rounded-full sm:w-40"
			/>
			<div class="min-w-0 flex-1">
				<h1 class="font-display text-4xl font-bold break-words lg:text-6xl">{data.name}</h1>
				{#if data.verified}
					<p class="mt-2 flex items-center gap-2 text-sm text-dim">
						<Icon name="shield" size={18} class="text-accent" />{t('artist.verified')}
					</p>
				{/if}
				<div class="mt-5 flex flex-wrap items-center gap-2">
					<button type="button" class="btn btn-primary" disabled={!tracks.length} onclick={() => player.play(tracks, 0, context)}>
						<Icon name="play" size={18} />{t('common.play')}
					</button>
					<button type="button" class="btn" disabled={!tracks.length} onclick={() => player.shuffle(tracks, context)}>
						<Icon name="shuffle" size={18} />{t('common.shuffle')}
					</button>
					<button
						type="button"
						class="btn"
						aria-pressed={saved}
						onclick={() => toggleSaved({ type: 'artist', id: data.id, title: data.name, image: data.avatarUrl ?? undefined })}
					>
						<Icon name={saved ? 'bookmarkFill' : 'bookmark'} size={18} />{t(saved ? 'common.saved' : 'common.save')}
					</button>
					{#if auth.signedIn}
						<Menu
							label={t('track.actionsFor', { title: data.name })}
							items={() => [
								{ label: t('track.report'), icon: 'flag', onSelect: () => ui.openReport({ type: 'artist', id: data.id, label: data.name }) }
							]}
						/>
					{/if}
				</div>
			</div>
		</header>
		{#if data.bio}<p class="mt-6 max-w-prose leading-relaxed whitespace-pre-line text-dim">{data.bio}</p>{/if}

		{#if data.topTracks.length}
			<section class="mt-10">
				<h2 class="section-title mb-3">{t('artist.topTracks')}</h2>
				<TrackList label={t('artist.topTracks')} {tracks} {context} />
			</section>
		{/if}
		<section class="mt-12">
			<h2 class="section-title mb-4">{t('artist.discography')}</h2>
			{#if data.albums.length}
				<div class="flex flex-wrap gap-x-5 gap-y-8">
					{#each data.albums as album (album.id)}
						<MediaCard
							href={resolve('/(app)/album/[id]', { id: album.id })}
							title={album.title}
							subtitle="{t(`common.${album.albumType}` as MessageKey)}, {year(album.releaseAt)}"
							cover={album.coverUrl}
							onPlay={() => playPage('album', album.id)}
						/>
					{/each}
				</div>
			{:else}
				<State kind="empty" icon="disc" message={t('artist.noReleases')} />
			{/if}
		</section>
	{/if}
</div>
