<script lang="ts">
	import { onMount, tick, untrack } from 'svelte';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { stage, type SlotName } from '#lib/stores/stage.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	let { inApp }: { inApp: boolean } = $props();

	const SETTLE_MS = 600;
	const FULL_SLOT: readonly SlotName[] = ['full'];
	const FOCUS_SLOTS: readonly SlotName[] = ['full', 'dock'];
	const layers: Record<SlotName, number> = { panel: 31, float: 45, full: 41, dock: 31 };

	let outer: HTMLElement;
	let inner: HTMLElement;
	let layer = $state(0);
	const showsVideo = $derived(ui.showsYouTubeVideo);
	const onlyFull = $derived(ui.videoInNowPlayingOnly);
	const requiresVisibleView = $derived(!ui.coverMode && (settings.musicFocus || onlyFull));
	const stageVisible = $derived(showsVideo && (!onlyFull || ui.nowPlayingOpen));
	let wasFullOpen = false;
	let wasFullOnly = untrack(() => onlyFull);

	onMount(() => void player.init(inner, () => (requiresVisibleView ? waitForVisibleView() : undefined)));

	function place() {
		const slots = onlyFull ? FULL_SLOT : settings.musicFocus ? FOCUS_SLOTS : undefined;
		const found = stageVisible ? stage.best(slots) : null;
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

	async function waitForVisibleView() {
		if (!inApp || document.hidden) return false;
		if (onlyFull) {
			try {
				await ui.openNowPlaying();
			} catch {
				return false;
			}
		}
		await tick();
		if (!requiresVisibleView) return true;
		if (!inApp || document.hidden) return false;
		const rect = place();
		if (!rect) return false;
		const width = Math.max(0, Math.min(innerWidth, rect.right) - Math.max(0, rect.left));
		const height = Math.max(0, Math.min(innerHeight, rect.bottom) - Math.max(0, rect.top));
		return width * height > (rect.width * rect.height) / 2;
	}

	function pauseRestrictedVideo() {
		if (requiresVisibleView && showsVideo && (player.isPlaying || player.isBusy)) player.pause();
	}

	$effect(() => {
		const fullOpen = ui.nowPlayingOpen;
		const leftFullView = !fullOpen && (wasFullOpen || !wasFullOnly);
		wasFullOpen = fullOpen;
		wasFullOnly = onlyFull;
		const playing = player.isPlaying;
		if (!showsVideo || !requiresVisibleView || !(playing || player.isBusy)) return;
		if (!inApp || document.hidden || (onlyFull && !fullOpen && (leftFullView || playing))) untrack(pauseRestrictedVideo);
	});

	// Letak diikuti setiap bingkai gambar selama tata letak mungkin masih bergerak, lalu cukup diperiksa
	// sesekali.
	$effect(() => {
		void stage.version;
		void settings.musicFocus;
		void onlyFull;
		if (!stageVisible) return;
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

<svelte:document onvisibilitychange={() => document.hidden && pauseRestrictedVideo()} />

<div bind:this={outer} class="invisible fixed top-0 left-0 overflow-hidden bg-black" class:hidden={!stageVisible} style:z-index={layer}>
	<div bind:this={inner} class="h-full w-full"></div>
</div>
