// Katalog YouTube Music. Di web lewat server Nada (`/v1/yt/...`), di aplikasi Tauri langsung dari
// sisi Rust, jadi aplikasinya tidak membutuhkan server.

import { invoke } from '@tauri-apps/api/core';
import { ApiError, request, type Schemas } from '#lib/api/client.ts';
import { i18n } from '#lib/i18n/index.svelte.ts';
import { isTauri } from '#lib/platform.ts';
import { settings } from '#lib/stores/settings.svelte.ts';

export type YtLink = Schemas['YtLink'];
export type YtTrack = Schemas['YtTrack'];
export type YtItem = Schemas['YtItem'];
export type YtShelf = Schemas['YtShelf'];
export type YtMore = Schemas['YtMore'];
export type YtHome = Schemas['YtHome'];
export type YtSearch = Schemas['YtSearch'];
export type YtSuggestions = Schemas['YtSuggestions'];
export type YtAlbum = Schemas['YtAlbum'];
export type YtPlaylist = Schemas['YtPlaylist'];
export type YtPlaylistMore = Schemas['YtPlaylistMore'];
export type YtArtist = Schemas['YtArtist'];
export type YtBrowse = Schemas['YtBrowse'];
export type YtGenreGroup = Schemas['YtGenreGroup'];
export type YtCharts = Schemas['YtCharts'];
export type YtRadio = Schemas['YtRadio'];
export type SearchFilter = 'songs' | 'videos' | 'albums' | 'artists' | 'playlists';

type Query = Record<string, string | undefined>;

/** Sama dengan `Op` di crate `nada-ytmusic`. */
type Op =
	| { op: 'home'; params?: string; next?: string }
	| { op: 'search'; query: string; filter?: SearchFilter; next?: string }
	| { op: 'suggest'; query: string }
	| { op: 'album' | 'playlist' | 'artist' | 'related'; id: string }
	| { op: 'playlistMore'; next: string }
	| { op: 'browse'; id: string; params?: string }
	| { op: 'genres' | 'charts' }
	| { op: 'radio'; id: string; next?: string }
	| { op: 'tracks'; ids: string[] }
	| { op: 'resolve'; url: string };

function address(op: Op): [path: string, query?: Query] {
	switch (op.op) {
		case 'home':
			return ['home', { params: op.params, next: op.next }];
		case 'search':
			return ['search', { q: op.query, filter: op.filter, next: op.next }];
		case 'suggest':
			return ['suggest', { q: op.query }];
		case 'album':
		case 'playlist':
		case 'artist':
			return [`${op.op}s/${op.id}`];
		case 'related':
			return [`related/${op.id}`];
		case 'playlistMore':
			return ['playlist-more', { next: op.next }];
		case 'browse':
			return [`browse/${op.id}`, { params: op.params }];
		case 'radio':
			return [`radio/${op.id}`, { next: op.next }];
		case 'tracks':
			return ['tracks', { ids: op.ids.join(',') }];
		case 'resolve':
			return ['resolve', { url: op.url }];
		default:
			return [op.op];
	}
}

async function run<T>(op: Op, { signal, country = settings.region }: { signal?: AbortSignal; country?: string } = {}): Promise<T> {
	if (isTauri) {
		signal?.throwIfAborted();
		try {
			const data = await invoke<string>('youtube_catalog', { op, locale: { language: i18n.locale, country } });
			signal?.throwIfAborted();
			return JSON.parse(data) as T;
		} catch (code) {
			signal?.throwIfAborted();
			throw new ApiError(0, String(code), 'katalog');
		}
	}
	const [path, query] = address(op);
	return request<T>(`/v1/yt/${path}`, { query: { ...query, hl: i18n.locale, gl: country }, auth: false, signal });
}

export const ytApi = {
	home: (params?: string, next?: string) => run<YtHome>({ op: 'home', params, next }),
	search: (query: string, filter?: SearchFilter, next?: string) => run<YtSearch>({ op: 'search', query, filter, next }),
	suggest: (query: string, signal?: AbortSignal) => run<YtSuggestions>({ op: 'suggest', query }, { signal }),
	album: (id: string, signal?: AbortSignal) => run<YtAlbum>({ op: 'album', id }, { signal }),
	playlist: (id: string, signal?: AbortSignal) => run<YtPlaylist>({ op: 'playlist', id }, { signal }),
	playlistMore: (next: string, signal?: AbortSignal) => run<YtPlaylistMore>({ op: 'playlistMore', next }, { signal }),
	artist: (id: string, signal?: AbortSignal) => run<YtArtist>({ op: 'artist', id }, { signal }),
	browse: (id: string, params?: string) => run<YtBrowse>({ op: 'browse', id, params }),
	genres: () => run<YtGenreGroup[]>({ op: 'genres' }),
	charts: (country: string) => run<YtCharts>({ op: 'charts' }, { country }),
	/** `id` lagu atau playlist. Lagu yang diminta selalu di urutan pertama. */
	radio: (id: string, next?: string) => run<YtRadio>({ op: 'radio', id, next }),
	related: (id: string) => run<YtBrowse>({ op: 'related', id }),
	/** Maksimal 50 ID; yang sudah tidak ada dilewati. */
	tracks: (ids: string[], signal?: AbortSignal) => run<YtTrack[]>({ op: 'tracks', ids }, { signal }),
	resolve: (url: string, signal?: AbortSignal) => run<{ id: string }>({ op: 'resolve', url }, { signal })
};

/** Semua lagu sebuah playlist. `onProgress` dipanggil setiap halaman (sekitar 100 lagu) selesai. */
export async function wholePlaylist(
	id: string,
	onProgress?: (count: number) => void,
	{ signal, limit = Infinity }: { signal?: AbortSignal; limit?: number } = {}
): Promise<YtPlaylist> {
	const page = await ytApi.playlist(id, signal);
	const tracks = [...page.tracks];
	let { unavailable, next } = page;
	if (tracks.length > limit) throw new ApiError(400, 'playlist_full', 'playlist exceeds limit');
	onProgress?.(tracks.length);
	const seen = new Set<string>();
	while (next) {
		if (seen.has(next)) throw new ApiError(503, 'catalog_unavailable', 'playlist continuation repeated');
		seen.add(next);
		const more: YtPlaylistMore = await ytApi.playlistMore(next, signal);
		tracks.push(...more.tracks);
		unavailable += more.unavailable;
		if (tracks.length > limit) throw new ApiError(400, 'playlist_full', 'playlist exceeds limit');
		onProgress?.(tracks.length);
		next = more.next;
	}
	return { ...page, tracks, unavailable, next: null };
}
