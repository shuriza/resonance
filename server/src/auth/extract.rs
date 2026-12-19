use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use uuid::Uuid;

use crate::error::ApiError;
use crate::state::AppState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Listener,
    Artist,
    Admin,
}

impl Role {
    pub fn parse(value: &str) -> Self {
        match value {
            "admin" => Self::Admin,
            "artist" => Self::Artist,
            _ => Self::Listener,
        }
    }
}

/// Pengguna yang terautentikasi lewat header `Authorization: Bearer <access token>`.
#[derive(Clone, Copy, Debug)]
pub struct AuthUser {
    pub id: Uuid,
    pub role: Role,
}

impl AuthUser {
    pub fn require_admin(&self) -> Result<(), ApiError> {
        if self.role == Role::Admin { Ok(()) } else { Err(ApiError::forbidden("admin only")) }
    }
}

fn bearer(parts: &Parts) -> Option<&str> {
    parts.headers.get(AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ").map(str::trim).filter(|t| !t.is_empty())
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let token = bearer(parts).ok_or_else(|| ApiError::unauthorized("missing_token", "missing bearer token"))?;
        let claims = state.tokens.verify_access(token)?;
        Ok(AuthUser { id: claims.sub, role: Role::parse(&claims.role) })
    }
}

/// Seperti `AuthUser` tetapi opsional: endpoint publik yang menampilkan info tambahan (misalnya
/// status suka) bila pengguna masuk. Token yang dikirim tetapi tidak valid tetap ditolak.
pub struct MaybeAuth(pub Option<AuthUser>);

impl MaybeAuth {
    pub fn id(&self) -> Option<Uuid> {
        self.0.map(|u| u.id)
    }
}

impl FromRequestParts<AppState> for MaybeAuth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        if bearer(parts).is_none() {
            return Ok(MaybeAuth(None));
        }
        AuthUser::from_request_parts(parts, state).await.map(|u| MaybeAuth(Some(u)))
    }
}
