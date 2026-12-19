//! Endpoint storage untuk backend berkas lokal (`STORAGE_BACKEND=fs`). Meniru perilaku URL
//! presigned S3 agar klien tidak perlu tahu backend mana yang aktif. Tidak dipasang saat memakai S3.

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures::StreamExt;
use serde::Deserialize;
use tokio::io::AsyncWriteExt;
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::error::{ApiError, ApiResult};
use crate::extract::{ApiPath, ApiQuery};
use crate::state::AppState;

pub fn router() -> axum::Router<AppState> {
    axum::Router::new()
        .route("/v1/storage/{*key}", get(download).put(upload))
        .route("/v1/files/{*key}", get(public_file))
}

#[derive(Deserialize)]
struct Signed {
    exp: i64,
    sig: String,
}

fn fs(state: &AppState) -> ApiResult<&nada_infra::storage::FsStorage> {
    state.storage.as_fs().ok_or_else(|| ApiError::not_found("route"))
}

async fn download(
    State(state): State<AppState>,
    ApiPath(key): ApiPath<String>,
    ApiQuery(signed): ApiQuery<Signed>,
    request: Request,
) -> ApiResult<Response> {
    let fs = fs(&state)?;
    fs.verify("GET", &key, signed.exp, &signed.sig)
        .map_err(|e| ApiError::new(StatusCode::FORBIDDEN, "invalid_signature", e.to_string()))?;
    serve(fs.path_for(&key)?, request, "private, max-age=3600").await
}

async fn public_file(
    State(state): State<AppState>,
    ApiPath(key): ApiPath<String>,
    request: Request,
) -> ApiResult<Response> {
    let fs = fs(&state)?;
    if !key.starts_with("public/") {
        return Err(ApiError::not_found("file"));
    }
    serve(fs.path_for(&key)?, request, "public, max-age=31536000, immutable").await
}

/// `ServeFile` menangani `Range`, `Content-Type`, dan `ETag` seperti CDN.
async fn serve(path: std::path::PathBuf, request: Request, cache: &'static str) -> ApiResult<Response> {
    if !path.is_file() {
        return Err(ApiError::not_found("file"));
    }
    let mut response = ServeFile::new(path).oneshot(request).await.map_err(ApiError::internal)?.into_response();
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    Ok(response)
}

async fn upload(
    State(state): State<AppState>,
    ApiPath(key): ApiPath<String>,
    ApiQuery(signed): ApiQuery<Signed>,
    body: Body,
) -> ApiResult<StatusCode> {
    let fs = fs(&state)?;
    fs.verify("PUT", &key, signed.exp, &signed.sig)
        .map_err(|e| ApiError::new(StatusCode::FORBIDDEN, "invalid_signature", e.to_string()))?;
    let target = fs.path_for(&key)?;
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(ApiError::internal)?;
    }
    let tmp = target.with_extension(format!("part-{}", uuid::Uuid::new_v4().simple()));
    let mut file = tokio::fs::File::create(&tmp).await.map_err(ApiError::internal)?;
    let limit = state.config.max_audio_bytes as u64;
    let mut written = 0u64;
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(err) => {
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(ApiError::bad_request("upload_interrupted", err.to_string()));
            }
        };
        written += chunk.len() as u64;
        if written > limit {
            drop(file);
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "file_too_large", "upload exceeds limit"));
        }
        file.write_all(&chunk).await.map_err(ApiError::internal)?;
    }
    file.flush().await.map_err(ApiError::internal)?;
    drop(file);
    tokio::fs::rename(&tmp, &target).await.map_err(ApiError::internal)?;
    Ok(StatusCode::OK)
}
