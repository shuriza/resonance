import { ApiError } from '#lib/api/client.ts';
import type { TrackRef } from '#lib/player/types.ts';
import { comparable } from '#lib/yt/match.ts';

const API = 'https://api.audius.co/v1';
const APP_NAME = 'Resonance';
type AudiusTrackRef = TrackRef & { source: Extract<TrackRef['source'], { kind: 'audius' }> };

interface AudiusTrack {
	id: string;
	title: string;
	duration?: number;
	artwork?: { '480x480'?: string; '150x150'?: string } | null;
	user?: { name?: string };
	is_available?: boolean;
	is_streamable?: boolean;
	is_unlisted?: boolean;
	is_explicit?: boolean;
	stream_conditions?: unknown;
	access?: { stream?: boolean };
}

export function isAudiusTrackId(id: unknown): id is string {
	return typeof id === 'string' && /^[a-z0-9]{1,32}$/i.test(id);
}

export function audiusStreamUrl(id: string): string {
	return `${API}/tracks/${encodeURIComponent(id)}/stream?app_name=${APP_NAME}`;
}

export async function audiusTracks(query: string, signal?: AbortSignal): Promise<AudiusTrackRef[]> {
	const params = new URLSearchParams({ app_name: APP_NAME, limit: '30' });
	const path = query ? 'search' : 'trending';
	if (query) params.set('query', query.slice(0, 200));
	const timeout = AbortSignal.timeout(12_000);
	const request = signal && AbortSignal.any ? AbortSignal.any([signal, timeout]) : (signal ?? timeout);
	const response = await fetch(`${API}/tracks/${path}?${params}`, { signal: request }).catch(() => {
		throw new ApiError(0, 'audius_unavailable', 'Audius request failed');
	});
	if (!response.ok) throw new ApiError(response.status, 'audius_unavailable', 'Audius request failed');
	const body = (await response.json()) as { data?: AudiusTrack[] };
	if (!Array.isArray(body.data)) throw new ApiError(response.status, 'audius_unavailable', 'Invalid Audius response');
	const tracks = new Map<string, AudiusTrackRef>();
	for (const entry of body.data) {
		if (!isAudiusTrackId(entry?.id) || typeof entry.title !== 'string' || typeof entry.user?.name !== 'string') continue;
		if (entry.is_available === false || entry.is_unlisted || !entry.is_streamable || entry.stream_conditions || !entry.access?.stream)
			continue;
		const title = entry.title.trim();
		const artist = entry.user.name.trim();
		if (!title || !artist) continue;
		const artworkUrl = entry.artwork?.['480x480'] ?? entry.artwork?.['150x150'];
		const durationMs = typeof entry.duration === 'number' && Number.isFinite(entry.duration) ? Math.round(entry.duration * 1000) : 0;
		tracks.set(entry.id, {
			source: { kind: 'audius', trackId: entry.id },
			title,
			artist,
			explicit: entry.is_explicit === true,
			...(durationMs > 0 && { durationMs }),
			...(typeof artworkUrl === 'string' && artworkUrl.startsWith('https://') && { artworkUrl })
		});
	}
	return [...tracks.values()];
}

function recordingTitle(title: string): string {
	return title
		.replace(/(?:\s+[-–—]\s+|\s*[(\[])(?:official (?:music |lyric )?video|official audio|lyric video|lyrics?|lirik)[)\]]?\s*$/i, '')
		.trim();
}

/** Hanya tawarkan satu kecocokan yang jelas. Pertahankan keterangan versi dalam judul. */
export function matchAudius(track: TrackRef, candidates: TrackRef[]): TrackRef | null {
	const title = comparable(recordingTitle(track.title));
	const artist = comparable(track.artist);
	const duration = track.durationMs;
	if (!title || !artist || !duration) return null;
	const matches = candidates.filter((candidate) => {
		const candidateTitle = comparable(recordingTitle(candidate.title));
		return (
			candidate.source.kind === 'audius' &&
			comparable(candidate.artist) === artist &&
			(candidateTitle === title || candidateTitle === `${artist} ${title}`) &&
			!!candidate.durationMs &&
			Math.abs(candidate.durationMs - duration) <= 4_000
		);
	});
	return matches.length === 1 ? matches[0] : null;
}

export async function searchAudiusVersion(original: TrackRef, signal?: AbortSignal) {
	const title = recordingTitle(original.title);
	const tracks = await audiusTracks(`${title} ${original.artist}`.trim(), signal);
	const match = matchAudius(original, tracks);
	if (match || !title) return { match, tracks: tracks.filter((track) => track !== match) };

	// Kueri artis dan judul kadang melewatkan rekaman yang judulnya sama persis.
	const byTitle = await audiusTracks(title, signal).catch((error) => {
		if (!tracks.length || signal?.aborted) throw error;
		return [];
	});
	const candidates = [...new Map([...tracks, ...byTitle].map((track) => [track.source.trackId, track])).values()];
	const found = matchAudius(original, candidates);
	return { match: found, tracks: candidates.filter((track) => track !== found) };
}
