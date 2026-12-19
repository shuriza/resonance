<script lang="ts">
	import Artwork from './Artwork.svelte';
	import Icon from './Icon.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';

	let {
		href,
		title,
		subtitle,
		cover,
		round = false,
		wide = false,
		active = false,
		playing = false,
		onPlay
	}: {
		href: string;
		title: string;
		subtitle?: string | null;
		cover?: string | null;
		/** Foto artis: bulat, tanpa sudut terpotong. */
		round?: boolean;
		/** Gambar video 16:9. */
		wide?: boolean;
		/** Halaman ini sedang menjadi isi antrean. */
		active?: boolean;
		playing?: boolean;
		onPlay?: () => void;
	} = $props();
</script>

<div class="group relative flex-none {wide ? 'w-56 sm:w-64' : 'w-36 sm:w-44'}">
	<a {href} class="block focus-visible:outline-offset-4">
		<Artwork src={cover} seed={title} size={wide ? 256 : 176} {wide} corner={round ? 0 : 12} class={round ? 'rounded-full' : ''} />
		<p class="mt-2 flex items-center gap-2 font-semibold">
			{#if active}<span class="diamond" aria-hidden="true"></span>{/if}
			<span class="truncate" {title}>{title}</span>
		</p>
		{#if subtitle}<p class="line-clamp-2 text-sm text-dim">{subtitle}</p>{/if}
	</a>
	{#if onPlay}
		<!-- Hanya untuk kursor: di layar sentuh, kartunya membuka halaman yang punya tombol putar. -->
		<button
			type="button"
			class="btn btn-primary absolute right-2 h-11 w-11 p-0 transition-opacity focus-visible:opacity-100 max-md:hidden {wide
				? 'top-[5.5rem]'
				: 'top-[7.75rem]'} {active ? '' : 'opacity-0 group-hover:opacity-100'}"
			aria-label={active && playing ? t('common.pause') : t('track.playTrack', { title })}
			onclick={onPlay}
		>
			<Icon name={active && playing ? 'pause' : 'play'} size={18} />
		</button>
	{/if}
</div>
