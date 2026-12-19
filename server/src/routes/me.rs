//! Data milik pengguna: profil, suka, album tersimpan, riwayat, perangkat, serta ekspor dan
//! penghapusan akun (hak subjek data menurut UU PDP).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use nada_infra::jobs::Job;
use nada_infra::media::TrackLayout;
use nada_infra::search::IndexName;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::{AuthUser, password};
use crate::dto::{
    AlbumSummary, ArtistRef, Page, PageParams, TrackDto, TrackRow, UserDto, cover_url, required_text, tracks_to_dto,
};
use crate::error::{ApiError, ApiResult};
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::routes::auth::load_user;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_me, update_me, delete_me))
        .routes(routes!(export_me))
        .routes(routes!(list_likes))
        .routes(routes!(like_track, unlike_track))
        .routes(routes!(list_saved_albums))
        .routes(routes!(save_album, unsave_album))
        .routes(routes!(recently_played))
        .routes(routes!(list_devices))
        .routes(routes!(register_device))
}

#[utoipa::path(get, path = "/me", tag = "me", security(("bearer" = [])), responses((status = 200, body = UserDto)))]
async fn get_me(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<UserDto>> {
    Ok(Json(load_user(&state, user.id).await?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMeRequest {
    pub name: Option<String>,
    pub locale: Option<String>,
}

#[utoipa::path(patch, path = "/me", tag = "me", security(("bearer" = [])), request_body = UpdateMeRequest, responses((status = 200, body = UserDto)))]
async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(body): ApiJson<UpdateMeRequest>,
) -> ApiResult<Json<UserDto>> {
    let name = body.name.as_deref().map(|n| required_text(n, "name", 100)).transpose()?;
    let locale = match body.locale.as_deref() {
        None => None,
        Some(l @ ("id" | "en")) => Some(l.to_string()),
        Some(_) => return Err(ApiError::bad_request("invalid_input", "locale must be id or en")),
    };
    sqlx::query!(
        "UPDATE users SET name = COALESCE($2, name), locale = COALESCE($3, locale), updated_at = now() WHERE id = $1",
        user.id,
        name,
        locale
    )
    .execute(&state.db)
    .await?;
    Ok(Json(load_user(&state, user.id).await?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeleteMeRequest {
    /// Wajib untuk akun yang punya password.
    pub password: Option<String>,
}

#[utoipa::path(
    delete, path = "/me", tag = "me", security(("bearer" = [])),
    request_body = DeleteMeRequest,
    responses(
        (status = 204, description = "Akun dan seluruh datanya dihapus"),
        (status = 403, description = "Password salah", body = crate::error::ErrorBody),
    )
)]
async fn delete_me(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(body): ApiJson<DeleteMeRequest>,
) -> ApiResult<StatusCode> {
    let stored = sqlx::query_scalar!("SELECT password_hash FROM users WHERE id = $1", user.id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("user"))?;
    if let Some(hash) = stored {
        let given = body.password.unwrap_or_default();
        if !password::verify(given, hash).await? {
            return Err(ApiError::forbidden("password is incorrect"));
        }
    }

    // Kumpulkan berkas yang perlu dibersihkan sebelum baris-barisnya hilang karena cascade.
    let track_ids = sqlx::query_scalar!(
        "SELECT t.id FROM tracks t JOIN artists a ON a.id = t.artist_id WHERE a.user_id = $1",
        user.id
    )
    .fetch_all(&state.db)
    .await?;
    let artist_id =
        sqlx::query_scalar!("SELECT id FROM artists WHERE user_id = $1", user.id).fetch_optional(&state.db).await?;
    let album_ids = sqlx::query_scalar!(
        "SELECT al.id FROM albums al JOIN artists a ON a.id = al.artist_id WHERE a.user_id = $1",
        user.id
    )
    .fetch_all(&state.db)
    .await?;
    let playlist_ids =
        sqlx::query_scalar!("SELECT id FROM playlists WHERE owner_id = $1", user.id).fetch_all(&state.db).await?;

    sqlx::query!("DELETE FROM users WHERE id = $1", user.id).execute(&state.db).await?;

    for id in &track_ids {
        state.jobs.push(Job::PurgePrefix { prefix: TrackLayout::new(*id).prefix() }).await?;
    }
    state.jobs.push(Job::PurgePrefix { prefix: format!("uploads/{}/", user.id) }).await?;
    if let Some(artist_id) = artist_id {
        state.jobs.push(Job::PurgePrefix { prefix: format!("public/artists/{artist_id}/") }).await?;
    }
    for id in &album_ids {
        state.jobs.push(Job::PurgePrefix { prefix: format!("public/covers/{id}/") }).await?;
    }
    if let Some(search) = &state.search {
        let to_strings = |ids: &[Uuid]| ids.iter().map(Uuid::to_string).collect::<Vec<_>>();
        let results = [
            search.delete(IndexName::Tracks, &to_strings(&track_ids)).await,
            search.delete(IndexName::Albums, &to_strings(&album_ids)).await,
            search.delete(IndexName::Playlists, &to_strings(&playlist_ids)).await,
            search.delete(IndexName::Artists, &artist_id.map(|a| vec![a.to_string()]).unwrap_or_default()).await,
        ];
        for err in results.into_iter().filter_map(Result::err) {
            tracing::warn!(%err, "gagal menghapus dokumen pencarian akun yang dihapus");
        }
    }
    tracing::info!(user_id = %user.id, tracks = track_ids.len(), "akun dihapus atas permintaan pengguna");
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DataExport {
    #[serde(with = "time::serde::rfc3339")]
    pub exported_at: OffsetDateTime,
    pub profile: UserDto,
    pub playlists: Vec<serde_json::Value>,
    pub likes: Vec<serde_json::Value>,
    pub saved_albums: Vec<serde_json::Value>,
    pub plays: Vec<serde_json::Value>,
    pub devices: Vec<serde_json::Value>,
    pub artist: Option<serde_json::Value>,
}

#[utoipa::path(
    get, path = "/me/export", tag = "me", security(("bearer" = [])),
    responses((status = 200, description = "Seluruh data pribadi pengguna dalam JSON", body = DataExport))
)]
async fn export_me(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<(axum::http::HeaderMap, Json<DataExport>)> {
    let profile = load_user(&state, user.id).await?;
    let playlists = sqlx::query!(
        r#"SELECT p.id, p.title, p.description, p.is_public, p.created_at,
                  COALESCE(array_agg(pt.track_id ORDER BY pt.position) FILTER (WHERE pt.track_id IS NOT NULL), '{}') AS "track_ids!"
           FROM playlists p LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id
           WHERE p.owner_id = $1 GROUP BY p.id ORDER BY p.created_at"#,
        user.id
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|p| {
        serde_json::json!({
            "id": p.id, "title": p.title, "description": p.description, "isPublic": p.is_public,
            "createdAt": rfc3339(p.created_at), "trackIds": p.track_ids,
        })
    })
    .collect();
    let likes = sqlx::query!(
        "SELECT l.track_id, t.title, l.created_at FROM likes l JOIN tracks t ON t.id = l.track_id WHERE l.user_id = $1 ORDER BY l.created_at",
        user.id
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|l| serde_json::json!({ "trackId": l.track_id, "title": l.title, "likedAt": rfc3339(l.created_at) }))
    .collect();
    let saved_albums = sqlx::query!(
        "SELECT s.album_id, a.title, s.created_at FROM saved_albums s JOIN albums a ON a.id = s.album_id WHERE s.user_id = $1 ORDER BY s.created_at",
        user.id
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|s| serde_json::json!({ "albumId": s.album_id, "title": s.title, "savedAt": rfc3339(s.created_at) }))
    .collect();
    let plays = sqlx::query!(
        "SELECT track_id, platform, country, started_at, played_ms FROM plays WHERE user_id = $1 ORDER BY started_at",
        user.id
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|p| {
        serde_json::json!({
            "trackId": p.track_id, "platform": p.platform, "country": p.country,
            "startedAt": rfc3339(p.started_at), "playedMs": p.played_ms,
        })
    })
    .collect();
    let devices = sqlx::query!("SELECT id, platform, name, last_seen FROM devices WHERE user_id = $1", user.id)
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .map(|d| serde_json::json!({ "id": d.id, "platform": d.platform, "name": d.name, "lastSeen": rfc3339(d.last_seen) }))
        .collect();
    let artist = sqlx::query!("SELECT id, name, bio, verified, created_at FROM artists WHERE user_id = $1", user.id)
        .fetch_optional(&state.db)
        .await?
        .map(|a| {
            serde_json::json!({
                "id": a.id, "name": a.name, "bio": a.bio, "verified": a.verified, "createdAt": rfc3339(a.created_at),
            })
        });

    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_DISPOSITION,
        axum::http::HeaderValue::from_static("attachment; filename=\"nada-data.json\""),
    );
    Ok((
        headers,
        Json(DataExport {
            exported_at: OffsetDateTime::now_utc(),
            profile,
            playlists,
            likes,
            saved_albums,
            plays,
            devices,
            artist,
        }),
    ))
}

fn rfc3339(t: OffsetDateTime) -> String {
    t.format(&time::format_description::well_known::Rfc3339).unwrap_or_default()
}

#[utoipa::path(
    get, path = "/me/likes", tag = "me", security(("bearer" = [])),
    params(PageParams), responses((status = 200, body = Page<TrackDto>))
)]
async fn list_likes(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(page): ApiQuery<PageParams>,
) -> ApiResult<Json<Page<TrackDto>>> {
    let rows = sqlx::query_as!(
        TrackRow,
        r#"SELECT t.id, t.title, t.duration_ms, t.explicit, t.track_number,
                  ar.id AS artist_id, ar.name AS artist_name, al.id AS album_id, al.title AS album_title,
                  al.cover_key, true AS "liked!"
           FROM likes l
           JOIN tracks t ON t.id = l.track_id
           JOIN albums al ON al.id = t.album_id
           JOIN artists ar ON ar.id = t.artist_id
           WHERE l.user_id = $1 AND t.status = 'live' AND al.release_at <= now()
           ORDER BY l.created_at DESC LIMIT $2 OFFSET $3"#,
        user.id,
        page.limit(),
        page.offset()
    )
    .fetch_all(&state.db)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM likes l JOIN tracks t ON t.id = l.track_id JOIN albums al ON al.id = t.album_id
           WHERE l.user_id = $1 AND t.status = 'live' AND al.release_at <= now()"#,
        user.id
    )
    .fetch_one(&state.db)
    .await?;
    Ok(Json(Page { items: tracks_to_dto(rows, &state.storage), total, limit: page.limit(), offset: page.offset() }))
}

