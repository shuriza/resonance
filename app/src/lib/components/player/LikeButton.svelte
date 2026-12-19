<script lang="ts">
	import Icon from '../Icon.svelte';
	import { toggleLike } from '#lib/commands.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';

	let { size = 20 }: { size?: number } = $props();

	const track = $derived(player.track);
	const liked = $derived(!!track && collection.isLiked(track.source));
</script>

<button
	type="button"
	class="icon-btn {liked ? 'text-text' : ''}"
	aria-pressed={liked}
	aria-label={t(liked ? 'track.unlike' : 'track.like')}
	disabled={!track}
	onclick={() => track && void toggleLike(track)}
>
	<Icon name={liked ? 'heartFill' : 'heart'} {size} />
</button>
