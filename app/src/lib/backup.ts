import { isAudiusTrackId } from '#lib/audius.ts';
import type { TrackRef } from '#lib/player/types.ts';
import { Stored } from '#lib/stored.svelte.ts';
import { collection, PLAYLIST_LIMIT, type LikedTrack, type LocalPlaylist, type SavedItem } from '#lib/stores/collection.svelte.ts';
import { history, type HistoryData } from '#lib/stores/history.svelte.ts';
import { trackKey } from '#lib/tracks.ts';

interface Backup {
	version: 1;
	liked: LikedTrack[];
	playlists: LocalPlaylist[];
	saved: SavedItem[];
	history: HistoryData;
}

const isObject = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value);
const isText = (value: unknown): value is string => typeof value === 'string';
const isTime = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
const isFlag = (value: unknown): value is boolean => typeof value === 'boolean';

function optional(value: unknown, validate: (value: unknown) => boolean): boolean {
	return value === undefined || validate(value);
}

function isTrack(value: unknown): value is TrackRef {
	if (!isObject(value) || !isObject(value.source)) return false;
	const { source } = value;
	const sourceValid =
		(source.kind === 'youtube' && isText(source.videoId) && /^[\w-]{11}$/.test(source.videoId)) ||
		(source.kind === 'audius' && isAudiusTrackId(source.trackId)) ||
		(source.kind === 'remote' && isText(source.trackId) && !!source.trackId) ||
		(source.kind === 'local' && isText(source.path) && !!source.path);
	return (
		sourceValid &&
		isText(value.title) &&
		isText(value.artist) &&
		optional(value.album, isText) &&
		optional(value.albumId, isText) &&
		optional(value.artworkUrl, isText) &&
		optional(value.durationMs, isTime) &&
		optional(value.explicit, isFlag) &&
		optional(value.video, isFlag) &&
		optional(
			value.artists,
			(artists) =>
				Array.isArray(artists) && artists.every((artist) => isObject(artist) && isText(artist.name) && optional(artist.id, isText))
		)
	);
}

function isHistory(value: unknown): value is HistoryData {
	if (!isObject(value) || !isObject(value.tracks) || !Array.isArray(value.plays)) return false;
	const tracks = value.tracks;
	return (
		Object.entries(tracks).every(([key, track]) => isTrack(track) && trackKey(track.source) === key) &&
		value.plays.every((play) => isObject(play) && isText(play.key) && Object.hasOwn(tracks, play.key) && isTime(play.at) && isTime(play.ms))
	);
}

export function readBackup(json: string): Backup | null {
	let value: unknown;
	try {
		value = JSON.parse(json);
	} catch {
		return null;
	}
	if (!isObject(value) || value.version !== 1 || !isHistory(value.history)) return null;
	const { liked, playlists, saved } = value;
	if (!Array.isArray(liked) || !liked.every((item) => isObject(item) && isTrack(item.track) && isTime(item.at))) return null;
	if (
		!Array.isArray(playlists) ||
		!playlists.every(
			(item) =>
				isObject(item) &&
				isText(item.id) &&
				!!item.id &&
				isText(item.title) &&
				isText(item.description) &&
				isTime(item.createdAt) &&
				isTime(item.updatedAt) &&
				Array.isArray(item.tracks) &&
				item.tracks.length <= PLAYLIST_LIMIT &&
				item.tracks.every(isTrack)
		)
	)
		return null;
	if (
		!Array.isArray(saved) ||
		!saved.every(
			(item) =>
				isObject(item) &&
				(item.type === 'album' || item.type === 'playlist' || item.type === 'artist') &&
				isText(item.id) &&
				!!item.id &&
				isText(item.title) &&
				optional(item.subtitle, isText) &&
				optional(item.image, isText) &&
				isTime(item.at)
		)
	)
		return null;
	return { version: 1, liked, playlists, saved, history: value.history };
}

export function downloadBackup() {
	const data: Backup = {
		version: 1,
		liked: collection.liked,
		playlists: collection.playlists,
		saved: collection.saved,
		history: history.data
	};
	const url = URL.createObjectURL(new Blob([JSON.stringify(data)], { type: 'application/json' }));
	const link = document.createElement('a');
	link.href = url;
	link.download = 'resonance-koleksi.json';
	link.click();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function restoreBackup(data: Backup): Promise<boolean> {
	return Stored.commit([...collection.restoreChanges(data), history.restoreChange(data.history)]);
}
