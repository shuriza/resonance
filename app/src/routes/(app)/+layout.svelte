<script lang="ts">
	import { afterNavigate, snapshot } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import AddToPlaylistDialog from '#lib/components/AddToPlaylistDialog.svelte';
	import Backdrop from '#lib/components/Backdrop.svelte';
	import ReportDialog from '#lib/components/ReportDialog.svelte';
	import ShortcutsDialog from '#lib/components/ShortcutsDialog.svelte';
	import NowPlaying from '#lib/components/player/NowPlaying.svelte';
	import OptionsDialog from '#lib/components/player/OptionsDialog.svelte';
	import PlayerBar from '#lib/components/player/PlayerBar.svelte';
	import PlayerPanel from '#lib/components/player/PlayerPanel.svelte';
	import VideoDock from '#lib/components/player/VideoDock.svelte';
	import MobileNav from '#lib/components/shell/MobileNav.svelte';
	import Sidebar from '#lib/components/shell/Sidebar.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { onShortcut } from '#lib/shortcuts.ts';
	import { characters } from '#lib/stores/characters.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	// Beranda menampilkan karakter dengan jelas di bagian atas, lalu meredup begitu daftar digulir.
	const home = $derived(page.url.pathname === resolve('/(app)'));
	let scrolled = $state(0);
	const dim = $derived(Math.min(1, scrolled / 260));
	const dockTrack = $derived(ui.dockTrack);

	// Yang bergulir adalah <main>, bukan jendela, jadi SvelteKit tidak mengurusnya: halaman baru mulai
	// dari atas, sedangkan tombol kembali memulihkan posisi sebelumnya.
	let content: HTMLElement | undefined = $state();
	afterNavigate(({ type, to, from }) => {
		if (type !== 'popstate' && !to?.url.hash && to?.url.pathname !== from?.url.pathname) content?.scrollTo(0, 0);
	});
	snapshot({ id: 'gulir', capture: () => content?.scrollTop ?? 0, restore: restoreScroll });

	/** Isi halaman dimuat ulang dari API, jadi tingginya baru cukup setelah beberapa saat. */
	function restoreScroll(top: number) {
		const deadline = performance.now() + 2000;
		let interrupted = false;
		const stop = () => (interrupted = true);
		content?.addEventListener('wheel', stop, { once: true, passive: true });
		content?.addEventListener('touchstart', stop, { once: true, passive: true });
		const step = () => {
			if (!content || interrupted) return;
			content.scrollTop = top;
			if (content.scrollTop < top - 1 && performance.now() < deadline) requestAnimationFrame(step);
		};
		step();
	}
</script>

<svelte:window onkeydown={onShortcut} />

<a href="#konten" class="sr-only z-50 bg-surface px-4 py-3 focus:not-sr-only focus:fixed focus:top-2 focus:left-2">{t('nav.skip')}</a>
<div class="flex h-dvh flex-col overflow-hidden pt-[env(safe-area-inset-top)]">
	<div class="flex min-h-0 flex-1">
		<Sidebar />
		<div class="relative isolate min-w-0 flex-1">
			<Backdrop scene={characters.active} mode={home ? 'utama' : 'redup'} {dim} />
			<main
				bind:this={content}
				id="konten"
				tabindex="-1"
				class="h-full overflow-y-auto outline-none"
				onscroll={(e) => (scrolled = e.currentTarget.scrollTop)}
			>
				{@render children()}
			</main>
		</div>
		<PlayerPanel {dockTrack} />
	</div>
	{#if dockTrack}
		<div class="flex shrink-0 justify-center border-t border-line bg-surface md:hidden">
			<VideoDock track={dockTrack} class="max-w-[22.25rem]" />
		</div>
	{/if}
	<PlayerBar />
	<MobileNav />
</div>
<NowPlaying />
<AddToPlaylistDialog />
<ReportDialog />
<OptionsDialog />
<ShortcutsDialog />
