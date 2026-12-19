// Mengenali tautan YouTube dan YouTube Music yang ditempel pengguna.

export type LinkTarget =
	| { type: 'track'; id: string }
	| { type: 'playlist'; id: string }
	| { type: 'album'; id: string }
	| { type: 'artist'; id: string }
	/** Alamat dengan nama, misalnya `/@nama`; ID-nya harus ditanyakan ke YouTube. */
	| { type: 'name'; url: string }
	/** Daftar pribadi yang tidak bisa dibuka tanpa masuk ke akun YouTube. */
	| { type: 'private' };

const VIDEO = /^[\w-]{11}$/;
const ID = /^[\w-]+$/;
const HOSTS = new Set(['youtube.com', 'www.youtube.com', 'm.youtube.com', 'music.youtube.com', 'youtu.be']);
/** Lagu disukai, Tonton nanti, dan riwayat: hanya terlihat pemiliknya. */
const PRIVATE = new Set(['LM', 'LL', 'WL', 'HL']);

function playlist(id: string): LinkTarget {
	const bare = id.replace(/^VL/, '');
	return PRIVATE.has(bare) ? { type: 'private' } : { type: 'playlist', id: bare };
}

/** Alamat pertama di dalam teks. Menu Bagikan di ponsel sering menyertakan judul di depannya. */
function firstUrl(text: string): URL | null {
	const found = /(?:^|[\s(<"'])(?:(https?:\/\/)?((?:[a-z]+\.)?(?:youtube\.com|youtu\.be)\/[^\s<>"'\])]+))/i.exec(text);
	if (!found) return null;
	try {
		return new URL(`${found[1] ?? 'https://'}${found[2].replace(/[.,!]+$/, '')}`);
	} catch {
		return null;
	}
}

export function parseYouTubeLink(text: string): LinkTarget | null {
	const url = firstUrl(text);
	if (!url || !HOSTS.has(url.hostname.toLowerCase())) return null;
	const [first = '', second = ''] = url.pathname.split('/').filter(Boolean);
	const listParam = url.searchParams.get('list');
	const list = listParam && ID.test(listParam) ? listParam : null;
	const video = url.hostname.toLowerCase() === 'youtu.be' ? first : (url.searchParams.get('v') ?? '');

	if (first === 'playlist' && list) return playlist(list);
	if (VIDEO.test(video)) {
		// Tautan lagu yang dibagikan dari dalam playlist berarti playlist itu, kecuali radio otomatis.
		return list && !list.startsWith('RD') ? playlist(list) : { type: 'track', id: video };
	}
	if (['shorts', 'embed', 'live', 'v'].includes(first) && VIDEO.test(second)) return { type: 'track', id: second };
	if (first === 'browse' && ID.test(second)) {
		if (second.startsWith('MPREb_')) return { type: 'album', id: second };
		if (second.startsWith('VL')) return playlist(second);
		if (second.startsWith('UC')) return { type: 'artist', id: second };
	}
	if (first === 'channel' && second.startsWith('UC') && ID.test(second)) return { type: 'artist', id: second };
	if (first.startsWith('@') || ((first === 'c' || first === 'user') && second)) {
		return { type: 'name', url: `https://www.youtube.com/${first.startsWith('@') ? first : `${first}/${second}`}` };
	}
	return null;
}
