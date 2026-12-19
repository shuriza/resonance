// Koleksi pendengar tanpa akun: lagu disukai, playlist buatan sendiri, dan album, playlist, atau artis
// yang disimpan. Semuanya di perangkat ini; cadangannya lewat lib/backup.ts.

import type { TrackRef, TrackSource } from '#lib/player/types.ts';
import { Stored } from '#lib/stored.svelte.ts';
import { trackKey } from '#lib/tracks.ts';

export interface LikedTrack {
	track: TrackRef;
	/** Milidetik Unix. */
	at: number;
}

export interface LocalPlaylist {
	id: string;
	title: string;
	description: string;
	tracks: TrackRef[];
	createdAt: number;
	updatedAt: number;
}

export interface SavedItem {
	type: 'album' | 'playlist' | 'artist';
	/** ID YouTube Music, atau UUID untuk rilis di server Nada. */
	id: string;
	title: string;
	subtitle?: string;
	image?: string;
	at: number;
}

export const PLAYLIST_LIMIT = 10_000;

const list = <T>(value: unknown): T[] => (Array.isArray(value) ? (value as T[]) : []);

class CollectionStore {
	#liked = new Stored('koleksi.suka', list<LikedTrack>);
	#playlists = new Stored('koleksi.playlist', list<LocalPlaylist>);
	#saved = new Stored('koleksi.simpan', list<SavedItem>);
	#likedKeys = $derived(new Set(this.#liked.current.map((item) => trackKey(item.track.source))));
	#savedKeys = $derived(new Set(this.#saved.current.map((item) => item.id)));

	/** Terbaru di depan. */
	get liked(): LikedTrack[] {
		return this.#liked.current;
	}

	get playlists(): LocalPlaylist[] {
		return this.#playlists.current;
	}

	get saved(): SavedItem[] {
		return this.#saved.current;
	}

	get ready(): boolean {
		return this.#liked.ready && this.#playlists.ready && this.#saved.ready;
	}

	init() {
		return Promise.all([this.#liked.load(), this.#playlists.load(), this.#saved.load()]);
	}

	isLiked(source: TrackSource): boolean {
		return this.#likedKeys.has(trackKey(source));
	}

	/** Mengembalikan status suka yang baru, atau `null` bila gagal disimpan. */
	async toggleLike(track: TrackRef): Promise<boolean | null> {
		const key = trackKey(track.source);
		const liked = !this.#likedKeys.has(key);
		const at = Date.now();
		const saved = await this.#liked.update((items) => {
			const rest = items.filter((item) => trackKey(item.track.source) !== key);
			return liked ? [{ track, at }, ...rest] : rest;
		});
		return saved ? liked : null;
	}

