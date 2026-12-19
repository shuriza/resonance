import { untrack } from 'svelte';
import { fetchLyrics, lineAt, type LyricSheet } from '#lib/lyrics.ts';
import { trackKey } from '#lib/tracks.ts';
import { library } from './library.svelte.ts';
import { player } from './player.svelte.ts';

/** Lirik lagu yang sedang diputar. Diambil hanya selagi ada tampilan yang membutuhkannya. */
class LyricsStore {
	sheet = $state.raw<LyricSheet | null>(null);
	status = $state<'idle' | 'loading' | 'ready' | 'error'>('idle');
	/** Baris aktif, atau -1. */
	active = $state(-1);
	#users = $state(0);
	#key: string | null = null;
	#request: AbortController | null = null;

	/** Dipanggil komponen yang menampilkan lirik. */
	use() {
		$effect(() => {
			untrack(() => this.#users++);
			return () => untrack(() => this.#users--);
		});
	}

	/** Dipanggil sekali dari layout utama. */
	start() {
		const key = $derived(player.track ? trackKey(player.track.source) : null);
		$effect(() => {
			const wanted = key;
			if (this.#users) untrack(() => wanted !== this.#key && this.#load(wanted));
		});
		$effect(() => {
			const lines = this.sheet?.lines;
			if (!this.#users || !lines?.length) return;
			// Baris berganti sedikit lebih awal supaya sempat dibaca.
			const follow = () => (this.active = lineAt(lines, player.positionAt(performance.now()) + 150));
			follow();
			if (!player.isPlaying) return;
			const id = setInterval(follow, 200);
			return () => clearInterval(id);
		});
	}

	retry() {
		void this.#load(this.#key);
	}

	async #load(key: string | null) {
		this.#request?.abort();
		const request = new AbortController();
		this.#request = request;
		const { track, snapshot } = player;
		this.#key = key;
		this.sheet = null;
		this.active = -1;
		this.status = key ? 'loading' : 'idle';
		if (!track || !key) return;
		try {
			// Berkas .lrc di samping file lokal lebih diutamakan daripada hasil pencarian.
			const own = track.source.kind === 'local' ? await library.lyrics(track.source.path) : null;
			const sheet = own?.lines.length
				? { lines: own.lines, plain: own.lines.map((line) => line.text), instrumental: false }
				: await fetchLyrics(track, snapshot.durationMs ?? track.durationMs ?? null, request.signal);
			if (request.signal.aborted) return;
			this.sheet = sheet;
			this.status = 'ready';
		} catch {
			if (!request.signal.aborted) this.status = 'error';
		}
	}
}

export const lyrics = new LyricsStore();
