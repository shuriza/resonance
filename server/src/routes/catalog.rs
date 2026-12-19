//! Katalog publik: lagu, album, artis, rilis baru, dan pencatatan pemutaran.
//! Lagu tampil untuk pendengar hanya bila statusnya `live` dan tanggal rilis albumnya sudah lewat;
//! album tampil bila punya minimal satu lagu seperti itu.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use serde::Deserialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::{AuthUser, MaybeAuth};
use crate::dto::{
    AlbumDto, AlbumSummary, ArtistDto, ArtistRef, ArtistSummary, TrackDto, TrackRow, cover_url, tracks_to_dto,
};
use crate::error::{ApiError, ApiResult};
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_track))
        .routes(routes!(record_play))
        .routes(routes!(get_album))
        .routes(routes!(get_artist))
        .routes(routes!(new_releases))
}

#[utoipa::path(
    get, path = "/tracks/{id}", tag = "catalog",
    params(("id" = Uuid, Path)),
    responses((status = 200, body = TrackDto), (status = 404, body = crate::error::ErrorBody))
)]
async fn get_track(
    State(state): State<AppState>,
    auth: MaybeAuth,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<Json<TrackDto>> {
    let row = sqlx::query_as!(
        TrackRow,
        r#"SELECT t.id, t.title, t.duration_ms, t.explicit, t.track_number,
                  ar.id AS artist_id, ar.name AS artist_name, al.id AS album_id, al.title AS album_title, al.cover_key,
                  EXISTS (SELECT 1 FROM likes l WHERE l.user_id = $2 AND l.track_id = t.id) AS "liked!"
           FROM tracks t JOIN albums al ON al.id = t.album_id JOIN artists ar ON ar.id = t.artist_id
           WHERE t.id = $1 AND t.status = 'live' AND al.release_at <= now()"#,
        id,
        auth.id()
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::not_found("track"))?;
    Ok(Json(row.into_dto(&state.storage)))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlayRequest {
    /// Lama lagu benar-benar diputar, dalam milidetik.
    pub played_ms: i64,
    /// `web`, `windows`, `macos`, `linux`, `android`, atau `ios`.
    pub platform: String,
    /// Waktu mulai putar. Bawaan: sekarang dikurangi `playedMs`.
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
}

#[utoipa::path(
    post, path = "/tracks/{id}/plays", tag = "catalog", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = PlayRequest,
    responses((status = 204), (status = 404, body = crate::error::ErrorBody))
)]
async fn record_play(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<PlayRequest>,
) -> ApiResult<StatusCode> {
    if nada_core::sync::Platform::parse(&body.platform).is_none() {
        return Err(ApiError::bad_request("invalid_input", "unknown platform"));
    }
    // Batasi ke durasi wajar agar klien yang salah hitung tidak merusak statistik.
    let played_ms = body.played_ms.clamp(0, 3 * 60 * 60 * 1000) as i32;
    let now = OffsetDateTime::now_utc();
    let started_at = body
        .started_at
        .filter(|t| *t <= now && *t > now - time::Duration::days(7))
        .unwrap_or(now - time::Duration::milliseconds(played_ms.into()));
    // Lokasi kasar dari header CDN (Cloudflare menambahkan CF-IPCountry), tidak pernah dari IP mentah.
    let country = (state.config.http.trusted_proxies > 0)
        .then(|| headers.get("cf-ipcountry").and_then(|v| v.to_str().ok()))
        .flatten()
        .filter(|c| c.len() == 2 && c.chars().all(|ch| ch.is_ascii_alphabetic()) && *c != "XX" && *c != "T1")
        .map(|c| c.to_ascii_uppercase());

    let inserted = sqlx::query!(
        "INSERT INTO plays (user_id, track_id, platform, country, started_at, played_ms)
         SELECT $1, t.id, $3, $4, $5, $6 FROM tracks t JOIN albums al ON al.id = t.album_id
         WHERE t.id = $2 AND t.status = 'live' AND al.release_at <= now()",
        user.id,
        id,
        body.platform,
        country,
        started_at,
        played_ms
    )
    .execute(&state.db)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(ApiError::not_found("track"));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/albums/{id}", tag = "catalog",
    params(("id" = Uuid, Path)),
    responses((status = 200, body = AlbumDto), (status = 404, body = crate::error::ErrorBody))
)]
async fn get_album(
    State(state): State<AppState>,
    auth: MaybeAuth,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<Json<AlbumDto>> {
    let album = sqlx::query!(
        r#"SELECT al.id, al.title, al.album_type, al.release_at, al.cover_key, ar.id AS artist_id, ar.name AS artist_name,
                  EXISTS (SELECT 1 FROM saved_albums s WHERE s.user_id = $2 AND s.album_id = al.id) AS "saved!"
           FROM albums al JOIN artists ar ON ar.id = al.artist_id
           WHERE al.id = $1 AND al.release_at <= now()
             AND EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = al.id AND t.status = 'live')"#,
        id,
        auth.id()
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::not_found("album"))?;
    let tracks = sqlx::query_as!(
        TrackRow,
        r#"SELECT t.id, t.title, t.duration_ms, t.explicit, t.track_number,
                  ar.id AS artist_id, ar.name AS artist_name, al.id AS album_id, al.title AS album_title, al.cover_key,
                  EXISTS (SELECT 1 FROM likes l WHERE l.user_id = $2 AND l.track_id = t.id) AS "liked!"
           FROM tracks t JOIN albums al ON al.id = t.album_id JOIN artists ar ON ar.id = t.artist_id
           WHERE t.album_id = $1 AND t.status = 'live'
           ORDER BY t.track_number"#,
        id,
        auth.id()
    )
    .fetch_all(&state.db)
    .await?;
    let duration_ms = tracks.iter().map(|t| i64::from(t.duration_ms.unwrap_or(0))).sum();
    Ok(Json(AlbumDto {
        summary: AlbumSummary {
            id: album.id,
            title: album.title,
            album_type: album.album_type,
            release_at: album.release_at,
            cover_url: cover_url(&state.storage, album.cover_key.as_deref()),
            artist: ArtistRef { id: album.artist_id, name: album.artist_name },
        },
        tracks: tracks_to_dto(tracks, &state.storage),
        duration_ms,
        saved: album.saved,
    }))
}

