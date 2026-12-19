<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import type { Album } from '#lib/api/client.ts';
	import { catalogApi } from '#lib/api/endpoints.ts';
	import CollectionHeader from '#lib/components/CollectionHeader.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { contextOf, queueLast, toggleSaved } from '#lib/commands.ts';
	import { formatDate, formatTotal } from '#lib/format.ts';
	import { t, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';
	import { fromNada } from '#lib/tracks.ts';

	const album = new Resource<Album>();

	$effect(() => {
		const id = page.params.id!;
		untrack(() => void album.load(() => catalogApi.album(id)));
	});
</script>

<svelte:head><title>{album.data?.title ?? t('common.album')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-6xl px-5 pt-8 pb-12 sm:px-8">
	{#if album.error}
		<State kind="error" message={album.error} onRetry={album.retry} />
	{:else if !album.data}
		<State kind="loading" />
	{:else}
		{@const data = album.data}
		{@const tracks = data.tracks.map(fromNada)}
		{@const context = contextOf.album(data.id, data.title)}
		{@const saved = collection.isSaved(data.id)}
		<CollectionHeader title={data.title} kind={t(`common.${data.albumType}` as MessageKey)} covers={[data.coverUrl]}>
			{#snippet meta()}
				<a href={resolve('/(app)/artis/[id]', { id: data.artist.id })} class="font-semibold text-text hover:underline">
					{data.artist.name}
				</a>
				<span>{t('album.released', { date: formatDate(data.releaseAt) })}</span>
				<span>{t('common.tracks', { n: data.tracks.length })}</span>
				<span>{formatTotal(data.durationMs)}</span>
			{/snippet}
			{#snippet actions()}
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
					onclick={() =>
						toggleSaved({ type: 'album', id: data.id, title: data.title, image: data.coverUrl ?? undefined, subtitle: data.artist.name })}
				>
					<Icon name={saved ? 'check' : 'plus'} size={18} />{saved ? t('common.saved') : t('album.saveAlbum')}
				</button>
				<Menu
					label={t('track.actionsFor', { title: data.title })}
					items={() => [
						...(tracks.length
							? [
									{ label: t('track.addToQueue'), icon: 'queue' as const, onSelect: () => queueLast(tracks) },
									{ label: t('track.addToPlaylist'), icon: 'library' as const, onSelect: () => ui.openAddToPlaylist(tracks) }
								]
							: []),
						...(auth.signedIn
							? [
									{
										label: t('track.report'),
										icon: 'flag' as const,
										onSelect: () => ui.openReport({ type: 'album', id: data.id, label: data.title })
									}
								]
							: [])
					]}
				/>
			{/snippet}
		</CollectionHeader>
		<div class="hairline mt-8 mb-3"></div>
		<TrackList label={data.title} showAlbum={false} {tracks} {context} />
	{/if}
</div>
