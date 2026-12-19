// Lirik dari LRCLIB, basis data lirik terbuka yang diisi komunitas (https://lrclib.net).

import initWasm, { parseLrc } from '#lib/wasm/nada-core/nada_core.js';
import type { TrackRef } from '#lib/player/types.ts';
import { kvGet, kvSet } from '#lib/storage.ts';
import { trackKey } from '#lib/tracks.ts';
import { comparable, plainTitle } from '#lib/yt/match.ts';

export interface LyricLine {
	timeMs: number;
	text: string;
}

export interface LyricSheet {
	/** Kosong bila liriknya tidak punya waktu. */
	lines: LyricLine[];
	plain: string[];
	instrumental: boolean;
}

interface LrclibRecord {
	trackName: string;
	artistName: string;
	duration: number;
	instrumental: boolean;
	plainLyrics: string | null;
	syncedLyrics: string | null;
}

const API = 'https://lrclib.net/api/';
/** LRCLIB meminta setiap aplikasi mengenalkan diri. Nama umum, tanpa data pengguna. */
const HEADERS = { 'Lrclib-Client': 'web-music-player' };
const DAY = 24 * 3600 * 1000;
/** Lirik bertanda waktu hanya dipakai bila rekamannya sama panjang; video musik sering lebih panjang. */
const SAME_RECORDING_S = 3;

/** Judul dan artis untuk pencarian. Unggahan biasa sering berjudul "Artis - Judul". */
export function searchTerms(track: TrackRef): { title: string; artist: string } {
	const title = plainTitle(track.title);
	const artist = track.artists?.[0]?.name ?? track.artist;
	const parts = title.split(/\s+[-–|]\s+/);
	if (!track.video || parts.length < 2) return { title, artist };
	const own = comparable(artist);
	if (comparable(parts[1]).includes(own) && own) return { title: parts[0], artist };
	return { title: parts[1], artist: comparable(parts[0]).includes(own) && own ? artist : parts[0] };
}

/** Catatan yang paling cocok: lirik bertanda waktu dengan durasi terdekat, selain itu lirik biasa. */
export function pickLyrics(records: LrclibRecord[], title: string, artist: string, durationS: number | null): LrclibRecord | null {
	const wanted = { title: comparable(title), artist: comparable(artist) };
	const usable = records.filter((record) => {
		const found = { title: comparable(plainTitle(record.trackName)), artist: comparable(record.artistName) };
		return found.title === wanted.title && (found.artist.includes(wanted.artist) || wanted.artist.includes(found.artist));
	});
	const distance = (record: LrclibRecord) => (durationS ? Math.abs(record.duration - durationS) : 0);
	const score = (record: LrclibRecord) => (record.syncedLyrics && distance(record) <= SAME_RECORDING_S ? 0 : 1000) + distance(record);
	return usable.filter((r) => r.instrumental || r.plainLyrics || r.syncedLyrics).sort((a, b) => score(a) - score(b))[0] ?? null;
}

async function ask<T>(path: string, query: Record<string, string>, signal?: AbortSignal): Promise<T | null> {
	const response = await fetch(`${API}${path}?${new URLSearchParams(query)}`, { headers: HEADERS, signal });
	if (response.status === 404) return null;
	if (!response.ok) throw new Error(`LRCLIB ${response.status}`);
	return (await response.json()) as T;
}

async function toSheet(record: LrclibRecord, durationS: number | null): Promise<LyricSheet> {
	const same = !durationS || Math.abs(record.duration - durationS) <= SAME_RECORDING_S;
	let lines: LyricLine[] = [];
	if (record.syncedLyrics) {
		await initWasm();
		lines = parseLrc(record.syncedLyrics).lines;
	}
	const plain = record.plainLyrics?.split(/\r?\n/) ?? lines.map((line) => line.text);
	return { lines: same ? lines : [], plain, instrumental: record.instrumental };
}

/** Lirik sebuah lagu, atau `null` bila belum ada di LRCLIB. Hasilnya disimpan di perangkat ini. */
export async function fetchLyrics(track: TrackRef, durationMs: number | null, signal?: AbortSignal): Promise<LyricSheet | null> {
	const key = `lirik:${trackKey(track.source)}`;
	const saved = await kvGet<{ at: number; sheet: LyricSheet | null }>(key);
	if (saved && Date.now() - saved.at < (saved.sheet ? 60 * DAY : DAY)) return saved.sheet;

	const { title, artist } = searchTerms(track);
	const durationS = durationMs ? Math.round(durationMs / 1000) : null;
	const exact = durationS
		? await ask<LrclibRecord>('get', { track_name: title, artist_name: artist, duration: String(durationS) }, signal)
		: null;
	let record = exact && (exact.syncedLyrics || exact.instrumental) ? exact : null;
	if (!record) {
		const found = (await ask<LrclibRecord[]>('search', { track_name: title, artist_name: artist }, signal)) ?? [];
		record = pickLyrics(exact ? [exact, ...found] : found, title, artist, durationS);
	}
	const sheet = record && (await toSheet(record, durationS));
	void kvSet(key, { at: Date.now(), sheet });
	return sheet;
}

/** Indeks baris yang sedang dinyanyikan, atau -1 sebelum baris pertama. */
export function lineAt(lines: LyricLine[], positionMs: number): number {
	let low = 0;
	let high = lines.length;
	while (low < high) {
		const middle = (low + high) >> 1;
		if (lines[middle].timeMs <= positionMs) low = middle + 1;
		else high = middle;
	}
	return low - 1;
}
