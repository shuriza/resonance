<script lang="ts">
	// Batang spektrum bergerak hanya selama lagu berbunyi.
	// Tombol jeda di pemutar sekaligus menghentikan gerakannya.
	let { active = false, bars = 5, class: className = '' }: { active?: boolean; bars?: number; class?: string } = $props();
</script>

<span class="spectrum {className}" class:active aria-hidden="true">
	{#each Array.from({ length: bars }, (_, i) => i) as i (i)}
		<span style="animation-delay: {i * -0.17}s; --rest: {[0.35, 0.6, 0.45, 0.7, 0.4][i % 5]}"></span>
	{/each}
</span>

<style>
	.spectrum {
		display: inline-flex;
		align-items: flex-end;
		gap: 2px;
		height: 14px;
	}
	.spectrum > span {
		width: 3px;
		height: 100%;
		background: var(--accent);
		transform-origin: bottom;
		transform: scaleY(var(--rest));
	}
	.spectrum.active > span {
		animation: pulse 0.9s ease-in-out infinite alternate;
	}
	@keyframes pulse {
		0% {
			transform: scaleY(0.25);
		}
		50% {
			transform: scaleY(1);
		}
		100% {
			transform: scaleY(0.5);
		}
	}
</style>