	/** Tambahkan banyak lagu sekaligus ke Lagu disukai; urutannya dipertahankan. */
	like(tracks: TrackRef[]): Promise<boolean> {
		const at = Date.now();
		return this.#liked.update((items) => {
			const known = new Set(items.map((item) => trackKey(item.track.source)));
			const fresh = unique(tracks).filter((track) => !known.has(trackKey(track.source)));
			return [...fresh.map((track) => ({ track, at })), ...items];
		});
	}

	unlikeAll(): Promise<boolean> {
		return this.#liked.update(() => []);
	}

	playlist(id: string): LocalPlaylist | null {
		return this.#playlists.current.find((playlist) => playlist.id === id) ?? null;
	}

	/** ID playlist baru, atau `null` bila gagal disimpan. */
	async createPlaylist(title: string, tracks: TrackRef[] = [], description = ''): Promise<string | null> {
		const now = Date.now();
		const playlist: LocalPlaylist = {
			id: crypto.randomUUID(),
			title: title.trim(),
			description: description.trim(),
			tracks: tracks.slice(0, PLAYLIST_LIMIT),
			createdAt: now,
			updatedAt: now
		};
		return (await this.#playlists.update((items) => [playlist, ...items])) ? playlist.id : null;
	}

	#change(id: string, change: (playlist: LocalPlaylist) => Partial<LocalPlaylist>): Promise<boolean> {
		const updatedAt = Date.now();
		return this.#playlists.update((items) => items.map((item) => (item.id === id ? { ...item, ...change(item), updatedAt } : item)));
	}

	rename(id: string, title: string, description: string): Promise<boolean> {
		return this.#change(id, () => ({ title: title.trim(), description: description.trim() }));
	}

	/** Lagu yang sudah ada di playlist dilewati. Mengembalikan jumlah yang ditambahkan. */
	async addTracks(id: string, tracks: TrackRef[]): Promise<number | null> {
		const before = this.playlist(id)?.tracks.length ?? 0;
		const saved = await this.#change(id, (playlist) => {
			const known = new Set(playlist.tracks.map((track) => trackKey(track.source)));
			const fresh = unique(tracks).filter((track) => !known.has(trackKey(track.source)));
			return { tracks: [...playlist.tracks, ...fresh].slice(0, PLAYLIST_LIMIT) };
		});
		return saved ? (this.playlist(id)?.tracks.length ?? before) - before : null;
	}

	removeTrack(id: string, index: number): Promise<boolean> {
		return this.#change(id, ({ tracks }) => ({ tracks: tracks.filter((_, i) => i !== index) }));
	}

	moveTrack(id: string, from: number, to: number): Promise<boolean> {
		return this.#change(id, ({ tracks }) => ({ tracks: moved(tracks, from, to) }));
	}

	deletePlaylist(id: string): Promise<boolean> {
		return this.#playlists.update((items) => items.filter((item) => item.id !== id));
	}

	/** Kembalikan playlist yang baru dihapus, di posisi semula. */
	restorePlaylist(playlist: LocalPlaylist, index: number): Promise<boolean> {
		return this.#playlists.update((items) =>
			items.some((item) => item.id === playlist.id) ? items : [...items.slice(0, index), playlist, ...items.slice(index)]
		);
	}

	isSaved(id: string): boolean {
		return this.#savedKeys.has(id);
	}

	async toggleSaved(item: Omit<SavedItem, 'at'>): Promise<boolean | null> {
		const save = !this.#savedKeys.has(item.id);
		const at = Date.now();
		const done = await this.#saved.update((items) => {
			const rest = items.filter((other) => other.id !== item.id);
			return save ? [{ ...item, at }, ...rest] : rest;
		});
		return done ? save : null;
	}

	save(item: Omit<SavedItem, 'at'>): Promise<boolean> {
		const entry = { ...item, at: Date.now() };
		return this.#saved.update((items) => joined(items, [entry], (item) => item.id).sort((a, b) => b.at - a.at));
	}

	restoreChanges(data: { liked: LikedTrack[]; playlists: LocalPlaylist[]; saved: SavedItem[] }) {
		return [
			this.#liked.prepare((items) => joined(items, data.liked, (item) => trackKey(item.track.source)).sort((a, b) => b.at - a.at)),
			this.#playlists.prepare((items) => joined(items, data.playlists, (item) => item.id).sort((a, b) => b.updatedAt - a.updatedAt)),
			this.#saved.prepare((items) => joined(items, data.saved, (item) => item.id).sort((a, b) => b.at - a.at))
		];
	}
}

export function moved<T>(items: T[], from: number, to: number): T[] {
	const next = [...items];
	const [item] = next.splice(from, 1);
	if (item !== undefined) next.splice(to, 0, item);
	return next;
}

export function unique(tracks: TrackRef[]): TrackRef[] {
	const seen = new Set<string>();
	return tracks.filter((track) => {
		const key = trackKey(track.source);
		return seen.has(key) ? false : !!seen.add(key);
	});
}

function joined<T>(existing: T[], incoming: T[], key: (item: T) => string): T[] {
	const known = new Set(existing.map(key));
	const fresh = incoming.filter((item) => {
		const id = key(item);
		if (known.has(id)) return false;
		known.add(id);
		return true;
	});
	return [...existing, ...fresh];
}

export const collection = new CollectionStore();