#[utoipa::path(
    get, path = "/artists/{id}", tag = "catalog",
    params(("id" = Uuid, Path)),
    responses((status = 200, body = ArtistDto), (status = 404, body = crate::error::ErrorBody))
)]
async fn get_artist(
    State(state): State<AppState>,
    auth: MaybeAuth,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<Json<ArtistDto>> {
    let artist = sqlx::query!("SELECT id, name, bio, avatar_key, verified FROM artists WHERE id = $1", id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("artist"))?;
    let albums = sqlx::query!(
        "SELECT id, title, album_type, release_at, cover_key FROM albums
         WHERE artist_id = $1 AND release_at <= now()
           AND EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = albums.id AND t.status = 'live')
         ORDER BY release_at DESC",
        id
    )
    .fetch_all(&state.db)
    .await?;
    // Lagu populer: jumlah putar 28 hari terakhir, lalu yang terbaru.
    let top = sqlx::query_as!(
        TrackRow,
        r#"SELECT t.id, t.title, t.duration_ms, t.explicit, t.track_number,
                  ar.id AS artist_id, ar.name AS artist_name, al.id AS album_id, al.title AS album_title, al.cover_key,
                  EXISTS (SELECT 1 FROM likes l WHERE l.user_id = $2 AND l.track_id = t.id) AS "liked!"
           FROM tracks t JOIN albums al ON al.id = t.album_id JOIN artists ar ON ar.id = t.artist_id
           LEFT JOIN LATERAL (SELECT count(*) AS n FROM plays p WHERE p.track_id = t.id
                              AND p.started_at > now() - interval '28 days') pc ON true
           WHERE t.artist_id = $1 AND t.status = 'live' AND al.release_at <= now()
           ORDER BY pc.n DESC NULLS LAST, al.release_at DESC, t.track_number
           LIMIT 10"#,
        id,
        auth.id()
    )
    .fetch_all(&state.db)
    .await?;
    let artist_ref = ArtistRef { id: artist.id, name: artist.name.clone() };
    Ok(Json(ArtistDto {
        summary: ArtistSummary {
            id: artist.id,
            name: artist.name,
            avatar_url: cover_url(&state.storage, artist.avatar_key.as_deref()),
            verified: artist.verified,
        },
        bio: artist.bio,
        albums: albums
            .into_iter()
            .map(|a| AlbumSummary {
                id: a.id,
                title: a.title,
                album_type: a.album_type,
                release_at: a.release_at,
                cover_url: cover_url(&state.storage, a.cover_key.as_deref()),
                artist: artist_ref.clone(),
            })
            .collect(),
        top_tracks: tracks_to_dto(top, &state.storage),
    }))
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LimitParams {
    /// Bawaan 20, maksimal 50.
    pub limit: Option<i64>,
}

#[utoipa::path(
    get, path = "/browse/new-releases", tag = "catalog",
    params(LimitParams),
    responses((status = 200, body = Vec<AlbumSummary>))
)]
async fn new_releases(
    State(state): State<AppState>,
    ApiQuery(params): ApiQuery<LimitParams>,
) -> ApiResult<Json<Vec<AlbumSummary>>> {
    let limit = params.limit.unwrap_or(20).clamp(1, 50);
    let rows = sqlx::query!(
        r#"SELECT al.id, al.title, al.album_type, al.release_at, al.cover_key, ar.id AS artist_id, ar.name AS artist_name
           FROM albums al JOIN artists ar ON ar.id = al.artist_id
           WHERE al.release_at <= now()
             AND EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = al.id AND t.status = 'live')
           ORDER BY al.release_at DESC LIMIT $1"#,
        limit
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| AlbumSummary {
                id: r.id,
                title: r.title,
                album_type: r.album_type,
                release_at: r.release_at,
                cover_url: cover_url(&state.storage, r.cover_key.as_deref()),
                artist: ArtistRef { id: r.artist_id, name: r.artist_name },
            })
            .collect(),
    ))
}
