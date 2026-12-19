<script lang="ts" module>
	import type { IconName } from './Icon.svelte';

	export type MenuItem = { label: string; icon?: IconName; danger?: boolean; href?: string; onSelect?: () => void } | 'separator';
</script>

<script lang="ts">
	import { tick } from 'svelte';
	import Icon from './Icon.svelte';

	let { label, items, icon = 'more' }: { label: string; items: () => MenuItem[]; icon?: IconName } = $props();

	let open = $state(false);
	let button: HTMLButtonElement | undefined = $state();
	let menu: HTMLDivElement | undefined = $state();
	let position = $state({ top: 0, left: 0 });
	let entries = $state<MenuItem[]>([]);

	async function show() {
		entries = items();
		open = true;
		await tick();
		place();
		menu?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
	}

	// Posisi fixed dihitung dari tombol supaya menu tidak terpotong wadah ber-scroll; dibalik ke atas
	// atau ke kiri bila ruang di bawah atau kanan tidak cukup.
	function place() {
		if (!button || !menu) return;
		const rect = button.getBoundingClientRect();
		const width = menu.offsetWidth;
		const height = menu.offsetHeight;
		const reserved = 112;
		let top = rect.bottom + 4;
		if (top + height > window.innerHeight - reserved) top = Math.max(8, rect.top - height - 4);
		let left = rect.right - width;
		if (left < 8) left = Math.min(rect.left, window.innerWidth - width - 8);
		position = { top, left };
	}

	function close(focusButton = true) {
		open = false;
		if (focusButton) button?.focus();
	}

	function onKeydown(event: KeyboardEvent) {
		const options = [...(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
		const index = options.indexOf(document.activeElement as HTMLElement);
		if (event.key === 'Escape') {
			event.preventDefault();
			close();
		} else if (event.key === 'ArrowDown') {
			event.preventDefault();
			options[(index + 1) % options.length]?.focus();
		} else if (event.key === 'ArrowUp') {
			event.preventDefault();
			options[(index - 1 + options.length) % options.length]?.focus();
		} else if (event.key === 'Home') {
			event.preventDefault();
			options[0]?.focus();
		} else if (event.key === 'End') {
			event.preventDefault();
			options[options.length - 1]?.focus();
		} else if (event.key === 'Tab') {
			close(false);
		}
	}

	function onWindowPointer(event: PointerEvent) {
		if (!open) return;
		const target = event.target as Node;
		if (!menu?.contains(target) && !button?.contains(target)) close(false);
	}
</script>

<svelte:window onpointerdown={onWindowPointer} onresize={() => open && close(false)} />

<button
	bind:this={button}
	type="button"
	class="icon-btn"
	aria-haspopup="menu"
	aria-expanded={open}
	aria-label={label}
	onclick={() => (open ? close() : show())}
>
	<Icon name={icon} />
</button>

{#if open}
	<div
		bind:this={menu}
		role="menu"
		tabindex="-1"
		aria-label={label}
		class="fixed z-50 min-w-52 border border-line-strong bg-surface-2 py-1 text-sm"
		style="top: {position.top}px; left: {position.left}px"
		onkeydown={onKeydown}
	>
		{#each entries as entry, i (i)}
			{#if entry === 'separator'}
				<div class="my-1 h-px bg-line" role="separator"></div>
			{:else if entry.href}
				<a
					role="menuitem"
					href={entry.href}
					class="flex min-h-11 items-center gap-3 px-3 hover:bg-surface-3 focus-visible:bg-surface-3"
					onclick={() => close(false)}
				>
					{#if entry.icon}<Icon name={entry.icon} size={18} class="text-dim" />{/if}
					{entry.label}
				</a>
			{:else}
				<button
					type="button"
					role="menuitem"
					class="flex min-h-11 w-full items-center gap-3 px-3 text-left hover:bg-surface-3 focus-visible:bg-surface-3 {entry.danger
						? 'text-danger'
						: ''}"
					onclick={() => {
						close();
						entry.onSelect?.();
					}}
				>
					{#if entry.icon}<Icon name={entry.icon} size={18} class={entry.danger ? '' : 'text-dim'} />{/if}
					{entry.label}
				</button>
			{/if}
		{/each}
	</div>
{/if}
