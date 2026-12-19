<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';

	// Teks panjang (deskripsi album, biografi) yang dipotong sampai diminta lengkap.
	let { text, lines = 3 }: { text: string; lines?: number } = $props();

	let open = $state(false);
	let box: HTMLElement | undefined = $state();
	let overflowing = $state(false);

	$effect(() => {
		void text;
		if (!box || open) return;
		const observer = new ResizeObserver(() => box && !open && (overflowing = box.scrollHeight > box.clientHeight + 2));
		observer.observe(box);
		return () => observer.disconnect();
	});
</script>

<div class="max-w-prose">
	<p
		bind:this={box}
		class="leading-relaxed whitespace-pre-line text-dim {open ? '' : 'overflow-hidden'}"
		style={open ? undefined : `display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: ${lines}`}
	>
		{text}
	</p>
	{#if overflowing || open}
		<button type="button" class="mt-1 min-h-9 text-sm font-semibold underline-offset-4 hover:underline" onclick={() => (open = !open)}>
			{t(open ? 'common.showLess' : 'common.showMore')}
		</button>
	{/if}
</div>
