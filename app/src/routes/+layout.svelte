<script lang="ts">
	import './layout.css';
	import '@fontsource/chakra-petch/500.css';
	import '@fontsource/chakra-petch/600.css';
	import '@fontsource/chakra-petch/700.css';
	import '@fontsource-variable/plus-jakarta-sans';
	import { invoke } from '@tauri-apps/api/core';
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import phoenix from '#lib/assets/nada-phoenix.png';
	import Toasts from '#lib/components/Toasts.svelte';
	import FloatingPlayer from '#lib/components/player/FloatingPlayer.svelte';
	import PreviewDock from '#lib/components/player/PreviewDock.svelte';
	import VideoStage from '#lib/components/player/VideoStage.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { isTauri } from '#lib/platform.ts';
	import { useAutoplay } from '#lib/player/autoplay.svelte.ts';
	import { useFallback } from '#lib/player/fallback.svelte.ts';
	import { useListeningHistory } from '#lib/player/history.svelte.ts';
	import { useSegmentSkip } from '#lib/player/skip.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';
	import { characters } from '#lib/stores/characters.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { history } from '#lib/stores/history.svelte.ts';
	import { library } from '#lib/stores/library.svelte.ts';
	import { lyrics } from '#lib/stores/lyrics.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { sleep } from '#lib/stores/sleep.svelte.ts';
	import { sync } from '#lib/stores/sync.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	settings.init();
	auth.init();
	void characters.init();
	void collection.init();
	void history.init();
	void library.init();
	document.documentElement.lang = i18n.locale;

	useAutoplay();
	useListeningHistory();
	useSegmentSkip();
	useFallback();
	lyrics.start();
	sleep.start();

	let width = $state(innerWidth);
	const bare = $derived(!page.route.id?.startsWith('/(app)'));
	const needsVideo = $derived(ui.showsYouTubeVideo && (player.isPlaying || player.isBusy) && (bare || width < 768 || !ui.panelOpen));

	$effect(() => characters.applyAccent(settings.resolvedTheme));

	$effect(() => {
		if (isTauri) void invoke('set_dark_mode', { dark: settings.resolvedTheme === 'dark' });
	});

	$effect(() => {
		if (player.ready) player.setQuality(settings.quality);
	});

	$effect(() => {
		const audioOnly = settings.audioOnly;
		if (player.ready && !isTauri) untrack(() => player.setAudioOnly(audioOnly));
	});

	$effect(() => {
		if (auth.signedIn && player.ready) untrack(() => sync.start());
		else untrack(() => sync.stop());
	});

	$effect(() => {
		const snapshot = player.snapshot;
		untrack(() => void sync.publish(snapshot));
	});
</script>

<svelte:window bind:innerWidth={width} />

<svelte:head>
	<link rel="icon" type="image/png" href={phoenix} />
</svelte:head>

{@render children()}
{#if ui.floatingPlayerAllowed}
	<FloatingPlayer forced={needsVideo} canExpand={!bare} />
{/if}
<VideoStage inApp={!bare} />
<PreviewDock />
<Toasts />
