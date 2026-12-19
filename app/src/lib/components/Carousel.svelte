<script lang="ts">
	import type { Snippet } from 'svelte';
	import { ms } from '#lib/motion.ts';
	import Icon from './Icon.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';

	// Rak yang digeser ke samping. Layar sentuh menggeser dengan jari; di komputer ada tombol panah, yang
	// hanya aktif bila masih ada isi di arah itu.
	let {
		title,
		subtitle,
		href,
		heading = 2,
		children
	}: {
		title: string;
		subtitle?: string | null;
		/** Halaman "lihat semua". */
		href?: string | null;
		heading?: 2 | 3;
		children: Snippet;
	} = $props();

	let track: HTMLElement | undefined = $state();
	let edges = $state({ start: true, end: true });

	function measure() {
		if (!track) return;
		const { scrollLeft, clientWidth, scrollWidth } = track;
		edges = { start: scrollLeft <= 4, end: scrollLeft + clientWidth >= scrollWidth - 4 };
	}

	$effect(() => {
		if (!track) return;
		const observer = new ResizeObserver(measure);
		observer.observe(track);
		for (const child of track.children) observer.observe(child);
		return () => observer.disconnect();
	});

	function page(direction: 1 | -1) {
		track?.scrollBy({ left: direction * track.clientWidth * 0.85, behavior: ms(1) ? 'smooth' : 'auto' });
	}
</script>

<section>
	<div class="mb-4 flex items-end justify-between gap-4">
		<div class="min-w-0">
			{#if subtitle}<p class="truncate text-sm text-dim">{subtitle}</p>{/if}
			<svelte:element this={`h${heading}`} class="section-title truncate">
				{#if href}<a {href} class="hover:underline">{title}</a>{:else}{title}{/if}
			</svelte:element>
		</div>
		<div class="flex flex-none items-center gap-1">
			{#if href}
				<a {href} class="btn btn-quiet min-h-9 px-3 text-sm text-dim" aria-label="{t('common.seeAll')}: {title}">{t('common.seeAll')}</a>
			{/if}
			{#if !edges.start || !edges.end}
				<span class="hidden gap-1 md:flex">
					<button
						type="button"
						class="icon-btn h-9 w-9 bg-surface"
						aria-label={t('common.scrollBack', { title })}
						disabled={edges.start}
						onclick={() => page(-1)}
					>
						<Icon name="chevronLeft" size={18} />
					</button>
					<button
						type="button"
						class="icon-btn h-9 w-9 bg-surface"
						aria-label={t('common.scrollForward', { title })}
						disabled={edges.end}
						onclick={() => page(1)}
					>
						<Icon name="chevronRight" size={18} />
					</button>
				</span>
			{/if}
		</div>
	</div>
	<div bind:this={track} class="scroll-x" onscroll={measure}>
		{@render children()}
	</div>
</section>
