import type { TrackRef } from '#lib/player/types.ts';
import type { HistoryData } from '#lib/stores/history.svelte.ts';
import type { LikedTrack } from '#lib/stores/collection.svelte.ts';
import { trackKey, videoIdOf } from '#lib/tracks.ts';

export interface Mix {
	/** Lagu pemicu; radio dari lagu ini menjadi isi mix. */
	seed: TrackRef;
	videoId: string;
	artist: string;
}

const DAY = 24 * 3600 * 1000;
/** Bobot pemutaran berkurang separuh setiap dua minggu. */
const HALF_LIFE = 14 * DAY;

/** Pilih satu lagu dari setiap artis yang paling sering didengar atau disukai. Semuanya dihitung di
 * perangkat ini. */
export function pickMixes(history: HistoryData, liked: LikedTrack[], now: number, count = 8): Mix[] {
	const scores = new Map<string, { track: TrackRef; score: number }>();
	const add = (key: string, track: TrackRef, score: number) => {
		const entry = scores.get(key);
		scores.set(key, { track, score: (entry?.score ?? 0) + score });
	};
	for (const play of history.plays) {
		const track = history.tracks[play.key];
		if (track && play.ms >= 30_000) add(play.key, track, 0.5 ** ((now - play.at) / HALF_LIFE));
	}
	for (const { track, at } of liked) add(trackKey(track.source), track, 1.5 + 0.5 ** ((now - at) / HALF_LIFE));

	const artists = new Map<string, { mix: Mix; best: number; total: number }>();
	for (const { track, score } of scores.values()) {
		const videoId = videoIdOf(track);
		const artist = track.artists?.[0]?.name ?? track.artist;
		if (!videoId || !artist) continue;
		const entry = artists.get(artist);
		const mix = !entry || score > entry.best ? { seed: track, videoId, artist } : entry.mix;
		artists.set(artist, { mix, best: Math.max(score, entry?.best ?? 0), total: score + (entry?.total ?? 0) });
	}
	return [...artists.values()]
		.sort((a, b) => b.total - a.total)
		.slice(0, count)
		.map((entry) => entry.mix);
}

/** Gabungkan beberapa daftar bergantian, tanpa lagu yang sama atau yang baru saja diputar. */
export function blend(lists: TrackRef[][], skip: Set<string>, limit = 60): TrackRef[] {
	const result: TrackRef[] = [];
	const seen = new Set(skip);
	for (let i = 0; result.length < limit && lists.some((list) => i < list.length); i++) {
		for (const list of lists) {
			const track = list[i];
			if (!track || seen.has(trackKey(track.source))) continue;
			seen.add(trackKey(track.source));
			result.push(track);
		}
	}
	return result.slice(0, limit);
}
