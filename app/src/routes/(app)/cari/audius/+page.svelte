<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import { ApiError } from '#lib/api/client.ts';
	import { audiusTracks, searchAudiusVersion } from '#lib/audius.ts';
	import Icon from '#lib/components/Icon.svelte';
	import SearchSources from '#lib/components/SearchSources.svelte';
	import State from '#lib/components/State.svelte';
	import TrackList from '#lib/components/TrackList.svelte';
	import { playTrack } from '#lib/commands.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { isTauri } from '#lib/platform.ts';
	import type { TrackRef } from '#lib/player/types.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { audiusHref, fromYouTube, trackHref } from '#lib/tracks.ts';
	import { ytApi } from '#lib/yt/api.ts';

	interface Results {
		original: TrackRef | null;
		match: TrackRef | null;
		tracks: TrackRef[];
	}

	const results = new Resource<Results>();
	const query = $derived(page.url.searchParams.get('q')?.trim().slice(0, 200) ?? '');
	const video = $derived(page.url.searchParams.get('video') ?? '');
	let text = $state('');

	$effect(() => {
		text = query;
	});

	$effect(() => {
		const [q, id] = [query, video];
		if (!isTauri) untrack(() => void results.load(() => search(q, id)));
	});

	async function search(q: string, id: string): Promise<Results> {
		if (!id) return { original: null, match: null, tracks: await audiusTracks(q) };
		if (!/^[\w-]{11}$/.test(id)) throw new ApiError(400, 'not_found', 'Invalid YouTube track ID');
		const [song] = await ytApi.tracks([id], AbortSignal.timeout(12_000));
		if (!song) throw new ApiError(404, 'not_found', 'YouTube track not found');
		const original = fromYouTube(song);
		return { original, ...(await searchAudiusVersion(original)) };
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		const q = text.trim();
		void goto(audiusHref(q ? { q } : undefined), { reset: false });
	}
</script>

<svelte:head><title>Audius · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-[88rem] px-5 pt-6 pb-12 sm:px-8">
	<SearchSources source="audius" {query} />
	{#if isTauri}
		<State kind="empty" message={t('audius.webOnly')} />
	{:else}
		<h1 class="mt-6 font-display text-2xl font-semibold">Audius</h1>
		<p class="mt-1 text-sm text-dim">{t('audius.hint')}</p>
		<form class="mt-4 flex max-w-2xl gap-2" role="search" onsubmit={submit}>
			<label class="sr-only" for="audius-query">{t('audius.search')}</label>
			<input
				id="audius-query"
				type="search"
				class="field min-w-0 flex-1"
				placeholder={t('audius.placeholder')}
				bind:value={text}
				maxlength="200"
				enterkeyhint="search"
			/>
			<button type="submit" class="btn"><Icon name="search" size={18} />{t('nav.search')}</button>
		</form>

		{#if results.loading || (!results.data && !results.error)}
			<State kind="loading" message={t('search.searching')} />
		{:else if results.error}
			<State kind="error" message={results.error} onRetry={results.retry} />
		{:else if results.data}
			{@const { original, match, tracks } = results.data}
			{#if original}
				<section class="mt-6 max-w-2xl border border-line bg-surface p-4">
					<h2 class="section-title">{original.title}</h2>
					<p class="mt-1 text-sm text-dim">{match ? t('audius.match', { artist: match.artist }) : t('audius.noMatch')}</p>
					<div class="mt-3 flex flex-wrap gap-2">
						{#if match}
							<button type="button" class="btn btn-primary" onclick={() => playTrack(match)}>
								<Icon name="play" size={18} />{t('audius.play')}
							</button>
						{/if}
						<a class="btn" href={trackHref(video)}>{t('audius.original')}</a>
					</div>
				</section>
			{/if}
			{#if tracks.length}
				{@const title = t(original ? 'audius.otherResults' : query ? 'audius.results' : 'audius.trending')}
				<section class="mt-8">
					<h2 class="section-title mb-3">{title}</h2>
					<TrackList {tracks} label={title} showAlbum={false} showArtwork />
				</section>
			{:else if !original}
				<State kind="empty" icon="search" message={query ? t('search.noResults', { q: query }) : t('audius.empty')} />
			{/if}
		{/if}
	{/if}
</div>
