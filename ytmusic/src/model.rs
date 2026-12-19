//! Bentuk data katalog yang dikirim ke UI. Jauh lebih ringkas daripada jawaban YouTube Music, yang
//! bisa lebih dari 1 MB per halaman.

use serde::{Deserialize, Serialize};

/// Artis atau pemilik playlist. `id` kosong bila YouTube Music tidak menautkan namanya.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtLink))]
pub struct Link {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtTrack))]
pub struct Track {
    /// ID video YouTube.
    pub id: String,
    pub title: String,
    pub artists: Vec<Link>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<Link>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Video musik atau unggahan biasa, bukan rekaman audio.
    pub video: bool,
    pub explicit: bool,
    /// Jumlah putar sebagai teks sesuai bahasa, misalnya "227 jt pemutaran".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plays: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtAlbumCard))]
pub struct AlbumCard {
    pub id: String,
    pub title: String,
    pub artists: Vec<Link>,
    /// "Single • 2026" dan sejenisnya, tanpa nama artis.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    pub explicit: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtPlaylistCard))]
pub struct PlaylistCard {
    /// ID playlist tanpa awalan `VL`.
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtTrend))]
pub enum Trend {
    Up,
    Down,
    Same,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtArtistCard))]
pub struct ArtistCard {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Peringkat di tangga lagu.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend: Option<Trend>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtItem))]
pub enum Item {
    Track(Track),
    Album(AlbumCard),
    Playlist(PlaylistCard),
    Artist(ArtistCard),
}

/// Halaman "lihat semua" milik sebuah rak.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtMore))]
pub struct More {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtShelf))]
pub struct Shelf {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    pub items: Vec<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub more: Option<More>,
}

/// Saringan suasana di beranda ("Bersantai", "Fokus").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtChip))]
pub struct Chip {
    pub title: String,
    pub params: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtHome))]
pub struct HomePage {
    pub chips: Vec<Chip>,
    pub shelves: Vec<Shelf>,
    /// Kirim kembali sebagai `next` untuk rak berikutnya.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtTopResult))]
pub struct TopResult {
    pub item: Item,
    /// Beberapa lagu populer bila hasil teratasnya artis.
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtSearch))]
pub struct SearchPage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<TopResult>,
    pub tracks: Vec<Track>,
    pub videos: Vec<Track>,
    pub albums: Vec<AlbumCard>,
    pub artists: Vec<ArtistCard>,
    pub playlists: Vec<PlaylistCard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtSuggestions))]
pub struct Suggestions {
    pub queries: Vec<String>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtAlbum))]
pub struct AlbumPage {
    pub id: String,
    pub title: String,
    pub artists: Vec<Link>,
    /// "Album • 2024".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Playlist berisi rekaman audio album ini.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playlist_id: Option<String>,
    pub tracks: Vec<Track>,
    pub shelves: Vec<Shelf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtPlaylist))]
pub struct PlaylistPage {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<Link>,
    /// "504 rb x ditonton • 19 lagu • 1 jam, 20 menit".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Halaman album, bila playlist ini sebenarnya sebuah album.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    pub tracks: Vec<Track>,
    /// Lagu di halaman ini yang masih tercatat tetapi sudah tidak bisa diputar.
    pub unavailable: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// Sambungan playlist panjang; satu halaman berisi sekitar 100 lagu.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtPlaylistMore))]
pub struct PlaylistMore {
    pub tracks: Vec<Track>,
    pub unavailable: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtArtist))]
pub struct ArtistPage {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// "11,6 jt audiens bulanan".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    pub top_tracks: Vec<Track>,
    /// Playlist berisi semua lagu teratas.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_tracks_id: Option<String>,
    pub shelves: Vec<Shelf>,
}

/// Halaman berisi rak saja: genre, rilis baru, diskografi.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtBrowse))]
pub struct BrowsePage {
    pub title: String,
    pub shelves: Vec<Shelf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtGenre))]
pub struct Genre {
    pub title: String,
    pub params: String,
    /// Warna penanda dari YouTube Music, `#rrggbb`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtGenreGroup))]
pub struct GenreGroup {
    pub title: String,
    pub items: Vec<Genre>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtCharts))]
pub struct ChartsPage {
    /// Kode negara yang punya tangga lagu. `ZZ` berarti dunia.
    pub countries: Vec<String>,
    /// Tangga lagu, playlist per genre, dan artis teratas.
    pub shelves: Vec<Shelf>,
}

/// Lagu yang diminta di urutan pertama, disusul lagu serupa.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtRadio))]
pub struct Radio {
    pub tracks: Vec<Track>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// Tujuan sebuah tautan yang tidak bisa dikenali dari bentuknya, misalnya `/@nama`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtResolved))]
pub struct Resolved {
    pub id: String,
}
