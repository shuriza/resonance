// Antrean WebAssembly dan pemutar YouTube atau audio langsung, dengan kontrol Media Session.

import initWasm, { Queue } from '#lib/wasm/nada-core/nada_core.js';
import { ApiError } from '#lib/api/client.ts';
import { searchAudiusVersion } from '#lib/audius.ts';
import { kvGet, kvUpdate } from '#lib/storage.ts';
import { deviceId } from '#lib/platform.ts';
import { curve, type Deck, type DeckEvents } from './deck.ts';
import { AudioDeck } from './audio.ts';
import { MediaControls } from './media-session.ts';
import {
	listenThreshold,
	type ListenReport,
	type Origin,
	type PlaybackStatus,
	type PlayerBackend,
	type PlayerSnapshot,
	type PlayQueue,
	type QueueContext,
	type QueueItem,
	type QueueView,
	type RepeatMode,
	type TrackRef
} from './types';
import type { YouTubeDeck } from './youtube.ts';

interface Saved {
	queue: string;
	positionMs: number;
	volume: number;
	rate?: number;
	session?: { id: string; startedAt: number };
}

type DeckName = 'youtube' | 'audio';

export class WebPlayer implements PlayerBackend {
	readonly kind = 'web' as const;
	#queue!: Queue;
	#decks: { youtube: YouTubeDeck; audio: Deck };
	#active: DeckName = 'youtube';
	#audioOnly: boolean;
	#playbackTrack: TrackRef | null = null;
	#audiusLookup: AbortController | null = null;
	#audiusMatches = new Map<string, TrackRef>();
	#media: MediaControls;
	/** Memberi tahu tab lain di browser ini bahwa tab ini mulai memutar. */
	#tabs = typeof BroadcastChannel === 'undefined' ? null : new BroadcastChannel('nada.player');
	#status: PlaybackStatus = 'idle';
	#error: string | null = null;
	/** Lagu aktif belum diserahkan ke sumber suaranya (antrean dipulihkan, selesai, atau gagal). */
	#needsLoad = false;
	/** Keinginan terakhir pengguna. Menjeda selagi memuat harus menang atas pemuatan yang selesai belakangan. */
	#wantPlay = false;
	#resumeAt = 0;
	#volume = 0.8;
	#rate = 1;
	#listened = 0;
	#lastTick = performance.now();
	#startedAt = Date.now();
	#savedRevision = -1;
	#lastSave = 0;
	#session: Saved['session'];
	#stateCallbacks: ((s: PlayerSnapshot) => void)[] = [];
	#queueCallbacks: ((q: QueueView) => void)[] = [];
	#listenCallbacks: ((r: ListenReport) => void)[] = [];
	#emittedRevision = -1;
	/** Salinan antrean dari WebAssembly, diambil ulang hanya bila isinya berubah. */
	#view: QueueView | null = null;

	/** `createYouTube` memasang bingkai YouTube di tempat yang disediakan UI. */
	constructor(createYouTube: (events: DeckEvents) => YouTubeDeck, audioOnly: boolean) {
		this.#audioOnly = audioOnly;
		const youtube = createYouTube(this.#eventsFor('youtube'));
		const audio = new AudioDeck(this.#eventsFor('audio'));
		this.#decks = { youtube, audio };
		this.#media = new MediaControls({
			play: () => void this.play(),
			pause: () => void this.pause(),
			next: () => void this.next(),
			previous: () => void this.previous(),
			seek: (ms) => void this.seek(ms),
			position: () => this.#position()
		});
		setTimeout(() => audio.prepare(), 1500);
	}

