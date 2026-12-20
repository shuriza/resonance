// Pemutar tersemat YouTube, dikendalikan lewat postMessage seperti yang dilakukan skrip resmi
// `iframe_api`. Skrip itu sengaja tidak dimuat: kode pihak ketiga di halaman ini bisa membaca koleksi
// pengguna, sedangkan bingkainya terisolasi di domain YouTube.
//
import type { Deck, DeckEvents } from './deck.ts';
import type { TrackRef } from './types.ts';

const ORIGIN = 'https://www.youtube-nocookie.com';

/** Nilai `playerState` dari YouTube. */
const UNSTARTED = -1;
const ENDED = 0;
const PLAYING = 1;
const PAUSED = 2;
const BUFFERING = 3;
const CUED = 5;

/** Setelah ini, bingkai yang tidak menjawab atau video yang tidak kunjung mulai dianggap gagal. */
const PATIENCE_MS = 15_000;

interface Info {
	currentTime?: number;
	duration?: number;
	playbackQuality?: string;
}

/** Pilihan laju putar. YouTube menentukan laju yang tersedia untuk setiap video. */
export const RATES = [0.5, 0.75, 1, 1.25, 1.5, 2];

export function errorCode(youtube: number): string {
	// 100, 101, dan 150 dipakai bergantian untuk video yang dihapus, privat, atau dilarang disematkan.
	if ([100, 101, 150].includes(youtube)) return 'video_blocked';
	return youtube === 153 ? 'video_identity' : 'video_failed';
}

export class YouTubeDeck implements Deck {
	/** Kualitas video yang sedang dikirim YouTube, misalnya `hd1080`. */
	onQuality: ((quality: string) => void) | null = null;
	#events: DeckEvents;
	#host: HTMLElement;
	#beforePlay: (() => Promise<boolean> | undefined) | undefined;
	#frame: HTMLIFrameElement | null = null;
	#ready: Promise<void> | null = null;
	#unlisten: (() => void) | null = null;
	#videoId: string | null = null;
	#generation = 0;
	#state = UNSTARTED;
	/** Masih menunggu laporan pertama video baru; laporan yang datang milik video sebelumnya. */
	#settling = false;
	#wantPlay = false;
	#position = 0;
	/** Kapan posisi terakhir diterima, untuk menghitung posisi di antara dua laporan. */
	#positionAt = 0;
	#duration: number | null = null;
	#volume = 100;
	#rate = 1;
	/** Lompatan yang belum dilaporkan selesai; laporan posisi lama diabaikan sampai mendekatinya. */
	#target: { ms: number; until: number } | null = null;
	#patience: ReturnType<typeof setTimeout> | undefined;

	constructor(host: HTMLElement, events: DeckEvents, beforePlay?: () => Promise<boolean> | undefined) {
		this.#host = host;
		this.#events = events;
		this.#beforePlay = beforePlay;
	}

