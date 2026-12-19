<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import Shelf from '#lib/components/Shelf.svelte';
	import State from '#lib/components/State.svelte';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { ytApi, type YtBrowse } from '#lib/yt/api.ts';

	const genre = new Resource<YtBrowse>();

	$effect(() => {
		const { params } = page.params;
		void i18n.locale;
		untrack(() => void genre.load(() => ytApi.browse('FEmusic_moods_and_genres_category', params)));
	});

	const title = $derived(genre.data?.title || page.url.searchParams.get('judul') || t('search.genres'));
</script>

<svelte:head><title>{title} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-[88rem] px-5 pt-8 pb-12 sm:px-8">
	<h1 class="font-display text-4xl font-bold lg:text-6xl">{title}</h1>
	{#if genre.error}
		<State kind="error" message={genre.error} onRetry={genre.retry} />
	{:else if genre.loading || !genre.data}
		<State kind="loading" />
	{:else}
		<div class="mt-10 space-y-12">
			{#each genre.data.shelves as shelf, i (i)}
				<Shelf {shelf} />
			{:else}
				<State kind="empty" message={t('search.genreEmpty')} />
			{/each}
		</div>
	{/if}
</div>
