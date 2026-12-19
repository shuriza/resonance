<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import CollectionHeader from '#lib/components/CollectionHeader.svelte';
	import Expandable from '#lib/components/Expandable.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import Shelf from '#lib/components/Shelf.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { contextOf, copyToPlaylist, queueLast, queueNext, share, toggleSaved } from '#lib/commands.ts';
	import { formatTotal } from '#lib/format.ts';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';
	import { albumHref, artistHref, fromYouTube } from '#lib/tracks.ts';
	import { ytApi, type YtAlbum } from '#lib/yt/api.ts';

	const album = new Resource<YtAlbum>();

	$effect(() => {
		const { id } = page.params;
		void i18n.locale;
		untrack(() => void album.load(() => ytApi.album(id!)));
	});

	const tracks = $derived((album.data?.tracks ?? []).map(fromYouTube));
	const plays = $derived((album.data?.tracks ?? []).map((track) => track.plays));
	const context = $derived(album.data && contextOf.album(album.data.id, album.data.title));
	const total = $derived(tracks.reduce((sum, track) => sum + (track.durationMs ?? 0), 0));
	const active = $derived(!!context && player.isContext(context.key));
</script>

<svelte:head><title>{album.data?.title ?? t('common.album')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-6xl px-5 pt-8 pb-12 sm:px-8">
	{#if album.error}
		<State kind="error" message={album.error} onRetry={album.retry} />
	{:else if album.loading || !album.data}
		<State kind="loading" />
	{:else if context}
		{@const data = album.data}
		{@const saved = collection.isSaved(data.id)}
		<CollectionHeader title={data.title} kind={data.detail ?? t('common.album')} covers={[data.image]}>
			{#snippet meta()}
				{#each data.artists as artist, i (i)}
					{#if artist.id}
						<a href={artistHref(artist.id)} class="font-semibold text-text hover:underline">{artist.name}</a>
					{:else}
						<span class="font-semibold text-text">{artist.name}</span>
					{/if}
				{/each}
				<span>{t('common.tracks', { n: tracks.length })}</span>
				{#if total}<span>{formatTotal(total)}</span>{/if}
			{/snippet}
			{#snippet actions()}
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
				<button type="button" class="btn" disabled={!tracks.length} onclick={() => player.shuffle(tracks, context)}>
					<Icon name="shuffle" size={18} />{t('common.shuffle')}
				</button>
				<button
					type="button"
					class="btn"
					aria-pressed={saved}
					onclick={() =>
						void toggleSaved({
							type: 'album',
							id: data.id,
							title: data.title,
							subtitle: data.artists.map((artist) => artist.name).join(', '),
							image: data.image ?? undefined
						})}
				>
					<Icon name={saved ? 'bookmarkFill' : 'bookmark'} size={18} />{t(saved ? 'common.saved' : 'common.save')}
				</button>
				<Menu
					label={t('track.actionsFor', { title: data.title })}
					items={() => [
						{ label: t('track.playNext'), icon: 'queueNext', onSelect: () => queueNext(tracks) },
						{ label: t('track.addToQueue'), icon: 'queue', onSelect: () => queueLast(tracks) },
						{ label: t('track.addToPlaylist'), icon: 'playlistAdd', onSelect: () => ui.openAddToPlaylist(tracks) },
						{ label: t('playlist.copy'), icon: 'library', onSelect: () => void copyToPlaylist(data.title, tracks) },
						'separator',
						{ label: t('common.share'), icon: 'share', onSelect: () => void share(data.title, albumHref(data.id)) }
					]}
				/>
			{/snippet}
		</CollectionHeader>
		<div class="hairline mt-8 mb-3"></div>
		{#if tracks.length}
			<TrackList {tracks} label={data.title} {context} detail={(_, i) => plays[i]} />
		{:else}
			<State kind="empty" icon="disc" message={t('album.empty')} />
		{/if}
		{#if data.description}<div class="mt-10"><Expandable text={data.description} /></div>{/if}
		<div class="mt-12 space-y-12">
			{#each data.shelves as shelf, i (i)}<Shelf {shelf} />{/each}
		</div>
	{/if}
</div>
