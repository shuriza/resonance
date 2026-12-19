//! Pencarian lagu, artis, album, dan playlist. Meilisearch (bila dikonfigurasi) hanya menentukan
//! urutan relevansi; datanya selalu diambil ulang dari database supaya status suka akurat dan lagu
//! yang diturunkan tidak muncul walau indeks belum diperbarui. Tanpa Meilisearch, server memakai
//! kemiripan trigram Postgres (`pg_trgm`) yang juga toleran salah ketik.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::MaybeAuth;
use crate::dto::{AlbumSummary, ArtistRef, ArtistSummary, OwnerRef, PlaylistSummary, TrackDto, TrackRow, cover_url};
use crate::error::{ApiError, ApiResult};
use crate::extract::ApiQuery;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(search))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SearchParams {
    pub q: String,
    /// Per jenis hasil. Bawaan 10, maksimal 30.
    pub limit: Option<i64>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub tracks: Vec<TrackDto>,
    pub artists: Vec<ArtistSummary>,
    pub albums: Vec<AlbumSummary>,
    pub playlists: Vec<PlaylistSummary>,
    /// `meilisearch` atau `postgres`.
    pub engine: String,
}

struct Ranked {
    tracks: Vec<Uuid>,
    artists: Vec<Uuid>,
    albums: Vec<Uuid>,
    playlists: Vec<Uuid>,
}

#[utoipa::path(
    get, path = "/search", tag = "search",
    params(SearchParams),
    responses((status = 200, body = SearchResponse), (status = 400, body = crate::error::ErrorBody))
)]
async fn search(
    State(state): State<AppState>,
    auth: MaybeAuth,
    ApiQuery(params): ApiQuery<SearchParams>,
) -> ApiResult<Json<SearchResponse>> {
    let q = params.q.trim();
    if q.is_empty() || q.chars().count() > 100 {
        return Err(ApiError::bad_request("invalid_query", "q must be 1-100 characters"));
    }
    let limit = params.limit.unwrap_or(10).clamp(1, 30);

    let (ranked, engine) = match &state.search {
        Some(client) => match client.search(q, limit as usize, nada_infra::now_unix()).await {
            Ok(hits) => {
                let ids = |values: Vec<String>| values.iter().filter_map(|v| v.parse().ok()).collect::<Vec<Uuid>>();
                (
                    Ranked {
                        tracks: ids(hits.tracks.into_iter().map(|d| d.id).collect()),
                        artists: ids(hits.artists.into_iter().map(|d| d.id).collect()),
                        albums: ids(hits.albums.into_iter().map(|d| d.id).collect()),
                        playlists: ids(hits.playlists.into_iter().map(|d| d.id).collect()),
                    },
                    "meilisearch",
                )
            }
            Err(err) => {
                tracing::warn!(%err, "Meilisearch gagal, memakai pencarian Postgres");
                (postgres_rank(&state, q, limit).await?, "postgres")
            }
        },
        None => (postgres_rank(&state, q, limit).await?, "postgres"),
    };
    hydrate(&state, ranked, auth.id(), engine).await.map(Json)
}

fn like_pattern(q: &str) -> String {
    let escaped = q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{escaped}%")
}

async fn postgres_rank(state: &AppState, q: &str, limit: i64) -> ApiResult<Ranked> {
    let pattern = like_pattern(q);
    let tracks = sqlx::query_scalar!(
        r#"SELECT t.id FROM tracks t JOIN albums al ON al.id = t.album_id JOIN artists ar ON ar.id = t.artist_id
           WHERE t.status = 'live' AND al.release_at <= now()
             AND (t.title % $1 OR ar.name % $1 OR t.title ILIKE $2 OR ar.name ILIKE $2 OR al.title ILIKE $2)
           ORDER BY greatest(similarity(t.title, $1), similarity(ar.name, $1) * 0.8,
                             CASE WHEN t.title ILIKE $2 THEN 0.5 ELSE 0 END) DESC, t.title
           LIMIT $3"#,
        q,
        pattern,
        limit
    )
    .fetch_all(&state.db)
    .await?;
    let artists = sqlx::query_scalar!(
        r#"SELECT id FROM artists WHERE name % $1 OR name ILIKE $2
           ORDER BY greatest(similarity(name, $1), CASE WHEN name ILIKE $2 THEN 0.5 ELSE 0 END) DESC, name LIMIT $3"#,
        q,
        pattern,
        limit
    )
    .fetch_all(&state.db)
    .await?;
    let albums = sqlx::query_scalar!(
        r#"SELECT al.id FROM albums al JOIN artists ar ON ar.id = al.artist_id
           WHERE al.release_at <= now() AND EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = al.id AND t.status = 'live')
             AND (al.title % $1 OR al.title ILIKE $2 OR ar.name ILIKE $2)
           ORDER BY greatest(similarity(al.title, $1), CASE WHEN al.title ILIKE $2 THEN 0.5 ELSE 0 END) DESC, al.title
           LIMIT $3"#,
        q,
        pattern,
        limit
    )
    .fetch_all(&state.db)
    .await?;
    let playlists = sqlx::query_scalar!(
        r#"SELECT id FROM playlists WHERE is_public AND (title % $1 OR title ILIKE $2)
           ORDER BY similarity(title, $1) DESC, title LIMIT $3"#,
        q,
        pattern,
        limit
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Ranked { tracks, artists, albums, playlists })
}

