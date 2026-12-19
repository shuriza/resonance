<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CollectionHeader from '#lib/components/CollectionHeader.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { libraryHref } from '#lib/components/shell/nav.ts';
	import { contextOf, queueLast } from '#lib/commands.ts';
	import { formatTotal } from '#lib/format.ts';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { collection, type LocalPlaylist } from '#lib/stores/collection.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';

	const playlist = $derived(collection.playlist(page.params.id!));
	let editing = $state(false);
	let deleting = $state(false);
	let busy = $state(false);
	let title = $state('');
	let description = $state('');

	function startEdit(item: LocalPlaylist) {
		title = item.title;
		description = item.description;
		editing = true;
	}

	async function persist(change: Promise<boolean>) {
		const done = await change;
		if (!done) toasts.error(errorText('storage_full'));
		return done;
	}

	async function rename(event: SubmitEvent) {
		event.preventDefault();
		if (!playlist || !title.trim() || busy) return;
		busy = true;
		try {
			if (await persist(collection.rename(playlist.id, title, description))) editing = false;
		} finally {
			busy = false;
		}
	}

	async function remove(item: LocalPlaylist) {
		if (busy) return;
		const index = collection.playlists.findIndex(({ id }) => id === item.id);
		busy = true;
		try {
			if (!(await persist(collection.deletePlaylist(item.id)))) return;
			deleting = false;
			toasts.show(t('playlist.deleted'), {
				action: { label: t('common.undo'), run: () => void persist(collection.restorePlaylist(item, index)) }
			});
			await goto(libraryHref());
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{playlist?.title ?? t('common.playlist')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-6xl px-5 pt-8 pb-12 sm:px-8">
	<a href={libraryHref()} class="btn btn-quiet mb-5"><Icon name="chevronLeft" size={18} />{t('library.title')}</a>
	{#if !collection.ready}
		<State kind="loading" />
	{:else if !playlist}
		<h1 class="font-display text-3xl font-semibold">{t('common.playlist')}</h1>
		<State kind="empty" icon="library" message={t('playlist.localMissing')} />
	{:else}
		{@const item = playlist}
		{@const context = contextOf.local(item.id, item.title)}
		{@const playing = player.isContext(context.key) && player.isPlaying}
		{@const total = item.tracks.reduce((ms, track) => ms + (track.durationMs ?? 0), 0)}
		<CollectionHeader title={item.title} kind={t('playlist.onDevice')} covers={item.tracks.slice(0, 4).map((track) => track.artworkUrl)}>
			{#snippet meta()}
				<span>{t('common.tracks', { n: item.tracks.length })}</span>
				{#if total}<span>· {formatTotal(total)}</span>{/if}
			{/snippet}
			{#snippet actions()}
				<button
					type="button"
					class="btn btn-primary"
					disabled={!item.tracks.length}
					onclick={() => (player.isContext(context.key) ? player.toggle() : player.play(item.tracks, 0, context))}
				>
					<Icon name={playing ? 'pause' : 'play'} size={18} />{t(playing ? 'common.pause' : 'library.playAll')}
				</button>
				<button type="button" class="btn" disabled={!item.tracks.length} onclick={() => player.shuffle(item.tracks, context)}>
					<Icon name="shuffle" size={18} />{t('common.shuffle')}
				</button>
				<Menu
					label={t('track.actionsFor', { title: item.title })}
					items={() => [
						{ label: t('playlist.editTitle'), icon: 'tune', onSelect: () => startEdit(item) },
						...(item.tracks.length
							? [{ label: t('track.addToQueue'), icon: 'queue' as const, onSelect: () => queueLast(item.tracks) }]
							: []),
						{ label: t('common.delete'), icon: 'trash', onSelect: () => (deleting = true) }
					]}
				/>
			{/snippet}
		</CollectionHeader>
		{#if item.description}<p class="mt-6 max-w-prose break-words whitespace-pre-line text-dim">{item.description}</p>{/if}
		<div class="hairline mt-8 mb-3"></div>
		{#if item.tracks.length}
			<TrackList
				tracks={item.tracks}
				label={item.title}
				{context}
				showArtwork
				onMove={(from, to) => void persist(collection.moveTrack(item.id, from, to))}
				extra={(_, index) => [
					{
						label: t('track.removeFromPlaylist'),
						icon: 'trash',
						onSelect: () => void persist(collection.removeTrack(item.id, index))
					}
				]}
			/>
		{:else}
			<State kind="empty" message={t('playlist.empty')}>
				<a href={resolve('/(app)/cari')} class="btn">{t('nav.search')}</a>
			</State>
		{/if}
	{/if}
</div>

<Dialog bind:open={editing} title={t('playlist.editTitle')}>
	<form id="edit-playlist" class="space-y-4" onsubmit={rename}>
		<div>
			<label for="edit-title" class="label">{t('library.playlistName')}</label>
			<input id="edit-title" class="field" bind:value={title} maxlength="100" required />
		</div>
		<div>
			<label for="edit-description" class="label">{t('library.description')}</label>
			<textarea id="edit-description" class="field min-h-24" bind:value={description} maxlength="500"></textarea>
		</div>
	</form>
	{#snippet footer()}
		<button type="button" class="btn btn-quiet" disabled={busy} onclick={() => (editing = false)}>{t('common.cancel')}</button>
		<button type="submit" form="edit-playlist" class="btn btn-primary" disabled={busy || !title.trim()}>{t('common.save')}</button>
	{/snippet}
</Dialog>

<Dialog bind:open={deleting} title={t('playlist.deleteTitle')}>
	<p>{t('playlist.deleteBody', { title: playlist?.title ?? '' })}</p>
	{#snippet footer()}
		<button type="button" class="btn btn-quiet" disabled={busy} onclick={() => (deleting = false)}>{t('common.cancel')}</button>
		<button type="button" class="btn btn-danger" disabled={busy || !playlist} onclick={() => playlist && void remove(playlist)}>
			{t('common.delete')}
		</button>
	{/snippet}
</Dialog>
