<script lang="ts">
	import ItemCard from './ItemCard.svelte';
	import type { YtItem } from '#lib/yt/api.ts';

	let { items }: { items: YtItem[] } = $props();
</script>

<ul class="flex flex-wrap gap-x-5 gap-y-8 max-sm:justify-between max-sm:gap-x-3">
	{#each items as item, i (`${item.type}:${item.id}:${i}`)}<li><ItemCard {item} /></li>{/each}
</ul>
