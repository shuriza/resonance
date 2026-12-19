//! URL streaming bertanda tangan.
//!
//! Klien web dan mobile memakai HLS: `GET /tracks/{id}/stream` mengembalikan URL playlist di server
//! ini yang ditandatangani dan kedaluwarsa. Saat playlist diminta, server menulis ulang rujukan
//! berkas media menjadi URL presigned storage/CDN, sehingga byte audio tidak pernah lewat server.
//! Pemutar desktop memakai `format=file`: satu URL presigned ke berkas fMP4 utuh.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use nada_infra::media::{Rendition, TrackLayout};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::MaybeAuth;
use crate::error::{ApiError, ApiResult};
use crate::extract::{ApiPath, ApiQuery};
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(stream_url)).routes(routes!(hls_playlist))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StreamParams {
    /// `auto` (bawaan, adaptif), `low` (hemat data), `normal`, atau `high`.
    pub quality: Option<String>,
    /// `hls` (bawaan) atau `file` (satu berkas fMP4 AAC untuk pemutar desktop).
    pub format: Option<String>,
    /// Sertakan isi playlist di jawaban (`playlists`), supaya pemutar tidak perlu dua permintaan lagi
    /// sebelum mengambil audio.
    pub inline: Option<bool>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StreamResponse {
    pub url: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub format: String,
    pub quality: String,
    /// Codec berkas untuk `format=file`, misalnya `aac`.
    pub codec: Option<String>,
    /// Untuk `inline=true`: isi playlist menurut namanya (`master.m3u8`, `low.m3u8`, ...). Segmennya
    /// sudah berupa URL bertanda tangan; master merujuk varian dengan nama di peta ini.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playlists: Option<BTreeMap<String, String>>,
}

/// Rilis yang sudah tayang bisa diputar tanpa akun.
#[utoipa::path(
    get, path = "/tracks/{id}/stream", tag = "stream", security((), ("bearer" = [])),
    params(("id" = Uuid, Path), StreamParams),
    responses(
        (status = 200, body = StreamResponse),
        (status = 404, body = crate::error::ErrorBody),
        (status = 409, description = "Lagu masih diproses (`not_ready`)", body = crate::error::ErrorBody),
    )
)]
async fn stream_url(
    State(state): State<AppState>,
    user: MaybeAuth,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(params): ApiQuery<StreamParams>,
) -> ApiResult<axum::Json<StreamResponse>> {
    let track = sqlx::query!(
        r#"SELECT t.status, (al.release_at <= now()) AS "released!", ar.user_id AS owner_id
           FROM tracks t JOIN albums al ON al.id = t.album_id JOIN artists ar ON ar.id = t.artist_id
           WHERE t.id = $1"#,
        id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::not_found("track"))?;
    // Musisi boleh mendengarkan rilisnya sendiri sebelum tanggal rilis.
    let own = user.id() == Some(track.owner_id);
    let visible = track.status == "live" && (track.released || own);
    if !visible {
        return Err(if own && track.status == "processing" {
            ApiError::conflict("not_ready", "track is still processing")
        } else {
            ApiError::not_found("track")
        });
    }

    let available: Vec<String> =
        sqlx::query_scalar!("SELECT quality FROM track_assets WHERE track_id = $1", id).fetch_all(&state.db).await?;
    if available.is_empty() {
        return Err(ApiError::conflict("not_ready", "track has no playable renditions"));
    }

    let quality = params.quality.as_deref().unwrap_or("auto");
    let format = params.format.as_deref().unwrap_or("hls");
    let ttl = state.config.stream_url_ttl;
    let expires_at = OffsetDateTime::now_utc() + ttl;
    let layout = TrackLayout::new(id);

    let response = match format {
        "hls" => {
            let chosen = match quality {
                "auto" => None,
                other => {
                    let rendition = Rendition::parse(other).ok_or_else(|| {
                        ApiError::bad_request("invalid_quality", "quality must be auto, low, normal or high")
                    })?;
                    if !available.iter().any(|q| q == rendition.name()) {
                        return Err(ApiError::conflict("not_ready", "requested quality is not available"));
                    }
                    Some(rendition)
                }
            };
            let exp = expires_at.unix_timestamp();
            let playlists = match params.inline {
                Some(true) => {
                    let mut playlists = BTreeMap::new();
                    for rendition in Rendition::ALL {
                        let wanted = chosen.is_none_or(|c| c == rendition);
                        if wanted && available.iter().any(|q| q == rendition.name()) {
                            let body = media_playlist(&state, &layout, rendition, exp).await?;
                            playlists.insert(format!("{}.m3u8", rendition.name()), body);
                        }
                    }
                    if chosen.is_none() {
                        let original = playlist_text(&state, layout.master_playlist()).await?;
                        let master = rewrite_master(&original, |variant| {
                            let name = format!("{variant}.m3u8");
                            playlists.contains_key(&name).then_some(name)
                        });
                        playlists.insert("master.m3u8".into(), master);
                    }
                    Some(playlists)
                }
                _ => None,
            };
            StreamResponse {
                url: signed_playlist_url(&state, id, chosen.map_or("master", Rendition::name), exp),
                expires_at,
                format: "hls".into(),
                quality: quality.into(),
                codec: None,
                playlists,
            }
        }
        "file" => {
            // Desktop mendekode AAC; varian Opus (hemat data) diganti normal.
            let rendition = match quality {
                "auto" | "low" => Rendition::Normal,
                other => Rendition::parse(other).ok_or_else(|| {
                    ApiError::bad_request("invalid_quality", "quality must be auto, low, normal or high")
                })?,
            };
            let chosen = if available.iter().any(|q| q == rendition.name()) {
                rendition
            } else {
                Rendition::ALL
                    .into_iter()
                    .rev()
                    .find(|r| r.decodable_on_desktop() && available.iter().any(|q| q == r.name()))
                    .ok_or_else(|| ApiError::conflict("not_ready", "no desktop-compatible rendition"))?
            };
            StreamResponse {
                url: state.storage.presign_get(&layout.media_file(chosen), ttl),
                expires_at,
                format: "file".into(),
                quality: chosen.name().into(),
                codec: Some(chosen.codec().into()),
                playlists: None,
            }
        }
        _ => return Err(ApiError::bad_request("invalid_format", "format must be hls or file")),
    };
    Ok(axum::Json(response))
}

