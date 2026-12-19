<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';

	let {
		open = $bindable(false),
		title,
		children,
		footer,
		wide = false,
		scrollBody = false
	}: { open?: boolean; title: string; children: Snippet; footer?: Snippet; wide?: boolean; scrollBody?: boolean } = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let opener: Element | null = null;
	let backdropPressed = false;
	const id = `dialog-${Math.random().toString(36).slice(2, 9)}`;

	// <dialog> native: fokus terkurung, Escape menutup, fokus kembali ke pemicu setelah ditutup.
	$effect(() => {
		if (!dialog) return;
		if (open && !dialog.open) {
			opener = document.activeElement;
			dialog.showModal();
		} else if (!open && dialog.open) {
			dialog.close();
		}
	});

	function onClose() {
		open = false;
		if (opener instanceof HTMLElement) opener.focus();
	}
</script>

<dialog
	bind:this={dialog}
	aria-labelledby={id}
	onclose={onClose}
	onpointerdown={(event) => (backdropPressed = event.target === dialog)}
	onclick={(event) => {
		if (backdropPressed && event.target === dialog) open = false;
		backdropPressed = false;
	}}
	class="m-auto max-h-[90dvh] w-[calc(100%-2rem)] border border-line bg-surface p-0 text-text backdrop:bg-[var(--scrim)] {wide
		? scrollBody
			? 'max-w-3xl'
			: 'max-w-2xl'
		: 'max-w-md'}"
	class:scroll-body={scrollBody}
>
	<div class="flex items-center justify-between gap-4 border-b border-line px-5 py-3">
		<h2 {id} class="font-display text-lg font-semibold">{title}</h2>
		<button type="button" class="icon-btn -mr-2" aria-label={t('common.close')} onclick={() => (open = false)}>
			<Icon name="close" />
		</button>
	</div>
	<div class="px-5 py-4" class:scroll-content={scrollBody}>
		{@render children()}
	</div>
	{#if footer}
		<div class="flex flex-wrap justify-end gap-2 border-t border-line px-5 py-3">
			{@render footer()}
		</div>
	{/if}
</dialog>

<style>
	.scroll-body[open] {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		overflow: hidden;
	}
	.scroll-content {
		overflow: auto;
		overscroll-behavior: contain;
	}
</style>
