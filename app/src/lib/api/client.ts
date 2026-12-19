import type { components } from './schema';

export type Schemas = components['schemas'];
export type User = Schemas['UserDto'];
export type Tokens = Schemas['TokensDto'];
export type AuthResponse = Schemas['AuthResponse'];
export type Track = Schemas['TrackDto'];
export type AlbumSummary = Schemas['AlbumSummary'];
export type Album = Schemas['AlbumDto'];
export type ArtistSummary = Schemas['ArtistSummary'];
export type Artist = Schemas['ArtistDto'];
export type PlaylistSummary = Schemas['PlaylistSummary'];
export type Playlist = Schemas['PlaylistDto'];
export type PlaylistEntry = Schemas['PlaylistEntryDto'];
export type SearchResults = Schemas['SearchResponse'];
export type StreamInfo = Schemas['StreamResponse'];
export type ArtistProfile = Schemas['ArtistProfileDto'];
export type UploadTicket = Schemas['UploadTicket'];
export type Release = Schemas['ReleaseDto'];
export type ReleaseTrack = Schemas['ReleaseTrackDto'];
export type ArtistStats = Schemas['ArtistStats'];
export type Report = Schemas['ReportDto'];
export type Device = Schemas['DeviceDto'];
export type Page<T> = { items: T[]; total: number; limit: number; offset: number };

const LOCAL_API = 'http://localhost:8080';
export const API_BASE = new URL(import.meta.env.VITE_API_URL ?? LOCAL_API, globalThis.location?.href ?? LOCAL_API).href.replace(
	/\/$/,
	''
);

/** Galat dari API. `code` stabil dan diterjemahkan UI; `status` 0 berarti jaringan gagal. */
export class ApiError extends Error {
	constructor(
		public status: number,
		public code: string,
		message: string
	) {
		super(message);
	}
}

interface AuthHooks {
	token(): string | null;
	refresh(): Promise<boolean>;
	expired(): void;
}

let hooks: AuthHooks = { token: () => null, refresh: async () => false, expired: () => {} };

export function configureAuth(next: AuthHooks) {
	hooks = next;
}

export interface RequestOptions {
	method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
	body?: unknown;
	query?: Record<string, string | number | boolean | undefined | null>;
	auth?: boolean;
	signal?: AbortSignal;
}

/** Jaringan seluler bisa menggantung tanpa galat; setelah ini permintaan dianggap gagal. */
const REQUEST_TIMEOUT_MS = 30_000;

function withTimeout(signal?: AbortSignal): AbortSignal {
	const timeout = AbortSignal.timeout(REQUEST_TIMEOUT_MS);
	if (!signal) return timeout;
	return AbortSignal.any ? AbortSignal.any([signal, timeout]) : signal;
}

export async function request<T>(path: string, options: RequestOptions = {}): Promise<T> {
	const { method = 'GET', body, query, auth = true, signal } = options;
	const url = new URL(API_BASE + path);
	for (const [key, value] of Object.entries(query ?? {})) {
		if (value !== undefined && value !== null && value !== '') url.searchParams.set(key, String(value));
	}

	const send = async (): Promise<Response> => {
		const headers: Record<string, string> = { Accept: 'application/json' };
		if (body !== undefined) headers['Content-Type'] = 'application/json';
		const token = auth ? hooks.token() : null;
		if (token) headers.Authorization = `Bearer ${token}`;
		try {
			return await fetch(url, {
				method,
				headers,
				body: body === undefined ? undefined : JSON.stringify(body),
				signal: withTimeout(signal)
			});
		} catch (err) {
			if (err instanceof DOMException && err.name === 'AbortError') throw err;
			throw new ApiError(0, 'network', 'network error');
		}
	};

	let response = await send();
	if (response.status === 401 && auth && hooks.token()) {
		if (await hooks.refresh()) {
			response = await send();
		}
		if (response.status === 401) hooks.expired();
	}
	if (!response.ok) {
		let code = 'generic';
		let message = response.statusText;
		try {
			const data = await response.json();
			code = data?.error?.code ?? code;
			message = data?.error?.message ?? message;
		} catch {
			// Badan galat bukan JSON (misalnya dari proxy); pakai kode umum.
		}
		throw new ApiError(response.status, code, message);
	}
	if (response.status === 204) return undefined as T;
	const type = response.headers.get('content-type') ?? '';
	return (type.includes('application/json') ? response.json() : response.text()) as Promise<T>;
}

/** Unggah berkas ke URL presigned dengan progres (fetch belum mendukung progres unggah). */
export function uploadFile(ticket: UploadTicket, file: File, onProgress: (fraction: number) => void): Promise<void> {
	return new Promise((resolve, reject) => {
		const xhr = new XMLHttpRequest();
		xhr.open(ticket.method, ticket.url);
		for (const [key, value] of Object.entries(ticket.headers)) xhr.setRequestHeader(key, value);
		xhr.upload.onprogress = (event) => {
			if (event.lengthComputable) onProgress(event.loaded / event.total);
		};
		xhr.onload = () =>
			xhr.status >= 200 && xhr.status < 300 ? resolve() : reject(new ApiError(xhr.status, 'upload_failed', xhr.statusText));
		xhr.onerror = () => reject(new ApiError(0, 'network', 'upload failed'));
		xhr.send(file);
	});
}
