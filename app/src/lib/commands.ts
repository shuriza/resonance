// Perintah yang bisa dipicu dari banyak tempat (kartu, baris lagu, menu), lengkap dengan umpan baliknya.

import { ApiError } from '#lib/api/client.ts';
import { catalogApi } from '#lib/api/endpoints.ts';
import type { MenuItem } from '#lib/components/Menu.svelte';
import { errorText, t } from '#lib/i18n/index.svelte.ts';
import { isTauri } from '#lib/platform.ts';
import type { QueueContext, TrackRef } from '#lib/player/types.ts';
import { collection, type SavedItem } from '#lib/stores/collection.svelte.ts';
import { player } from '#lib/stores/player.svelte.ts';
import { preview } from '#lib/stores/preview.svelte.ts';
import { toasts } from '#lib/stores/toast.svelte.ts';
import { ui } from '#lib/stores/ui.svelte.ts';
import { albumHref, artistHref, audiusHref, fromNada, fromYouTube, shareTarget, videoIdOf } from '#lib/tracks.ts';
import { ytApi, type YtPlaylistMore } from '#lib/yt/api.ts';

const UUID = /^[0-9a-f]{8}-/i;

async function attempt(action: () => Promise<void>) {
	try {
		await action();
	} catch (err) {
		toasts.error(errorText(err instanceof ApiError ? err.code : null));
	}
}

/** Kunci konteks antrean untuk sebuah halaman, lihat `player.isContext`. */
export const contextOf = {
	album: (id: string, title: string): QueueContext => ({ key: `album:${id}`, title }),
	playlist: (id: string, title: string): QueueContext => ({ key: `playlist:${id}`, title }),
	artist: (id: string, title: string): QueueContext => ({ key: `artis:${id}`, title }),
	radio: (id: string, title: string): QueueContext => ({ key: `radio:${id}`, title: t('radio.title', { title }) }),
	local: (id: string, title: string): QueueContext => ({ key: `lokal:${id}`, title })
};

/** Putar playlist YouTube Music dari halaman yang sudah dimuat; sisanya menyusul masuk antrean. */
export async function playPlaylist(
	{ id, title }: { id: string; title: string },
	tracks: TrackRef[],
	next: string | null | undefined,
	{ start = 0, shuffle = false } = {}
) {
	const context = contextOf.playlist(id, title);
	if (shuffle) player.shuffle(tracks, context);
	else player.play(tracks, start, context);
	// Halaman kosong berarti YouTube berhenti menyambung.
	for (let page: YtPlaylistMore; next; next = page.tracks.length ? page.next : null) {
		page = await ytApi.playlistMore(next);
		if (!player.isContext(context.key)) return;
		player.extendContext(context.key, page.tracks.map(fromYouTube));
	}
}

/** Putar sebuah halaman dari kartunya. Halaman yang sedang diputar dijeda atau dilanjutkan. */
export function playPage(type: 'album' | 'playlist' | 'artist' | 'radio', id: string) {
	const key = { album: 'album', playlist: 'playlist', artist: 'artis', radio: 'radio' }[type];
	if (player.isContext(`${key}:${id}`)) return player.toggle();
	void attempt(async () => {
		if (type === 'album') {
			if (UUID.test(id)) {
				const album = await catalogApi.album(id);
				return player.play(album.tracks.map(fromNada), 0, contextOf.album(id, album.title));
			}
			const album = await ytApi.album(id);
			player.play(album.tracks.map(fromYouTube), 0, contextOf.album(id, album.title));
		} else if (type === 'playlist') {
			const playlist = await ytApi.playlist(id);
			await playPlaylist(playlist, playlist.tracks.map(fromYouTube), playlist.next);
		} else if (type === 'artist') {
			const artist = UUID.test(id) ? await catalogApi.artist(id) : null;
			if (artist) return player.play(artist.topTracks.map(fromNada), 0, contextOf.artist(id, artist.name));
			const page = await ytApi.artist(id);
			player.play(page.topTracks.map(fromYouTube), 0, contextOf.artist(id, page.name));
		} else {
			const radio = await ytApi.radio(id);
			const [first] = radio.tracks;
			if (first) player.play(radio.tracks.map(fromYouTube), 0, contextOf.radio(id, first.title));
		}
	});
}

/** Putar satu lagu; lagu serupa menyusul sendiri (lihat player/autoplay.svelte.ts). */
export function playTrack(track: TrackRef) {
	if (player.isCurrent(track.source)) player.toggle();
	else player.play([track]);
}

