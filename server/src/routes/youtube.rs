//! Katalog YouTube Music untuk pendengar, tanpa akun. Server hanya meneruskan keterangan lagu dan
//! menyimpannya sebentar di memori; audionya diputar pemutar tersemat YouTube di browser.
//!
//! Router ini tidak membutuhkan database, jadi bisa dijalankan sendiri (lihat `routes::catalog_only`).

use std::sync::Arc;

use axum::extract::{FromRef, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use nada_ytmusic::{
    AlbumPage, ArtistPage, BrowsePage, Catalog, ChartsPage, Client, Error, Filter, GenreGroup, HomePage, Language,
    Locale, Op, PlaylistMore, PlaylistPage, Radio, Resolved, SearchPage, Suggestions, Track,
};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::error::{ApiError, ApiResult, ErrorBody};
use crate::extract::{ApiPath, ApiQuery};

#[derive(Clone)]
pub struct CatalogState(Arc<Catalog>);

impl CatalogState {
    pub fn new(client: Client) -> Self {
        Self(Arc::new(Catalog::new(client)))
    }
}

pub fn router<S>() -> OpenApiRouter<S>
where
    S: Clone + Send + Sync + 'static,
    CatalogState: FromRef<S>,
{
    OpenApiRouter::new()
        .routes(routes!(home))
        .routes(routes!(search))
        .routes(routes!(suggest))
        .routes(routes!(album))
        .routes(routes!(playlist))
        .routes(routes!(playlist_more))
        .routes(routes!(artist))
        .routes(routes!(browse))
        .routes(routes!(genres))
        .routes(routes!(charts))
        .routes(routes!(radio))
        .routes(routes!(related))
        .routes(routes!(tracks))
        .routes(routes!(resolve))
}

impl From<Error> for ApiError {
    fn from(err: Error) -> Self {
        let status = match err {
            Error::Invalid => StatusCode::BAD_REQUEST,
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::Private => StatusCode::FORBIDDEN,
            Error::Busy | Error::Network(_) | Error::Changed => StatusCode::SERVICE_UNAVAILABLE,
        };
        if err.is_temporary() {
            tracing::warn!(%err, "katalog YouTube Music tidak menjawab");
        }
        Self::new(status, err.code(), err.to_string())
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Region {
    /// Bahasa teks.
    #[serde(default)]
    #[param(inline)]
    pub hl: Language,
    /// Negara dua huruf. Menentukan isi rak dan lagu yang tersedia.
    pub gl: Option<String>,
}

async fn answer(state: &CatalogState, op: Op, region: Region) -> ApiResult<Response> {
    let locale = Locale { language: region.hl, country: region.gl.unwrap_or_else(|| "ID".into()) };
    // Browser menyimpan lebih singkat daripada server supaya perubahan tetap cepat terlihat.
    let max_age = op.ttl().as_secs() / 5;
    let json = state.0.json(op, locale).await?;
    let mut response = json.to_string().into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    let cache = HeaderValue::from_str(&format!("public, max-age={max_age}")).expect("angka selalu sah di header");
    headers.insert(header::CACHE_CONTROL, cache);
    Ok(response)
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HomeParams {
    /// Saringan suasana dari `chips`.
    pub params: Option<String>,
    /// `next` dari jawaban sebelumnya.
    pub next: Option<String>,
}

#[utoipa::path(
    get, path = "/yt/home", tag = "youtube", params(Region, HomeParams),
    responses((status = 200, body = HomePage), (status = 503, body = ErrorBody))
)]
async fn home(
    State(state): State<CatalogState>,
    ApiQuery(region): ApiQuery<Region>,
    ApiQuery(query): ApiQuery<HomeParams>,
) -> ApiResult<Response> {
    answer(&state, Op::Home { params: query.params, next: query.next }, region).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CatalogSearchParams {
    pub q: String,
    /// Kosong untuk semua jenis hasil.
    #[param(inline)]
    pub filter: Option<Filter>,
    pub next: Option<String>,
}

#[utoipa::path(
    get, path = "/yt/search", tag = "youtube", params(Region, CatalogSearchParams),
    responses((status = 200, body = SearchPage), (status = 400, body = ErrorBody), (status = 503, body = ErrorBody))
)]
async fn search(
    State(state): State<CatalogState>,
    ApiQuery(region): ApiQuery<Region>,
    ApiQuery(query): ApiQuery<CatalogSearchParams>,
) -> ApiResult<Response> {
    answer(&state, Op::Search { query: query.q, filter: query.filter, next: query.next }, region).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SuggestParams {
    pub q: String,
}

#[utoipa::path(
    get, path = "/yt/suggest", tag = "youtube", params(Region, SuggestParams),
    responses((status = 200, body = Suggestions), (status = 503, body = ErrorBody))
)]
async fn suggest(
    State(state): State<CatalogState>,
    ApiQuery(region): ApiQuery<Region>,
    ApiQuery(query): ApiQuery<SuggestParams>,
) -> ApiResult<Response> {
    answer(&state, Op::Suggest { query: query.q }, region).await
}

#[utoipa::path(
    get, path = "/yt/albums/{id}", tag = "youtube", params(("id" = String, Path), Region),
    responses((status = 200, body = AlbumPage), (status = 404, body = ErrorBody))
)]
async fn album(
    State(state): State<CatalogState>,
    ApiPath(id): ApiPath<String>,
    ApiQuery(region): ApiQuery<Region>,
) -> ApiResult<Response> {
    answer(&state, Op::Album { id }, region).await
}

