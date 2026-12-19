<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { downloadBackup, readBackup, restoreBackup } from '#lib/backup.ts';
	import Artwork from '#lib/components/Artwork.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import MediaCard from '#lib/components/MediaCard.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { libraryHref, type LibraryTab } from '#lib/components/shell/nav.ts';
	import { playPage } from '#lib/commands.ts';
	import { formatAgo, formatNumber, formatTotal } from '#lib/format.ts';
	import { errorText, t, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { history, summarize } from '#lib/stores/history.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';
	import { albumHref, artistHref, playlistHref } from '#lib/tracks.ts';

	const tabs: { id?: LibraryTab; label: MessageKey }[] = [
		{ label: 'library.playlists' },
		{ id: 'favorit', label: 'library.favorites' },
		{ id: 'tersimpan', label: 'library.saved' },
		{ id: 'riwayat', label: 'library.history' },
		{ id: 'statistik', label: 'library.stats' }
	];
	const active = $derived(page.params.tab === 'disukai' ? 'favorit' : page.params.tab);
	const links = { album: albumHref, playlist: playlistHref, artist: artistHref };
	const likes = $derived(collection.liked.map(({ track }) => track));
	const recent = $derived(history.recent.map(({ track }) => track));
	const likedContext = $derived({ key: 'suka', title: t('library.liked') });
	const historyContext = $derived({ key: 'riwayat', title: t('library.history') });
	const stats = $derived(active === 'statistik' ? summarize(history.data) : null);

	let creating = $state(false);
	let title = $state('');
	let description = $state('');
	let busy = $state(false);
	let restoring = $state(false);
	let fileInput = $state<HTMLInputElement>();

	async function create(event: SubmitEvent) {
		event.preventDefault();
		if (busy || !title.trim()) return;
		busy = true;
		try {
			const id = await collection.createPlaylist(title, [], description);
			if (!id) return toasts.error(errorText('storage_full'));
			creating = false;
			toasts.show(t('library.created', { title: title.trim() }));
			await goto(resolve('/(app)/pustaka/playlist/[id]', { id }));
		} finally {
			busy = false;
		}
	}

	async function restore(file: File | undefined) {
		if (!file || restoring) return;
		restoring = true;
		try {
			const backup = readBackup(await file.text());
			if (!backup) return toasts.error(t('backup.invalid'));
			if (await restoreBackup(backup)) toasts.show(t('backup.restored'));
			else toasts.error(errorText('storage_full'));
		} catch {
			toasts.error(t('backup.failed'));
		} finally {
			restoring = false;
		}
	}
</script>

<svelte:head><title>{t('library.title')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-6xl px-5 pt-8 pb-12 sm:px-8">
	<header class="flex flex-wrap items-end justify-between gap-4">
		<div>
			<h1 class="font-display text-3xl font-semibold lg:text-4xl">{t('library.title')}</h1>
			<p class="mt-1 text-sm text-dim">{t('library.onDevice')}</p>
		</div>
		<div class="flex flex-wrap gap-2">
			<a href={resolve('/(app)/impor')} class="btn btn-primary"><Icon name="link" size={18} />{t('import.action')}</a>
			<button
				type="button"
				class="btn"
				disabled={!collection.ready}
				onclick={() => {
					title = '';
					description = '';
					creating = true;
				}}
			>
				<Icon name="plus" size={18} />{t('library.newPlaylist')}
			</button>
		</div>
	</header>

	<nav aria-label={t('library.title')} class="scroll-x mt-6 gap-1 border-b border-line">
		{#each tabs as tab (tab.label)}
			<a
				href={libraryHref(tab.id)}
				aria-current={active === tab.id ? 'page' : undefined}
				class="flex min-h-11 flex-none items-center border-b-2 px-3 text-sm {active === tab.id
					? 'border-accent font-semibold text-text'
					: 'border-transparent text-dim hover:text-text'}"
			>
				{t(tab.label)}
			</a>
		{/each}
	</nav>

	{#if !collection.ready || !history.ready}
		<State kind="loading" />
	{:else if active === 'favorit'}
		{#if likes.length}
			<div class="my-5 flex flex-wrap items-center gap-2">
				<button type="button" class="btn btn-primary" onclick={() => player.play(likes, 0, likedContext)}>
					<Icon name="play" size={18} />{t('library.playAll')}
				</button>
				<button type="button" class="btn" onclick={() => player.shuffle(likes, likedContext)}>
					<Icon name="shuffle" size={18} />{t('common.shuffle')}
				</button>
				<span class="text-sm text-dim">{t('common.tracks', { n: likes.length })}</span>
			</div>
			<TrackList tracks={likes} label={t('library.liked')} context={likedContext} showArtwork />
		{:else}
			<State kind="empty" icon="heart" message={t('library.likedEmpty')} />
		{/if}
	{:else if active === 'tersimpan'}
		{#if collection.saved.length}
			<ul class="mt-6 flex flex-wrap gap-x-5 gap-y-8 max-sm:gap-x-3">
				{#each collection.saved as item (`${item.type}:${item.id}`)}
					<li>
						<MediaCard
							href={links[item.type](item.id)}
							title={item.title}
							subtitle={item.subtitle ?? t(`common.${item.type}`)}
							cover={item.image}
							round={item.type === 'artist'}
							onPlay={() => playPage(item.type, item.id)}
						/>
					</li>
				{/each}
			</ul>
		{:else}
			<State kind="empty" icon="bookmark" message={t('library.savedEmpty')} />
		{/if}
	{:else if active === 'riwayat'}
		{#if recent.length}
			<div class="mt-4">
				<TrackList
					tracks={recent}
					label={t('library.history')}
					context={historyContext}
					showArtwork
					detail={(_, index) => formatAgo(history.recent[index].at)}
				/>
			</div>
		{:else}
			<State kind="empty" icon="history" message={t('home.recentEmpty')} />
		{/if}
	{:else if stats}
		<dl class="mt-6 grid grid-cols-2 gap-4 border-y border-line py-5">
			<div>
				<dt class="text-sm text-dim">{t('library.totalPlays')}</dt>
				<dd class="mt-1 font-display text-3xl font-semibold">{formatNumber(stats.plays)}</dd>
			</div>
			<div>
				<dt class="text-sm text-dim">{t('library.listeningTime')}</dt>
				<dd class="mt-1 font-display text-3xl font-semibold">{formatTotal(stats.ms)}</dd>
			</div>
		</dl>
		{#if stats.tracks.length}
			<div class="mt-8 grid gap-8 xl:grid-cols-2">
				<section class="min-w-0">
					<h2 class="section-title mb-3">{t('library.topTracks')}</h2>
					<TrackList
						tracks={stats.tracks.slice(0, 10).map(({ item }) => item)}
						label={t('library.topTracks')}
						showArtwork
						detail={(_, index) => t('stats.playsCount', { n: formatNumber(stats?.tracks[index]?.plays ?? 0) })}
					/>
				</section>
				<section>
					<h2 class="section-title mb-3">{t('library.topArtists')}</h2>
					<ol class="divide-y divide-line">
						{#each stats.artists.slice(0, 10) as { item, plays }, i (item.id ?? item.name)}
							<li class="flex min-h-12 items-center gap-3">
								<span class="w-5 flex-none text-center text-sm text-dim">{i + 1}</span>
								{#if item.id}
									<a href={artistHref(item.id)} class="min-w-0 flex-1 truncate hover:underline">{item.name}</a>
								{:else}
									<span class="min-w-0 flex-1 truncate">{item.name}</span>
								{/if}
								<span class="text-sm text-dim">{t('stats.playsCount', { n: formatNumber(plays) })}</span>
							</li>
						{/each}
					</ol>
				</section>
			</div>
		{:else}
			<State kind="empty" icon="chart" message={t('library.statsEmpty')} />
		{/if}
	{:else}
		<ul class="mt-5 divide-y divide-line border-b border-line">
			<li>
				<a href={libraryHref('favorit')} class="flex min-h-16 items-center gap-3 px-2 hover:bg-surface-2">
					<span class="grid size-11 flex-none place-items-center bg-surface-3 text-accent"><Icon name="heartFill" /></span>
					<span class="min-w-0 flex-1 font-semibold">{t('library.liked')}</span>
					<span class="flex-none text-sm text-dim">{t('common.tracks', { n: likes.length })}</span>
				</a>
			</li>
			{#each collection.playlists as playlist (playlist.id)}
				<li>
					<a
						href={resolve('/(app)/pustaka/playlist/[id]', { id: playlist.id })}
						class="flex min-h-16 items-center gap-3 px-2 hover:bg-surface-2"
					>
						<Artwork src={playlist.tracks[0]?.artworkUrl} seed={playlist.title} size={44} corner={6} class="w-11 flex-none" />
						<span class="min-w-0 flex-1 truncate font-semibold">{playlist.title}</span>
						<span class="flex-none text-sm text-dim">{t('common.tracks', { n: playlist.tracks.length })}</span>
					</a>
				</li>
			{:else}
				<li class="px-2 py-4 text-sm text-dim">{t('library.playlistsEmpty')}</li>
			{/each}
		</ul>
	{/if}

	{#if !active}
		<section class="mt-10 border-t border-line pt-5">
			<h2 class="section-title">{t('backup.title')}</h2>
			<p class="mt-1 max-w-prose text-sm text-dim">{t('backup.hint')}</p>
			<div class="mt-3 flex flex-wrap gap-2">
				<button type="button" class="btn" disabled={!collection.ready || !history.ready} onclick={downloadBackup}>
					<Icon name="download" size={18} />{t('backup.download')}
				</button>
				<button type="button" class="btn" disabled={restoring || !collection.ready || !history.ready} onclick={() => fileInput?.click()}>
					<Icon name="upload" size={18} />{t(restoring ? 'backup.restoring' : 'backup.restore')}
				</button>
				<input
					type="file"
					accept=".json,application/json"
					bind:this={fileInput}
					hidden
					onchange={(event) => {
						const file = event.currentTarget.files?.[0];
						event.currentTarget.value = '';
						void restore(file);
					}}
				/>
			</div>
		</section>
	{/if}
</div>

<Dialog bind:open={creating} title={t('library.newPlaylist')}>
	<form id="create-playlist" class="space-y-4" onsubmit={create}>
		<div>
			<label for="new-title" class="label">{t('library.playlistName')}</label>
			<input id="new-title" class="field" bind:value={title} maxlength="100" required />
		</div>
		<div>
			<label for="new-description" class="label">{t('library.description')}</label>
			<textarea id="new-description" class="field min-h-24" bind:value={description} maxlength="500"></textarea>
		</div>
	</form>
	{#snippet footer()}
		<button type="button" class="btn btn-quiet" disabled={busy} onclick={() => (creating = false)}>{t('common.cancel')}</button>
		<button type="submit" form="create-playlist" class="btn btn-primary" disabled={busy || !title.trim()}>{t('library.create')}</button>
	{/snippet}
</Dialog>
