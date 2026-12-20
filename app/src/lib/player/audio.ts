// Audio langsung dari Audius dan HLS dari server Nada memakai elemen audio yang sama.

import type Hls from 'hls.js';
import { ApiError, type StreamInfo } from '#lib/api/client.ts';
import { catalogApi } from '#lib/api/endpoints.ts';
import { audiusStreamUrl, isAudiusTrackId } from '#lib/audius.ts';
import { settings } from '#lib/stores/settings.svelte.ts';
import type { Deck, DeckEvents } from './deck.ts';
import type { TrackRef } from './types.ts';

const MAX_NETWORK_RETRIES = 2;

/** Browser Apple memakai pemutar HLS bawaannya (perlu untuk pemutaran latar belakang di iOS). Chrome
 * 142+ juga mengaku mendukung HLS, tetapi gagal memutar playlist byte-range campuran Opus/AAC, jadi
 * browser lain memakai hls.js dan native hanya cadangan. */
const nativeHlsFirst = navigator.vendor.startsWith('Apple');

export class AudioDeck implements Deck {
	#audio = new Audio();
	#events: DeckEvents;
	#hls: Hls | null = null;
	#blobs: string[] = [];
	#track: TrackRef | null = null;
	#generation = 0;
	#attached = false;
	#wantPlay = false;
	#resumeAt = 0;
	#networkRetries = 0;

