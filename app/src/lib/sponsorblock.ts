// Bagian video yang bukan musik (intro, sponsor, ajakan subscribe), dikumpulkan komunitas SponsorBlock.
// Data berlisensi CC BY-NC-SA 4.0 dari https://sponsor.ajay.app.

export interface Segment {
	id: string;
	category: string;
	startMs: number;
	endMs: number;
}

const CATEGORIES = ['sponsor', 'selfpromo', 'interaction', 'intro', 'outro', 'music_offtopic'];

interface RawVideo {
	videoID: string;
	segments: { UUID: string; category: string; actionType: string; segment: [number, number]; votes: number }[];
}

/** Hanya potongan hash ID video yang dikirim, jadi layanan itu tidak tahu lagu mana yang diputar. */
export async function fetchSegments(videoId: string, signal?: AbortSignal): Promise<Segment[]> {
	// `crypto.subtle` hanya ada di HTTPS dan localhost.
	if (!globalThis.crypto?.subtle) return [];
	const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(videoId));
	const hash = [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, '0')).join('');
	const url = `https://sponsor.ajay.app/api/skipSegments/${hash.slice(0, 5)}?categories=${encodeURIComponent(JSON.stringify(CATEGORIES))}`;
	const response = await fetch(url, { signal });
	// 404 berarti tidak ada laporan untuk potongan hash ini.
	if (!response.ok) return [];
	const videos = (await response.json()) as RawVideo[];
	return mergeSegments(videos.find((video) => video.videoID === videoId)?.segments ?? []);
}

/** Gabungkan laporan yang bertumpuk supaya pemutar cukup melompat sekali. */
export function mergeSegments(raw: RawVideo['segments']): Segment[] {
	const segments = raw
		.filter((item) => item.actionType === 'skip' && item.votes >= 0 && item.segment[1] - item.segment[0] >= 1)
		.map((item) => ({ id: item.UUID, category: item.category, startMs: item.segment[0] * 1000, endMs: item.segment[1] * 1000 }))
		.sort((a, b) => a.startMs - b.startMs);
	const merged: Segment[] = [];
	for (const segment of segments) {
		const last = merged.at(-1);
		if (last && segment.startMs <= last.endMs + 500) last.endMs = Math.max(last.endMs, segment.endMs);
		else merged.push({ ...segment });
	}
	return merged;
}