fn playlist_path(id: Uuid, name: &str) -> String {
    format!("/v1/hls/{id}/{name}.m3u8")
}

fn signed_playlist_url(state: &AppState, id: Uuid, name: &str, expires_at: i64) -> String {
    let path = playlist_path(id, name);
    let query = state.hls_signer.signed_query("GET", &path, expires_at);
    format!("{}{path}?{query}", state.config.public_base_url)
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SignedParams {
    pub exp: i64,
    pub sig: String,
}

#[utoipa::path(
    get, path = "/hls/{id}/{file}", tag = "stream",
    params(("id" = Uuid, Path), ("file" = String, Path, description = "`master.m3u8`, `low.m3u8`, `normal.m3u8`, atau `high.m3u8`"), SignedParams),
    responses(
        (status = 200, description = "Playlist HLS", content_type = "application/vnd.apple.mpegurl"),
        (status = 403, description = "Tanda tangan salah atau kedaluwarsa", body = crate::error::ErrorBody),
    )
)]
async fn hls_playlist(
    State(state): State<AppState>,
    ApiPath((id, file)): ApiPath<(Uuid, String)>,
    ApiQuery(params): ApiQuery<SignedParams>,
) -> ApiResult<Response> {
    let name = file.strip_suffix(".m3u8").ok_or_else(|| ApiError::not_found("playlist"))?;
    let rendition = match name {
        "master" => None,
        other => Some(Rendition::parse(other).ok_or_else(|| ApiError::not_found("playlist"))?),
    };
    state
        .hls_signer
        .verify_query("GET", &playlist_path(id, name), params.exp, &params.sig, nada_infra::now_unix())
        .map_err(|err| ApiError::new(StatusCode::FORBIDDEN, "invalid_signature", err.to_string()))?;

    let status = sqlx::query_scalar!("SELECT status FROM tracks WHERE id = $1", id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("track"))?;
    if status != "live" {
        return Err(ApiError::not_found("track"));
    }

    let layout = TrackLayout::new(id);
    let body = match rendition {
        None => rewrite_master(&playlist_text(&state, layout.master_playlist()).await?, |variant| {
            Rendition::parse(variant).map(|r| signed_playlist_url(&state, id, r.name(), params.exp))
        }),
        Some(r) => media_playlist(&state, &layout, r, params.exp).await?,
    };

    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/vnd.apple.mpegurl"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=60"));
    Ok(response)
}

/// Playlist asli dari storage, disimpan sebentar di memori karena isinya tidak pernah berubah.
async fn playlist_text(state: &AppState, key: String) -> ApiResult<Arc<str>> {
    if let Some(text) = state.playlist_cache.get(&key) {
        return Ok(text);
    }
    let bytes = state.storage.get_bytes(&key).await?;
    let text: Arc<str> = String::from_utf8_lossy(&bytes).into();
    state.playlist_cache.put(key, text.clone());
    Ok(text)
}

