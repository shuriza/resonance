import { describe, expect, it } from 'vitest';
import { parseYouTubeLink } from './link.ts';

describe('parseYouTubeLink', () => {
	it.each([
		['https://music.youtube.com/watch?v=5F28ye50-Kc&si=abc', { type: 'track', id: '5F28ye50-Kc' }],
		['https://youtu.be/5F28ye50-Kc?si=x', { type: 'track', id: '5F28ye50-Kc' }],
		['https://www.youtube.com/shorts/5F28ye50-Kc', { type: 'track', id: '5F28ye50-Kc' }],
		['https://music.youtube.com/playlist?list=PL8rgLaI6&si=x', { type: 'playlist', id: 'PL8rgLaI6' }],
		['https://music.youtube.com/playlist?list=OLAK5uy_abc', { type: 'playlist', id: 'OLAK5uy_abc' }],
		['https://music.youtube.com/browse/VLPL123', { type: 'playlist', id: 'PL123' }],
		['https://music.youtube.com/browse/MPREb_N1mNDe0n1Q6', { type: 'album', id: 'MPREb_N1mNDe0n1Q6' }],
		['https://music.youtube.com/channel/UCzhVLh7xVyH3MpqO_KY6SYg', { type: 'artist', id: 'UCzhVLh7xVyH3MpqO_KY6SYg' }]
	])('%s', (url, target) => {
		expect(parseYouTubeLink(url)).toEqual(target);
	});

	it('memilih playlist bila lagu dibagikan dari dalamnya, kecuali radio', () => {
		const inside = 'https://music.youtube.com/watch?v=5F28ye50-Kc&list=';
		expect(parseYouTubeLink(`${inside}PL123`)).toEqual({ type: 'playlist', id: 'PL123' });
		expect(parseYouTubeLink(`${inside}RDAMVM5F28ye50-Kc`)).toEqual({ type: 'track', id: '5F28ye50-Kc' });
	});

	it('mengenali daftar pribadi dan nama channel', () => {
		expect(parseYouTubeLink('https://music.youtube.com/playlist?list=LM')).toEqual({ type: 'private' });
		expect(parseYouTubeLink('https://music.youtube.com/browse/VLLM')).toEqual({ type: 'private' });
		expect(parseYouTubeLink('https://music.youtube.com/@Hindia')).toEqual({ type: 'name', url: 'https://www.youtube.com/@Hindia' });
	});

	it('menemukan tautan di tengah teks dari menu Bagikan', () => {
		const text = 'Dengarkan Teh Hijau oleh Tulus\nyoutu.be/5F28ye50-Kc';
		expect(parseYouTubeLink(text)).toEqual({ type: 'track', id: '5F28ye50-Kc' });
		expect(parseYouTubeLink('Lihat (https://youtu.be/5F28ye50-Kc).')).toEqual({ type: 'track', id: '5F28ye50-Kc' });
	});

	it.each([
		'',
		'tulus',
		'https://open.spotify.com/playlist/x',
		'https://youtube.com.palsu.id/watch?v=5F28ye50-Kc',
		'https://youtube.com/',
		'https://notyoutube.com/watch?v=5F28ye50-Kc',
		'https://example.com/youtu.be/5F28ye50-Kc',
		'https://music.youtube.com/playlist?list=PL123%2Ftest'
	])('menolak %s', (text) => {
		expect(parseYouTubeLink(text)).toBeNull();
	});
});
