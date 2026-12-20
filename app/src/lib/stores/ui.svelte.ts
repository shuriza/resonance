// Dialog dan panel global yang bisa dibuka dari mana saja.

import { goto } from '$app/navigation';
import { page } from '$app/state';
import { MediaQuery } from 'svelte/reactivity';
import { isTauri } from '#lib/platform.ts';
import type { TrackRef } from '#lib/player/types.ts';
import { player } from './player.svelte.ts';
import { settings } from './settings.svelte.ts';

export interface ReportTarget {
	type: 'track' | 'album' | 'artist' | 'playlist';
	id: string;
	label: string;
}

/** Isi di bawah pemutar: antrean, lirik, atau musik terkait. */
export type PlayerTab = 'queue' | 'lyrics' | 'related';

const PANEL_KEY = 'nada.panel';
const desktopPanel = new MediaQuery('(min-width: 768px)');
const mobileDevice = /Android|iPhone|iPad|iPod/i.test(navigator.userAgent);
/** Lebar tempat panel kanan muat di samping isi halaman tanpa menyempitkannya. */
const WIDE = '(min-width: 1280px)';

class UiStore {
	addToPlaylist = $state.raw<TrackRef[] | null>(null);
	report = $state<ReportTarget | null>(null);
	shortcutsOpen = $state(false);
	/** Kecepatan, kualitas, pengatur tidur, dan lainnya. */
	optionsOpen = $state(false);
	/** Pemutar kecil yang melayang di atas halaman. */
	floating = $state(false);
	tab = $state<PlayerTab>('queue');
	#openingNowPlaying: Promise<void> | null = null;
	/** Panel kanan di layar lebar, tetap terbuka saat berpindah halaman. */
	#docked = $state(matchMedia(WIDE).matches && localStorage.getItem(PANEL_KEY) !== '0');
	/** Fokus musik membuka rincian saat sesi dimulai. Pengguna bisa meringkasnya sambil mendengarkan. */
	#focusPanelOpen = $state(true);

	/* Layar penuh disimpan di riwayat navigasi, jadi tombol kembali di browser dan Android menutupnya,
	 * bukan meninggalkan halaman di bawahnya. */
	get nowPlayingOpen(): boolean {
		return page.state.panel === 'nowPlaying';
	}

	get videoInNowPlayingOnly(): boolean {
		return !isTauri && (mobileDevice || !desktopPanel.current);
	}

	get coverMode(): boolean {
		return !isTauri && settings.playerMode === 'cover';
	}

	get showsYouTubeVideo(): boolean {
		return player.usesYouTube && !this.coverMode;
	}

	get floatingPlayerAllowed(): boolean {
		return !settings.musicFocus && (isTauri || settings.playerMode === 'video') && !this.videoInNowPlayingOnly;
	}

	get dockTrack(): TrackRef | null {
		return settings.musicFocus && !this.videoInNowPlayingOnly && this.showsYouTubeVideo ? player.track : null;
	}

	get panelOpen(): boolean {
		return this.dockTrack ? this.#focusPanelOpen : this.#docked;
	}

	openNowPlaying() {
		if (this.nowPlayingOpen) return;
		this.#openingNowPlaying ??= goto('', { state: { panel: 'nowPlaying' }, shallow: true }).finally(() => {
			this.#openingNowPlaying = null;
		});
		return this.#openingNowPlaying;
	}

	closeNowPlaying() {
		if (this.nowPlayingOpen) window.history.back();
	}

	setPanel(open: boolean) {
		if (this.dockTrack) {
			this.#focusPanelOpen = open;
			return;
		}
		this.#docked = open;
		localStorage.setItem(PANEL_KEY, open ? '1' : '0');
	}

	/** Tampilkan antrean, lirik, atau musik terkait: di panel kanan, atau di layar penuh bila sempit. */
	openTab(tab: PlayerTab) {
		this.tab = tab;
		if (this.nowPlayingOpen) return;
		if (desktopPanel.current) this.setPanel(true);
		else this.openNowPlaying();
	}

	toggleTab(tab: PlayerTab) {
		if (desktopPanel.current && this.panelOpen && this.tab === tab && !this.nowPlayingOpen) this.setPanel(false);
		else this.openTab(tab);
	}

	openAddToPlaylist(tracks: TrackRef[]) {
		if (tracks.length) this.addToPlaylist = tracks;
	}

	openReport(target: ReportTarget) {
		this.report = target;
	}
}

export const ui = new UiStore();
