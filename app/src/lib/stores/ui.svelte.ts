// Dialog dan panel global yang bisa dibuka dari mana saja.

import { goto } from '$app/navigation';
import { page } from '$app/state';
import type { TrackRef } from '#lib/player/types.ts';

export interface ReportTarget {
	type: 'track' | 'album' | 'artist' | 'playlist';
	id: string;
	label: string;
}

/** Isi di bawah pemutar: antrean, lirik, atau musik terkait. */
export type PlayerTab = 'queue' | 'lyrics' | 'related';

const PANEL_KEY = 'nada.panel';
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

	/* Layar penuh disimpan di riwayat navigasi, jadi tombol kembali di browser dan Android menutupnya,
	 * bukan meninggalkan halaman di bawahnya. */
	get nowPlayingOpen(): boolean {
		return page.state.panel === 'nowPlaying';
	}

	get panelOpen(): boolean {
		return this.#docked;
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
		this.#docked = open;
		localStorage.setItem(PANEL_KEY, open ? '1' : '0');
	}

	/** Tampilkan antrean, lirik, atau musik terkait: di panel kanan, atau di layar penuh bila sempit. */
	openTab(tab: PlayerTab) {
		this.tab = tab;
		if (this.nowPlayingOpen) return;
		if (matchMedia('(min-width: 768px)').matches) this.setPanel(true);
		else this.openNowPlaying();
	}

	toggleTab(tab: PlayerTab) {
		if (this.panelOpen && this.tab === tab && !this.nowPlayingOpen) this.setPanel(false);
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
