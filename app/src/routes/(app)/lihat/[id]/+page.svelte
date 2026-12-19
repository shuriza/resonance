<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import CardGrid from '#lib/components/CardGrid.svelte';
	import Shelf from '#lib/components/Shelf.svelte';
	import State from '#lib/components/State.svelte';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { ytApi, type YtBrowse } from '#lib/yt/api.ts';

	// Halaman "lihat semua" untuk rak yang tidak punya halaman sendiri: diskografi, rilis baru, video.
	const list = new Resource<YtBrowse>();

	$effect(() => {
		const { id } = page.params;
		const params = page.url.searchParams.get('params') ?? undefined;
		void i18n.locale;
		untrack(() => void list.load(() => ytApi.browse(id!, params)));
	});

	const shelf = $derived(page.url.searchParams.get('judul'));
	const title = $derived([list.data?.title, shelf].filter((part, i, all) => part && all.indexOf(part) === i).join(': '));
</script>

<svelte:head><title>{title || t('common.seeAll')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-[88rem] px-5 pt-8 pb-12 sm:px-8">
	<h1 class="font-display text-3xl font-semibold">{title || t('common.seeAll')}</h1>
	{#if list.error}
		<State kind="error" message={list.error} onRetry={list.retry} />
	{:else if list.loading || !list.data}
		<State kind="loading" />
	{:else if list.data.shelves.length === 1}
		<div class="mt-8"><CardGrid items={list.data.shelves[0].items} /></div>
	{:else}
		<div class="mt-10 space-y-12">
			{#each list.data.shelves as item, i (i)}
				<Shelf shelf={item} />
			{:else}
				<State kind="empty" message={t('search.genreEmpty')} />
			{/each}
		</div>
	{/if}
</div>
