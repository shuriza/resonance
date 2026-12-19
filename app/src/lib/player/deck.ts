import type { TrackRef } from './types.ts';

/** Kejadian dari sumber suara, dikirim ke pemilik antrean. */
export interface DeckEvents {
	playing(): void;
	paused(): void;
	waiting(): void;
	ended(): void;
	/** Posisi atau durasi berubah di luar detak biasa, misalnya setelah lompat. */
	progress(): void;
	/** Kode galat, diterjemahkan dengan `errorText`. */
	error(code: string): void;
	/** Browser menolak memutar tanpa sentuhan pengguna. */
	blocked(): void;
}

/** Satu sumber suara di browser: berkas HLS dari server Nada, atau pemutar tersemat YouTube. */
export interface Deck {
	/** Selesai setelah lagu diserahkan ke pemutarnya. Pemuatan yang tersusul pemuatan lain diabaikan. */
	load(track: TrackRef, startMs: number, autoplay: boolean): Promise<void>;
	play(): void;
	pause(): void;
	seek(positionMs: number): void;
	stop(): void;
	/** 0..1, sudah termasuk kurva pendengaran. */
	setVolume(volume: number): void;
	setRate(rate: number): void;
	readonly positionMs: number;
	readonly durationMs: number | null;
}

/** Kurva kuadrat agar penggeser volume terasa linear di telinga (sama dengan desktop). */
export function curve(volume: number): number {
	return Math.min(1, Math.max(0, volume)) ** 2;
}
