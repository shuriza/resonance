import { catalogApi } from '#lib/api/endpoints.ts';
import { isTauri, platform } from '#lib/platform.ts';
import { NativePlayer } from '#lib/player/native.ts';
import {
	EMPTY_QUEUE,
	EMPTY_SNAPSHOT,
	type Origin,
	type PlayerBackend,
	type PlayerSnapshot,
	type QueueContext,
	type QueueView,
	type RepeatMode,
	type TrackRef,
	type TrackSource
} from '#lib/player/types.ts';
import { YouTubeDeck } from '#lib/player/youtube.ts';
import type { DeckEvents } from '#lib/player/deck.ts';
import { trackKey } from '#lib/tracks.ts';
import { auth } from './auth.svelte.ts';
import { settings } from './settings.svelte.ts';

class PlayerStore {
	snapshot = $state.raw<PlayerSnapshot>(EMPTY_SNAPSHOT);
	queue = $state.raw<QueueView>(EMPTY_QUEUE);
	ready = $state(false);
	/** Kualitas video yang sedang dikirim YouTube, misalnya `hd1080`. */
	videoQuality = $state<string | null>(null);
	/** Waktu lokal saat snapshot terakhir diterima, untuk menggerakkan posisi di antara event. */
	#receivedAt = 0;
	#backend: PlayerBackend | null = null;

	get current() {
		return this.snapshot.current ?? null;
	}

	get track(): TrackRef | null {
		return this.snapshot.current?.track ?? null;
	}

	get usesYouTube() {
		return this.track?.source.kind === 'youtube' && (isTauri || !settings.audioOnly);
	}

	get artworkUrl() {
		return this.snapshot.playbackArtworkUrl ?? this.track?.artworkUrl;
	}

	get isPlaying() {
		return this.snapshot.status === 'playing';
	}

	get isBusy() {
		return this.snapshot.status === 'loading';
	}

	/** Posisi perkiraan sekarang: snapshot terakhir ditambah waktu berjalan bila sedang diputar. */
	positionAt(now: number): number {
		const { positionMs, status, rate, durationMs } = this.snapshot;
		if (status !== 'playing') return positionMs;
		const moved = positionMs + Math.max(0, now - this.#receivedAt) * rate;
		return durationMs ? Math.min(moved, durationMs) : moved;
	}

	isCurrent(source: TrackSource): boolean {
		return !!this.track && trackKey(this.track.source) === trackKey(source);
	}

	/** Halaman dengan kunci ini yang sedang diputar, lihat `QueueContext::key`. */
	isContext(key: string): boolean {
		return this.queue.context?.key === key;
	}

	/** `host` menampung bingkai YouTube dan harus tetap terpasang selama aplikasi terbuka. */
	async init(host: HTMLElement, beforeYouTubePlay: () => Promise<boolean> | undefined) {
		if (this.#backend) return;
		const createYouTube = (events: DeckEvents) => {
			const deck = new YouTubeDeck(host, events, beforeYouTubePlay);
			deck.onQuality = (quality) => (this.videoQuality = quality);
			return deck;
		};
		const backend: PlayerBackend = isTauri
			? new NativePlayer(createYouTube)
			: new (await import('#lib/player/web.ts')).WebPlayer(createYouTube, settings.audioOnly);
		backend.onState((snapshot) => {
			this.snapshot = snapshot;
			this.#receivedAt = performance.now();
		});
		backend.onQueue((queue) => (this.queue = queue));
		// Statistik musisi di server Nada. Riwayat pendengar sendiri dicatat `player/history.svelte.ts`.
		backend.onListen((report) => {
			if (report.track.source.kind !== 'remote' || !auth.signedIn) return;
			void catalogApi
				.recordPlay(report.track.source.trackId, {
					playedMs: report.listenedMs,
					platform: platform(),
					startedAt: new Date(report.startedAtMs).toISOString()
				})
				.catch(() => undefined);
		});
		this.#backend = backend;
		await backend.init();
		this.ready = true;
	}

	queueSnapshot() {
		return this.#backend?.queueSnapshot() ?? Promise.resolve(null);
	}

	setQuality(quality: string) {
		this.#backend?.setQuality(quality);
	}

	setAudioOnly(on: boolean) {
		this.#run((backend) => backend.setAudioOnly?.(on) ?? Promise.resolve());
	}

	#run(action: (b: PlayerBackend) => Promise<void>) {
		if (this.#backend) void action(this.#backend).catch((err) => console.error('perintah pemutar gagal', err));
	}

	/** Putar sebuah daftar mulai dari lagu ke-`start`. `context` adalah halaman asalnya. */
	play(tracks: TrackRef[], start = 0, context: QueueContext | null = null) {
		if (tracks.length) this.#run((b) => b.setQueue(tracks, start, true, context));
	}

	shuffle(tracks: TrackRef[], context: QueueContext | null = null) {
		if (!tracks.length) return;
		this.#run(async (b) => {
			await b.setShuffle(true);
			await b.setQueue(tracks, Math.floor(Math.random() * tracks.length), true, context);
		});
	}

