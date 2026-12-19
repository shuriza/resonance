// Library file lokal (aplikasi desktop). Data dari perintah Tauri di app/src-tauri/src/library.rs.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { LocalTrack } from '#lib/wasm/nada-core/nada_core.js';
import { supportsLocalFiles } from '#lib/platform.ts';
import type { TrackRef } from '#lib/player/types.ts';

export type { LocalTrack };

export interface ScanSummary {
	addedOrUpdated: number;
	removed: number;
	unchanged: number;
	total: number;
	errors: { path: string; message: string }[];
}

export function trackRefFromLocal(track: LocalTrack): TrackRef {
	return {
		source: { kind: 'local', path: track.path },
		title: track.title,
		artist: track.artist,
		album: track.album || undefined,
		artworkUrl: track.artwork ?? undefined,
		durationMs: track.durationMs,
		explicit: false
	};
}

class LibraryStore {
	folders = $state<string[]>([]);
	tracks = $state<LocalTrack[]>([]);
	loaded = $state(false);
	loading = $state(false);
	error = $state<string | null>(null);
	scanning = $state(false);
	progress = $state<{ discovered: number; processed: number } | null>(null);
	lastScan = $state<ScanSummary | null>(null);
	#listening = false;

	async init() {
		if (!supportsLocalFiles || this.#listening) return;
		this.#listening = true;
		await listen<{ discovered: number; processed: number }>('library://scan-progress', (e) => (this.progress = e.payload));
		await listen('library://changed', () => void this.refresh());
		await this.refresh();
	}

	async refresh() {
		this.loading = true;
		this.error = null;
		try {
			const [folders, tracks] = await Promise.all([invoke<string[]>('library_folders'), invoke<LocalTrack[]>('library_tracks')]);
			this.folders = folders;
			this.tracks = tracks;
			this.loaded = true;
		} catch (err) {
			this.error = String(err);
		} finally {
			this.loading = false;
		}
	}

	async #scanWith(run: () => Promise<ScanSummary>) {
		this.scanning = true;
		this.progress = null;
		this.error = null;
		try {
			this.lastScan = await run();
		} catch (err) {
			this.error = String(err);
		} finally {
			this.scanning = false;
			this.progress = null;
			await this.refresh();
		}
	}

	addFolder(path: string) {
		return this.#scanWith(() => invoke<ScanSummary>('library_add_folder', { path }));
	}

	rescan() {
		return this.#scanWith(() => invoke<ScanSummary>('library_scan'));
	}

	async removeFolder(path: string) {
		await invoke('library_remove_folder', { path });
		await this.refresh();
	}

	/** Path lagu yang cocok, urut relevansi (logika pencarian nada-core, toleran salah ketik). */
	search(query: string) {
		return invoke<string[]>('library_search', { query });
	}

	lyrics(path: string) {
		return invoke<import('#lib/wasm/nada-core/nada_core.js').Lyrics | null>('library_lyrics', { path });
	}
}

export const library = new LibraryStore();
