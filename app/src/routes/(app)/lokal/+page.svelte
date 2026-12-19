<script lang="ts">
	import { open } from '@tauri-apps/plugin-dialog';
	import Icon from '#lib/components/Icon.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { errorText, t, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import { supportsLocalFiles } from '#lib/platform.ts';
	import { library, trackRefFromLocal, type LocalTrack } from '#lib/stores/library.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';

	type Sort = 'artist' | 'title' | 'album' | 'duration' | 'recent';
	const sorts: { value: Sort; label: MessageKey }[] = [
		{ value: 'artist', label: 'local.sortArtist' },
		{ value: 'title', label: 'local.sortTitle' },
		{ value: 'album', label: 'local.sortAlbum' },
		{ value: 'duration', label: 'local.sortDuration' },
		{ value: 'recent', label: 'local.sortRecent' }
	];

	let query = $state('');
	let sort = $state<Sort>('artist');
	let matches = $state.raw<string[] | null>(null);
	let timer: ReturnType<typeof setTimeout> | undefined;

	// Pencarian dijalankan nada-core di Rust (toleran salah ketik), hasilnya path urut relevansi.
	$effect(() => {
		const q = query.trim();
		void library.tracks;
		clearTimeout(timer);
		if (!q) {
			matches = null;
			return;
		}
		timer = setTimeout(async () => (matches = await library.search(q)), 150);
	});

	const collator = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });
	const list = $derived.by(() => {
		if (matches) {
			const byPath = new Map(library.tracks.map((track) => [track.path, track]));
			return matches.map((path) => byPath.get(path)).filter((track): track is LocalTrack => !!track);
		}
		if (sort === 'artist') return library.tracks;
		const tracks = [...library.tracks];
		if (sort === 'title') tracks.sort((a, b) => collator.compare(a.title, b.title));
		if (sort === 'album')
			tracks.sort((a, b) => collator.compare(a.album || '\uffff', b.album || '\uffff') || (a.trackNumber ?? 0) - (b.trackNumber ?? 0));
		if (sort === 'duration') tracks.sort((a, b) => a.durationMs - b.durationMs);
		if (sort === 'recent') tracks.sort((a, b) => b.modifiedMs - a.modifiedMs);
		return tracks;
	});
	const refs = $derived(list.map(trackRefFromLocal));

	async function addFolder() {
		const path = await open({ directory: true, multiple: false, title: t('local.addFolder') });
		if (typeof path !== 'string') return;
		await library.addFolder(path);
		report();
	}

	async function rescan() {
		await library.rescan();
		report();
	}

	function report() {
		if (library.error) toasts.error(errorText(null));
		else if (library.lastScan)
			toasts.show(t('local.scanDone', { total: library.lastScan.total, changed: library.lastScan.addedOrUpdated }));
	}
</script>

<svelte:head><title>{t('local.title')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-6xl px-5 pt-8 pb-12 sm:px-8">
	<div class="flex flex-wrap items-end justify-between gap-4">
		<div>
			<h1 class="font-display text-3xl font-semibold">{t('local.title')}</h1>
			{#if library.tracks.length}<p class="mt-1 text-dim">{t('local.count', { n: library.tracks.length })}</p>{/if}
		</div>
		{#if supportsLocalFiles}
			<div class="flex flex-wrap gap-2">
				<button type="button" class="btn btn-primary" disabled={!refs.length} onclick={() => player.play(refs)}>
					<Icon name="play" size={18} />{t('local.playAll')}
				</button>
				<button type="button" class="btn" disabled={!refs.length} onclick={() => player.shuffle(refs)}>
					<Icon name="shuffle" size={18} />{t('common.shuffle')}
				</button>
				<button type="button" class="btn" disabled={library.scanning} onclick={addFolder}>
					<Icon name="folder" size={18} />{t('local.addFolder')}
				</button>
				<button type="button" class="btn" disabled={library.scanning || !library.folders.length} onclick={rescan}>
					<Icon name="refresh" size={18} />{t('local.rescan')}
				</button>
			</div>
		{/if}
	</div>

	{#if !supportsLocalFiles}
		<State kind="empty" icon="folder" message={t('local.desktopOnly')} />
	{:else}
		{#if library.folders.length}
			<ul class="mt-5 flex flex-wrap gap-2" aria-label={t('local.folders')}>
				{#each library.folders as folder (folder)}
					<li class="flex items-center gap-1 border border-line bg-surface pl-3 text-sm">
						<span class="max-w-72 truncate" title={folder}>{folder}</span>
						<button
							type="button"
							class="icon-btn h-9 w-9"
							aria-label={t('local.removeFolder', { path: folder })}
							disabled={library.scanning}
							onclick={() => library.removeFolder(folder)}
						>
							<Icon name="close" size={14} />
						</button>
					</li>
				{/each}
			</ul>
		{/if}
		{#if library.scanning}
			<State
				kind="loading"
				message={library.progress
					? t('local.scanning', { processed: library.progress.processed, discovered: library.progress.discovered })
					: t('common.loading')}
			/>
		{:else if library.lastScan?.errors.length}
			<p class="mt-4 text-sm text-dim">{t('local.scanErrors', { n: library.lastScan.errors.length })}</p>
		{/if}

		{#if library.error}
			<State kind="error" message={errorText(null)} onRetry={() => library.refresh()} />
		{:else if !library.loaded}
			<State kind="loading" />
		{:else if !library.tracks.length && !library.scanning}
			<State kind="empty" icon="folder" message={t('local.empty')}>
				<button type="button" class="btn" onclick={addFolder}><Icon name="folder" size={18} />{t('local.addFolder')}</button>
			</State>
		{:else if library.tracks.length}
			<div class="mt-6 mb-3 flex flex-wrap gap-3">
				<div class="min-w-56 flex-1">
					<label for="local-q" class="sr-only">{t('local.search')}</label>
					<input id="local-q" type="search" class="field" bind:value={query} placeholder={t('local.search')} autocomplete="off" />
				</div>
				<div>
					<label for="local-sort" class="sr-only">{t('local.sort')}</label>
					<select id="local-sort" class="field" bind:value={sort} disabled={!!matches}>
						{#each sorts as option (option.value)}<option value={option.value}>{t(option.label)}</option>{/each}
					</select>
				</div>
			</div>
			{#if matches && !list.length}
				<State kind="empty" icon="search" message={t('local.noMatch', { q: query })} />
			{:else}
				<TrackList label={t('local.title')} showArtwork tracks={refs} />
			{/if}
		{/if}
	{/if}
</div>
