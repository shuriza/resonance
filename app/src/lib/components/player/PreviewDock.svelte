<script lang="ts">
	import { untrack } from 'svelte';
	import { fade } from 'svelte/transition';
	import Icon from '../Icon.svelte';
	import { ms } from '#lib/motion.ts';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { preview } from '#lib/stores/preview.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	// Cuplikan lagu lain. Bingkai YouTube-nya sendiri, jadi antrean dan posisi lagu utama tidak tersentuh.
	const track = $derived(preview.track);
	const uid = $derived(player.current?.uid ?? null);
	const playing = $derived(player.isPlaying);

	$effect(() => {
		const current = uid;
		const resumed = playing;
		untrack(() => preview.mainChanged(current, resumed));
	});

	$effect(() => {
		if (!ui.floatingPlayerAllowed && track) untrack(() => preview.close());
	});
</script>

{#if track && ui.floatingPlayerAllowed}
	<section
		aria-label={t('preview.title')}
		class="fixed right-4 bottom-[calc(8.5rem+env(safe-area-inset-bottom))] z-[46] w-[17.5rem] border border-line-strong bg-surface md:bottom-[6.5rem]"
		transition:fade={{ duration: ui.floatingPlayerAllowed ? ms(120) : 0 }}
	>
		<div class="flex items-center gap-1 pl-3">
			<p class="min-w-0 flex-1 truncate text-sm">
				<span class="text-dim">{t('preview.title')}:</span> <span class="font-semibold">{track.title}</span>
			</p>
			<button type="button" class="icon-btn" aria-label={t('preview.close')} onclick={() => preview.close()}>
				<Icon name="close" size={18} />
			</button>
		</div>
		<div class="h-[12.5rem] w-full bg-black" {@attach (node) => preview.mount(node)}></div>
		<div class="h-0.5 bg-line" aria-hidden="true">
			<div class="h-full bg-accent" style="width: {preview.progress * 100}%"></div>
		</div>
		<div class="flex items-center justify-between gap-2 py-1.5 pr-1.5 pl-3">
			<p class="min-w-0 truncate text-sm text-dim" role="status">
				{preview.status === 'error' ? errorText(preview.error) : preview.status === 'loading' ? t('player.loading') : track.artist}
			</p>
			<button type="button" class="btn btn-quiet px-3 text-sm" onclick={() => preview.playFull()}>
				<Icon name="play" size={16} />{t('preview.playFull')}
			</button>
		</div>
	</section>
{/if}
