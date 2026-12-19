<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { CharacterScene } from '#lib/stores/characters.svelte.ts';

	let { scene }: { scene: CharacterScene | null } = $props();
</script>

{#if scene?.credit}
	<p class="text-xs text-dim">
		{#if scene.creditUrl}
			<a href={scene.creditUrl} target="_blank" rel="noreferrer" class="underline-offset-4 hover:text-text hover:underline">
				{t('character.creditLine', { credit: scene.credit })}
			</a>
		{:else}
			{t('character.creditLine', { credit: scene.credit })}
		{/if}
	</p>
{/if}