#[utoipa::path(
    get, path = "/yt/playlists/{id}", tag = "youtube", params(("id" = String, Path), Region),
    responses(
        (status = 200, body = PlaylistPage),
        (status = 403, description = "Playlist pribadi (`private_playlist`)", body = ErrorBody),
        (status = 404, body = ErrorBody)
    )
)]
async fn playlist(
    State(state): State<CatalogState>,
    ApiPath(id): ApiPath<String>,
    ApiQuery(region): ApiQuery<Region>,
) -> ApiResult<Response> {
    answer(&state, Op::Playlist { id }, region).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct NextParams {
    pub next: String,
}

#[utoipa::path(
    get, path = "/yt/playlist-more", tag = "youtube", params(Region, NextParams),
    responses((status = 200, body = PlaylistMore), (status = 503, body = ErrorBody))
)]
async fn playlist_more(
    State(state): State<CatalogState>,
    ApiQuery(region): ApiQuery<Region>,
    ApiQuery(query): ApiQuery<NextParams>,
) -> ApiResult<Response> {
    answer(&state, Op::PlaylistMore { next: query.next }, region).await
}

#[utoipa::path(
    get, path = "/yt/artists/{id}", tag = "youtube", params(("id" = String, Path), Region),
    responses((status = 200, body = ArtistPage), (status = 404, body = ErrorBody))
)]
async fn artist(
    State(state): State<CatalogState>,
    ApiPath(id): ApiPath<String>,
    ApiQuery(region): ApiQuery<Region>,
) -> ApiResult<Response> {
    answer(&state, Op::Artist { id }, region).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BrowseParams {
    pub params: Option<String>,
}

#[utoipa::path(
    get, path = "/yt/browse/{id}", tag = "youtube",
    params(("id" = String, Path, description = "`id` dari `more` sebuah rak"), Region, BrowseParams),
    responses((status = 200, body = BrowsePage), (status = 404, body = ErrorBody))
)]
async fn browse(
    State(state): State<CatalogState>,
    ApiPath(id): ApiPath<String>,
    ApiQuery(region): ApiQuery<Region>,
    ApiQuery(query): ApiQuery<BrowseParams>,
) -> ApiResult<Response> {
    answer(&state, Op::Browse { id, params: query.params }, region).await
}

#[utoipa::path(
    get, path = "/yt/genres", tag = "youtube", params(Region),
    responses((status = 200, body = Vec<GenreGroup>), (status = 503, body = ErrorBody))
)]
async fn genres(State(state): State<CatalogState>, ApiQuery(region): ApiQuery<Region>) -> ApiResult<Response> {
    answer(&state, Op::Genres, region).await
}

/// Tangga lagu negara `gl`; `ZZ` untuk seluruh dunia.
#[utoipa::path(
    get, path = "/yt/charts", tag = "youtube", params(Region),
    responses((status = 200, body = ChartsPage), (status = 503, body = ErrorBody))
)]
async fn charts(State(state): State<CatalogState>, ApiQuery(region): ApiQuery<Region>) -> ApiResult<Response> {
    answer(&state, Op::Charts, region).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RadioParams {
    pub next: Option<String>,
}

#[utoipa::path(
    get, path = "/yt/radio/{id}", tag = "youtube",
    params(("id" = String, Path, description = "ID video atau playlist"), Region, RadioParams),
    responses((status = 200, body = Radio), (status = 404, body = ErrorBody))
)]
async fn radio(
    State(state): State<CatalogState>,
    ApiPath(id): ApiPath<String>,
    ApiQuery(region): ApiQuery<Region>,
    ApiQuery(query): ApiQuery<RadioParams>,
) -> ApiResult<Response> {
    answer(&state, Op::Radio { id, next: query.next }, region).await
}

#[utoipa::path(
    get, path = "/yt/related/{id}", tag = "youtube", params(("id" = String, Path), Region),
    responses((status = 200, body = BrowsePage), (status = 404, body = ErrorBody))
)]
async fn related(
    State(state): State<CatalogState>,
    ApiPath(id): ApiPath<String>,
    ApiQuery(region): ApiQuery<Region>,
) -> ApiResult<Response> {
    answer(&state, Op::Related { id }, region).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TracksParams {
    /// ID video dipisah koma, maksimal 50.
    pub ids: String,
}

#[utoipa::path(
    get, path = "/yt/tracks", tag = "youtube", params(Region, TracksParams),
    responses((status = 200, body = Vec<Track>), (status = 400, body = ErrorBody))
)]
async fn tracks(
    State(state): State<CatalogState>,
    ApiQuery(region): ApiQuery<Region>,
    ApiQuery(query): ApiQuery<TracksParams>,
) -> ApiResult<Response> {
    let ids = query.ids.split(',').map(Into::into).collect();
    answer(&state, Op::Tracks { ids }, region).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ResolveParams {
    /// Tautan YouTube tanpa ID, misalnya `https://music.youtube.com/@nama`.
    pub url: String,
}

#[utoipa::path(
    get, path = "/yt/resolve", tag = "youtube", params(Region, ResolveParams),
    responses((status = 200, body = Resolved), (status = 404, body = ErrorBody))
)]
async fn resolve(
    State(state): State<CatalogState>,
    ApiQuery(region): ApiQuery<Region>,
    ApiQuery(query): ApiQuery<ResolveParams>,
) -> ApiResult<Response> {
    answer(&state, Op::Resolve { url: query.url }, region).await
}