#[utoipa::path(put, path = "/me/likes/{track_id}", tag = "me", security(("bearer" = [])), params(("track_id" = Uuid, Path)), responses((status = 204), (status = 404, body = crate::error::ErrorBody)))]
async fn like_track(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(track_id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    let inserted = sqlx::query!(
        "INSERT INTO likes (user_id, track_id)
         SELECT $1, t.id FROM tracks t JOIN albums al ON al.id = t.album_id
         WHERE t.id = $2 AND t.status = 'live' AND al.release_at <= now()
         ON CONFLICT DO NOTHING",
        user.id,
        track_id
    )
    .execute(&state.db)
    .await?;
    if inserted.rows_affected() == 0 {
        let exists = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM likes WHERE user_id = $1 AND track_id = $2) AS "e!""#,
            user.id,
            track_id
        )
        .fetch_one(&state.db)
        .await?;
        if !exists {
            return Err(ApiError::not_found("track"));
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/me/likes/{track_id}", tag = "me", security(("bearer" = [])), params(("track_id" = Uuid, Path)), responses((status = 204)))]
async fn unlike_track(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(track_id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    sqlx::query!("DELETE FROM likes WHERE user_id = $1 AND track_id = $2", user.id, track_id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/me/albums", tag = "me", security(("bearer" = [])), params(PageParams), responses((status = 200, body = Page<AlbumSummary>)))]
async fn list_saved_albums(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(page): ApiQuery<PageParams>,
) -> ApiResult<Json<Page<AlbumSummary>>> {
    let rows = sqlx::query!(
        r#"SELECT al.id, al.title, al.album_type, al.release_at, al.cover_key, ar.id AS artist_id, ar.name AS artist_name
           FROM saved_albums s JOIN albums al ON al.id = s.album_id JOIN artists ar ON ar.id = al.artist_id
           WHERE s.user_id = $1 AND al.release_at <= now()
             AND EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = al.id AND t.status = 'live')
           ORDER BY s.created_at DESC LIMIT $2 OFFSET $3"#,
        user.id,
        page.limit(),
        page.offset()
    )
    .fetch_all(&state.db)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM saved_albums s JOIN albums al ON al.id = s.album_id
           WHERE s.user_id = $1 AND al.release_at <= now()
             AND EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = al.id AND t.status = 'live')"#,
        user.id
    )
    .fetch_one(&state.db)
    .await?;
    let items = rows
        .into_iter()
        .map(|r| AlbumSummary {
            id: r.id,
            title: r.title,
            album_type: r.album_type,
            release_at: r.release_at,
            cover_url: cover_url(&state.storage, r.cover_key.as_deref()),
            artist: ArtistRef { id: r.artist_id, name: r.artist_name },
        })
        .collect();
    Ok(Json(Page { items, total, limit: page.limit(), offset: page.offset() }))
}

#[utoipa::path(put, path = "/me/albums/{album_id}", tag = "me", security(("bearer" = [])), params(("album_id" = Uuid, Path)), responses((status = 204), (status = 404, body = crate::error::ErrorBody)))]
async fn save_album(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(album_id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    let visible = sqlx::query_scalar!(
        r#"SELECT EXISTS (
             SELECT 1 FROM albums al JOIN tracks t ON t.album_id = al.id
             WHERE al.id = $1 AND al.release_at <= now() AND t.status = 'live'
           ) AS "e!""#,
        album_id
    )
    .fetch_one(&state.db)
    .await?;
    if !visible {
        return Err(ApiError::not_found("album"));
    }
    sqlx::query!(
        "INSERT INTO saved_albums (user_id, album_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        user.id,
        album_id
    )
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/me/albums/{album_id}", tag = "me", security(("bearer" = [])), params(("album_id" = Uuid, Path)), responses((status = 204)))]
async fn unsave_album(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(album_id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    sqlx::query!("DELETE FROM saved_albums WHERE user_id = $1 AND album_id = $2", user.id, album_id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/me/recent", tag = "me", security(("bearer" = [])), responses((status = 200, body = Vec<TrackDto>)))]
async fn recently_played(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Vec<TrackDto>>> {
    let rows = sqlx::query_as!(
        TrackRow,
        r#"SELECT t.id, t.title, t.duration_ms, t.explicit, t.track_number,
                  ar.id AS artist_id, ar.name AS artist_name, al.id AS album_id, al.title AS album_title, al.cover_key,
                  EXISTS (SELECT 1 FROM likes l WHERE l.user_id = $1 AND l.track_id = t.id) AS "liked!"
           FROM (SELECT track_id, max(started_at) AS last_played FROM plays WHERE user_id = $1
                 GROUP BY track_id ORDER BY last_played DESC LIMIT 30) recent
           JOIN tracks t ON t.id = recent.track_id
           JOIN albums al ON al.id = t.album_id
           JOIN artists ar ON ar.id = t.artist_id
           WHERE t.status = 'live' AND al.release_at <= now()
           ORDER BY recent.last_played DESC"#,
        user.id
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(tracks_to_dto(rows, &state.storage)))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDto {
    pub id: Uuid,
    pub platform: String,
    pub name: String,
    #[serde(with = "time::serde::rfc3339")]
    pub last_seen: OffsetDateTime,
}

#[utoipa::path(get, path = "/me/devices", tag = "me", security(("bearer" = [])), responses((status = 200, body = Vec<DeviceDto>)))]
async fn list_devices(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Vec<DeviceDto>>> {
    let devices = sqlx::query_as!(
        DeviceDto,
        "SELECT id, platform, name, last_seen FROM devices WHERE user_id = $1 ORDER BY last_seen DESC",
        user.id
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(devices))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RegisterDeviceRequest {
    /// `web`, `windows`, `macos`, `linux`, `android`, atau `ios`.
    pub platform: String,
    pub name: String,
    pub push_token: Option<String>,
}

#[utoipa::path(
    put, path = "/me/devices/{device_id}", tag = "me", security(("bearer" = [])),
    params(("device_id" = Uuid, Path, description = "UUID yang dibuat klien sekali per instalasi")),
    request_body = RegisterDeviceRequest, responses((status = 204))
)]
async fn register_device(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(device_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RegisterDeviceRequest>,
) -> ApiResult<StatusCode> {
    if nada_core::sync::Platform::parse(&body.platform).is_none() {
        return Err(ApiError::bad_request("invalid_input", "unknown platform"));
    }
    let name = required_text(&body.name, "name", 100)?;
    sqlx::query!(
        "INSERT INTO devices (id, user_id, platform, name, push_token) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (user_id, id) DO UPDATE SET platform = excluded.platform, name = excluded.name,
         push_token = excluded.push_token, last_seen = now()",
        device_id,
        user.id,
        body.platform,
        name,
        body.push_token
    )
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
