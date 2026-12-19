//! Playlist milik pengguna: buat, ubah, hapus, tambah lagu, urutkan ulang.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use nada_infra::search::{IndexName, PlaylistDoc};
use serde::Deserialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::{AuthUser, MaybeAuth};
use crate::dto::{OwnerRef, PlaylistDto, PlaylistEntryDto, PlaylistSummary, TrackRow, cover_url, required_text};
use crate::error::{ApiError, ApiResult};
use crate::extract::{ApiJson, ApiPath};
use crate::state::AppState;

const MAX_ENTRIES: i64 = 10_000;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_playlists, create_playlist))
        .routes(routes!(get_playlist, update_playlist, delete_playlist))
        .routes(routes!(add_tracks))
        .routes(routes!(remove_entry))
        .routes(routes!(move_entry))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatePlaylistRequest {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub is_public: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePlaylistRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub is_public: Option<bool>,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddTracksRequest {
    pub track_ids: Vec<Uuid>,
    /// Posisi sisip (0 = paling atas). Bawaan: di akhir.
    pub position: Option<i32>,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MoveEntryRequest {
    pub from: i32,
    pub to: i32,
}

#[utoipa::path(get, path = "/playlists", tag = "playlists", security(("bearer" = [])), responses((status = 200, body = Vec<PlaylistSummary>)))]
async fn list_playlists(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Vec<PlaylistSummary>>> {
    let rows = sqlx::query!(
        r#"SELECT p.id, p.title, p.description, p.is_public, p.updated_at, u.id AS owner_id, u.name AS owner_name,
                  (SELECT count(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) AS "track_count!",
                  ARRAY(SELECT DISTINCT ON (al.id) al.cover_key FROM playlist_tracks pt
                        JOIN tracks t ON t.id = pt.track_id JOIN albums al ON al.id = t.album_id
                        WHERE pt.playlist_id = p.id AND al.cover_key IS NOT NULL
                        ORDER BY al.id LIMIT 4) AS "cover_keys!: Vec<String>"
           FROM playlists p JOIN users u ON u.id = p.owner_id
           WHERE p.owner_id = $1 ORDER BY p.updated_at DESC"#,
        user.id
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| PlaylistSummary {
                id: r.id,
                title: r.title,
                description: r.description,
                is_public: r.is_public,
                owner: OwnerRef { id: r.owner_id, name: r.owner_name },
                track_count: r.track_count,
                cover_urls: r.cover_keys.iter().filter_map(|k| cover_url(&state.storage, Some(k))).collect(),
                updated_at: r.updated_at,
            })
            .collect(),
    ))
}

#[utoipa::path(
    post, path = "/playlists", tag = "playlists", security(("bearer" = [])),
    request_body = CreatePlaylistRequest, responses((status = 201, body = PlaylistDto))
)]
async fn create_playlist(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(body): ApiJson<CreatePlaylistRequest>,
) -> ApiResult<impl IntoResponse> {
    let title = required_text(&body.title, "title", 100)?;
    let description = body.description.trim().chars().take(500).collect::<String>();
    let id = sqlx::query_scalar!(
        "INSERT INTO playlists (owner_id, title, description, is_public) VALUES ($1, $2, $3, $4) RETURNING id",
        user.id,
        title,
        description,
        body.is_public
    )
    .fetch_one(&state.db)
    .await?;
    let playlist = load_playlist(&state, id, Some(user.id)).await?;
    index_playlist(&state, &playlist).await;
    Ok((StatusCode::CREATED, Json(playlist)))
}

#[utoipa::path(
    get, path = "/playlists/{id}", tag = "playlists",
    params(("id" = Uuid, Path)),
    responses((status = 200, body = PlaylistDto), (status = 404, body = crate::error::ErrorBody))
)]
async fn get_playlist(
    State(state): State<AppState>,
    auth: MaybeAuth,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<Json<PlaylistDto>> {
    Ok(Json(load_playlist(&state, id, auth.id()).await?))
}

#[utoipa::path(
    patch, path = "/playlists/{id}", tag = "playlists", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = UpdatePlaylistRequest,
    responses((status = 200, body = PlaylistDto), (status = 404, body = crate::error::ErrorBody))
)]
async fn update_playlist(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePlaylistRequest>,
) -> ApiResult<Json<PlaylistDto>> {
    let title = body.title.as_deref().map(|t| required_text(t, "title", 100)).transpose()?;
    let description = body.description.map(|d| d.trim().chars().take(500).collect::<String>());
    let updated = sqlx::query!(
        "UPDATE playlists SET title = COALESCE($3, title), description = COALESCE($4, description),
         is_public = COALESCE($5, is_public), updated_at = now() WHERE id = $1 AND owner_id = $2",
        id,
        user.id,
        title,
        description,
        body.is_public
    )
    .execute(&state.db)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::not_found("playlist"));
    }
    let playlist = load_playlist(&state, id, Some(user.id)).await?;
    index_playlist(&state, &playlist).await;
    Ok(Json(playlist))
}

