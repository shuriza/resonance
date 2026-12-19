//! Aplikasi web statis dari `WEB_DIR`, supaya satu proses cukup untuk menjalankan Nada. Di belakang
//! Caddy atau CDN bagian ini tidak dipakai (lihat deploy/Caddyfile, aturannya sama).

use std::path::Path;

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderValue, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use tower_http::compression::CompressionLayer;
use tower_http::services::{ServeDir, ServeFile};

use crate::error::ApiError;

pub fn service(dir: &Path) -> Router {
    // Semua alamat aplikasi dilayani halaman yang sama.
    let files = ServeDir::new(dir).fallback(ServeFile::new(dir.join("index.html")));
    Router::new().fallback_service(files).layer(CompressionLayer::new()).layer(middleware::from_fn(headers))
}

async fn headers(request: Request, next: Next) -> Response {
    // Alamat API yang tidak ada tidak boleh dijawab halaman web.
    if request.uri().path().starts_with("/v1/") {
        return ApiError::not_found("endpoint").into_response();
    }
    // Nama berkas di folder ini memuat hash isinya, jadi aman disimpan selamanya.
    let immutable = request.uri().path().starts_with("/_app/immutable/");
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let cache = if immutable { "public, max-age=31536000, immutable" } else { "no-cache" };
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    // Pemutar tersemat YouTube menolak halaman yang menyembunyikan asalnya.
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin"));
    response
}
