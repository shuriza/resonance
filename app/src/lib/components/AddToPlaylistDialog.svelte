<script lang="ts">
	import Artwork from './Artwork.svelte';
	import Dialog from './Dialog.svelte';
	import Icon from './Icon.svelte';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { collection, type LocalPlaylist } from '#lib/stores/collection.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	let open = $state(false);
	let title = $state('');

	$effect(() => {
		if (ui.addToPlaylist) open = true;
	});
	$effect(() => {
		if (!open) ui.addToPlaylist = null;
	});

	async function addTo(playlist: LocalPlaylist) {
		const tracks = ui.addToPlaylist;
		if (!tracks) return;
		open = false;
		const added = await collection.addTracks(playlist.id, tracks);
		if (added === null) toasts.error(errorText('storage_full'));
		else toasts.show(t(added ? 'library.addedTo' : 'library.alreadyIn', { title: playlist.title }));
	}

	async function create(event: SubmitEvent) {
		event.preventDefault();
		const tracks = ui.addToPlaylist;
		const name = title.trim();
		if (!tracks || !name) return;
		open = false;
		title = '';
		if (await collection.createPlaylist(name, tracks)) toasts.show(t('library.addedTo', { title: name }));
		else toasts.error(errorText('storage_full'));
	}
</script>

<Dialog bind:open title={t('track.addToPlaylist')}>
	<form class="flex items-end gap-2" onsubmit={create}>
		<div class="flex-1">
			<label for="new-playlist" class="label">{t('library.newPlaylist')}</label>
			<input id="new-playlist" class="field" bind:value={title} maxlength="100" placeholder={t('library.playlistName')} />
		</div>
		<button type="submit" class="btn" disabled={!title.trim()}><Icon name="plus" size={18} />{t('library.create')}</button>
	</form>
	{#if collection.playlists.length}
		<ul class="mt-4 max-h-72 overflow-y-auto border-t border-line pt-2">
			{#each collection.playlists as playlist (playlist.id)}
				<li>
					<button
						type="button"
						class="flex min-h-14 w-full items-center gap-3 px-2 text-left hover:bg-surface-2"
						onclick={() => void addTo(playlist)}
					>
						<Artwork src={playlist.tracks[0]?.artworkUrl} seed={playlist.title} size={40} corner={4} class="w-10 flex-none" />
						<span class="min-w-0 flex-1 truncate font-medium">{playlist.title}</span>
						<span class="flex-none text-sm text-dim">{t('common.tracks', { n: playlist.tracks.length })}</span>
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</Dialog>
