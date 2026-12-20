// Tipe antrean berasal dari nada-core (dihasilkan tsify), sama persis dengan yang dipakai Rust.
import type {
	ArtistLink,
	Origin,
	PlayQueue,
	QueueContext,
	QueueItem,
	QueueView,
	RepeatMode,
	TrackRef,
	TrackSource
} from '#lib/wasm/nada-core/nada_core.js';

export type { ArtistLink, Origin, PlayQueue, QueueContext, QueueItem, QueueView, RepeatMode, TrackRef, TrackSource };

export type PlaybackStatus = 'idle' | 'loading' | 'playing' | 'paused' | 'error';

/** Sama dengan `PlayerSnapshot` di app/src-tauri/src/player/mod.rs. */
export interface PlayerSnapshot {
	status: PlaybackStatus;
	current?: QueueItem | null;
	positionMs: number;
	durationMs?: number | null;
	volume: number;
	/** Laju putar, 1 untuk normal. */
	rate: number;
	shuffle: boolean;
	repeat: RepeatMode;
	queueRevision: number;
	queueLength: number;
	/** Kode galat, diterjemahkan dengan `errorText`. */
	error?: string | null;
	/** Sumber yang benar-benar diputar saat metadata antreannya berasal dari katalog lain. */
	playbackSource?: TrackSource['kind'];
	playbackArtworkUrl?: string;
}

export interface ListenReport {
	track: TrackRef;
	listenedMs: number;
	startedAtMs: number;
}

export interface PlayerBackend {
	readonly kind: 'web' | 'native';
	init(): Promise<void>;
	onState(callback: (snapshot: PlayerSnapshot) => void): void;
	onQueue(callback: (queue: QueueView) => void): void;
	/** Hanya web. Di aplikasi Tauri, pemutaran dicatat langsung oleh sisi Rust. */
	onListen(callback: (report: ListenReport) => void): void;
	queueView(): Promise<QueueView>;
	/** Antrean lengkap untuk sinkronisasi antarperangkat. */
	queueSnapshot(): Promise<PlayQueue>;
	setQueue(tracks: TrackRef[], start: number, autoplay: boolean, context: QueueContext | null): Promise<void>;
	playNext(tracks: TrackRef[]): Promise<void>;
	append(tracks: TrackRef[]): Promise<void>;
	/** Sambung antrean dengan lagu serupa. */
	extendRadio(tracks: TrackRef[]): Promise<number | void>;
	/** Tambahkan sisa daftar `key` yang baru selesai dimuat; diabaikan bila daftar lain sudah diputar. */
	extendContext(key: string, tracks: TrackRef[]): Promise<void>;
	remove(uid: string): Promise<void>;
	move(from: number, to: number): Promise<void>;
	/** Hapus lagu yang belum diputar dari satu asal. */
	clearUpcoming(origin: Origin): Promise<void>;
	jump(uid: string): Promise<void>;
	play(): Promise<void>;
	pause(): Promise<void>;
	toggle(): Promise<void>;
	next(): Promise<void>;
	previous(): Promise<void>;
	seek(positionMs: number): Promise<void>;
	setVolume(volume: number): Promise<void>;
	setRate(rate: number): Promise<void>;
	setShuffle(on: boolean): Promise<void>;
	setRepeat(mode: RepeatMode): Promise<void>;
	/** Kualitas untuk backend yang meminta URL stream sendiri (Tauri). */
	setQuality(quality: string): void;
	setAudioOnly?(on: boolean): Promise<void>;
}

export const EMPTY_SNAPSHOT: PlayerSnapshot = {
	status: 'idle',
	current: null,
	positionMs: 0,
	durationMs: null,
	volume: 0.8,
	rate: 1,
	shuffle: false,
	repeat: 'off',
	queueRevision: 0,
	queueLength: 0,
	error: null
};

export const EMPTY_QUEUE: QueueView = { items: [], current: undefined, shuffle: false, repeat: 'off', revision: 0, context: undefined };

/** Lapor pemutaran setelah 30 detik, atau separuh lagu untuk lagu pendek (sama dengan Rust). */
export function listenThreshold(durationMs: number | null | undefined): number {
	return durationMs ? Math.min(durationMs / 2, 30_000) : 30_000;
}
