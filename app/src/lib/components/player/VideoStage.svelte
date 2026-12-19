<script lang="ts">
	import { onMount, tick, untrack } from 'svelte';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { stage, type SlotName } from '#lib/stores/stage.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	let { canExpand }: { canExpand: boolean } = $props();

	const SETTLE_MS = 600;
	const layers: Record<SlotName, number> = { panel: 31, float: 45, full: 41 };

	let outer: HTMLElement;
	let inner: HTMLElement;
	let layer = $state(0);
	const visible = $derived(player.track?.source.kind === 'youtube');
	let wasFull = false;
	let wasFocused = false;

	onMount(() => void player.init(inner, () => (settings.musicFocus ? showFocusView() : undefined)));

	function place() {
		const focused = settings.musicFocus;
		const found = focused && (!canExpand || !ui.nowPlayingOpen) ? null : stage.best(focused ? 'full' : undefined);
		if (!found) {
			outer.style.visibility = 'hidden';
			return null;
		}
		const { name, rect } = found;
		layer = layers[name];
		outer.style.transform = `translate(${rect.left}px, ${rect.top}px)`;
		outer.style.width = `${rect.width}px`;
		outer.style.height = `${rect.height}px`;
		outer.style.visibility = 'visible';
		return rect;
	}

	async function showFocusView() {
		if (!canExpand || document.hidden) return false;
		try {
			await ui.openNowPlaying();
		} catch {
			return false;
		}
		await tick();
		if (!settings.musicFocus) return true;
		if (document.hidden) return false;
		const rect = place();
		if (!rect) return false;
		const width = Math.max(0, Math.min(innerWidth, rect.right) - Math.max(0, rect.left));
		const height = Math.max(0, Math.min(innerHeight, rect.bottom) - Math.max(0, rect.top));
		return width * height > (rect.width * rect.height) / 2;
	}

	function pauseFocusVideo() {
		if (settings.musicFocus && visible && (player.isPlaying || player.isBusy)) player.pause();
	}

	$effect(() => {
		const focused = settings.musicFocus;
		const full = canExpand && ui.nowPlayingOpen;
		const closed = !full && (wasFull || !wasFocused);
		const playingOutOfView = player.isPlaying && (!full || document.hidden);
		if (focused && (closed || playingOutOfView)) untrack(pauseFocusVideo);
		wasFull = full;
		wasFocused = focused;
	});

	// Letak diikuti setiap bingkai gambar selama tata letak mungkin masih bergerak, lalu cukup diperiksa
	// sesekali.
	$effect(() => {
		void stage.version;
		void settings.musicFocus;
		if (!visible) return;
		let frame = 0;
		let until = 0;
		const follow = () => {
			place();
			frame = performance.now() < until ? requestAnimationFrame(follow) : 0;
		};
		const nudge = () => {
			until = performance.now() + SETTLE_MS;
			frame ||= requestAnimationFrame(follow);
		};
		nudge();
		const slow = setInterval(() => frame || place(), 250);
		const events = ['resize', 'scroll', 'transitionrun', 'transitionend', 'pointerup'];
		for (const name of events) window.addEventListener(name, nudge, { capture: true, passive: true });
		return () => {
			cancelAnimationFrame(frame);
			clearInterval(slow);
			for (const name of events) window.removeEventListener(name, nudge, { capture: true });
		};
	});
</script>

<svelte:document onvisibilitychange={() => document.hidden && pauseFocusVideo()} />

<div
	bind:this={outer}
	class="invisible fixed top-0 left-0 overflow-hidden bg-black"
	class:hidden={!visible || (settings.musicFocus && !ui.nowPlayingOpen)}
	style:z-index={layer}
>
	<div bind:this={inner} class="h-full w-full"></div>
</div>
