<script lang="ts">
	import LyricsView from './LyricsView.svelte';
	import QueueView from './QueueView.svelte';
	import RelatedView from './RelatedView.svelte';
	import { t, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import { ui, type PlayerTab } from '#lib/stores/ui.svelte.ts';

	let { large = false, collapsed = false }: { large?: boolean; collapsed?: boolean } = $props();

	const tabs: { id: PlayerTab; label: MessageKey }[] = [
		{ id: 'queue', label: 'player.queue' },
		{ id: 'lyrics', label: 'player.lyrics' },
		{ id: 'related', label: 'player.related' }
	];
	const prefix = `pemutar-${Math.random().toString(36).slice(2, 8)}`;
	let buttons: HTMLButtonElement[] = $state([]);

	function select(tab: PlayerTab) {
		ui.tab = tab;
		if (collapsed) ui.setPanel(true);
	}

	function onKeydown(event: KeyboardEvent, index: number) {
		const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
		if (!step) return;
		event.preventDefault();
		const next = (index + step + tabs.length) % tabs.length;
		select(tabs[next].id);
		buttons[next]?.focus();
	}
</script>

<div role="tablist" aria-label={t('player.sections')} class="flex flex-none border-b border-line px-2">
	{#each tabs as tab, i (tab.id)}
		<button
			bind:this={buttons[i]}
			type="button"
			role="tab"
			id="{prefix}-{tab.id}"
			aria-selected={ui.tab === tab.id}
			aria-controls="{prefix}-isi"
			tabindex={ui.tab === tab.id ? 0 : -1}
			class="-mb-px flex min-h-11 items-center gap-2 border-b-2 px-3 text-sm {ui.tab === tab.id
				? 'border-accent font-semibold text-text'
				: 'border-transparent text-dim hover:text-text'}"
			onclick={() => select(tab.id)}
			onkeydown={(event) => onKeydown(event, i)}
		>
			{t(tab.label)}
		</button>
	{/each}
</div>
<div
	id="{prefix}-isi"
	hidden={collapsed}
	role="tabpanel"
	aria-labelledby="{prefix}-{ui.tab}"
	tabindex="-1"
	data-gulir
	class="min-h-0 flex-1 overflow-y-auto overscroll-contain outline-none"
>
	{#if !collapsed}
		{#if ui.tab === 'queue'}<QueueView />{:else if ui.tab === 'lyrics'}<LyricsView {large} />{:else}<RelatedView />{/if}
	{/if}
</div>
