//! Bentuk data JSON API (camelCase). Skema OpenAPI dihasilkan dari tipe-tipe ini dan dipakai
//! untuk membangkitkan tipe TypeScript klien.

use nada_infra::storage::Storage;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    /// `listener`, `artist`, atau `admin`.
    pub role: String,
    /// `free` atau `premium`.
    pub plan: String,
    /// `id` atau `en`.
    pub locale: String,
    pub has_password: bool,
    pub artist_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TokensDto {
    pub access_token: String,
    pub refresh_token: String,
    /// Umur access token dalam detik.
    pub expires_in: u64,
    pub token_type: &'static str,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuthResponse {
    pub user: UserDto,
    pub tokens: TokensDto,
}

#[derive(Serialize, ToSchema, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRef {
    pub id: Uuid,
    pub name: String,
}

#[derive(Serialize, ToSchema, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AlbumRef {
    pub id: Uuid,
    pub title: String,
    pub cover_url: Option<String>,
}

#[derive(Serialize, ToSchema, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TrackDto {
    pub id: Uuid,
    pub title: String,
    pub duration_ms: Option<i32>,
    pub explicit: bool,
    pub track_number: i32,
    pub artist: ArtistRef,
    pub album: AlbumRef,
    /// `true` bila pengguna yang masuk menyukai lagu ini.
    pub liked: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub id: Uuid,
    pub title: String,
    /// `single`, `ep`, atau `album`.
    pub album_type: String,
    #[serde(with = "time::serde::rfc3339")]
    pub release_at: OffsetDateTime,
    pub cover_url: Option<String>,
    pub artist: ArtistRef,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDto {
    #[serde(flatten)]
    pub summary: AlbumSummary,
    pub tracks: Vec<TrackDto>,
    pub duration_ms: i64,
    pub saved: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub id: Uuid,
    pub name: String,
    pub avatar_url: Option<String>,
    pub verified: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDto {
    #[serde(flatten)]
    pub summary: ArtistSummary,
    pub bio: String,
    pub albums: Vec<AlbumSummary>,
    pub top_tracks: Vec<TrackDto>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnerRef {
    pub id: Uuid,
    pub name: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub id: Uuid,
    pub title: String,
    pub description: String,
    pub is_public: bool,
    pub owner: OwnerRef,
    pub track_count: i64,
    /// Hingga empat sampul dari lagu pertama untuk mosaik.
    pub cover_urls: Vec<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntryDto {
    pub entry_id: Uuid,
    pub position: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub added_at: OffsetDateTime,
    pub track: TrackDto,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDto {
    #[serde(flatten)]
    pub summary: PlaylistSummary,
    pub entries: Vec<PlaylistEntryDto>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageParams {
    /// Bawaan 50, maksimal 100.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

impl PageParams {
    pub fn limit(&self) -> i64 {
        self.limit.unwrap_or(50).clamp(1, 100)
    }

    pub fn offset(&self) -> i64 {
        self.offset.unwrap_or(0).max(0)
    }
}

/// Baris lagu hasil join dengan artis dan album, dipakai banyak query.
pub struct TrackRow {
    pub id: Uuid,
    pub title: String,
    pub duration_ms: Option<i32>,
    pub explicit: bool,
    pub track_number: i32,
    pub artist_id: Uuid,
    pub artist_name: String,
    pub album_id: Uuid,
    pub album_title: String,
    pub cover_key: Option<String>,
    pub liked: bool,
}

impl TrackRow {
    pub fn into_dto(self, storage: &Storage) -> TrackDto {
        TrackDto {
            id: self.id,
            title: self.title,
            duration_ms: self.duration_ms,
            explicit: self.explicit,
            track_number: self.track_number,
            artist: ArtistRef { id: self.artist_id, name: self.artist_name },
            album: AlbumRef {
                id: self.album_id,
                title: self.album_title,
                cover_url: cover_url(storage, self.cover_key.as_deref()),
            },
            liked: self.liked,
        }
    }
}

pub fn cover_url(storage: &Storage, key: Option<&str>) -> Option<String> {
    key.filter(|k| k.starts_with("public/")).map(|k| storage.public_url(k))
}

pub fn tracks_to_dto(rows: Vec<TrackRow>, storage: &Storage) -> Vec<TrackDto> {
    rows.into_iter().map(|r| r.into_dto(storage)).collect()
}

/// Validasi panjang teks wajib (setelah trim).
pub fn required_text(value: &str, field: &'static str, max: usize) -> Result<String, crate::error::ApiError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max {
        return Err(crate::error::ApiError::bad_request(
            "invalid_input",
            format!("{field} must be 1-{max} characters"),
        ));
    }
    Ok(trimmed.to_string())
}
