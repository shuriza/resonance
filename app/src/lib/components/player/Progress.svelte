<script lang="ts">
	import { formatDuration } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';

	let { large = false }: { large?: boolean } = $props();

	let now = $state(performance.now());
	let dragging = $state<number | null>(null);

	// Posisi digerakkan di sisi UI di antara event dari pemutar, empat kali per detik.
	$effect(() => {
		void player.snapshot;
		now = performance.now();
		if (!player.isPlaying) return;
		const id = setInterval(() => (now = performance.now()), 250);
		return () => clearInterval(id);
	});

	const duration = $derived(player.snapshot.durationMs ?? 0);
	const position = $derived(dragging ?? player.positionAt(now));
	const fill = $derived(duration ? Math.min(100, (position / duration) * 100) : 0);
</script>

<div class="w-full {large ? '' : 'flex items-center gap-3'}">
	<span class="tabular w-10 text-right font-display text-xs text-dim {large ? 'hidden' : ''}">{formatDuration(position)}</span>
	<input
		type="range"
		class="range {large ? 'block w-full' : 'flex-1'}"
		min="0"
		max={duration || 1}
		step="1000"
		value={position}
		style="--fill: {fill}%"
		aria-label={t('player.seek')}
		aria-valuetext="{formatDuration(position)} / {formatDuration(duration)}"
		disabled={!player.current || !duration}
		oninput={(e) => (dragging = Number(e.currentTarget.value))}
		onchange={(e) => {
			player.seek(Number(e.currentTarget.value));
			dragging = null;
		}}
	/>
	<span class="tabular w-10 font-display text-xs text-dim {large ? 'hidden' : ''}">{formatDuration(duration)}</span>
	{#if large}
		<div class="tabular mt-1 flex justify-between font-display text-sm text-dim">
			<span>{formatDuration(position)}</span><span>{formatDuration(duration)}</span>
		</div>
	{/if}
</div>
