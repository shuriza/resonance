import { describe, expect, it } from 'vitest';
import type { TrackRef } from '#lib/player/types.ts';
import { matchAudius } from './audius.ts';

const youtube: TrackRef = {
	source: { kind: 'youtube', videoId: 'abcdefghijk' },
	title: 'Fly (Official Music Video)',
	artist: 'Ljazz',
	durationMs: 142_000,
	explicit: false
};

const audius: TrackRef = {
	...youtube,
	source: { kind: 'audius', trackId: 'aBRzExr' },
	title: 'Fly',
	durationMs: 143_000
};

describe('matchAudius', () => {
	it('mencocokkan judul, artis, dan durasi rekaman', () => {
		expect(matchAudius(youtube, [audius])).toEqual(audius);
	});

	it('mempertahankan keterangan versi rekaman', () => {
		const different = [
			{ ...audius, title: 'Fly (Live)' },
			{ ...audius, title: 'Fly (Remix)' },
			{ ...audius, artist: 'Artis lain' },
			{ ...audius, durationMs: 130_000 },
			{ ...audius, durationMs: undefined }
		];
		for (const candidate of different) expect(matchAudius(youtube, [candidate])).toBeNull();
	});

	it('tidak memilih sendiri ketika ada beberapa rekaman serupa', () => {
		expect(matchAudius(youtube, [audius, { ...audius, source: { kind: 'audius', trackId: 'B123' } }])).toBeNull();
	});
});
