<script lang="ts">
	import Artwork from '../Artwork.svelte';
	import type { TrackRef } from '#lib/player/types.ts';
	import { stage } from '#lib/stores/stage.svelte.ts';

	let { track, class: className = '' }: { track: TrackRef; class?: string } = $props();
</script>

<div class="h-[200px] w-full shrink-0 {className}" {@attach stage.slot('dock')}>
	<Artwork src={track.artworkUrl} seed={track.title} size={360} wide corner={0} class="h-full w-full" />
</div>