#[utoipa::path(
    delete, path = "/playlists/{id}", tag = "playlists", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 204), (status = 404, body = crate::error::ErrorBody))
)]
async fn delete_playlist(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    let deleted =
        sqlx::query!("DELETE FROM playlists WHERE id = $1 AND owner_id = $2", id, user.id).execute(&state.db).await?;
    if deleted.rows_affected() == 0 {
        return Err(ApiError::not_found("playlist"));
    }
    if let Some(search) = &state.search
        && let Err(err) = search.delete(IndexName::Playlists, &[id.to_string()]).await
    {
        tracing::warn!(%err, "gagal menghapus playlist dari indeks");
    }
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/playlists/{id}/tracks", tag = "playlists", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = AddTracksRequest,
    responses((status = 200, body = PlaylistDto), (status = 404, body = crate::error::ErrorBody))
)]
async fn add_tracks(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<AddTracksRequest>,
) -> ApiResult<Json<PlaylistDto>> {
    if body.track_ids.is_empty() || body.track_ids.len() > 500 {
        return Err(ApiError::bad_request("invalid_input", "trackIds must contain 1-500 items"));
    }
    let mut tx = state.db.begin().await?;
    lock_owned_playlist(&mut tx, id, user.id).await?;
    let count = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM playlist_tracks WHERE playlist_id = $1"#, id)
        .fetch_one(&mut *tx)
        .await?;
    if count + body.track_ids.len() as i64 > MAX_ENTRIES {
        return Err(ApiError::bad_request("playlist_full", format!("a playlist holds at most {MAX_ENTRIES} tracks")));
    }
    let playable = sqlx::query_scalar!(
        r#"SELECT count(DISTINCT t.id) AS "n!" FROM tracks t JOIN albums al ON al.id = t.album_id
           WHERE t.id = ANY($1) AND t.status = 'live' AND al.release_at <= now()"#,
        &body.track_ids
    )
    .fetch_one(&mut *tx)
    .await?;
    let distinct = body.track_ids.iter().collect::<std::collections::HashSet<_>>().len() as i64;
    if playable != distinct {
        return Err(ApiError::not_found("track"));
    }

    let position = body.position.map_or(count as i32, |p| p.clamp(0, count as i32));
    let added = body.track_ids.len() as i32;
    sqlx::query!(
        "UPDATE playlist_tracks SET position = position + $3 WHERE playlist_id = $1 AND position >= $2",
        id,
        position,
        added
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO playlist_tracks (playlist_id, track_id, position)
         SELECT $1, track_id, $3 + ord::int - 1 FROM unnest($2::uuid[]) WITH ORDINALITY AS u(track_id, ord)",
        id,
        &body.track_ids,
        position
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("UPDATE playlists SET updated_at = now() WHERE id = $1", id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(load_playlist(&state, id, Some(user.id)).await?))
}

#[utoipa::path(
    delete, path = "/playlists/{id}/tracks/{entry_id}", tag = "playlists", security(("bearer" = [])),
    params(("id" = Uuid, Path), ("entry_id" = Uuid, Path)),
    responses((status = 200, body = PlaylistDto), (status = 404, body = crate::error::ErrorBody))
)]
async fn remove_entry(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath((id, entry_id)): ApiPath<(Uuid, Uuid)>,
) -> ApiResult<Json<PlaylistDto>> {
    let mut tx = state.db.begin().await?;
    lock_owned_playlist(&mut tx, id, user.id).await?;
    let position = sqlx::query_scalar!(
        "DELETE FROM playlist_tracks WHERE id = $1 AND playlist_id = $2 RETURNING position",
        entry_id,
        id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("entry"))?;
    sqlx::query!(
        "UPDATE playlist_tracks SET position = position - 1 WHERE playlist_id = $1 AND position > $2",
        id,
        position
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("UPDATE playlists SET updated_at = now() WHERE id = $1", id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(load_playlist(&state, id, Some(user.id)).await?))
}

#[utoipa::path(
    post, path = "/playlists/{id}/tracks/move", tag = "playlists", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = MoveEntryRequest,
    responses((status = 200, body = PlaylistDto), (status = 400, body = crate::error::ErrorBody))
)]
async fn move_entry(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<MoveEntryRequest>,
) -> ApiResult<Json<PlaylistDto>> {
    let mut tx = state.db.begin().await?;
    lock_owned_playlist(&mut tx, id, user.id).await?;
    let count = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM playlist_tracks WHERE playlist_id = $1"#, id)
        .fetch_one(&mut *tx)
        .await? as i32;
    let positions: Vec<i32> =
        sqlx::query_scalar!("SELECT position FROM playlist_tracks WHERE playlist_id = $1 ORDER BY position", id)
            .fetch_all(&mut *tx)
            .await?;
    if body.from < 0 || body.to < 0 || body.from >= count || body.to >= count {
        return Err(ApiError::bad_request("invalid_position", "position out of range"));
    }
    // Rapatkan posisi dulu bila ada celah (misalnya setelah lagu dihapus dari katalog).
    if positions.iter().enumerate().any(|(i, p)| *p != i as i32) {
        sqlx::query!(
            "UPDATE playlist_tracks pt SET position = r.rn - 1
             FROM (SELECT id, row_number() OVER (ORDER BY position) AS rn FROM playlist_tracks WHERE playlist_id = $1) r
             WHERE pt.id = r.id",
            id
        )
        .execute(&mut *tx)
        .await?;
    }
    if body.from != body.to {
        sqlx::query!(
            "UPDATE playlist_tracks SET position = CASE
                WHEN position = $2 THEN $3
                WHEN $2 < $3 AND position > $2 AND position <= $3 THEN position - 1
                WHEN $2 > $3 AND position >= $3 AND position < $2 THEN position + 1
                ELSE position END
             WHERE playlist_id = $1",
            id,
            body.from,
            body.to
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!("UPDATE playlists SET updated_at = now() WHERE id = $1", id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Json(load_playlist(&state, id, Some(user.id)).await?))
}

async fn lock_owned_playlist(tx: &mut sqlx::PgConnection, id: Uuid, user_id: Uuid) -> ApiResult<()> {
    sqlx::query_scalar!("SELECT id FROM playlists WHERE id = $1 AND owner_id = $2 FOR UPDATE", id, user_id)
        .fetch_optional(tx)
        .await?
        .ok_or_else(|| ApiError::not_found("playlist"))?;
    Ok(())
}

/// Playlist privat hanya terlihat oleh pemiliknya (selain itu 404, bukan 403, agar keberadaannya
/// tidak bocor).
pub async fn load_playlist(state: &AppState, id: Uuid, viewer: Option<Uuid>) -> ApiResult<PlaylistDto> {
    let head = sqlx::query!(
        r#"SELECT p.id, p.title, p.description, p.is_public, p.updated_at, p.owner_id, u.name AS owner_name
           FROM playlists p JOIN users u ON u.id = p.owner_id WHERE p.id = $1"#,
        id
    )
    .fetch_optional(&state.db)
    .await?
    .filter(|p| p.is_public || Some(p.owner_id) == viewer)
    .ok_or_else(|| ApiError::not_found("playlist"))?;

    struct EntryRow {
        entry_id: Uuid,
        position: i32,
        added_at: time::OffsetDateTime,
        track: TrackRow,
    }
    let rows = sqlx::query!(
        r#"SELECT pt.id AS entry_id, pt.position, pt.added_at,
                  t.id, t.title, t.duration_ms, t.explicit, t.track_number,
                  ar.id AS artist_id, ar.name AS artist_name, al.id AS album_id, al.title AS album_title, al.cover_key,
                  EXISTS (SELECT 1 FROM likes l WHERE l.user_id = $2 AND l.track_id = t.id) AS "liked!"
           FROM playlist_tracks pt
           JOIN tracks t ON t.id = pt.track_id
           JOIN albums al ON al.id = t.album_id
           JOIN artists ar ON ar.id = t.artist_id
           WHERE pt.playlist_id = $1 AND t.status = 'live' AND al.release_at <= now()
           ORDER BY pt.position"#,
        id,
        viewer
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|r| EntryRow {
        entry_id: r.entry_id,
        position: r.position,
        added_at: r.added_at,
        track: TrackRow {
            id: r.id,
            title: r.title,
            duration_ms: r.duration_ms,
            explicit: r.explicit,
            track_number: r.track_number,
            artist_id: r.artist_id,
            artist_name: r.artist_name,
            album_id: r.album_id,
            album_title: r.album_title,
            cover_key: r.cover_key,
            liked: r.liked,
        },
    })
    .collect::<Vec<_>>();

    let mut covers: Vec<String> = Vec::new();
    for row in &rows {
        if let Some(url) = cover_url(&state.storage, row.track.cover_key.as_deref())
            && !covers.contains(&url)
        {
            covers.push(url);
        }
        if covers.len() == 4 {
            break;
        }
    }
    let entries: Vec<PlaylistEntryDto> = rows
        .into_iter()
        .map(|r| PlaylistEntryDto {
            entry_id: r.entry_id,
            position: r.position,
            added_at: r.added_at,
            track: r.track.into_dto(&state.storage),
        })
        .collect();
    Ok(PlaylistDto {
        summary: PlaylistSummary {
            id: head.id,
            title: head.title,
            description: head.description,
            is_public: head.is_public,
            owner: OwnerRef { id: head.owner_id, name: head.owner_name },
            track_count: entries.len() as i64,
            cover_urls: covers,
            updated_at: head.updated_at,
        },
        entries,
    })
}

/// Playlist publik dicari lewat Meilisearch; yang privat dihapus dari indeks.
async fn index_playlist(state: &AppState, playlist: &PlaylistDto) {
    let Some(search) = &state.search else { return };
    let s = &playlist.summary;
    let result = if s.is_public {
        let doc = PlaylistDoc {
            id: s.id.to_string(),
            title: s.title.clone(),
            owner_name: s.owner.name.clone(),
            cover_url: s.cover_urls.first().cloned(),
        };
        search.upsert(IndexName::Playlists, &[doc]).await
    } else {
        search.delete(IndexName::Playlists, &[s.id.to_string()]).await
    };
    if let Err(err) = result {
        tracing::warn!(%err, playlist = %s.id, "gagal memperbarui indeks playlist");
    }
}
