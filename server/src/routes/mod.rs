pub mod artist;
pub mod auth;
pub mod catalog;
pub mod health;
pub mod me;
pub mod moderation;
pub mod oauth;
pub mod playlists;
pub mod search;
pub mod storage_fs;
pub mod stream;
pub mod web;
pub mod youtube;

use std::time::Duration;

use axum::body::Body;
use axum::extract::{FromRef, MatchedPath};
use axum::http::{HeaderName, HeaderValue, Method, Request, Response, header};
use axum::routing::get;
use axum::{Json, Router, middleware};
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::sensitive_headers::SetSensitiveRequestHeadersLayer;
use tower_http::trace::TraceLayer;
use tracing::Span;
use tracing::field::Empty;
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi};
use utoipa_axum::router::OpenApiRouter;
use utoipa_scalar::{Scalar, Servable};

use crate::config::HttpConfig;
use crate::ratelimit::{self, RateLimits};
use crate::state::AppState;
use crate::sync;
use youtube::CatalogState;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Nada API",
        version = "0.1.0",
        description = "API aplikasi musik Nada. Semua path berawalan `/v1`. Galat berbentuk `{ \"error\": { \"code\", \"message\" } }`; klien menerjemahkan `code` ke bahasa pengguna."
    ),
    modifiers(&BearerAuth),
    tags(
        (name = "auth", description = "Daftar, masuk, token"),
        (name = "me", description = "Data milik pengguna, ekspor dan hapus akun"),
        (name = "catalog", description = "Lagu, album, artis"),
        (name = "stream", description = "URL streaming bertanda tangan"),
        (name = "playlists", description = "Playlist"),
        (name = "search", description = "Pencarian"),
        (name = "artist", description = "Studio musisi: unggah, rilis, statistik"),
        (name = "moderation", description = "Laporan pelanggaran dan takedown"),
        (name = "youtube", description = "Katalog YouTube Music, tanpa akun"),
        (name = "server", description = "Kemampuan server ini"),
    )
)]
pub struct ApiDoc;

struct BearerAuth;

impl Modify for BearerAuth {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).bearer_format("JWT").build()),
        );
    }
}

/// Router `/v1` beserta dokumen OpenAPI-nya. Tidak butuh state, jadi spesifikasi bisa dicetak
/// tanpa database (`nada-server openapi`).
pub fn api() -> (Router<AppState>, utoipa::openapi::OpenApi) {
    let v1 = OpenApiRouter::new()
        .merge(auth::router())
        .merge(oauth::router())
        .merge(me::router())
        .merge(catalog::router())
        .merge(stream::router())
        .merge(playlists::router())
        .merge(search::router())
        .merge(artist::router())
        .merge(moderation::router())
        .merge(public());
    documented(v1)
}

/// Bagian yang tidak menyentuh database.
fn public<S>() -> OpenApiRouter<S>
where
    S: Clone + Send + Sync + 'static,
    CatalogState: FromRef<S>,
    health::Features: FromRef<S>,
{
    health::router().merge(youtube::router())
}

fn documented<S: Clone + Send + Sync + 'static>(v1: OpenApiRouter<S>) -> (Router<S>, utoipa::openapi::OpenApi) {
    OpenApiRouter::with_openapi(ApiDoc::openapi()).nest("/v1", v1).split_for_parts()
}

pub fn openapi() -> utoipa::openapi::OpenApi {
    api().1
}

pub fn build(state: AppState) -> Router {
    let mut router = with_docs(api()).route("/v1/ws/sync", get(sync::ws_handler)).route("/readyz", get(health::readyz));
    if state.storage.as_fs().is_some() {
        router = router.merge(storage_fs::router());
    }
    let limits = RateLimits::new(&state.config.http, state.redis.clone());
    let http = state.config.http.clone();
    finish(router.with_state(state), &http, limits)
}

/// State server yang berjalan tanpa database.
#[derive(Clone)]
struct CatalogOnly(CatalogState);

impl FromRef<CatalogOnly> for CatalogState {
    fn from_ref(state: &CatalogOnly) -> Self {
        state.0.clone()
    }
}

impl FromRef<CatalogOnly> for health::Features {
    fn from_ref(_: &CatalogOnly) -> Self {
        Self { accounts: false }
    }
}

/// Server ringan untuk pendengar: katalog YouTube Music dan, bila `WEB_DIR` diisi, aplikasi webnya.
/// Satu proses tanpa database, Redis, maupun worker.
pub fn catalog_only(http: &HttpConfig, client: nada_ytmusic::Client) -> Router {
    let state = CatalogOnly(CatalogState::new(client));
    finish(with_docs(documented(public())).with_state(state), http, RateLimits::new(http, None))
}

fn with_docs<S: Clone + Send + Sync + 'static>(
    (api_router, openapi): (Router<S>, utoipa::openapi::OpenApi),
) -> Router<S> {
    let spec = openapi.clone();
    Router::new()
        // Berkas media dari storage lokal tidak ikut dikompresi karena dilayani per byte range.
        .merge(api_router.layer(CompressionLayer::new()))
        .route("/v1/openapi.json", get(move || async move { Json(spec) }))
        .merge(Scalar::with_url("/docs", openapi))
        .route("/healthz", get(health::healthz))
}

fn finish(mut router: Router, http: &HttpConfig, limits: RateLimits) -> Router {
    if let Some(dir) = &http.web_dir {
        router = router.fallback_service(web::service(dir));
    }
    let request_id = HeaderName::from_static("x-request-id");
    router
        .layer(middleware::from_fn_with_state(limits, ratelimit::enforce))
        .layer(cors(&http.cors_origins))
        .layer(PropagateRequestIdLayer::new(request_id.clone()))
        .layer(TraceLayer::new_for_http().make_span_with(request_span).on_request(()).on_response(record_response))
        .layer(SetRequestIdLayer::new(request_id, MakeRequestUuid))
        .layer(SetSensitiveRequestHeadersLayer::new([header::AUTHORIZATION]))
}

/// Query sengaja tidak dicatat karena bisa memuat token WebSocket atau tanda tangan URL.
fn request_span(request: &Request<Body>) -> Span {
    let method = request.method();
    let path = request.uri().path();
    let route = request.extensions().get::<MatchedPath>().map_or(path, MatchedPath::as_str);
    let request_id = request.headers().get("x-request-id").and_then(|v| v.to_str().ok());
    tracing::info_span!(
        "http",
        otel.name = format!("{method} {route}"),
        otel.kind = "server",
        http.request.method = %method,
        http.route = route,
        url.path = path,
        request_id,
        http.response.status_code = Empty,
    )
}

fn record_response(response: &Response<Body>, latency: Duration, span: &Span) {
    span.record("http.response.status_code", response.status().as_u16());
    tracing::debug!(latency_ms = latency.as_millis() as u64, "permintaan selesai");
}

/// Token dikirim lewat header `Authorization`, bukan cookie, jadi CORS terbuka tidak membuka celah
/// CSRF. Tetap dibatasi ke origin yang terdaftar bila `CORS_ORIGINS` diisi.
fn cors(origins: &[String]) -> CorsLayer {
    let allow_origin = if origins.is_empty() {
        AllowOrigin::any()
    } else {
        AllowOrigin::list(origins.iter().filter_map(|o| HeaderValue::from_str(o).ok()))
    };
    CorsLayer::new()
        .allow_origin(allow_origin)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE, Method::OPTIONS])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::RANGE])
        .expose_headers([header::CONTENT_DISPOSITION, header::CONTENT_RANGE, header::CONTENT_LENGTH])
        .max_age(Duration::from_secs(3600))
}
