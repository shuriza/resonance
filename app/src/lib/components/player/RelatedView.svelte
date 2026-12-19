<script lang="ts">
	import { untrack } from 'svelte';
	import Shelf from '../Shelf.svelte';
	import State from '../State.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { videoIdOf } from '#lib/tracks.ts';
	import { ytApi, type YtBrowse } from '#lib/yt/api.ts';

	const related = new Resource<YtBrowse>();
	const videoId = $derived(videoIdOf(player.track));

	$effect(() => {
		const id = videoId;
		if (id) untrack(() => void related.load(() => ytApi.related(id)));
	});
</script>

<div class="space-y-8 px-4 py-4">
	{#if !videoId}
		<State kind="empty" icon="radio" message={t(player.track ? 'related.onlyYouTube' : 'player.nothingHint')} />
	{:else if related.error}
		<State kind="error" message={related.error} onRetry={related.retry} />
	{:else if related.loading || !related.data}
		<State kind="loading" />
	{:else}
		{#each related.data.shelves as shelf, i (i)}
			<Shelf {shelf} heading={3} />
		{:else}
			<State kind="empty" icon="radio" message={t('related.empty')} />
		{/each}
	{/if}
</div>