/// Playlist satu kualitas dengan segmen berupa URL presigned yang berlaku sampai `exp`.
async fn media_playlist(state: &AppState, layout: &TrackLayout, rendition: Rendition, exp: i64) -> ApiResult<String> {
    let remaining = Duration::from_secs((exp - nada_infra::now_unix()).max(60) as u64);
    let media_url = state.storage.presign_get(&layout.media_file(rendition), remaining);
    Ok(rewrite_media(&playlist_text(state, layout.media_playlist(rendition)).await?, &media_url))
}

/// Ganti setiap rujukan varian (`low.m3u8`) di master playlist dengan URL bertanda tangan.
/// Varian yang tidak dikenali dibuang bersama baris `#EXT-X-STREAM-INF` di atasnya.
pub fn rewrite_master(text: &str, mut sign: impl FnMut(&str) -> Option<String>) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            out.push(trimmed.to_string());
            continue;
        }
        let variant = trimmed.rsplit('/').next().unwrap_or(trimmed).trim_end_matches(".m3u8");
        match sign(variant) {
            Some(url) => out.push(url),
            None => {
                if out.last().is_some_and(|l| l.starts_with("#EXT-X-STREAM-INF")) {
                    out.pop();
                }
            }
        }
    }
    out.join("\n") + "\n"
}

/// Ganti rujukan berkas media (baris segmen dan `URI` di `#EXT-X-MAP`) dengan satu URL presigned.
/// Semua segmen menunjuk berkas yang sama dengan byte range berbeda.
pub fn rewrite_media(text: &str, media_url: &str) -> String {
    let mut out = String::with_capacity(text.len() + 256);
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#EXT-X-MAP:") {
            out.push_str("#EXT-X-MAP:");
            out.push_str(&replace_uri_attribute(rest, media_url));
        } else if trimmed.starts_with('#') {
            out.push_str(trimmed);
        } else {
            out.push_str(media_url);
        }
        out.push('\n');
    }
    out
}

fn replace_uri_attribute(attributes: &str, url: &str) -> String {
    let Some(start) = attributes.find("URI=\"") else {
        return attributes.to_string();
    };
    let value_start = start + 5;
    let Some(len) = attributes[value_start..].find('"') else {
        return attributes.to_string();
    };
    format!("{}{}{}", &attributes[..value_start], url, &attributes[value_start + len..])
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTER: &str = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-STREAM-INF:BANDWIDTH=86885,CODECS=\"opus\"\nlow.m3u8\n\n#EXT-X-STREAM-INF:BANDWIDTH=131290,CODECS=\"mp4a.40.2\"\nnormal.m3u8\n\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"x\"\naneh.m3u8\n";
    const MEDIA: &str = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:6\n#EXT-X-MAP:URI=\"low.mp4\",BYTERANGE=\"742@0\"\n#EXTINF:6.000000,\n#EXT-X-BYTERANGE:58680@742\nlow.mp4\n#EXTINF:2.0,\n#EXT-X-BYTERANGE:21792@59422\nlow.mp4\n#EXT-X-ENDLIST\n";

    #[test]
    fn master_variants_are_signed_and_unknown_dropped() {
        let out = rewrite_master(MASTER, |v| {
            Rendition::parse(v).map(|r| format!("https://api/v1/hls/x/{}.m3u8?sig", r.name()))
        });
        assert!(out.contains("https://api/v1/hls/x/low.m3u8?sig"));
        assert!(out.contains("https://api/v1/hls/x/normal.m3u8?sig"));
        assert!(!out.contains("aneh"));
        assert!(!out.contains("BANDWIDTH=1,"), "STREAM-INF varian yang dibuang ikut hilang");
        assert_eq!(out.matches("#EXT-X-STREAM-INF").count(), 2);
    }

    #[test]
    fn media_references_point_to_presigned_file() {
        let out = rewrite_media(MEDIA, "https://cdn/low.mp4?X-Amz-Signature=abc");
        assert!(out.contains("#EXT-X-MAP:URI=\"https://cdn/low.mp4?X-Amz-Signature=abc\",BYTERANGE=\"742@0\""));
        assert_eq!(out.matches("\nhttps://cdn/low.mp4?X-Amz-Signature=abc\n").count(), 2);
        assert!(out.contains("#EXT-X-BYTERANGE:58680@742"));
        assert!(!out.lines().any(|l| l == "low.mp4"));
        assert!(out.trim_end().ends_with("#EXT-X-ENDLIST"));
    }
}
