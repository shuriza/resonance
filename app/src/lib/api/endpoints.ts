// Fungsi API bertipe. Bentuk data berasal dari skema OpenAPI server (`pnpm gen:api`).

import {
	request,
	type Album,
	type AlbumSummary,
	type Artist,
	type ArtistProfile,
	type ArtistStats,
	type AuthResponse,
	type Device,
	type Page,
	type Playlist,
	type PlaylistSummary,
	type Release,
	type Report,
	type Schemas,
	type SearchResults,
	type StreamInfo,
	type Tokens,
	type Track,
	type UploadTicket,
	type User
} from './client';

export const authApi = {
	login: (body: Schemas['LoginRequest']) => request<AuthResponse>('/v1/auth/login', { method: 'POST', body, auth: false }),
	register: (body: Schemas['RegisterRequest']) => request<AuthResponse>('/v1/auth/register', { method: 'POST', body, auth: false }),
	refresh: (refreshToken: string) => request<Tokens>('/v1/auth/refresh', { method: 'POST', body: { refreshToken }, auth: false }),
	logout: (refreshToken: string) => request<void>('/v1/auth/logout', { method: 'POST', body: { refreshToken }, auth: false }),
	/** Penyedia login yang dikonfigurasi di server ini. */
	providers: () => request<Schemas['OAuthProviders']>('/v1/auth/oauth/providers', { auth: false }),
	/** Tukar kode sekali pakai dari alur Google atau Apple dengan sesi. */
	exchange: (code: string, codeVerifier: string) =>
		request<AuthResponse>('/v1/auth/oauth/token', { method: 'POST', body: { code, codeVerifier }, auth: false })
};

export const meApi = {
	get: () => request<User>('/v1/me'),
	update: (body: Schemas['UpdateMeRequest']) => request<User>('/v1/me', { method: 'PATCH', body }),
	remove: (password?: string) => request<void>('/v1/me', { method: 'DELETE', body: { password } }),
	exportData: () => request<Schemas['DataExport']>('/v1/me/export'),
	likes: (limit = 100, offset = 0) => request<Page<Track>>('/v1/me/likes', { query: { limit, offset } }),
	like: (trackId: string) => request<void>(`/v1/me/likes/${trackId}`, { method: 'PUT' }),
	unlike: (trackId: string) => request<void>(`/v1/me/likes/${trackId}`, { method: 'DELETE' }),
	albums: (limit = 100, offset = 0) => request<Page<AlbumSummary>>('/v1/me/albums', { query: { limit, offset } }),
	saveAlbum: (albumId: string) => request<void>(`/v1/me/albums/${albumId}`, { method: 'PUT' }),
	unsaveAlbum: (albumId: string) => request<void>(`/v1/me/albums/${albumId}`, { method: 'DELETE' }),
	recent: () => request<Track[]>('/v1/me/recent'),
	devices: () => request<Device[]>('/v1/me/devices'),
	registerDevice: (deviceId: string, body: Schemas['RegisterDeviceRequest']) =>
		request<void>(`/v1/me/devices/${deviceId}`, { method: 'PUT', body })
};

export const catalogApi = {
	track: (id: string) => request<Track>(`/v1/tracks/${id}`),
	album: (id: string) => request<Album>(`/v1/albums/${id}`),
	artist: (id: string) => request<Artist>(`/v1/artists/${id}`),
	newReleases: (limit = 20) => request<AlbumSummary[]>('/v1/browse/new-releases', { query: { limit } }),
	recordPlay: (trackId: string, body: Schemas['PlayRequest']) => request<void>(`/v1/tracks/${trackId}/plays`, { method: 'POST', body }),
	/** `inline` menyertakan isi playlist, menghemat dua permintaan sebelum audio bisa diambil. */
	stream: (trackId: string, quality: string, inline: boolean) =>
		request<StreamInfo>(`/v1/tracks/${trackId}/stream`, { query: { quality, inline } })
};

export const searchApi = {
	search: (q: string, limit = 10, signal?: AbortSignal) => request<SearchResults>('/v1/search', { query: { q, limit }, signal })
};

export const playlistApi = {
	mine: () => request<PlaylistSummary[]>('/v1/playlists'),
	create: (body: Schemas['CreatePlaylistRequest']) => request<Playlist>('/v1/playlists', { method: 'POST', body }),
	get: (id: string) => request<Playlist>(`/v1/playlists/${id}`),
	update: (id: string, body: Schemas['UpdatePlaylistRequest']) => request<Playlist>(`/v1/playlists/${id}`, { method: 'PATCH', body }),
	remove: (id: string) => request<void>(`/v1/playlists/${id}`, { method: 'DELETE' }),
	addTracks: (id: string, trackIds: string[], position?: number) =>
		request<Playlist>(`/v1/playlists/${id}/tracks`, { method: 'POST', body: { trackIds, position } }),
	removeEntry: (id: string, entryId: string) => request<Playlist>(`/v1/playlists/${id}/tracks/${entryId}`, { method: 'DELETE' }),
	move: (id: string, from: number, to: number) =>
		request<Playlist>(`/v1/playlists/${id}/tracks/move`, { method: 'POST', body: { from, to } })
};

export const artistApi = {
	profile: () => request<ArtistProfile>('/v1/artist/profile'),
	createProfile: (body: Schemas['CreateArtistRequest']) => request<ArtistProfile>('/v1/artist/profile', { method: 'POST', body }),
	updateProfile: (body: Schemas['UpdateArtistRequest']) => request<ArtistProfile>('/v1/artist/profile', { method: 'PATCH', body }),
	createUpload: (body: Schemas['CreateUploadRequest']) => request<UploadTicket>('/v1/artist/uploads', { method: 'POST', body }),
	releases: () => request<Release[]>('/v1/artist/releases'),
	createRelease: (body: Schemas['CreateReleaseRequest']) => request<Release>('/v1/artist/releases', { method: 'POST', body }),
	release: (id: string) => request<Release>(`/v1/artist/releases/${id}`),
	updateRelease: (id: string, body: Schemas['UpdateReleaseRequest']) =>
		request<Release>(`/v1/artist/releases/${id}`, { method: 'PATCH', body }),
	deleteRelease: (id: string) => request<void>(`/v1/artist/releases/${id}`, { method: 'DELETE' }),
	stats: (days: number) => request<ArtistStats>('/v1/artist/stats', { query: { days } })
};

export const moderationApi = {
	report: (body: Schemas['CreateReportRequest']) => request<Schemas['ReportCreated']>('/v1/reports', { method: 'POST', body }),
	list: (status = 'open') => request<Report[]>('/v1/admin/reports', { query: { status } }),
	resolve: (id: string, action: 'dismiss' | 'takedown', note?: string) =>
		request<void>(`/v1/admin/reports/${id}/resolve`, { method: 'POST', body: { action, note } })
};