	playNext(tracks: TrackRef[]) {
		this.#run((b) => b.playNext(tracks));
	}

	append(tracks: TrackRef[]) {
		this.#run((b) => b.append(tracks));
	}

	async extendRadio(tracks: TrackRef[]) {
		const revision = this.queue.revision;
		const added = await this.#backend?.extendRadio(tracks);
		return typeof added === 'number' ? added > 0 : this.queue.revision !== revision;
	}

	extendContext(key: string, tracks: TrackRef[]) {
		this.#run((b) => b.extendContext(key, tracks));
	}

	/** Ganti lagu aktif dengan versi lain tanpa mengubah sisa antrean. */
	replaceCurrent(track: TrackRef) {
		const uid = this.current?.uid;
		if (!uid) return;
		this.#run(async (b) => {
			await b.playNext([track]);
			await b.remove(uid);
		});
	}

	clear() {
		this.#run((b) => b.setQueue([], 0, false, null));
	}

	remove(uid: string) {
		this.#run((b) => b.remove(uid));
	}

	move(from: number, to: number) {
		this.#run((b) => b.move(from, to));
	}

	clearUpcoming(origin: Origin) {
		this.#run((b) => b.clearUpcoming(origin));
	}

	jump(uid: string) {
		this.#run((b) => b.jump(uid));
	}

	toggle() {
		this.#run((b) => b.toggle());
	}

	resume() {
		this.#run((b) => b.play());
	}

	pause() {
		this.#run((b) => b.pause());
	}

	next() {
		this.#run((b) => b.next());
	}

	previous() {
		this.#run((b) => b.previous());
	}

	seek(positionMs: number) {
		const target = Math.max(0, Math.min(positionMs, this.snapshot.durationMs ?? positionMs));
		this.snapshot = { ...this.snapshot, positionMs: target };
		this.#receivedAt = performance.now();
		this.#run((b) => b.seek(target));
	}

	/** Mundur atau maju sekian milidetik. */
	skip(deltaMs: number) {
		if (this.current) this.seek(this.positionAt(performance.now()) + deltaMs);
	}

	setVolume(volume: number) {
		const next = Math.min(1, Math.max(0, volume));
		this.snapshot = { ...this.snapshot, volume: next };
		this.#run((b) => b.setVolume(next));
	}

	setRate(rate: number) {
		this.#run((b) => b.setRate(rate));
	}

	toggleShuffle() {
		const on = !this.snapshot.shuffle;
		this.#run((b) => b.setShuffle(on));
	}

	cycleRepeat() {
		const order: RepeatMode[] = ['off', 'all', 'one'];
		const next = order[(order.indexOf(this.snapshot.repeat) + 1) % order.length];
		this.#run((b) => b.setRepeat(next));
	}
}

export const player = new PlayerStore();