	get positionMs(): number {
		if (this.#target) return this.#target.ms;
		const moving = this.#state === PLAYING ? (performance.now() - this.#positionAt) * this.#rate : 0;
		// Laporan datang beberapa kali per detik; lebih dari dua detik tanpa laporan berarti tersendat.
		const position = this.#position + Math.min(moving, 2000);
		return Math.round(this.#duration ? Math.min(position, this.#duration) : position);
	}

	get durationMs(): number | null {
		return this.#duration;
	}

	/** Siapkan bingkai sebelum dibutuhkan, supaya lagu pertama mulai lebih cepat. */
	prepare(): Promise<void> {
		if (!this.#ready) {
			const ready = this.#open();
			this.#ready = ready;
			void ready.catch(() => {
				if (this.#ready === ready) this.destroy();
			});
		}
		return this.#ready;
	}

	#open(): Promise<void> {
		const frame = document.createElement('iframe');
		const query = new URLSearchParams({
			enablejsapi: '1',
			origin: location.origin,
			playsinline: '1',
			controls: '1',
			rel: '0',
			iv_load_policy: '3',
			hl: document.documentElement.lang || 'id'
		});
		frame.src = `${ORIGIN}/embed/?${query}`;
		frame.title = 'YouTube';
		frame.allow = 'autoplay; encrypted-media; picture-in-picture';
		frame.allowFullscreen = true;
		// YouTube menolak pemutar yang menyembunyikan asal halamannya (galat 153).
		frame.referrerPolicy = 'strict-origin-when-cross-origin';
		frame.className = 'block h-full w-full border-0';
		this.#frame = frame;
		return new Promise((resolve, reject) => {
			let greet: ReturnType<typeof setInterval> | undefined;
			const giveUp = setTimeout(() => reject(new Error('pemutar YouTube tidak menjawab')), PATIENCE_MS);
			const onMessage = (event: MessageEvent) => {
				if (event.source !== frame.contentWindow || event.origin !== ORIGIN) return;
				const message = parse(event.data);
				if (message?.event === 'onReady') {
					clearInterval(greet);
					clearTimeout(giveUp);
					for (const name of ['onStateChange', 'onError', 'onAutoplayBlocked']) this.#command('addEventListener', name);
					this.#command('setVolume', this.#volume);
					resolve();
				} else if (message) {
					this.#receive(message);
				}
			};
			window.addEventListener('message', onMessage);
			const onLoad = () => (greet ??= setInterval(() => this.#post({ event: 'listening' }), 100));
			this.#unlisten = () => {
				clearInterval(greet);
				clearTimeout(giveUp);
				window.removeEventListener('message', onMessage);
				frame.removeEventListener('load', onLoad);
				reject(new DOMException('Pemutar ditutup', 'AbortError'));
			};
			frame.addEventListener('load', onLoad);
			this.#host.append(frame);
		});
	}

	async load(track: TrackRef, startMs: number, autoplay: boolean) {
		if (track.source.kind !== 'youtube') return;
		const generation = ++this.#generation;
		const { videoId } = track.source;
		this.#videoId = null;
		this.#state = UNSTARTED;
		this.#settling = true;
		this.#wantPlay = autoplay;
		this.#position = startMs;
		this.#target = null;
		this.#duration = track.durationMs ?? null;
		clearTimeout(this.#patience);
		try {
			await this.prepare();
		} catch {
			if (generation === this.#generation) this.#events.error('network');
			return;
		}
		if (generation !== this.#generation) return;
		const view = this.#wantPlay ? this.#waitForView() : undefined;
		if (view) await view;
		if (generation !== this.#generation) return;
		this.#videoId = videoId;
		this.#start(this.#position);
	}

	/** Tunggu area video terlihat bila mode pemutar memerlukannya. */
	#waitForView() {
		const view = this.#beforePlay?.();
		if (!view) return;
		const generation = this.#generation;
		return view.then((visible) => {
			if (generation !== this.#generation || !this.#wantPlay) return false;
			if (!visible) {
				this.#wantPlay = false;
				this.#events.paused();
			}
			return visible;
		});
	}

	#start(startMs: number) {
		this.#command(this.#wantPlay ? 'loadVideoById' : 'cueVideoById', { videoId: this.#videoId, startSeconds: startMs / 1000 });
		if (this.#wantPlay) this.#wait();
	}

	/** Video yang tidak kunjung mulai dilaporkan sebagai gangguan jaringan. */
	#wait() {
		clearTimeout(this.#patience);
		this.#patience = setTimeout(() => {
			if (this.#wantPlay && this.#state !== PLAYING) this.#events.error('network');
		}, PATIENCE_MS);
	}

	play() {
		this.#wantPlay = true;
		if (!this.#videoId) return;
		const generation = this.#generation;
		const play = () => {
			if (generation !== this.#generation || !this.#wantPlay) return;
			this.#command('playVideo');
			this.#wait();
		};
		const view = this.#waitForView();
		if (view) void view.then((visible) => visible && play());
		else play();
	}

	pause() {
		this.#wantPlay = false;
		clearTimeout(this.#patience);
		if (this.#videoId) this.#command('pauseVideo');
	}

	seek(positionMs: number) {
		this.#position = positionMs;
		this.#positionAt = performance.now();
		if (!this.#videoId) return;
		if (!this.#wantPlay && (this.#state === CUED || this.#state === UNSTARTED)) {
			// `seekTo` pada video yang belum mulai akan memutarnya.
			this.#start(positionMs);
			return;
		}
		this.#target = { ms: positionMs, until: performance.now() + 3000 };
		this.#command('seekTo', positionMs / 1000, true);
	}

	stop() {
		this.#generation++;
		this.#videoId = null;
		this.#wantPlay = false;
		this.#state = UNSTARTED;
		this.#position = 0;
		this.#target = null;
		clearTimeout(this.#patience);
		this.#command('stopVideo');
	}

	setVolume(volume: number) {
		this.#volume = Math.round(volume * 100);
		this.#command('setVolume', this.#volume);
	}

	setRate(rate: number) {
		this.#rate = rate;
		this.#command('setPlaybackRate', rate);
	}

	/** Lepas bingkainya: pratinjau selesai, atau bingkai gagal dimuat dan akan dibuat ulang. */
	destroy() {
		this.#generation++;
		clearTimeout(this.#patience);
		this.#unlisten?.();
		this.#unlisten = null;
		this.#frame?.remove();
		this.#frame = null;
		this.#ready = null;
		this.#videoId = null;
	}

	#post(message: Record<string, unknown>) {
		this.#frame?.contentWindow?.postMessage(JSON.stringify({ id: 'nada', channel: 'widget', ...message }), ORIGIN);
	}

	/** Perintah sebelum bingkai siap tidak perlu dikirim: volume dan laju dipasang ulang saat siap. */
	#command(func: string, ...args: unknown[]) {
		if (this.#unlisten) this.#post({ event: 'command', func, args });
	}

	#receive({ event, info }: { event: string; info?: unknown }) {
		if (!this.#videoId) return;
		if (event === 'onStateChange' && typeof info === 'number') this.#changeState(info);
		else if (event === 'onError' && typeof info === 'number') {
			clearTimeout(this.#patience);
			this.#events.error(errorCode(info));
		} else if (event === 'onAutoplayBlocked') {
			this.#wantPlay = false;
			clearTimeout(this.#patience);
			this.#events.blocked();
		} else if (event === 'infoDelivery' && info && typeof info === 'object') this.#update(info as Info);
	}

	#update(info: Info) {
		if (info.playbackQuality) this.onQuality?.(info.playbackQuality);
		if (this.#settling) return;
		if (info.duration && Math.round(info.duration * 1000) !== this.#duration) {
			this.#duration = Math.round(info.duration * 1000);
			this.#events.progress();
		}
		if (info.currentTime === undefined) return;
		const ms = info.currentTime * 1000;
		if (this.#target) {
			const arrived = Math.abs(ms - this.#target.ms) < 1500;
			if (!arrived && performance.now() < this.#target.until) return;
			this.#target = null;
		}
		this.#position = ms;
		this.#positionAt = performance.now();
	}

	#changeState(state: number) {
		// Mengganti video yang sedang berbunyi melaporkan "jeda" dulu, milik video lama.
		if (this.#settling && (state === PAUSED || state === ENDED)) return;
		this.#settling = false;
		this.#state = state;
		this.#positionAt = performance.now();
		if (state === PLAYING) {
			clearTimeout(this.#patience);
			// Sebagian video baru kembali ke laju normal.
			if (this.#rate !== 1) this.#command('setPlaybackRate', this.#rate);
			// Juga terjadi saat pengguna menekan videonya langsung.
			this.#wantPlay = true;
			this.#events.playing();
		} else if (state === PAUSED) {
			this.#wantPlay = false;
			this.#events.paused();
		} else if (state === BUFFERING && this.#wantPlay) {
			this.#wait();
			this.#events.waiting();
		} else if (state === ENDED) {
			this.#events.ended();
		}
	}
}

function parse(data: unknown): { event: string; info?: unknown } | null {
	if (typeof data !== 'string') return null;
	try {
		const message = JSON.parse(data);
		return typeof message?.event === 'string' ? message : null;
	} catch {
		return null;
	}
}
