// Pemutar aplikasi Tauri: antrean dan audio berjalan di Rust (lihat app/src-tauri/src/player).
// UI hanya mengirim perintah dan menerima status lewat event. Pengecualiannya lagu YouTube: Rust tetap
// memegang antreannya, tetapi suaranya dari pemutar tersemat di WebView ini, yang melapor balik.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { curve, type DeckEvents } from './deck.ts';
import type {
	Origin,
	PlayerBackend,
	PlayerSnapshot,
	PlayQueue,
	QueueContext,
	QueueView,
	RepeatMode,
	TrackRef
} from './types';
import type { YouTubeDeck } from './youtube.ts';

/** Perintah untuk pemutar tersemat, sama dengan `external::Order` di Rust. */
type Order =
	| { type: 'load'; token: number; track: TrackRef; startMs: number; autoplay: boolean }
	| { type: 'play' }
	| { type: 'pause' }
	| { type: 'seek'; positionMs: number }
	| { type: 'volume'; volume: number }
	| { type: 'rate'; rate: number }
	| { type: 'stop' };

interface Report {
	token: number;
	playing: boolean;
	buffering: boolean;
	ended: boolean;
	error: string | null;
}

export class NativePlayer implements PlayerBackend {
	readonly kind = 'native' as const;
	#state: ((s: PlayerSnapshot) => void)[] = [];
	#queue: ((q: QueueView) => void)[] = [];
	#youtube: YouTubeDeck;
	#report: Report = { token: 0, playing: false, buffering: false, ended: false, error: null };

	constructor(createYouTube: (events: DeckEvents) => YouTubeDeck) {
		const report = (change: Partial<Report>) => () => this.#send(change);
		this.#youtube = createYouTube({
			playing: report({ playing: true, buffering: false }),
			paused: report({ playing: false, buffering: false }),
			waiting: report({ playing: true, buffering: true }),
			ended: report({ playing: false, ended: true }),
			progress: report({}),
			blocked: report({ playing: false, buffering: false }),
			error: (error) => this.#send({ playing: false, buffering: false, error })
		});
	}

	async init() {
		await listen<PlayerSnapshot>('player://state', (event) => this.#state.forEach((cb) => cb(event.payload)));
		await listen<QueueView>('player://queue', (event) => this.#queue.forEach((cb) => cb(event.payload)));
		await listen<Order>('player://external', (event) => this.#obey(event.payload));
		// Saat tersembunyi, Rust berhenti mengirim event; keadaan terbaru dikirim begitu terlihat lagi.
		document.addEventListener('visibilitychange', () => void invoke('player_set_visible', { visible: !document.hidden }));
		await invoke('player_set_visible', { visible: true });
		const [snapshot, queue] = await Promise.all([invoke<PlayerSnapshot>('player_snapshot'), invoke<QueueView>('player_queue')]);
		this.#youtube.setVolume(curve(snapshot.volume));
		this.#youtube.setRate(snapshot.rate);
		this.#state.forEach((cb) => cb(snapshot));
		this.#queue.forEach((cb) => cb(queue));
		setInterval(() => this.#report.playing && this.#send({}), 500);
		setTimeout(() => void this.#youtube.prepare().catch(() => undefined), 1500);
	}

	#obey(order: Order) {
		switch (order.type) {
			case 'load':
				this.#report = { token: order.token, playing: order.autoplay, buffering: order.autoplay, ended: false, error: null };
				return void this.#youtube.load(order.track, order.startMs, order.autoplay);
			case 'play':
				return this.#youtube.play();
			case 'pause':
				return this.#youtube.pause();
			case 'seek':
				return this.#youtube.seek(order.positionMs);
			case 'volume':
				return this.#youtube.setVolume(curve(order.volume));
			case 'rate':
				return this.#youtube.setRate(order.rate);
			case 'stop':
				this.#report = { ...this.#report, token: 0, playing: false };
				return this.#youtube.stop();
		}
	}

	#send(change: Partial<Report>) {
		if (!this.#report.token) return;
		this.#report = { ...this.#report, ...change };
		const { positionMs, durationMs } = this.#youtube;
		void invoke('player_external_report', { report: { ...this.#report, positionMs, durationMs } });
	}

	onState(callback: (s: PlayerSnapshot) => void) {
		this.#state.push(callback);
	}
	onQueue(callback: (q: QueueView) => void) {
		this.#queue.push(callback);
	}
	onListen() {}

	setQuality(quality: string) {
		void invoke('player_set_quality', { quality });
	}

	queueView = () => invoke<QueueView>('player_queue');
	queueSnapshot = () => invoke<PlayQueue>('player_queue_snapshot');
	setQueue = (tracks: TrackRef[], start: number, autoplay: boolean, context: QueueContext | null) =>
		invoke<void>('player_set_queue', { tracks, start, autoplay, context });
	playNext = (tracks: TrackRef[]) => invoke<void>('player_play_next', { tracks });
	append = (tracks: TrackRef[]) => invoke<void>('player_append', { tracks });
	extendRadio = (tracks: TrackRef[]) => invoke<void>('player_extend_radio', { tracks });
	extendContext = (key: string, tracks: TrackRef[]) => invoke<void>('player_extend_context', { key, tracks });
	remove = (uid: string) => invoke<void>('player_remove', { uid });
	move = (from: number, to: number) => invoke<void>('player_move', { from, to });
	clearUpcoming = (origin: Origin) => invoke<void>('player_clear_upcoming', { origin });
	jump = (uid: string) => invoke<void>('player_jump', { uid });
	play = () => invoke<void>('player_play');
	pause = () => invoke<void>('player_pause');
	toggle = () => invoke<void>('player_toggle');
	next = () => invoke<void>('player_next');
	previous = () => invoke<void>('player_previous');
	seek = (positionMs: number) => invoke<void>('player_seek', { positionMs: Math.max(0, Math.round(positionMs)) });
	setVolume = (volume: number) => invoke<void>('player_set_volume', { volume });
	setRate = (rate: number) => invoke<void>('player_set_rate', { rate });
	setShuffle = (on: boolean) => invoke<void>('player_set_shuffle', { on });
	setRepeat = (mode: RepeatMode) => invoke<void>('player_set_repeat', { mode });
}
