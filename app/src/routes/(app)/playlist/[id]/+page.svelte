<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { ApiError } from '#lib/api/client.ts';
	import CollectionHeader from '#lib/components/CollectionHeader.svelte';
	import Expandable from '#lib/components/Expandable.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import MorePages from '#lib/components/MorePages.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { contextOf, copyToPlaylist, playPage, playPlaylist, queueLast, share, toggleSaved } from '#lib/commands.ts';
	import { errorText, i18n, t } from '#lib/i18n/index.svelte.ts';
	import type { TrackRef } from '#lib/player/types.ts';
	import { Pages } from '#lib/pages.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';
	import { albumHref, artistHref, fromYouTube, playlistHref } from '#lib/tracks.ts';
	import { wholePlaylist, ytApi, type YtPlaylist } from '#lib/yt/api.ts';

	const playlist = new Resource<YtPlaylist>();
	const pages = new Pages<TrackRef>();
	let copying = $state(false);

	$effect(() => {
		const { id } = page.params;
		void i18n.locale;
		untrack(
			() =>
				void playlist.load(async () => {
					const data = await ytApi.playlist(id!);
					// Tautan "Bagikan" sebuah album sebenarnya menunjuk playlist bawaannya.
					if (data.albumId) void goto(albumHref(data.albumId), { replace: true });
					pages.start(data.tracks.map(fromYouTube), data.next, async (next) => {
						const more = await ytApi.playlistMore(next);
						return { items: more.tracks.map(fromYouTube), next: more.next };
					});
					return data;
				})
		);
	});

	const context = $derived(playlist.data && contextOf.playlist(playlist.data.id, playlist.data.title));
	const active = $derived(!!context && player.isContext(context.key));
	const tracks = $derived(pages.items);

	/** Salinan memuat seluruh lagu, bukan hanya halaman yang sudah digulir. */
	async function copy(data: YtPlaylist) {
		copying = true;
		try {
			const all = await wholePlaylist(data.id);
			const id = await copyToPlaylist(data.title, all.tracks.map(fromYouTube));
			if (id) void goto(resolve('/(app)/pustaka/playlist/[id]', { id }));
		} catch (err) {
			toasts.error(errorText(err instanceof ApiError ? err.code : null));
		} finally {
			copying = false;
		}
	}

	const play = (options: { start?: number; shuffle?: boolean } = {}) =>
		playlist.data && void playPlaylist(playlist.data, tracks, pages.next, options).catch(() => undefined);
</script>

<svelte:head><title>{playlist.data?.title ?? t('common.playlist')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-6xl px-5 pt-8 pb-12 sm:px-8">
	{#if playlist.error}
		<State kind="error" message={playlist.error} onRetry={playlist.retry} />
	{:else if playlist.loading || !playlist.data}
		<State kind="loading" />
	{:else if context}
		{@const data = playlist.data}
		{@const saved = collection.isSaved(data.id)}
		<CollectionHeader title={data.title} kind={t('common.playlist')} covers={[data.image]}>
			{#snippet meta()}
				{#if data.author}
					{#if data.author.id}
						<a href={artistHref(data.author.id)} class="font-semibold text-text hover:underline">{data.author.name}</a>
					{:else}
						<span class="font-semibold text-text">{data.author.name}</span>
					{/if}
				{/if}
				{#if data.detail}<span>{data.detail}</span>{/if}
			{/snippet}
			{#snippet actions()}
				<button type="button" class="btn btn-primary" disabled={!tracks.length} onclick={() => (active ? player.toggle() : play())}>
					<Icon name={active && player.isPlaying ? 'pause' : 'play'} size={18} />{t(
						active && player.isPlaying ? 'common.pause' : 'common.play'
					)}
				</button>
				<button type="button" class="btn" disabled={!tracks.length} onclick={() => play({ shuffle: true })}>
					<Icon name="shuffle" size={18} />{t('common.shuffle')}
				</button>
				<button
					type="button"
					class="btn"
					aria-pressed={saved}
					onclick={() =>
						void toggleSaved({
							type: 'playlist',
							id: data.id,
							title: data.title,
							subtitle: data.author?.name,
							image: data.image ?? undefined
						})}
				>
					<Icon name={saved ? 'bookmarkFill' : 'bookmark'} size={18} />{t(saved ? 'common.saved' : 'common.save')}
				</button>
				<button type="button" class="btn" disabled={copying || !tracks.length} onclick={() => void copy(data)}>
					<Icon name="library" size={18} />{t(copying ? 'playlist.copying' : 'playlist.copy')}
				</button>
				<Menu
					label={t('track.actionsFor', { title: data.title })}
					items={() => [
						{ label: t('track.addToQueue'), icon: 'queue', onSelect: () => queueLast(tracks) },
						{ label: t('track.startRadio'), icon: 'radio', onSelect: () => playPage('radio', data.id) },
						{ label: t('common.share'), icon: 'share', onSelect: () => void share(data.title, playlistHref(data.id)) }
					]}
				/>
			{/snippet}
		</CollectionHeader>
		{#if data.description}<div class="mt-6"><Expandable text={data.description} lines={2} /></div>{/if}
		<div class="hairline mt-8 mb-3"></div>
		{#if tracks.length}
			<TrackList {tracks} label={data.title} {context} showArtwork onPlay={(start) => play({ start })} />
			<MorePages {pages} />
		{:else}
			<State kind="empty" message={t('playlist.emptyRemote')} />
		{/if}
		{#if data.unavailable}<p class="mt-4 text-sm text-dim">{t('playlist.unavailable', { n: data.unavailable })}</p>{/if}
	{/if}
</div>