	constructor(events: DeckEvents) {
		this.#events = events;
		const audio = this.#audio;
		audio.preload = 'auto';
		audio.addEventListener('playing', () => {
			if (!this.#attached || audio.paused) return;
			this.#networkRetries = 0;
			events.playing();
		});
		audio.addEventListener('pause', () => this.#attached && audio.paused && !audio.ended && events.paused());
		audio.addEventListener('waiting', () => this.#attached && events.waiting());
		audio.addEventListener('ended', () => this.#attached && audio.ended && events.ended());
		audio.addEventListener('durationchange', () => events.progress());
		audio.addEventListener('error', () => {
			if (!this.#attached || !audio.error) return;
			console.warn('[pemutar] galat elemen audio', audio.error?.code, audio.error?.message);
			events.error(audio.error.code === MediaError.MEDIA_ERR_NETWORK ? 'network' : 'stream_unavailable');
		});
	}

	/** Ambil hls.js selagi santai supaya lagu pertama tidak menunggu unduhannya. */
	prepare() {
		if (!nativeHlsFirst) void import('hls.js').catch(() => undefined);
	}

	get positionMs(): number {
		return this.#attached ? Math.round((this.#audio.currentTime || 0) * 1000) : this.#resumeAt;
	}

	get durationMs(): number | null {
		const seconds = this.#audio.duration;
		return Number.isFinite(seconds) && seconds > 0 ? Math.round(seconds * 1000) : (this.#track?.durationMs ?? null);
	}

	load(track: TrackRef, startMs: number, autoplay: boolean) {
		this.#networkRetries = 0;
		return this.#load(track, startMs, autoplay);
	}

	async #load(track: TrackRef, startMs: number, autoplay: boolean) {
		const generation = ++this.#generation;
		this.#track = track;
		this.#wantPlay = autoplay;
		this.#resumeAt = startMs;
		this.#detach();
		try {
			const { source } = track;
			if (source.kind === 'audius' && isAudiusTrackId(source.trackId)) {
				this.#audio.src = audiusStreamUrl(source.trackId);
			} else if (source.kind === 'remote') {
				const info = await catalogApi.stream(source.trackId, settings.quality, !nativeHlsFirst);
				if (generation !== this.#generation) return;
				await this.#attachHls(info, generation);
				if (generation !== this.#generation) return;
			} else {
				throw new DeckError('unsupported_format');
			}
			this.#attached = true;
			if (this.#resumeAt > 0) this.#audio.currentTime = this.#resumeAt / 1000;
			if (this.#wantPlay) await this.#audio.play();
		} catch (err) {
			if (generation !== this.#generation) return;
			// `play()` yang dipotong jeda atau lagu berikutnya bukan kegagalan.
			if (err instanceof DOMException && err.name === 'AbortError') return;
			if (err instanceof DOMException && err.name === 'NotAllowedError') return this.#events.blocked();
			console.warn('[pemutar] gagal memuat lagu', err);
			if (err instanceof DeckError) this.#events.error(err.code);
			else this.#events.error(err instanceof ApiError && err.status === 0 ? 'network' : 'stream_unavailable');
		}
	}

	play() {
		this.#wantPlay = true;
		if (this.#attached) void this.#audio.play().catch(() => undefined);
	}

	pause() {
		this.#wantPlay = false;
		this.#audio.pause();
	}

	seek(positionMs: number) {
		this.#resumeAt = positionMs;
		if (this.#attached) this.#audio.currentTime = positionMs / 1000;
	}

	stop() {
		this.#generation++;
		this.#detach();
	}

	setVolume(volume: number) {
		this.#audio.volume = volume;
	}

	setRate(rate: number) {
		// `defaultPlaybackRate` dipakai lagi setiap kali sumber baru dipasang.
		this.#audio.defaultPlaybackRate = rate;
		this.#audio.playbackRate = rate;
	}

	/** Pasang sumber HLS ke elemen audio. */
	async #attachHls(info: StreamInfo, generation: number) {
		const nativeHls = !!this.#audio.canPlayType('application/vnd.apple.mpegurl');
		const playNative = () => {
			this.#audio.src = info.url;
		};
		if (nativeHls && nativeHlsFirst) return playNative();
		const { default: HlsClass } = await import('hls.js');
		if (generation !== this.#generation) return;
		if (!HlsClass.isSupported()) {
			if (nativeHls) return playNative();
			throw new DeckError('unsupported_format');
		}
		const hls = new HlsClass({
			maxBufferLength: 30,
			enableWorker: true,
			startPosition: this.#resumeAt > 0 ? this.#resumeAt / 1000 : -1
		});
		hls.on(HlsClass.Events.ERROR, (_event, data) => {
			if (!data.fatal || generation !== this.#generation) return;
			console.warn('[pemutar] galat HLS', data.type, data.details, data.error?.message);
			if (data.type === HlsClass.ErrorTypes.MEDIA_ERROR) {
				hls.recoverMediaError();
			} else if (data.type === HlsClass.ErrorTypes.NETWORK_ERROR) {
				// URL bertanda tangan bisa kedaluwarsa setelah jeda panjang: minta URL baru, tetapi
				// berhenti setelah beberapa kali supaya storage yang mati tidak dibombardir.
				if (this.#networkRetries < MAX_NETWORK_RETRIES && this.#track) {
					this.#networkRetries++;
					void this.#load(this.#track, this.positionMs, this.#wantPlay);
					return;
				}
				this.#resumeAt = this.positionMs;
				this.stop();
				this.#events.error('network');
			} else {
				this.#events.error('stream_unavailable');
			}
		});
		hls.loadSource(this.#localPlaylist(info) ?? info.url);
		hls.attachMedia(this.#audio);
		this.#hls = hls;
	}

	/** Playlist yang ikut di jawaban API, dirakit menjadi URL blob. Master merujuk variannya dengan
	 * nama, jadi nama itu diganti dengan blob masing-masing. */
	#localPlaylist(info: StreamInfo): string | null {
		if (!info.playlists) return null;
		const blob = (text: string) => {
			const url = URL.createObjectURL(new Blob([text], { type: 'application/vnd.apple.mpegurl' }));
			this.#blobs.push(url);
			return url;
		};
		const { 'master.m3u8': master, ...variants } = info.playlists;
		const urls = new Map(Object.entries(variants).map(([name, text]) => [name, blob(text)]));
		if (!master) return [...urls.values()][0] ?? null;
		return blob(
			master
				.split('\n')
				.map((line) => urls.get(line) ?? line)
				.join('\n')
		);
	}

	#detach() {
		this.#attached = false;
		this.#hls?.destroy();
		this.#hls = null;
		for (const url of this.#blobs) URL.revokeObjectURL(url);
		this.#blobs = [];
		this.#audio.removeAttribute('src');
		this.#audio.load();
	}
}

class DeckError extends Error {
	constructor(public code: string) {
		super(code);
	}
}