export function queueNext(tracks: TrackRef[]) {
	player.playNext(tracks);
	toasts.show(tracks.length === 1 ? t('track.playingNext', { title: tracks[0].title }) : t('track.manyNext', { n: tracks.length }));
}

export function queueLast(tracks: TrackRef[]) {
	player.append(tracks);
	toasts.show(tracks.length === 1 ? t('track.addedToQueue', { title: tracks[0].title }) : t('track.manyQueued', { n: tracks.length }));
}

export async function toggleLike(track: TrackRef) {
	const liked = await collection.toggleLike(track);
	if (liked === null) return toasts.error(errorText('storage_full'));
	toasts.show(t(liked ? 'track.liked' : 'track.unliked'), {
		action: liked ? undefined : { label: t('common.undo'), run: () => void collection.toggleLike(track) }
	});
}

export async function toggleSaved(item: Omit<SavedItem, 'at'>) {
	const saved = await collection.toggleSaved(item);
	if (saved === null) return toasts.error(errorText('storage_full'));
	toasts.show(t(saved ? 'library.itemSaved' : 'library.itemRemoved', { title: item.title }), {
		action: saved ? undefined : { label: t('common.undo'), run: () => void collection.toggleSaved(item) }
	});
}

/** Simpan salinan daftar lagu sebagai playlist buatan sendiri. */
export async function copyToPlaylist(title: string, tracks: TrackRef[]): Promise<string | null> {
	const id = await collection.createPlaylist(title, tracks);
	if (id) toasts.show(t('library.created', { title }));
	else toasts.error(errorText('storage_full'));
	return id;
}

/** Menu Bagikan bawaan perangkat; di komputer tanpa menu itu, tautannya disalin. */
export async function share(title: string, path: string) {
	const url = new URL(path, location.origin).href;
	if (navigator.share && matchMedia('(pointer: coarse)').matches) {
		await navigator.share({ title, url }).catch(() => undefined);
		return;
	}
	try {
		await navigator.clipboard.writeText(url);
		toasts.show(t('common.linkCopied'));
	} catch {
		toasts.error(t('common.copyFailed', { url }));
	}
}

/** Isi menu sebuah lagu, sama di semua daftar. `extra` ditambahkan di bagian bawah. */
export function trackMenu(track: TrackRef, extra: MenuItem[] = []): MenuItem[] {
	const videoId = videoIdOf(track);
	const shareable = shareTarget(track);
	const liked = collection.isLiked(track.source);
	const items: MenuItem[] = [
		{ label: t('track.playNext'), icon: 'queueNext', onSelect: () => queueNext([track]) },
		{ label: t('track.addToQueue'), icon: 'queue', onSelect: () => queueLast([track]) },
		{ label: t('track.addToPlaylist'), icon: 'playlistAdd', onSelect: () => ui.openAddToPlaylist([track]) },
		{ label: t(liked ? 'track.unlike' : 'track.like'), icon: liked ? 'heartFill' : 'heart', onSelect: () => void toggleLike(track) }
	];
	if (videoId) {
		items.push('separator');
		if (!isTauri) items.push({ label: t('audius.findVersion'), icon: 'note', href: audiusHref({ video: videoId }) });
		items.push({ label: t('track.startRadio'), icon: 'radio', onSelect: () => playPage('radio', videoId) });
		if (ui.floatingPlayerAllowed) items.push({ label: t('track.preview'), icon: 'preview', onSelect: () => preview.start(track) });
	}
	const links: MenuItem[] = [];
	if (track.albumId) links.push({ label: t('track.goToAlbum'), icon: 'disc', href: albumHref(track.albumId) });
	const artist = track.artists?.find((item) => item.id);
	if (artist?.id) links.push({ label: t('track.goToArtist'), icon: 'mic', href: artistHref(artist.id) });
	if (shareable) links.push({ label: t('common.share'), icon: 'share', onSelect: () => void share(track.title, shareable) });
	if (links.length) items.push('separator', ...links);
	if (extra.length) items.push('separator', ...extra);
	const { source } = track;
	if (source.kind === 'remote') {
		const report = { type: 'track' as const, id: source.trackId, label: track.title };
		items.push('separator', { label: t('track.report'), icon: 'flag', onSelect: () => ui.openReport(report) });
	}
	return items;
}
