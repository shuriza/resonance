// Riwayat putar dan statistik, dihitung di perangkat ini dari semua sumber lagu.

import type { TrackRef } from '#lib/player/types.ts';
import { listenThreshold } from '#lib/player/types.ts';
import { Stored } from '#lib/stored.svelte.ts';
import { trackKey } from '#lib/tracks.ts';

export interface Play {
	/** Kunci lagu, lihat `trackKey`. */
	key: string;
	/** Milidetik Unix saat mulai diputar. */
	at: number;
	/** Lama benar-benar didengarkan. */
	ms: number;
}

export interface HistoryData {
	/** Terbaru di depan. */
	plays: Play[];
	tracks: Record<string, TrackRef>;
}

export interface Ranked<T> {
	item: T;
	plays: number;
	ms: number;
}

export interface Stats {
	plays: number;
	ms: number;
	tracks: Ranked<TrackRef>[];
	artists: Ranked<{ name: string; id?: string; image?: string }>[];
}

/** Kira-kira setahun untuk pendengar yang aktif. Yang lebih lama dibuang. */
const LIMIT = 10_000;

function read(value: unknown): HistoryData {
	const data = value as Partial<HistoryData> | undefined;
	return { plays: Array.isArray(data?.plays) ? data.plays : [], tracks: data?.tracks ?? {} };
}

/** Buang pemutaran tertua dan keterangan lagu yang tidak lagi dirujuk. */
export function trimmed(data: HistoryData, limit = LIMIT): HistoryData {
	if (data.plays.length <= limit) return data;
	const plays = data.plays.slice(0, limit);
	const used = new Set(plays.map((play) => play.key));
	return { plays, tracks: Object.fromEntries(Object.entries(data.tracks).filter(([key]) => used.has(key))) };
}

/** Ringkasan sejak `since`. Pemutaran dihitung setelah 30 detik atau separuh lagu, menit dari semuanya. */
export function summarize({ plays, tracks }: HistoryData, since = 0): Stats {
	const byTrack = new Map<string, Ranked<TrackRef>>();
	const byArtist = new Map<string, Ranked<{ name: string; id?: string; image?: string }>>();
	const total = { plays: 0, ms: 0 };
	for (const play of plays) {
		const track = tracks[play.key];
		if (!track || play.at < since) continue;
		const counted = play.ms >= listenThreshold(track.durationMs) ? 1 : 0;
		const artists = track.artists?.length ? track.artists : [{ name: track.artist }];
		const add = <T>(map: Map<string, Ranked<T>>, key: string, item: T) => {
			const entry = map.get(key) ?? { item, plays: 0, ms: 0 };
			map.set(key, { ...entry, plays: entry.plays + counted, ms: entry.ms + play.ms });
		};
		total.plays += counted;
		total.ms += play.ms;
		add(byTrack, play.key, track);
		for (const artist of artists) if (artist.name) add(byArtist, artist.id ?? artist.name, { ...artist, image: track.artworkUrl });
	}
	const ranked = <T>(map: Map<string, Ranked<T>>) =>
		[...map.values()].filter((entry) => entry.plays > 0).sort((a, b) => b.plays - a.plays || b.ms - a.ms);
	return { ...total, tracks: ranked(byTrack), artists: ranked(byArtist) };
}

class HistoryStore {
	#data = new Stored('koleksi.riwayat', read);

	get data(): HistoryData {
		return this.#data.current;
	}

	get ready(): boolean {
		return this.#data.ready;
	}

	/** Lagu yang terakhir diputar, tanpa pengulangan. */
	recent = $derived.by(() => {
		const { plays, tracks } = this.#data.current;
		const seen = new Set<string>();
		const result: { track: TrackRef; at: number }[] = [];
		for (const { key, at } of plays) {
			if (seen.has(key) || !tracks[key]) continue;
			seen.add(key);
			result.push({ track: tracks[key], at });
		}
		return result;
	});

	init() {
		return this.#data.load();
	}

	/** Catat atau perbarui satu pemutaran; `at` mengenali pemutaran yang sama. */
	record(track: TrackRef, at: number, ms: number): Promise<boolean> {
		const key = trackKey(track.source);
		return this.#data.update(({ plays, tracks }) =>
			trimmed({
				plays: [{ key, at, ms: Math.round(ms) }, ...plays.filter((play) => play.at !== at || play.key !== key)],
				tracks: { ...tracks, [key]: track }
			})
		);
	}

	/** Hapus semua pemutaran satu lagu. */
	forget(track: TrackRef): Promise<boolean> {
		const key = trackKey(track.source);
		return this.#data.update(({ plays, tracks }) => {
			const { [key]: _, ...rest } = tracks;
			return { plays: plays.filter((play) => play.key !== key), tracks: rest };
		});
	}

	clear(): Promise<boolean> {
		return this.#data.update(() => read(undefined));
	}

	restoreChange(data: HistoryData) {
		return this.#data.prepare((existing) => {
			const seen = new Set(existing.plays.map((play) => `${play.at} ${play.key}`));
			const plays = [...existing.plays];
			for (const play of data.plays) {
				const key = `${play.at} ${play.key}`;
				if (seen.has(key)) continue;
				seen.add(key);
				plays.push(play);
			}
			return trimmed({ plays: plays.sort((a, b) => b.at - a.at), tracks: { ...data.tracks, ...existing.tracks } });
		});
	}
}

export const history = new HistoryStore();
