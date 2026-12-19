use axum::Json;
use axum::extract::{FromRef, State};
use axum::http::StatusCode;
use serde::Serialize;
use serde_json::{Value, json};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::state::AppState;

/// Yang tersedia di server ini. UI menyembunyikan bagian yang tidak ada.
#[derive(Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Features {
    /// Akun, studio musisi, dan sinkronisasi antarperangkat. Tidak ada tanpa database.
    pub accounts: bool,
}

impl FromRef<AppState> for Features {
    fn from_ref(_: &AppState) -> Self {
        Self { accounts: true }
    }
}

pub fn router<S>() -> OpenApiRouter<S>
where
    S: Clone + Send + Sync + 'static,
    Features: FromRef<S>,
{
    OpenApiRouter::new().routes(routes!(features))
}

#[utoipa::path(get, path = "/features", tag = "server", responses((status = 200, body = Features)))]
async fn features(State(features): State<Features>) -> Json<Features> {
    Json(features)
}

/// Proses hidup (untuk liveness probe).
pub async fn healthz() -> &'static str {
    "ok"
}

/// Siap melayani: database dan Redis (bila dikonfigurasi) bisa dihubungi.
pub async fn readyz(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let db = sqlx::query_scalar!("SELECT 1 AS \"one!\"").fetch_one(&state.db).await.is_ok();
    let redis = match &state.redis {
        Some(conn) => {
            let mut conn = conn.clone();
            redis::cmd("PING").query_async::<String>(&mut conn).await.is_ok()
        }
        None => true,
    };
    let search = match &state.search {
        Some(client) => client.healthy().await,
        None => true,
    };
    let ok = db && redis;
    let status = if ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    // Pencarian tidak memblokir kesiapan karena ada cadangan Postgres.
    (status, Json(json!({ "database": db, "redis": redis, "search": search })))
}
