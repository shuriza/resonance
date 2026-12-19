//! Laporan pelanggaran (hak cipta, konten eksplisit tanpa label, penyalahgunaan) dan tindak lanjut
//! moderator. Takedown memblokir lagu seketika; berkasnya tetap disimpan untuk proses banding.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::{AuthUser, MaybeAuth};
use crate::error::{ApiError, ApiResult};
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::indexing;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(create_report)).routes(routes!(list_reports)).routes(routes!(resolve_report))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateReportRequest {
    /// `track`, `album`, `artist`, atau `playlist`.
    pub target_type: String,
    pub target_id: Uuid,
    /// `copyright`, `explicit_unlabeled`, `abuse`, atau `other`.
    pub reason: String,
    pub details: String,
    /// Wajib bila pelapor tidak masuk, agar tim bisa menghubungi pemegang hak.
    pub contact_email: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportCreated {
    pub id: Uuid,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportDto {
    pub id: Uuid,
    pub target_type: String,
    pub target_id: Uuid,
    /// Judul atau nama target saat ini, bila masih ada.
    pub target_label: Option<String>,
    pub reason: String,
    pub details: String,
    pub contact_email: Option<String>,
    pub status: String,
    pub resolution_note: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub resolved_at: Option<OffsetDateTime>,
}

#[utoipa::path(
    post, path = "/reports", tag = "moderation",
    request_body = CreateReportRequest,
    responses((status = 201, body = ReportCreated), (status = 400, body = crate::error::ErrorBody))
)]
async fn create_report(
    State(state): State<AppState>,
    auth: MaybeAuth,
    ApiJson(body): ApiJson<CreateReportRequest>,
) -> ApiResult<impl IntoResponse> {
    if !matches!(body.target_type.as_str(), "track" | "album" | "artist" | "playlist") {
        return Err(ApiError::bad_request("invalid_input", "unknown target type"));
    }
    if !matches!(body.reason.as_str(), "copyright" | "explicit_unlabeled" | "abuse" | "other") {
        return Err(ApiError::bad_request("invalid_input", "unknown reason"));
    }
    let details = body.details.trim();
    if details.is_empty() || details.chars().count() > 4000 {
        return Err(ApiError::bad_request("invalid_input", "details must be 1-4000 characters"));
    }
    let contact = match body.contact_email.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
        Some(email) => Some(crate::routes::auth::normalize_email(email)?),
        None if auth.0.is_none() => {
            return Err(ApiError::bad_request("contact_required", "contactEmail is required when not signed in"));
        }
        None => None,
    };
    let id = sqlx::query_scalar!(
        "INSERT INTO reports (reporter_id, target_type, target_id, reason, details, contact_email)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        auth.id(),
        body.target_type,
        body.target_id,
        body.reason,
        details,
        contact
    )
    .fetch_one(&state.db)
    .await?;
    Ok((StatusCode::CREATED, Json(ReportCreated { id })))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReportFilter {
    /// `open` (bawaan), `dismissed`, `actioned`, atau `all`.
    pub status: Option<String>,
}

#[utoipa::path(
    get, path = "/admin/reports", tag = "moderation", security(("bearer" = [])),
    params(ReportFilter), responses((status = 200, body = Vec<ReportDto>), (status = 403, body = crate::error::ErrorBody))
)]
async fn list_reports(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(filter): ApiQuery<ReportFilter>,
) -> ApiResult<Json<Vec<ReportDto>>> {
    user.require_admin()?;
    let status = filter.status.unwrap_or_else(|| "open".into());
    let reports = sqlx::query_as!(
        ReportDto,
        r#"SELECT r.id, r.target_type, r.target_id, r.reason, r.details, r.contact_email, r.status,
                  r.resolution_note, r.created_at, r.resolved_at,
                  CASE r.target_type
                    WHEN 'track' THEN (SELECT title FROM tracks WHERE id = r.target_id)
                    WHEN 'album' THEN (SELECT title FROM albums WHERE id = r.target_id)
                    WHEN 'artist' THEN (SELECT name FROM artists WHERE id = r.target_id)
                    WHEN 'playlist' THEN (SELECT title FROM playlists WHERE id = r.target_id)
                  END AS target_label
           FROM reports r WHERE $1 = 'all' OR r.status = $1
           ORDER BY r.created_at LIMIT 200"#,
        status
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(reports))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResolveReportRequest {
    /// `dismiss` atau `takedown`.
    pub action: String,
    pub note: Option<String>,
}

#[utoipa::path(
    post, path = "/admin/reports/{id}/resolve", tag = "moderation", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = ResolveReportRequest,
    responses((status = 204), (status = 403, body = crate::error::ErrorBody), (status = 404, body = crate::error::ErrorBody))
)]
async fn resolve_report(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ResolveReportRequest>,
) -> ApiResult<StatusCode> {
    user.require_admin()?;
    let new_status = match body.action.as_str() {
        "dismiss" => "dismissed",
        "takedown" => "actioned",
        _ => return Err(ApiError::bad_request("invalid_input", "action must be dismiss or takedown")),
    };
    let mut tx = state.db.begin().await?;
    let report =
        sqlx::query!("SELECT target_type, target_id FROM reports WHERE id = $1 AND status = 'open' FOR UPDATE", id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| ApiError::not_found("open report"))?;

    let mut affected_albums: Vec<Uuid> = Vec::new();
    if new_status == "actioned" {
        affected_albums =
            match report.target_type.as_str() {
                "track" => {
                    sqlx::query_scalar!(
                        "UPDATE tracks SET status = 'blocked', updated_at = now() WHERE id = $1 RETURNING album_id",
                        report.target_id
                    )
                    .fetch_all(&mut *tx)
                    .await?
                }
                "album" => sqlx::query_scalar!(
                    "UPDATE tracks SET status = 'blocked', updated_at = now() WHERE album_id = $1 RETURNING album_id",
                    report.target_id
                )
                .fetch_all(&mut *tx)
                .await?,
                "artist" => sqlx::query_scalar!(
                    "UPDATE tracks SET status = 'blocked', updated_at = now() WHERE artist_id = $1 RETURNING album_id",
                    report.target_id
                )
                .fetch_all(&mut *tx)
                .await?,
                _ => {
                    sqlx::query!(
                        "UPDATE playlists SET is_public = false, updated_at = now() WHERE id = $1",
                        report.target_id
                    )
                    .execute(&mut *tx)
                    .await?;
                    Vec::new()
                }
            };
    }
    let note = body.note.map(|n| n.trim().chars().take(2000).collect::<String>());
    sqlx::query!(
        "UPDATE reports SET status = $2, resolved_by = $3, resolution_note = $4, resolved_at = now() WHERE id = $1",
        id,
        new_status,
        user.id,
        note
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    affected_albums.sort_unstable();
    affected_albums.dedup();
    for album_id in affected_albums {
        indexing::reindex_album(&state, album_id).await;
    }
    if new_status == "actioned"
        && report.target_type == "playlist"
        && let Some(search) = &state.search
    {
        let _ = search.delete(nada_infra::search::IndexName::Playlists, &[report.target_id.to_string()]).await;
    }
    tracing::info!(report = %id, action = %body.action, moderator = %user.id, "laporan ditindaklanjuti");
    Ok(StatusCode::NO_CONTENT)
}
