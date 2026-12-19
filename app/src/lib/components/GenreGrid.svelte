<script lang="ts">
	import { resolve } from '$app/paths';
	import type { YtGenreGroup } from '#lib/yt/api.ts';

	// Warna setiap genre berasal dari YouTube Music dan hanya menjadi segitiga penanda di sudut, jadi
	// teksnya tetap memakai warna teks biasa.
	let { group, heading = 2 }: { group: YtGenreGroup; heading?: 2 | 3 } = $props();
</script>

<section>
	<svelte:element this={`h${heading}`} class="section-title mb-4">{group.title}</svelte:element>
	<ul class="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4 2xl:grid-cols-6">
		{#each group.items as genre (genre.params)}
			<li>
				<a
					href="{resolve('/(app)/genre/[params]', { params: genre.params })}?judul={encodeURIComponent(genre.title)}"
					class="genre relative flex h-16 items-end overflow-hidden bg-surface p-3 font-display font-semibold hover:bg-surface-2"
					style="--warna: {genre.color ?? 'var(--line-strong)'}"
				>
					<span class="truncate">{genre.title}</span>
				</a>
			</li>
		{/each}
	</ul>
</section>

<style>
	.genre::after {
		content: '';
		position: absolute;
		top: 0;
		right: 0;
		width: 26px;
		height: 26px;
		background: var(--warna);
		clip-path: polygon(0 0, 100% 0, 100% 100%);
	}
</style>
