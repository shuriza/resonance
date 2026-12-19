<script lang="ts">
	import State from '../State.svelte';
	import { ms } from '#lib/motion.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { lyrics } from '#lib/stores/lyrics.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';

	let { large = false }: { large?: boolean } = $props();

	lyrics.use();

	let box: HTMLElement | undefined = $state();
	/** Pengguna sedang menggulir sendiri; jangan ditarik kembali ke baris aktif dulu. */
	let browsing = $state(false);
	let timer: ReturnType<typeof setTimeout> | undefined;

	const sheet = $derived(lyrics.sheet);

	function browse() {
		browsing = true;
		clearTimeout(timer);
		timer = setTimeout(() => (browsing = false), 4000);
	}

	$effect(() => {
		const index = lyrics.active;
		if (browsing || index < 0 || !box) return;
		const line = box.querySelector<HTMLElement>(`[data-baris="${index}"]`);
		const scroller = box.closest<HTMLElement>('[data-gulir]') ?? box;
		if (!line) return;
		const offset = line.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
		const top = scroller.scrollTop + offset - scroller.clientHeight * 0.38;
		scroller.scrollTo({ top, behavior: ms(1) ? 'smooth' : 'auto' });
	});
</script>

<section bind:this={box} aria-label={t('player.lyrics')} class="px-4 py-4" onwheel={browse} ontouchmove={browse}>
	{#if !player.track}
		<p class="text-dim">{t('player.nothingHint')}</p>
	{:else if lyrics.status === 'loading' || lyrics.status === 'idle'}
		<State kind="loading" message={t('lyrics.loading')} />
	{:else if lyrics.status === 'error'}
		<State kind="error" message={t('lyrics.failed')} onRetry={() => lyrics.retry()} />
	{:else if !sheet || (!sheet.lines.length && !sheet.plain.some(Boolean))}
		<State kind="empty" icon="lyrics" message={t(sheet?.instrumental ? 'lyrics.instrumental' : 'lyrics.missing')} />
	{:else}
		{#if sheet.lines.length}
			<ol class="font-display font-medium {large ? 'text-2xl leading-snug md:text-3xl' : 'text-lg leading-snug'}">
				{#each sheet.lines as line, i (i)}
					<li data-baris={i}>
						<button
							type="button"
							class="block w-full py-1.5 text-left transition-colors hover:text-text {i === lyrics.active ? 'text-text' : 'text-dim'}"
							aria-current={i === lyrics.active ? 'true' : undefined}
							onclick={() => {
								browsing = false;
								player.seek(line.timeMs);
								if (!player.isPlaying) player.resume();
							}}
						>
							{#if line.text}{line.text}{:else}<span aria-hidden="true">•••</span><span class="sr-only">{t('lyrics.break')}</span>{/if}
						</button>
					</li>
				{/each}
			</ol>
		{:else}
			<p class="mb-4 text-sm text-dim">{t('lyrics.unsynced')}</p>
			<div class={large ? 'text-lg leading-relaxed' : 'leading-relaxed'}>
				{#each sheet.plain as line, i (i)}<p class="min-h-[1em]">{line}</p>{/each}
			</div>
		{/if}
		<p class="mt-6 text-sm text-dim">
			<a href="https://lrclib.net" target="_blank" rel="noreferrer" class="underline underline-offset-4 hover:text-text">{t('lyrics.source')}</a>
		</p>
	{/if}
</section>
