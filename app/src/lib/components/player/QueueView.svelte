<script lang="ts">
	import Artwork from '../Artwork.svelte';
	import Icon from '../Icon.svelte';
	import Menu from '../Menu.svelte';
	import Spectrum from '../Spectrum.svelte';
	import { trackMenu } from '#lib/commands.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Origin, QueueItem } from '#lib/player/types.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';

	/** Album atau playlist yang sangat panjang tidak digambar seluruhnya. */
	const SHOWN = 100;

	interface Section {
		origin: Origin;
		items: { item: QueueItem; position: number }[];
	}

	const items = $derived(player.queue.items);
	const current = $derived(player.queue.current ?? -1);
	const sections = $derived.by(() => {
		const result: Record<Origin, Section['items']> = { user: [], context: [], radio: [] };
		for (let i = current + 1; i < items.length; i++) result[items[i].origin ?? 'context'].push({ item: items[i], position: i });
		return (['user', 'context', 'radio'] as const).map((origin) => ({ origin, items: result[origin] })).filter((s) => s.items.length);
	});

	function title(origin: Origin): string {
		if (origin === 'user') return t('queue.yours');
		if (origin === 'radio') return t('queue.radio');
		return player.queue.context ? t('queue.from', { title: player.queue.context.title }) : t('queue.upNext');
	}

	let dragged = $state<number | null>(null);
	let target = $state<number | null>(null);

	function drop() {
		if (dragged !== null && target !== null && dragged !== target) player.move(dragged, target);
		dragged = null;
		target = null;
	}
</script>

{#snippet entry(item: QueueItem, position: number)}
	<li
		class="group relative flex items-center gap-3 py-1.5 pl-2 hover:bg-surface-2"
		class:opacity-40={dragged === position}
		ondragover={(event) => {
			if (dragged === null) return;
			event.preventDefault();
			target = position;
		}}
		ondrop={(event) => event.preventDefault()}
	>
		{#if target === position && dragged !== null && dragged !== position}
			<span class="absolute inset-x-0 h-0.5 bg-accent {position > dragged ? 'bottom-0' : 'top-0'}" aria-hidden="true"></span>
		{/if}
		<div class="relative w-10 flex-none">
			<Artwork src={item.track.artworkUrl} seed={item.track.title} size={40} corner={4} />
			<span
				class="absolute inset-0 z-[1] hidden cursor-grab place-items-center bg-[var(--scrim)] text-text opacity-0 group-hover:opacity-100 pointer-fine:grid"
				draggable="true"
				role="presentation"
				title={t('playlist.dragHint')}
				ondragstart={(event) => {
					dragged = position;
					event.dataTransfer?.setData('text/plain', item.track.title);
				}}
				ondragend={drop}
			>
				<Icon name="drag" size={16} />
			</span>
		</div>
		<div class="min-w-0 flex-1">
			<button
				type="button"
				class="block max-w-full truncate text-left text-sm font-medium after:absolute after:inset-0"
				aria-label={t('track.playTrack', { title: item.track.title })}
				onclick={() => player.jump(item.uid)}
			>
				{item.track.title}
			</button>
			<p class="truncate text-xs text-dim">{item.track.artist || t('common.unknownArtist')}</p>
		</div>
		<div class="relative z-[1] flex">
			<button
				type="button"
				class="icon-btn h-11 w-9"
				aria-label={t('queue.remove', { title: item.track.title })}
				onclick={() => player.remove(item.uid)}
			>
				<Icon name="close" size={16} />
			</button>
			<Menu
				label={t('track.actionsFor', { title: item.track.title })}
				items={() =>
					trackMenu(item.track, [
						...(position > current + 1
							? [
									{
										label: t('queue.moveUp', { title: item.track.title }),
										icon: 'arrowUp' as const,
										onSelect: () => player.move(position, position - 1)
									}
								]
							: []),
						...(position < items.length - 1
							? [
									{
										label: t('queue.moveDown', { title: item.track.title }),
										icon: 'arrowDown' as const,
										onSelect: () => player.move(position, position + 1)
									}
								]
							: [])
					])}
			/>
		</div>
	</li>
{/snippet}

<div class="px-2 py-3">
	{#if items.length === 0}
		<p class="px-2 text-dim">{t('queue.empty')}</p>
	{:else}
		{#if current >= 0}
			{@const { track } = items[current]}
			<h3 class="mb-1 px-2 text-xs font-semibold text-dim">{t('queue.current')}</h3>
			<div class="mb-4 flex items-center gap-3 bg-surface-2 px-2 py-1.5">
				<Artwork src={track.artworkUrl} seed={track.title} size={40} corner={4} class="w-10 flex-none" />
				<div class="min-w-0 flex-1">
					<p class="truncate text-sm font-semibold text-accent">{track.title}</p>
					<p class="truncate text-xs text-dim">{track.artist || t('common.unknownArtist')}</p>
				</div>
				<Spectrum active={player.isPlaying} bars={4} />
			</div>
		{/if}
		{#each sections as section (section.origin)}
			<section class="mb-4">
				<div class="flex min-h-9 items-center justify-between gap-2 px-2">
					<h3 class="truncate text-xs font-semibold text-dim">{title(section.origin)}</h3>
					{#if section.origin === 'user'}
						<button type="button" class="btn btn-quiet min-h-9 px-2 text-sm" onclick={() => player.clearUpcoming('user')}>
							{t('queue.clear')}
						</button>
					{:else if section.origin === 'radio'}
						<button type="button" class="btn btn-quiet min-h-9 px-2 text-sm" onclick={() => settings.setAutoplay(false)}>
							{t('queue.stopRadio')}
						</button>
					{/if}
				</div>
				<ol aria-label={title(section.origin)}>
					{#each section.items.slice(0, SHOWN) as { item, position } (item.uid)}
						{@render entry(item, position)}
					{/each}
				</ol>
				{#if section.items.length > SHOWN}
					<p class="px-2 pt-2 text-sm text-dim">{t('queue.more', { n: section.items.length - SHOWN })}</p>
				{/if}
			</section>
		{:else}
			<p class="px-2 text-sm text-dim">{t('queue.upNextEmpty')}</p>
		{/each}
		{#if !settings.autoplay}
			<button type="button" class="btn mx-2 mt-2" onclick={() => settings.setAutoplay(true)}>
				<Icon name="radio" size={18} />{t('queue.startRadio')}
			</button>
		{/if}
	{/if}
</div>
