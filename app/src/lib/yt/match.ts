import type { TrackRef } from '#lib/player/types.ts';
import type { YtTrack } from './api.ts';

/** Judul tanpa hiasan yang berbeda-beda antar-unggahan: "(Official Video)", "[Lirik]", "feat. X". */
export function plainTitle(title: string): string {
	return title
		.replace(/[([][^)\]]*(official|video|audio|lyric|lirik|visuali[sz]er|remaster|hd|4k|mv|m\/v)[^)\]]*[)\]]/gi, ' ')
		.replace(/[([]?\s*\b(feat|ft)\.?\s[^)\]]*[)\]]?/gi, ' ')
		.replace(/\s[-–|]\s*(official.*|lyrics?.*|lirik.*|remaster.*|\d{4} remaster.*)$/i, ' ')
		.replace(/\s+/g, ' ')
		.trim();
}

/** Bentuk untuk dibandingkan: huruf kecil, tanpa diakritik dan tanda baca. */
export function comparable(text: string): string {
	return text
		.normalize('NFKD')
		.replace(/\p{M}/gu, '')
		.toLowerCase()
		.replace(/[^\p{L}\p{N}]+/gu, ' ')
		.trim();
}

/** Versi lain dari lagu yang sama: judul dan artisnya cocok, durasinya paling dekat. */
export function bestMatch(track: TrackRef, candidates: YtTrack[]): YtTrack | null {
	const title = comparable(plainTitle(track.title));
	const artist = comparable(track.artist);
	const videoId = track.source.kind === 'youtube' ? track.source.videoId : null;
	const distance = (candidate: YtTrack) =>
		track.durationMs && candidate.durationMs ? Math.abs(track.durationMs - candidate.durationMs) : 10_000;
	return (
		candidates
			.filter((candidate) => {
				if (candidate.id === videoId || comparable(plainTitle(candidate.title)) !== title) return false;
				return candidate.artists.some(({ name }) => artist.includes(comparable(name)) || comparable(name).includes(artist));
			})
			.filter((candidate) => distance(candidate) <= 15_000)
			.sort((a, b) => distance(a) - distance(b))[0] ?? null
	);
}
