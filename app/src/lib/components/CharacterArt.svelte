<script lang="ts">
	import { characters } from '#lib/stores/characters.svelte.ts';

	// Gambar karakter memenuhi satu panel (layar masuk). Teks hanya ada di tepi atas dan bawah, jadi
	// tirainya pekat di sana dan bening di tengah.
	const character = $derived(characters.active);
</script>

{#if character}
	<div class="absolute inset-0 -z-10" aria-hidden="true">
		<img
			src={character.image}
			alt=""
			width="1600"
			height={Math.round(1600 / character.ratio)}
			fetchpriority="high"
			class="h-full w-full object-cover"
			style="object-position: {character.focus.x * 100}% {character.focus.y * 100}%"
		/>
		<div class="tirai absolute inset-0"></div>
	</div>
{/if}

<style>
	.tirai {
		background: linear-gradient(
			to bottom,
			color-mix(in srgb, var(--bg) 88%, transparent) 0%,
			color-mix(in srgb, var(--bg) 78%, transparent) 14%,
			transparent 40%,
			transparent 62%,
			color-mix(in srgb, var(--bg) 86%, transparent) 88%,
			color-mix(in srgb, var(--bg) 92%, transparent) 100%
		);
	}
</style>
