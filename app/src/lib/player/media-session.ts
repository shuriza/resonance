import { imageSrc } from '#lib/tracks.ts';
import type { PlayerSnapshot, QueueItem } from './types.ts';

interface Actions {
	play(): void;
	pause(): void;
	next(): void;
	previous(): void;
	seek(positionMs: number): void;
	position(): number;
}

/** Tombol media keyboard dan panel media sistem operasi. Browser hanya memberikannya kepada halaman
 * yang punya pemutar sendiri, sedangkan suara YouTube berasal dari bingkainya. Karena itu di komputer
 * halaman ini ikut memutar rekaman hening. Di ponsel tidak, supaya bilah medianya tetap milik YouTube. */
export class MediaControls {
	#session = 'mediaSession' in navigator ? navigator.mediaSession : null;
	#silence: HTMLAudioElement | null = null;
	#shown: string | null = null;

	constructor(actions: Actions) {
		if (!this.#session) return;
		const step = 10_000;
		const handlers: [MediaSessionAction, MediaSessionActionHandler][] = [
			['play', () => actions.play()],
			['pause', () => actions.pause()],
			['previoustrack', () => actions.previous()],
			['nexttrack', () => actions.next()],
			['seekto', (details) => details.seekTime != null && actions.seek(details.seekTime * 1000)],
			['seekbackward', () => actions.seek(Math.max(0, actions.position() - step))],
			['seekforward', () => actions.seek(actions.position() + step)]
		];
		for (const [action, handler] of handlers) {
			try {
				this.#session.setActionHandler(action, handler);
			} catch {
				// Ketersediaan masing-masing tombol berbeda antarbrowser.
			}
		}
		if (matchMedia('(hover: hover) and (pointer: fine)').matches) {
			this.#silence = new Audio(silence());
			this.#silence.loop = true;
		}
	}

	show(item: QueueItem | null | undefined, artwork = item?.track.artworkUrl) {
		const shown = item ? `${item.uid}:${artwork ?? ''}` : null;
		if (!this.#session || this.#shown === shown) return;
		this.#shown = shown;
		const src = imageSrc(artwork, 512);
		this.#session.metadata = item
			? new MediaMetadata({
					title: item.track.title,
					artist: item.track.artist,
					album: item.track.album ?? '',
					artwork: src?.startsWith('http') ? [{ src, sizes: '512x512' }] : []
				})
			: null;
	}

	update({ status, current, positionMs, durationMs, rate, playbackSource }: PlayerSnapshot) {
		if (!this.#session) return;
		const playing = status === 'playing';
		if (this.#silence) {
			const playSilence = playing && (playbackSource ?? current?.track.source.kind) === 'youtube';
			if (playSilence && this.#silence.paused) void this.#silence.play().catch(() => undefined);
			else if (!playSilence && !this.#silence.paused) this.#silence.pause();
		}
		this.#session.playbackState = playing ? 'playing' : current ? 'paused' : 'none';
		if (!durationMs || positionMs > durationMs) return;
		try {
			this.#session.setPositionState({ duration: durationMs / 1000, position: positionMs / 1000, playbackRate: rate });
		} catch {
			// Beberapa browser menolak posisi saat metadata belum siap.
		}
	}
}

/** Rekaman hening 10 detik. Browser mengabaikan pemutar yang lebih pendek dari 5 detik. */
function silence(): string {
	const rate = 8000;
	const samples = rate * 10;
	const wav = new DataView(new ArrayBuffer(44 + samples));
	const text = (offset: number, value: string) => [...value].forEach((c, i) => wav.setUint8(offset + i, c.charCodeAt(0)));
	text(0, 'RIFF');
	wav.setUint32(4, 36 + samples, true);
	text(8, 'WAVEfmt ');
	wav.setUint32(16, 16, true);
	wav.setUint16(20, 1, true);
	wav.setUint16(22, 1, true);
	wav.setUint32(24, rate, true);
	wav.setUint32(28, rate, true);
	wav.setUint16(32, 1, true);
	wav.setUint16(34, 8, true);
	text(36, 'data');
	wav.setUint32(40, samples, true);
	new Uint8Array(wav.buffer, 44).fill(128);
	return URL.createObjectURL(new Blob([wav], { type: 'audio/wav' }));
}