fn reorder<T>(ids: &[Uuid], items: Vec<T>, id_of: impl Fn(&T) -> Uuid) -> Vec<T> {
    let rank: HashMap<Uuid, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let mut items = items;
    items.sort_by_key(|item| rank.get(&id_of(item)).copied().unwrap_or(usize::MAX));
    items
}

async fn hydrate(state: &AppState, ranked: Ranked, viewer: Option<Uuid>, engine: &str) -> ApiResult<SearchResponse> {
    let tracks = sqlx::query_as!(
        TrackRow,
        r#"SELECT t.id, t.title, t.duration_ms, t.explicit, t.track_number,
                  ar.id AS artist_id, ar.name AS artist_name, al.id AS album_id, al.title AS album_title, al.cover_key,
                  EXISTS (SELECT 1 FROM likes l WHERE l.user_id = $2 AND l.track_id = t.id) AS "liked!"
           FROM tracks t JOIN albums al ON al.id = t.album_id JOIN artists ar ON ar.id = t.artist_id
           WHERE t.id = ANY($1) AND t.status = 'live' AND al.release_at <= now()"#,
        &ranked.tracks,
        viewer
    )
    .fetch_all(&state.db)
    .await?;
    let tracks = reorder(&ranked.tracks, tracks, |t| t.id).into_iter().map(|t| t.into_dto(&state.storage)).collect();

    let artists =
        sqlx::query!("SELECT id, name, avatar_key, verified FROM artists WHERE id = ANY($1)", &ranked.artists)
            .fetch_all(&state.db)
            .await?
            .into_iter()
            .map(|a| ArtistSummary {
                id: a.id,
                name: a.name,
                avatar_url: cover_url(&state.storage, a.avatar_key.as_deref()),
                verified: a.verified,
            })
            .collect();
    let artists = reorder(&ranked.artists, artists, |a: &ArtistSummary| a.id);

    let albums = sqlx::query!(
        r#"SELECT al.id, al.title, al.album_type, al.release_at, al.cover_key, ar.id AS artist_id, ar.name AS artist_name
           FROM albums al JOIN artists ar ON ar.id = al.artist_id
           WHERE al.id = ANY($1) AND al.release_at <= now()"#,
        &ranked.albums
    )
    .fetch_all(&state.db)
    .await?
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
    let albums = reorder(&ranked.albums, albums, |a: &AlbumSummary| a.id);

    let playlists = sqlx::query!(
        r#"SELECT p.id, p.title, p.description, p.is_public, p.updated_at, u.id AS owner_id, u.name AS owner_name,
                  (SELECT count(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) AS "track_count!",
                  ARRAY(SELECT DISTINCT ON (al.id) al.cover_key FROM playlist_tracks pt
                        JOIN tracks t ON t.id = pt.track_id JOIN albums al ON al.id = t.album_id
                        WHERE pt.playlist_id = p.id AND al.cover_key IS NOT NULL
                        ORDER BY al.id LIMIT 4) AS "cover_keys!: Vec<String>"
           FROM playlists p JOIN users u ON u.id = p.owner_id
           WHERE p.id = ANY($1) AND p.is_public"#,
        &ranked.playlists
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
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
    .collect();
    let playlists = reorder(&ranked.playlists, playlists, |p: &PlaylistSummary| p.id);

    Ok(SearchResponse { tracks, artists, albums, playlists, engine: engine.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_pattern_escapes_wildcards() {
        assert_eq!(like_pattern("100%_a\\b"), "%100\\%\\_a\\\\b%");
    }

    #[test]
    fn reorder_follows_rank() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let c = Uuid::from_u128(3);
        assert_eq!(reorder(&[c, a, b], vec![a, b, c], |x| *x), vec![c, a, b]);
    }
}
