// Pengenal, metadata, dan tautan lagu dari berbagai sumber.

import { convertFileSrc } from '@tauri-apps/api/core';
import { resolve } from '$app/paths';
import type { Track } from '#lib/api/client.ts';
import { isTauri } from '#lib/platform.ts';
import type { TrackRef, TrackSource } from '#lib/player/types.ts';
import type { YtTrack } from '#lib/yt/api.ts';

/** Pengenal yang sama di semua tab dan perangkat, misalnya `yt:5F28ye50-Kc`. */
export function trackKey(source: TrackSource): string {
	switch (source.kind) {
		case 'youtube':
			return `yt:${source.videoId}`;
		case 'audius':
			return `audius:${source.trackId}`;
		case 'remote':
			return `nada:${source.trackId}`;
		case 'local':
			return `file:${source.path}`;
	}
}

export function videoIdOf(track: TrackRef | null | undefined): string | null {
	return track?.source.kind === 'youtube' ? track.source.videoId : null;
}

export function fromYouTube(track: YtTrack): TrackRef {
	return {
		source: { kind: 'youtube', videoId: track.id },
		title: track.title,
		artist: track.artists.map((artist) => artist.name).join(', '),
		artists: track.artists.map(({ name, id }) => (id ? { name, id } : { name })),
		...(track.album && { album: track.album.name }),
		...(track.album?.id && { albumId: track.album.id }),
		...(track.image && { artworkUrl: track.image }),
		...(track.durationMs && { durationMs: track.durationMs }),
		...(track.video && { video: true }),
		explicit: track.explicit
	};
}

export function fromNada(track: Track): TrackRef {
	return {
		source: { kind: 'remote', trackId: track.id },
		title: track.title,
		artist: track.artist.name,
		artists: [{ name: track.artist.name, id: track.artist.id }],
		album: track.album.title,
		albumId: track.album.id,
		...(track.album.coverUrl && { artworkUrl: track.album.coverUrl }),
		...(track.durationMs && { durationMs: track.durationMs }),
		explicit: track.explicit
	};
}

const SIZED = /^https:\/\/[a-z0-9]+\.(?:googleusercontent|ggpht)\.com\/[^=]+/;
const VIDEO_STILL = /^https:\/\/i\.ytimg\.com\/vi\/([\w-]{11})\//;

/** Alamat gambar untuk ditampilkan selebar `width` piksel. Gambar lain dipakai apa adanya; path lokal
 * lewat protokol aset Tauri. */
export function imageSrc(url: string | null | undefined, width: number, height = width): string | undefined {
	if (!url) return undefined;
	const base = SIZED.exec(url)?.[0];
	if (base) return `${base}=w${width}-h${height}-p-l90-rj`;
	const video = VIDEO_STILL.exec(url)?.[1];
	// hq720 tidak selalu ada; Artwork kembali ke mqdefault bila kosong.
	if (video) return `https://i.ytimg.com/vi/${video}/${width > 320 ? 'hq720' : 'mqdefault'}.jpg`;
	if (/^(https?:|data:|blob:|\/)/.test(url)) return url;
	return isTauri ? convertFileSrc(url) : undefined;
}

export const artistHref = (id: string) => resolve('/(app)/artis/[id]', { id });
export const albumHref = (id: string) => resolve('/(app)/album/[id]', { id });
export const playlistHref = (id: string) => resolve('/(app)/playlist/[id]', { id });
export const trackHref = (videoId: string) => resolve('/(app)/lagu/[id]', { id: videoId });

export function audiusHref(params?: { q: string } | { video: string }): string {
	const route = resolve('/(app)/cari/audius');
	return params ? `${route}?${new URLSearchParams(params)}` : route;
}

/** Halaman yang dibagikan untuk sebuah lagu, atau `null` untuk file lokal. */
export function shareTarget(track: TrackRef): string | null {
	if (track.source.kind === 'youtube') return trackHref(track.source.videoId);
	return track.source.kind === 'remote' && track.albumId ? albumHref(track.albumId) : null;
}
