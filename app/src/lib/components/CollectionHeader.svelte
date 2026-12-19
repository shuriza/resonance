<script lang="ts">
	import type { Snippet } from 'svelte';
	import Artwork from './Artwork.svelte';

	// Kepala halaman album dan playlist: sampul besar sebagai titik fokus layar.
	let {
		title,
		kind,
		covers,
		meta,
		actions
	}: { title: string; kind: string; covers: (string | null | undefined)[]; meta: Snippet; actions: Snippet } = $props();

	const mosaic = $derived(covers.filter(Boolean).length >= 4 ? covers.filter(Boolean).slice(0, 4) : null);
</script>

<header class="grid items-end gap-6 sm:grid-cols-[minmax(0,13rem)_1fr] lg:grid-cols-[minmax(0,15rem)_1fr] lg:gap-8">
	<div class="max-w-56 sm:max-w-none">
		{#if mosaic}
			<div class="chamfer grid grid-cols-2" style="--c: 26px">
				{#each mosaic as cover, i (i)}<Artwork src={cover} seed={title} size={120} corner={0} eager={i === 0} />{/each}
			</div>
		{:else}
			<Artwork src={covers[0]} seed={title} alt={title} size={240} corner={26} eager />
		{/if}
	</div>
	<div class="min-w-0">
		<p class="text-sm text-dim">{kind}</p>
		<h1 class="mt-1 line-clamp-3 font-display text-3xl leading-tight font-bold break-words lg:text-5xl">{title}</h1>
		<div class="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1 text-dim">{@render meta()}</div>
		<div class="mt-6 flex flex-wrap items-center gap-2">{@render actions()}</div>
	</div>
</header>
