<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { ApiError } from '#lib/api/client.ts';
	import Artwork from '#lib/components/Artwork.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import State from '#lib/components/State.svelte';
	import { libraryHref } from '#lib/components/shell/nav.ts';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import type { TrackRef } from '#lib/player/types.ts';
	import { collection, PLAYLIST_LIMIT, type SavedItem } from '#lib/stores/collection.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';
	import { fromYouTube } from '#lib/tracks.ts';
	import { ytApi, wholePlaylist } from '#lib/yt/api.ts';
	import { parseYouTubeLink } from '#lib/yt/link.ts';

	type Candidate =
		| { type: 'playlist' | 'album'; title: string; image?: string; description?: string; tracks: TrackRef[]; unavailable?: number }
		| { type: 'artist'; title: string; image?: string; item: Omit<SavedItem, 'at'> }
		| { type: 'track'; title: string; image?: string; track: TrackRef };

	let link = $state(untrack(() => page.url.searchParams.get('url') ?? ''));
	let result = $state.raw<Candidate | null>(null);
	let error = $state<string | null>(null);
	let loading = $state(false);
	let saving = $state(false);
	let count = $state(0);
	let request: AbortController | null = null;

	onDestroy(() => request?.abort());

	async function lookup(event: SubmitEvent) {
		event.preventDefault();
		if (loading || saving) return;
		result = null;
		error = null;
		const target = parseYouTubeLink(link);
		if (!target) return void (error = t('import.invalid'));
		if (target.type === 'private') return void (error = errorText('private_playlist'));

		const controller = new AbortController();
		request = controller;
		const { signal } = controller;
		loading = true;
		count = 0;
		try {
			if (target.type === 'artist' || target.type === 'name') {
				const id = target.type === 'name' ? (await ytApi.resolve(target.url, signal)).id : target.id;
				const artist = await ytApi.artist(id, signal);
				result = {
					type: 'artist',
					title: artist.name,
					image: artist.image ?? undefined,
					item: {
						type: 'artist',
						id: artist.id,
						title: artist.name,
						image: artist.image ?? undefined,
						subtitle: artist.detail ?? undefined
					}
				};
			} else if (target.type === 'track') {
				const [song] = await ytApi.tracks([target.id], signal);
				if (!song) return void (error = t('import.missing'));
				const track = fromYouTube(song);
				result = { type: 'track', title: track.title, image: track.artworkUrl, track };
			} else {
				const data =
					target.type === 'album'
						? await ytApi.album(target.id, signal)
						: await wholePlaylist(target.id, (loaded) => (count = loaded), { signal, limit: PLAYLIST_LIMIT });
				if (!data.tracks.length) return void (error = t('import.empty'));
				result = {
					type: target.type === 'album' || ('albumId' in data && data.albumId) ? 'album' : 'playlist',
					title: data.title,
					image: data.image ?? undefined,
					description: data.description ?? undefined,
					tracks: data.tracks.map(fromYouTube),
					unavailable: 'unavailable' in data ? data.unavailable : undefined
				};
			}
		} catch (err) {
			if (signal.aborted) return;
			const code = err instanceof ApiError ? err.code : null;
			error = code === 'not_found' || code === 'invalid_input' ? t('import.missing') : errorText(code);
		} finally {
			if (request === controller) {
				request = null;
				loading = false;
			}
		}
	}

	async function save(item: Candidate) {
		if (saving || !collection.ready) return;
		saving = true;
		error = null;
		try {
			let href: string;
			if (item.type === 'artist') {
				if (!(await collection.save(item.item))) return void (error = errorText('storage_full'));
				href = libraryHref('tersimpan');
			} else if (item.type === 'track') {
				if (!(await collection.like([item.track]))) return void (error = errorText('storage_full'));
				href = libraryHref('favorit');
			} else {
				const id = await collection.createPlaylist(item.title, item.tracks, item.description);
				if (!id) return void (error = errorText('storage_full'));
				href = resolve('/(app)/pustaka/playlist/[id]', { id });
			}
			toasts.show(t('import.done', { title: item.title }));
			await goto(href);
		} finally {
			saving = false;
		}
	}
</script>

<svelte:head><title>{t('import.title')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-3xl px-5 pt-8 pb-12 sm:px-8">
	<a href={libraryHref()} class="btn btn-quiet mb-5"><Icon name="chevronLeft" size={18} />{t('library.title')}</a>
	<h1 class="font-display text-3xl font-semibold lg:text-4xl">{t('import.title')}</h1>
	<p class="mt-2 max-w-prose text-dim">{t('import.hint')}</p>

	<form class="mt-6" onsubmit={lookup}>
		<label for="youtube-link" class="label">{t('import.link')}</label>
		<div class="flex flex-wrap gap-2 sm:flex-nowrap">
			<input
				id="youtube-link"
				type="text"
				inputmode="url"
				autocomplete="off"
				spellcheck="false"
				class="field min-w-0 sm:flex-1"
				placeholder="https://music.youtube.com/playlist?list=…"
				bind:value={link}
				disabled={loading || saving}
				oninput={() => {
					result = null;
					error = null;
				}}
				required
			/>
			<button type="submit" class="btn {result ? '' : 'btn-primary'}" disabled={loading || saving || !link.trim()}>
				<Icon name="search" size={18} />{t('import.check')}
			</button>
		</div>
		<p class="hint">{t('import.visibility')}</p>
	</form>

	{#if loading}
		<State kind="loading" message={count ? t('import.progress', { n: count }) : t('import.loading')} />
		<button type="button" class="btn" onclick={() => request?.abort()}>{t('common.cancel')}</button>
	{:else if result}
		{@const item = result}
		<section class="mt-6 border-y border-line py-5">
			<div class="flex items-center gap-4">
				<Artwork
					src={item.image}
					seed={item.title}
					size={80}
					corner={item.type === 'artist' ? 0 : 10}
					class="w-20 flex-none {item.type === 'artist' ? 'rounded-full' : ''}"
				/>
				<div class="min-w-0">
					<p class="text-sm text-dim">{t(`common.${item.type}`)}</p>
					<h2 class="mt-1 font-display text-xl font-semibold break-words">{item.title}</h2>
					{#if 'tracks' in item}
						<p class="mt-1 text-sm text-dim">{t('common.tracks', { n: item.tracks.length })}</p>
					{:else if item.type === 'track'}
						<p class="mt-1 text-sm text-dim">{item.track.artist}</p>
					{/if}
				</div>
			</div>
			{#if 'unavailable' in item && item.unavailable}
				<p class="mt-3 text-sm text-dim">{t('playlist.unavailable', { n: item.unavailable })}</p>
			{/if}
			<button type="button" class="btn btn-primary mt-4" disabled={saving || !collection.ready} onclick={() => void save(item)}>
				<Icon name={'tracks' in item ? 'playlistAdd' : item.type === 'artist' ? 'bookmark' : 'heart'} size={18} />
				{t(
					saving
						? 'import.saving'
						: 'tracks' in item
							? 'import.savePlaylist'
							: item.type === 'artist'
								? 'import.saveArtist'
								: 'import.saveTrack'
				)}
			</button>
		</section>
	{/if}
	{#if error}<State kind="error" message={error} />{/if}
</div>