	async init() {
		await initWasm();
		const saved = await kvGet<Saved>('player');
		this.#queue = new Queue(deviceId().slice(0, 8), Date.now());
		if (saved) {
			try {
				this.#queue = Queue.fromJson(saved.queue);
				this.#resumeAt = saved.positionMs;
				this.#volume = saved.volume;
				this.#rate = saved.rate ?? 1;
				this.#session = saved.session;
			} catch {
				// Snapshot rusak atau dari versi lama: mulai dengan antrean kosong.
			}
		}
		this.#needsLoad = this.#queue.length > 0;
		if (this.#needsLoad) this.#status = 'paused';
		this.#savedRevision = this.#queue.revision();
		for (const deck of Object.values(this.#decks)) {
			deck.setVolume(curve(this.#volume));
			deck.setRate(this.#rate);
		}
		this.#media.show(this.#current());
		setInterval(() => this.#tick(), 250);
		this.#tabs?.addEventListener('message', () => {
			if (this.#wantPlay) void this.pause();
		});
		window.addEventListener('online', () => {
			if (this.#status === 'error' && this.#error === 'network' && this.#wantPlay) void this.#load(true, this.#resumeAt);
		});
		window.addEventListener('pagehide', () => this.#persist(this.#status === 'playing'));
		this.#emit(true);
	}

	onState(callback: (s: PlayerSnapshot) => void) {
		this.#stateCallbacks.push(callback);
	}
	onQueue(callback: (q: QueueView) => void) {
		this.#queueCallbacks.push(callback);
	}
	onListen(callback: (r: ListenReport) => void) {
		this.#listenCallbacks.push(callback);
	}
	setQuality() {
		// Dibaca dari pengaturan setiap kali lagu dimuat.
	}

	async setAudioOnly(on: boolean) {
		if (this.#audioOnly === on) return;
		const position = this.#position();
		this.#audioOnly = on;
		if (on) this.#decks.youtube.destroy();
		if (this.#current()?.track.source.kind !== 'youtube' || (this.#needsLoad && this.#status === 'paused')) return;
		await this.#load(this.#wantPlay && (on || !document.hidden), position);
	}

	async queueView() {
		return this.#queueNow();
	}

	async queueSnapshot() {
		return JSON.parse(this.#queue.toJson()) as PlayQueue;
	}

	async setQueue(tracks: TrackRef[], start: number, autoplay: boolean, context: QueueContext | null) {
		this.#reportListen();
		this.#queue.replace(tracks, start, context);
		await this.#load(autoplay, 0, true);
	}

	async playNext(tracks: TrackRef[]) {
		const wasEmpty = this.#queue.length === 0;
		this.#queue.playNext(tracks);
		if (wasEmpty && this.#queue.length) await this.#load(true, 0, true);
		this.#emit(true);
	}

	async append(tracks: TrackRef[]) {
		const wasEmpty = this.#queue.length === 0;
		this.#queue.append(tracks);
		if (wasEmpty && this.#queue.length) await this.#load(true, 0, true);
		this.#emit(true);
	}

	async extendRadio(tracks: TrackRef[]) {
		const added = this.#queue.extendRadio(tracks);
		this.#emit(true);
		return added;
	}

	async extendContext(key: string, tracks: TrackRef[]) {
		this.#queue.extendContext(key, tracks);
		this.#emit(true);
	}

	async remove(uid: string) {
		const playing = this.#wantPlay;
		if (this.#queue.remove(uid) === true) await this.#load(playing, 0);
		this.#emit(true);
	}

	async move(from: number, to: number) {
		this.#queue.moveItem(from, to);
		this.#emit(true);
	}

	async clearUpcoming(origin: Origin) {
		this.#queue.clearUpcoming(origin);
		this.#emit(true);
	}

	async jump(uid: string) {
		this.#reportListen();
		if (this.#queue.jumpTo(uid)) await this.#load(true, 0, true);
	}

	async play() {
		if (!this.#current()) return;
		this.#wantPlay = true;
		if (this.#needsLoad || this.#status === 'error') return this.#load(true, this.#resumeAt, true);
		this.#persist(true, { positionMs: this.#position() });
		if (!this.#audiusLookup) this.#decks[this.#active].play();
		if (this.#status === 'paused') this.#status = 'loading';
		this.#emit(true);
	}

	async pause() {
		this.#wantPlay = false;
		if (!this.#audiusLookup) this.#decks[this.#active].pause();
		if (this.#status === 'loading' || this.#status === 'playing') this.#status = 'paused';
		this.#emit(true);
		this.#persist(true);
	}

	async toggle() {
		if (this.#status === 'playing' || this.#status === 'loading') await this.pause();
		else await this.play();
	}

	async next() {
		this.#reportListen();
		await this.#apply(this.#queue.advance(true), true);
	}

	async previous() {
		const step = this.#queue.previous(this.#position());
		if (step.action === 'restart') return this.seek(0);
		this.#reportListen();
		await this.#apply(step, true);
	}

	async seek(positionMs: number) {
		const target = Math.max(0, positionMs);
		this.#resumeAt = target;
		if (!this.#needsLoad && !this.#audiusLookup) this.#decks[this.#active].seek(target);
		this.#emit(true);
		this.#persist(true);
	}

	async setVolume(volume: number) {
		this.#volume = Math.min(1, Math.max(0, volume));
		for (const deck of Object.values(this.#decks)) deck.setVolume(curve(this.#volume));
		this.#emit(true);
		this.#persist(true);
	}

	async setRate(rate: number) {
		this.#rate = rate;
		for (const deck of Object.values(this.#decks)) deck.setRate(rate);
		this.#emit(true);
		this.#persist(true);
	}

	async setShuffle(on: boolean) {
		this.#queue.setShuffle(on);
		this.#emit(true);
	}

	async setRepeat(mode: RepeatMode) {
		this.#queue.setRepeat(mode);
		this.#emit(true);
	}

	#queueNow(): QueueView {
		if (this.#view?.revision !== this.#queue.revision()) this.#view = this.#queue.view() as QueueView;
		return this.#view as QueueView;
	}

	#current(): QueueItem | undefined {
		const { items, current } = this.#queueNow();
		return current === undefined ? undefined : items[current];
	}

	async #apply(step: { action: string; item?: QueueItem | null }, newSession = false) {
		if (step.action === 'finished') {
			this.#cancelLookup();
			this.#decks[this.#active].stop();
			this.#playbackTrack = null;
			this.#needsLoad = true;
			this.#wantPlay = false;
			this.#resumeAt = 0;
			this.#status = 'paused';
			this.#error = null;
			this.#media.show(this.#current());
			this.#emit(true);
			if (newSession && this.#current()) this.#persist(true, { positionMs: 0 });
			return;
		}
		await this.#load(true, 0, newSession);
	}

	async #load(autoplay: boolean, startMs: number, newSession = false) {
		const item = this.#current();
		this.#cancelLookup();
		this.#playbackTrack = null;
		this.#needsLoad = false;
		this.#wantPlay = autoplay;
		this.#error = null;
		this.#resumeAt = startMs;
		this.#startedAt = Date.now();
		this.#listened = 0;
		if (newSession) this.#persist(true, { positionMs: startMs });
		this.#media.show(item);
		if (!item) {
			this.#decks[this.#active].stop();
			this.#status = 'idle';
			this.#emit(true);
			return;
		}
		const { track } = item;
		if (!this.#audioOnly || track.source.kind !== 'youtube') return this.#start(track);
		const { videoId } = track.source;
		const cached = this.#audiusMatches.get(videoId);
		if (cached) return this.#start(cached);

		const lookup = new AbortController();
		this.#audiusLookup = lookup;
		this.#decks[this.#active].stop();
		this.#status = autoplay ? 'loading' : 'paused';
		this.#emit(true);
		let match: TrackRef | null;
		try {
			({ match } = await searchAudiusVersion(track, lookup.signal));
		} catch (err) {
			if (lookup !== this.#audiusLookup) return;
			this.#lookupFailed(err instanceof ApiError ? err.code : 'audius_unavailable');
			return;
		}
		if (lookup !== this.#audiusLookup) return;
		if (!match) return this.#lookupFailed('audius_no_match');
		this.#audiusLookup = null;
		this.#audiusMatches.set(videoId, match);
		await this.#start(match);
	}

	#cancelLookup() {
		this.#audiusLookup?.abort();
		this.#audiusLookup = null;
	}

	#lookupFailed(error: string) {
		this.#audiusLookup = null;
		this.#needsLoad = true;
		this.#error = error;
		this.#status = 'error';
		this.#emit(true);
	}

	#start(track: TrackRef) {
		const wanted: DeckName = track.source.kind === 'youtube' ? 'youtube' : 'audio';
		if (wanted !== this.#active) this.#decks[this.#active].stop();
		this.#active = wanted;
		this.#playbackTrack = track;
		this.#media.show(this.#current(), track.artworkUrl);
		this.#status = this.#wantPlay ? 'loading' : 'paused';
		this.#emit(true);
		return this.#decks[wanted].load(track, this.#resumeAt, this.#wantPlay);
	}

	#eventsFor(name: DeckName): DeckEvents {
		// Sumber yang tidak aktif bisa masih mengirim sisa kejadian setelah dihentikan.
		const when = (action: () => void) => () => {
			if (this.#active === name && !this.#needsLoad && !this.#audiusLookup) action();
		};
		const status = (next: PlaybackStatus) => {
			this.#status = next;
			this.#emit(true);
		};
		return {
			playing: when(() => {
				// Pengguna juga bisa menekan Putar langsung di pemutar YouTube.
				if (name === 'youtube' && !this.#wantPlay) this.#persist(true, { positionMs: this.#position() });
				this.#wantPlay = true;
				this.#error = null;
				this.#tabs?.postMessage('playing');
				status('playing');
			}),
			paused: when(() => {
				this.#wantPlay = false;
				if (this.#status !== 'error') status('paused');
				this.#persist(true);
			}),
			waiting: when(() => this.#wantPlay && status('loading')),
			ended: when(() => {
				this.#reportListen();
				void this.#apply(this.#queue.advance(false));
			}),
			progress: when(() => this.#emit(true)),
			blocked: when(() => {
				this.#wantPlay = false;
				this.#error = 'autoplay_blocked';
				status('paused');
			}),
			error: (code) => {
				if (this.#active !== name || this.#needsLoad || this.#audiusLookup) return;
				this.#resumeAt = this.#position();
				this.#needsLoad = true;
				this.#error = code;
				status('error');
			}
		};
	}

	#position(): number {
		return this.#needsLoad || this.#audiusLookup ? this.#resumeAt : this.#decks[this.#active].positionMs;
	}

	#duration(): number | null {
		const stored = this.#current()?.track.durationMs ?? null;
		return this.#needsLoad || this.#audiusLookup ? stored : (this.#decks[this.#active].durationMs ?? stored);
	}

	#snapshot(): PlayerSnapshot {
		const view = this.#queueNow();
		return {
			status: this.#status,
			current: this.#current() ?? null,
			positionMs: this.#position(),
			durationMs: this.#duration(),
			volume: this.#volume,
			rate: this.#rate,
			shuffle: view.shuffle,
			repeat: view.repeat,
			queueRevision: view.revision,
			queueLength: view.items.length,
			error: this.#error,
			playbackSource: this.#playbackTrack?.source.kind,
			playbackArtworkUrl: this.#playbackTrack?.artworkUrl
		};
	}

	#emit(force: boolean) {
		if (!force && this.#status !== 'playing') return;
		const snapshot = this.#snapshot();
		if (snapshot.queueRevision !== this.#emittedRevision) {
			this.#emittedRevision = snapshot.queueRevision;
			for (const callback of this.#queueCallbacks) callback(this.#queueNow());
		}
		for (const callback of this.#stateCallbacks) callback(snapshot);
		this.#media.update(snapshot);
	}

	#tick() {
		const now = performance.now();
		if (this.#status === 'playing') this.#listened += now - this.#lastTick;
		this.#lastTick = now;
		this.#emit(false);
		this.#persist(false);
	}

	#reportListen() {
		const listened = this.#listened;
		this.#listened = 0;
		const current = this.#current();
		if (current && listened > 0 && listened >= listenThreshold(current.track.durationMs)) {
			const report = { track: current.track, listenedMs: Math.round(listened), startedAtMs: this.#startedAt };
			for (const callback of this.#listenCallbacks) callback(report);
		}
		this.#startedAt = Date.now();
	}

	#persist(force: boolean, newSession?: { positionMs: number }) {
		const revision = this.#queue.revision();
		// Berkala hanya selagi memutar, supaya tab yang diam tidak menimpa posisi milik tab yang dipakai.
		const due = this.#status === 'playing' && Date.now() - this.#lastSave > 10_000;
		if (!force && revision === this.#savedRevision && !due) return;
		this.#savedRevision = revision;
		this.#lastSave = Date.now();
		if (newSession) {
			const startedAt = Math.max(performance.timeOrigin + performance.now(), (this.#session?.startedAt ?? 0) + 1);
			this.#session = { id: crypto.randomUUID(), startedAt };
		}
		const saved: Saved = {
			queue: this.#queue.toJson(),
			positionMs: newSession?.positionMs ?? this.#position(),
			volume: this.#volume,
			rate: this.#rate,
			session: this.#session
		};
		// Tab yang dijeda menyimpan keadaan terakhirnya. Periksa sesi dalam transaksi yang sama
		// supaya penulisan itu tidak menimpa antrean tab yang baru mulai memutar.
		void kvUpdate<Saved>('player', (latest) => {
			const previous = latest?.session;
			if (!latest || !previous) return saved;
			const current = saved.session;
			if (current && (current.id === previous.id || current.startedAt > previous.startedAt)) return saved;
			return latest;
		});
	}
}
