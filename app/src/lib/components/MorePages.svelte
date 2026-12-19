<script lang="ts" generics="T">
	import Sentinel from './Sentinel.svelte';
	import State from './State.svelte';
	import type { Pages } from '#lib/pages.svelte.ts';

	// Ujung daftar `Pages`: memuat lanjutannya sendiri, atau menawarkan coba lagi bila gagal.
	let { pages }: { pages: Pages<T> } = $props();
</script>

{#if pages.error}
	<State kind="error" message={pages.error} onRetry={() => void pages.more()} />
{:else if pages.next}
	<Sentinel onVisible={() => void pages.more()} key={pages.items.length} />
	{#if pages.loading}<State kind="loading" />{/if}
{/if}
