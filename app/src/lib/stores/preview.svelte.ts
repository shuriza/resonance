import type { TrackRef } from '#lib/player/types.ts';
import { curve } from '#lib/player/deck.ts';
import { YouTubeDeck } from '#lib/player/youtube.ts';
import { player } from './player.svelte.ts';

const LENGTH_MS = 30_000;

/** Dengarkan cuplikan lagu lain. Lagu yang sedang diputar dijeda sebentar, lalu dilanjutkan dari posisi
 * yang sama; antreannya tidak berubah. Dua lagu tidak pernah berbunyi bersamaan. */
class PreviewStore {
	track = $state.raw<TrackRef | null>(null);
	status = $state<'loading' | 'playing' | 'error'>('loading');
	error = $state<string | null>(null);
	/** 0..1 */
	progress = $state(0);
	#deck: YouTubeDeck | null = null;
	#original: string | null = null;
	#resume: string | null = null;

	start(track: TrackRef) {
		const uid = player.current?.uid ?? null;
		if (uid !== this.#original) this.#resume = null;
		this.#original = uid;
		this.#deck?.stop();
		this.progress = 0;
		this.status = 'loading';
		this.error = null;
		this.track = { ...track };
	}

	/** Dipasang di tempat video `PreviewDock`; berjalan lagi setiap kali lagunya diganti. */
	mount(host: HTMLElement) {
		const track = this.track;
		if (!track) return;
		const deck = new YouTubeDeck(host, {
			playing: () => {
				if (player.isPlaying || player.isBusy) {
					this.#resume = player.current?.uid ?? null;
					player.pause();
				}
				deck.setVolume(curve(player.snapshot.volume));
				this.status = 'playing';
			},
			paused: () => this.close(),
			waiting: () => (this.status = 'loading'),
			ended: () => this.close(),
			progress: () => undefined,
			blocked: () => this.#failed('autoplay_blocked'),
			error: (code) => this.#failed(code)
		});
		this.#deck = deck;
		deck.setVolume(0);
		void deck.load(track, 0, true);
		const id = setInterval(() => {
			if (this.status !== 'playing') return;
			this.progress = Math.min(1, deck.positionMs / LENGTH_MS);
			if (this.progress >= 1) this.close();
		}, 200);
		return () => {
			clearInterval(id);
			deck.destroy();
			if (this.#deck === deck) this.#deck = null;
		};
	}

	/** Tutup cuplikan dan lanjutkan lagu utama bila tadinya berbunyi. */
	close() {
		this.#deck?.stop();
		this.track = null;
		this.#resumeMain();
	}

	mainChanged(uid: string | null, playing: boolean) {
		if (this.track && (uid !== this.#original || (playing && this.status === 'playing'))) {
			this.#resume = null;
			this.close();
		}
	}

	#resumeMain() {
		const uid = this.#resume;
		this.#resume = null;
		if (uid && uid === player.current?.uid) player.resume();
	}

	#failed(code: string) {
		this.#deck?.stop();
		this.error = code;
		this.status = 'error';
		this.#resumeMain();
	}

	/** Putar lagu ini sepenuhnya, menggantikan lagu utama. */
	playFull() {
		const track = this.track;
		this.#resume = null;
		this.close();
		if (track) player.play([track]);
	}
}

export const preview = new PreviewStore();
