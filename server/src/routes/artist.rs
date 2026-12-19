//! Studio musisi: profil artis, unggah langsung ke storage, rilis (dengan jadwal), dan statistik.
//!
//! Alur unggah: klien meminta tiket (`POST /artist/uploads`), mengunggah berkas langsung ke storage
//! dengan URL presigned, lalu membuat rilis yang merujuk id unggahan. Server memeriksa berkas ada,
//! membuat lagu berstatus `processing`, dan mengantrekan transcoding ke worker.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use nada_infra::jobs::Job;
use nada_infra::media::TrackLayout;
use nada_infra::search::IndexName;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::dto::{cover_url, required_text};
use crate::error::{ApiError, ApiResult};
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::indexing;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_profile, create_profile, update_profile))
        .routes(routes!(create_upload))
        .routes(routes!(list_releases, create_release))
        .routes(routes!(get_release, update_release, delete_release))
        .routes(routes!(stats))
}

const AUDIO_TYPES: &[(&str, &str)] = &[
    ("audio/mpeg", "mp3"),
    ("audio/flac", "flac"),
    ("audio/x-flac", "flac"),
    ("audio/wav", "wav"),
    ("audio/x-wav", "wav"),
    ("audio/wave", "wav"),
    ("audio/aac", "aac"),
    ("audio/mp4", "m4a"),
    ("audio/x-m4a", "m4a"),
    ("audio/ogg", "ogg"),
    ("audio/opus", "opus"),
];
const IMAGE_TYPES: &[(&str, &str)] = &[("image/jpeg", "jpg"), ("image/png", "png"), ("image/webp", "webp")];

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtistProfileDto {
    pub id: Uuid,
    pub name: String,
    pub bio: String,
    pub avatar_url: Option<String>,
    pub verified: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateArtistRequest {
    pub name: String,
    #[serde(default)]
    pub bio: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateArtistRequest {
    pub name: Option<String>,
    pub bio: Option<String>,
    /// Id unggahan gambar (jenis `artwork`) untuk foto profil.
    pub avatar_upload_id: Option<Uuid>,
}

async fn artist_id_of(state: &AppState, user_id: Uuid) -> ApiResult<Uuid> {
    sqlx::query_scalar!("SELECT id FROM artists WHERE user_id = $1", user_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::new(StatusCode::FORBIDDEN, "not_an_artist", "create an artist profile first"))
}

async fn load_profile(state: &AppState, user_id: Uuid) -> ApiResult<ArtistProfileDto> {
    let row =
        sqlx::query!("SELECT id, name, bio, avatar_key, verified, created_at FROM artists WHERE user_id = $1", user_id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| ApiError::not_found("artist profile"))?;
    Ok(ArtistProfileDto {
        id: row.id,
        name: row.name,
        bio: row.bio,
        avatar_url: cover_url(&state.storage, row.avatar_key.as_deref()),
        verified: row.verified,
        created_at: row.created_at,
    })
}

#[utoipa::path(get, path = "/artist/profile", tag = "artist", security(("bearer" = [])), responses((status = 200, body = ArtistProfileDto), (status = 404, body = crate::error::ErrorBody)))]
async fn get_profile(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<ArtistProfileDto>> {
    Ok(Json(load_profile(&state, user.id).await?))
}

#[utoipa::path(
    post, path = "/artist/profile", tag = "artist", security(("bearer" = [])),
    request_body = CreateArtistRequest,
    responses((status = 201, body = ArtistProfileDto), (status = 409, body = crate::error::ErrorBody))
)]
async fn create_profile(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(body): ApiJson<CreateArtistRequest>,
) -> ApiResult<impl IntoResponse> {
    let name = required_text(&body.name, "name", 100)?;
    let bio = body.bio.trim().chars().take(2000).collect::<String>();
    let mut tx = state.db.begin().await?;
    let id = sqlx::query_scalar!(
        "INSERT INTO artists (user_id, name, bio) VALUES ($1, $2, $3) ON CONFLICT (user_id) DO NOTHING RETURNING id",
        user.id,
        name,
        bio
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::conflict("already_artist", "artist profile already exists"))?;
    sqlx::query!("UPDATE users SET role = 'artist', updated_at = now() WHERE id = $1 AND role = 'listener'", user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    indexing::reindex_artist(&state, id).await;
    Ok((StatusCode::CREATED, Json(load_profile(&state, user.id).await?)))
}

#[utoipa::path(
    patch, path = "/artist/profile", tag = "artist", security(("bearer" = [])),
    request_body = UpdateArtistRequest, responses((status = 200, body = ArtistProfileDto))
)]
async fn update_profile(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(body): ApiJson<UpdateArtistRequest>,
) -> ApiResult<Json<ArtistProfileDto>> {
    let artist_id = artist_id_of(&state, user.id).await?;
    let name = body.name.as_deref().map(|n| required_text(n, "name", 100)).transpose()?;
    let bio = body.bio.map(|b| b.trim().chars().take(2000).collect::<String>());
    let avatar_key = match body.avatar_upload_id {
        Some(upload_id) => {
            let upload = take_upload(&state, user.id, upload_id, "artwork").await?;
            // Foto profil disalin ke area publik apa adanya; ukuran sudah dibatasi saat unggah.
            let ext = upload.storage_key.rsplit('.').next().unwrap_or("jpg").to_string();
            let key = format!("public/artists/{artist_id}/avatar-{}.{ext}", Uuid::new_v4().simple());
            let bytes = state.storage.get_bytes(&upload.storage_key).await?;
            state.storage.put_bytes(&key, bytes, &upload.content_type).await?;
            Some(key)
        }
        None => None,
    };
    sqlx::query!(
        "UPDATE artists SET name = COALESCE($2, name), bio = COALESCE($3, bio), avatar_key = COALESCE($4, avatar_key) WHERE id = $1",
        artist_id,
        name,
        bio,
        avatar_key
    )
    .execute(&state.db)
    .await?;
    indexing::reindex_artist(&state, artist_id).await;
    Ok(Json(load_profile(&state, user.id).await?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateUploadRequest {
    /// `audio` atau `artwork`.
    pub kind: String,
    pub content_type: String,
    pub file_name: String,
    pub size_bytes: i64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UploadTicket {
    pub upload_id: Uuid,
    /// URL presigned untuk `PUT` berisi berkas mentah.
    pub url: String,
    pub method: String,
    /// Header yang wajib dikirim bersama `PUT`.
    pub headers: HashMap<String, String>,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

#[utoipa::path(
    post, path = "/artist/uploads", tag = "artist", security(("bearer" = [])),
    request_body = CreateUploadRequest,
    responses((status = 201, body = UploadTicket), (status = 400, body = crate::error::ErrorBody))
)]
async fn create_upload(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(body): ApiJson<CreateUploadRequest>,
) -> ApiResult<impl IntoResponse> {
    artist_id_of(&state, user.id).await?;
    let content_type = body.content_type.trim().to_ascii_lowercase();
    let (allowed, max_bytes) = match body.kind.as_str() {
        "audio" => (AUDIO_TYPES, state.config.max_audio_bytes),
        "artwork" => (IMAGE_TYPES, state.config.max_artwork_bytes),
        _ => return Err(ApiError::bad_request("invalid_input", "kind must be audio or artwork")),
    };
    let ext =
        allowed.iter().find(|(ct, _)| *ct == content_type).map(|(_, ext)| *ext).ok_or_else(|| {
            ApiError::bad_request("unsupported_type", format!("unsupported content type {content_type}"))
        })?;
    if body.size_bytes <= 0 || body.size_bytes > max_bytes {
        return Err(ApiError::bad_request("file_too_large", format!("file must be at most {max_bytes} bytes")));
    }
    let file_name = body.file_name.trim().chars().take(200).collect::<String>();
    let upload_id = Uuid::new_v4();
    let key = format!("uploads/{}/{}.{ext}", user.id, upload_id);
    sqlx::query!(
        "INSERT INTO uploads (id, user_id, kind, storage_key, content_type, file_name, declared_size)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
        upload_id,
        user.id,
        body.kind,
        key,
        content_type,
        file_name,
        body.size_bytes
    )
    .execute(&state.db)
    .await?;
    let ttl = state.config.upload_url_ttl;
    let ticket = UploadTicket {
        upload_id,
        url: state.storage.presign_put(&key, ttl),
        method: "PUT".into(),
        headers: HashMap::from([("Content-Type".to_string(), content_type)]),
        expires_at: OffsetDateTime::now_utc() + ttl,
    };
    Ok((StatusCode::CREATED, Json(ticket)))
}

struct UploadRow {
    storage_key: String,
    content_type: String,
}

/// Ambil unggahan milik pengguna yang belum dipakai, pastikan berkasnya ada dan ukurannya sah.
async fn take_upload(state: &AppState, user_id: Uuid, upload_id: Uuid, kind: &str) -> ApiResult<UploadRow> {
    let row = sqlx::query!(
        "SELECT storage_key, content_type, declared_size FROM uploads
         WHERE id = $1 AND user_id = $2 AND kind = $3 AND consumed_at IS NULL",
        upload_id,
        user_id,
        kind
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::bad_request("invalid_upload", format!("upload {upload_id} is not available")))?;
    let max = if kind == "audio" { state.config.max_audio_bytes } else { state.config.max_artwork_bytes };
    match state.storage.head(&row.storage_key).await? {
        None => {
            Err(ApiError::bad_request("upload_missing", format!("file for upload {upload_id} has not been uploaded")))
        }
        Some(size) if size == 0 || size as i64 > max => {
            Err(ApiError::bad_request("file_too_large", format!("upload {upload_id} exceeds the size limit")))
        }
        Some(_) => Ok(UploadRow { storage_key: row.storage_key, content_type: row.content_type }),
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseTrackInput {
    pub title: String,
    pub audio_upload_id: Uuid,
    #[serde(default)]
    pub explicit: bool,
    pub isrc: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateReleaseRequest {
    pub title: String,
    /// `single`, `ep`, atau `album`.
    pub album_type: String,
    /// Jadwal rilis. Bawaan: segera setelah semua lagu selesai diproses.
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub release_at: Option<OffsetDateTime>,
    pub cover_upload_id: Option<Uuid>,
    pub tracks: Vec<ReleaseTrackInput>,
    /// Musisi menyatakan memiliki hak atas rekaman dan lagu serta memberi izin streaming
    /// non-eksklusif. Wajib `true`.
    pub rights_confirmed: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseTrackDto {
    pub id: Uuid,
    pub title: String,
    pub track_number: i32,
    /// `processing`, `live`, `failed`, atau `blocked`.
    pub status: String,
    pub duration_ms: Option<i32>,
    pub explicit: bool,
    pub isrc: Option<String>,
    pub failure_reason: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseDto {
    pub id: Uuid,
    pub title: String,
    pub album_type: String,
    #[serde(with = "time::serde::rfc3339")]
    pub release_at: OffsetDateTime,
    pub cover_url: Option<String>,
    /// Sampul sudah diunggah tetapi masih diproses.
    pub cover_pending: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub tracks: Vec<ReleaseTrackDto>,
}

fn validate_isrc(isrc: Option<&str>) -> ApiResult<Option<String>> {
    let Some(raw) = isrc.map(str::trim).filter(|s| !s.is_empty()) else { return Ok(None) };
    let isrc: String = raw.chars().filter(|c| *c != '-').collect::<String>().to_ascii_uppercase();
    let bytes = isrc.as_bytes();
    let valid = bytes.len() == 12
        && bytes[..2].iter().all(u8::is_ascii_uppercase)
        && bytes[2..5].iter().all(u8::is_ascii_alphanumeric)
        && bytes[5..].iter().all(u8::is_ascii_digit);
    if valid { Ok(Some(isrc)) } else { Err(ApiError::bad_request("invalid_isrc", format!("invalid ISRC {raw}"))) }
}

#[utoipa::path(
    post, path = "/artist/releases", tag = "artist", security(("bearer" = [])),
    request_body = CreateReleaseRequest,
    responses((status = 201, body = ReleaseDto), (status = 400, body = crate::error::ErrorBody))
)]
async fn create_release(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(body): ApiJson<CreateReleaseRequest>,
) -> ApiResult<impl IntoResponse> {
    let artist_id = artist_id_of(&state, user.id).await?;
    if !body.rights_confirmed {
        return Err(ApiError::bad_request(
            "rights_not_confirmed",
            "you must confirm you own the rights to this release",
        ));
    }
    let title = required_text(&body.title, "title", 200)?;
    if !matches!(body.album_type.as_str(), "single" | "ep" | "album") {
        return Err(ApiError::bad_request("invalid_input", "albumType must be single, ep or album"));
    }
    if body.tracks.is_empty() || body.tracks.len() > 50 {
        return Err(ApiError::bad_request("invalid_input", "a release needs 1-50 tracks"));
    }
    let mut seen = std::collections::HashSet::new();
    if !body.tracks.iter().all(|t| seen.insert(t.audio_upload_id)) {
        return Err(ApiError::bad_request("invalid_input", "each track needs its own audio upload"));
    }

    let mut tracks = Vec::with_capacity(body.tracks.len());
    for input in &body.tracks {
        let title = required_text(&input.title, "track title", 200)?;
        let isrc = validate_isrc(input.isrc.as_deref())?;
        let upload = take_upload(&state, user.id, input.audio_upload_id, "audio").await?;
        tracks.push((title, isrc, input.explicit, input.audio_upload_id, upload.storage_key));
    }
    let cover = match body.cover_upload_id {
        Some(id) => Some((id, take_upload(&state, user.id, id, "artwork").await?.storage_key)),
        None => None,
    };
    let release_at = body.release_at.unwrap_or_else(OffsetDateTime::now_utc);

    let mut tx = state.db.begin().await?;
    let album_id = sqlx::query_scalar!(
        "INSERT INTO albums (artist_id, title, album_type, cover_key, release_at) VALUES ($1, $2, $3, $4, $5) RETURNING id",
        artist_id,
        title,
        body.album_type,
        cover.as_ref().map(|(_, key)| key.clone()),
        release_at
    )
    .fetch_one(&mut *tx)
    .await?;
    let mut track_ids = Vec::with_capacity(tracks.len());
    for (index, (track_title, isrc, explicit, upload_id, source_key)) in tracks.into_iter().enumerate() {
        let track_id = sqlx::query_scalar!(
            "INSERT INTO tracks (album_id, artist_id, title, track_number, isrc, explicit, status, source_key)
             VALUES ($1, $2, $3, $4, $5, $6, 'processing', $7) RETURNING id",
            album_id,
            artist_id,
            track_title,
            index as i32 + 1,
            isrc,
            explicit,
            source_key
        )
        .fetch_one(&mut *tx)
        .await?;
        let consumed =
            sqlx::query!("UPDATE uploads SET consumed_at = now() WHERE id = $1 AND consumed_at IS NULL", upload_id)
                .execute(&mut *tx)
                .await?;
        if consumed.rows_affected() == 0 {
            return Err(ApiError::conflict("upload_used", "an upload was used by another release"));
        }
        track_ids.push(track_id);
    }
    if let Some((upload_id, _)) = &cover {
        sqlx::query!("UPDATE uploads SET consumed_at = now() WHERE id = $1", upload_id).execute(&mut *tx).await?;
    }
    tx.commit().await?;

    for track_id in &track_ids {
        state.jobs.push(Job::TranscodeTrack { track_id: *track_id }).await?;
    }
    if cover.is_some() {
        state.jobs.push(Job::ProcessCover { album_id }).await?;
    }
    tracing::info!(%album_id, tracks = track_ids.len(), "rilis baru dibuat, menunggu transcoding");
    Ok((StatusCode::CREATED, Json(load_release(&state, artist_id, album_id).await?)))
}

async fn load_release(state: &AppState, artist_id: Uuid, album_id: Uuid) -> ApiResult<ReleaseDto> {
    let album = sqlx::query!(
        "SELECT id, title, album_type, release_at, cover_key, created_at FROM albums WHERE id = $1 AND artist_id = $2",
        album_id,
        artist_id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::not_found("release"))?;
    let tracks = sqlx::query_as!(
        ReleaseTrackDto,
        "SELECT id, title, track_number, status, duration_ms, explicit, isrc, failure_reason
         FROM tracks WHERE album_id = $1 ORDER BY track_number",
        album_id
    )
    .fetch_all(&state.db)
    .await?;
    Ok(ReleaseDto {
        id: album.id,
        title: album.title,
        album_type: album.album_type,
        release_at: album.release_at,
        cover_url: cover_url(&state.storage, album.cover_key.as_deref()),
        cover_pending: album.cover_key.as_deref().is_some_and(|k| !k.starts_with("public/")),
        created_at: album.created_at,
        tracks,
    })
}

#[utoipa::path(get, path = "/artist/releases", tag = "artist", security(("bearer" = [])), responses((status = 200, body = Vec<ReleaseDto>)))]
async fn list_releases(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Vec<ReleaseDto>>> {
    let artist_id = artist_id_of(&state, user.id).await?;
    let ids = sqlx::query_scalar!("SELECT id FROM albums WHERE artist_id = $1 ORDER BY created_at DESC", artist_id)
        .fetch_all(&state.db)
        .await?;
    let mut releases = Vec::with_capacity(ids.len());
    for id in ids {
        releases.push(load_release(&state, artist_id, id).await?);
    }
    Ok(Json(releases))
}

#[utoipa::path(get, path = "/artist/releases/{id}", tag = "artist", security(("bearer" = [])), params(("id" = Uuid, Path)), responses((status = 200, body = ReleaseDto), (status = 404, body = crate::error::ErrorBody)))]
async fn get_release(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<Json<ReleaseDto>> {
    let artist_id = artist_id_of(&state, user.id).await?;
    Ok(Json(load_release(&state, artist_id, id).await?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReleaseRequest {
    pub title: Option<String>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub release_at: Option<OffsetDateTime>,
}

#[utoipa::path(
    patch, path = "/artist/releases/{id}", tag = "artist", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = UpdateReleaseRequest,
    responses((status = 200, body = ReleaseDto), (status = 404, body = crate::error::ErrorBody))
)]
async fn update_release(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateReleaseRequest>,
) -> ApiResult<Json<ReleaseDto>> {
    let artist_id = artist_id_of(&state, user.id).await?;
    let title = body.title.as_deref().map(|t| required_text(t, "title", 200)).transpose()?;
    let updated = sqlx::query!(
        "UPDATE albums SET title = COALESCE($3, title), release_at = COALESCE($4, release_at), updated_at = now()
         WHERE id = $1 AND artist_id = $2",
        id,
        artist_id,
        title,
        body.release_at
    )
    .execute(&state.db)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::not_found("release"));
    }
    indexing::reindex_album(&state, id).await;
    Ok(Json(load_release(&state, artist_id, id).await?))
}

#[utoipa::path(
    delete, path = "/artist/releases/{id}", tag = "artist", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 204), (status = 404, body = crate::error::ErrorBody))
)]
async fn delete_release(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    let artist_id = artist_id_of(&state, user.id).await?;
    let track_ids = sqlx::query_scalar!(
        "SELECT t.id FROM tracks t JOIN albums al ON al.id = t.album_id WHERE al.id = $1 AND al.artist_id = $2",
        id,
        artist_id
    )
    .fetch_all(&state.db)
    .await?;
    let deleted =
        sqlx::query!("DELETE FROM albums WHERE id = $1 AND artist_id = $2", id, artist_id).execute(&state.db).await?;
    if deleted.rows_affected() == 0 {
        return Err(ApiError::not_found("release"));
    }
    for track_id in &track_ids {
        state.jobs.push(Job::PurgePrefix { prefix: TrackLayout::new(*track_id).prefix() }).await?;
    }
    state.jobs.push(Job::PurgePrefix { prefix: format!("public/covers/{id}/") }).await?;
    if let Some(search) = &state.search {
        let ids: Vec<String> = track_ids.iter().map(Uuid::to_string).collect();
        if let Err(err) = search.delete(IndexName::Tracks, &ids).await {
            tracing::warn!(%err, "gagal menghapus lagu dari indeks");
        }
        if let Err(err) = search.delete(IndexName::Albums, &[id.to_string()]).await {
            tracing::warn!(%err, "gagal menghapus album dari indeks");
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StatsParams {
    /// Rentang hari ke belakang: bawaan 28, maksimal 365.
    pub days: Option<i32>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DayCount {
    /// Tanggal (WIB) dalam format `YYYY-MM-DD`.
    pub date: String,
    pub plays: i64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TrackCount {
    pub track_id: Uuid,
    pub title: String,
    pub plays: i64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CountryCount {
    /// Kode negara ISO 3166-1 alpha-2.
    pub country: String,
    pub plays: i64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtistStats {
    pub days: i32,
    pub total_plays: i64,
    pub unique_listeners: i64,
    pub total_played_ms: i64,
    /// Satu entri per hari, termasuk hari tanpa pemutaran.
    pub plays_by_day: Vec<DayCount>,
    pub top_tracks: Vec<TrackCount>,
    pub countries: Vec<CountryCount>,
}

#[utoipa::path(
    get, path = "/artist/stats", tag = "artist", security(("bearer" = [])),
    params(StatsParams), responses((status = 200, body = ArtistStats))
)]
async fn stats(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(params): ApiQuery<StatsParams>,
) -> ApiResult<Json<ArtistStats>> {
    let artist_id = artist_id_of(&state, user.id).await?;
    let days = params.days.unwrap_or(28).clamp(1, 365);
    let totals = sqlx::query!(
        r#"SELECT count(*) AS "plays!", count(DISTINCT p.user_id) AS "listeners!",
                  COALESCE(sum(p.played_ms), 0)::bigint AS "played_ms!"
           FROM plays p JOIN tracks t ON t.id = p.track_id
           WHERE t.artist_id = $1 AND p.started_at >= now() - make_interval(days => $2)"#,
        artist_id,
        days
    )
    .fetch_one(&state.db)
    .await?;
    let by_day = sqlx::query!(
        r#"SELECT (p.started_at AT TIME ZONE 'Asia/Jakarta')::date AS "day!", count(*) AS "plays!"
           FROM plays p JOIN tracks t ON t.id = p.track_id
           WHERE t.artist_id = $1 AND p.started_at >= now() - make_interval(days => $2)
           GROUP BY 1 ORDER BY 1"#,
        artist_id,
        days
    )
    .fetch_all(&state.db)
    .await?;
    let top_tracks = sqlx::query_as!(
        TrackCount,
        r#"SELECT t.id AS track_id, t.title, count(*) AS "plays!"
           FROM plays p JOIN tracks t ON t.id = p.track_id
           WHERE t.artist_id = $1 AND p.started_at >= now() - make_interval(days => $2)
           GROUP BY t.id, t.title ORDER BY 3 DESC, t.title LIMIT 10"#,
        artist_id,
        days
    )
    .fetch_all(&state.db)
    .await?;
    let countries = sqlx::query_as!(
        CountryCount,
        r#"SELECT p.country AS "country!", count(*) AS "plays!"
           FROM plays p JOIN tracks t ON t.id = p.track_id
           WHERE t.artist_id = $1 AND p.country IS NOT NULL AND p.started_at >= now() - make_interval(days => $2)
           GROUP BY 1 ORDER BY 2 DESC LIMIT 10"#,
        artist_id,
        days
    )
    .fetch_all(&state.db)
    .await?;

    let counts: HashMap<Date, i64> = by_day.into_iter().map(|r| (r.day, r.plays)).collect();
    let today = (OffsetDateTime::now_utc() + time::Duration::hours(7)).date();
    let plays_by_day = (0..days)
        .rev()
        .map(|back| {
            let date = today - time::Duration::days(i64::from(back));
            DayCount { date: date.to_string(), plays: counts.get(&date).copied().unwrap_or(0) }
        })
        .collect();

    Ok(Json(ArtistStats {
        days,
        total_plays: totals.plays,
        unique_listeners: totals.listeners,
        total_played_ms: totals.played_ms,
        plays_by_day,
        top_tracks,
        countries,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isrc_validation() {
        assert_eq!(validate_isrc(Some("id-a01-24-00001")).unwrap().as_deref(), Some("IDA012400001"));
        assert_eq!(validate_isrc(Some("  ")).unwrap(), None);
        assert!(validate_isrc(Some("12A0124000001")).is_err());
        assert!(validate_isrc(Some("IDA01240000X")).is_err());
    }
}
