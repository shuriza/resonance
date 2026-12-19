//! Daftar, masuk (email, Google, Apple), perbarui token, dan keluar.

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Json, response::IntoResponse};
use serde::Deserialize;
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::oauth::{Provider, VerifiedIdentity};
use crate::auth::{password, tokens};
use crate::dto::{AuthResponse, TokensDto, UserDto, required_text};
use crate::error::{ApiError, ApiResult};
use crate::extract::{ApiJson, ApiPath};
use crate::state::AppState;

/// Berapa lama token yang baru dirotasi masih diterima sebelum dianggap dicuri.
const REFRESH_REUSE_GRACE: Duration = Duration::seconds(30);

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(register))
        .routes(routes!(login))
        .routes(routes!(refresh))
        .routes(routes!(logout))
        .routes(routes!(oauth_login))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RegisterRequest {
    pub email: String,
    pub password: String,
    pub name: String,
    /// `id` (bawaan) atau `en`.
    pub locale: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OAuthRequest {
    pub id_token: String,
    pub nonce: Option<String>,
    /// Apple hanya memberi nama ke aplikasi pada login pertama, jadi klien meneruskannya.
    pub name: Option<String>,
    pub locale: Option<String>,
}

pub fn normalize_email(email: &str) -> Result<String, ApiError> {
    let email = email.trim().to_lowercase();
    let valid = email.len() <= 254
        && !email.contains(char::is_whitespace)
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
        });
    if valid { Ok(email) } else { Err(ApiError::bad_request("invalid_email", "invalid email address")) }
}

fn normalize_locale(locale: Option<&str>) -> &'static str {
    match locale {
        Some("en") => "en",
        _ => "id",
    }
}

#[utoipa::path(
    post, path = "/auth/register", tag = "auth",
    request_body = RegisterRequest,
    responses(
        (status = 201, body = AuthResponse),
        (status = 409, description = "Email sudah terdaftar (`email_taken`)", body = crate::error::ErrorBody),
    )
)]
async fn register(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<RegisterRequest>,
) -> ApiResult<impl IntoResponse> {
    let email = normalize_email(&body.email)?;
    let name = required_text(&body.name, "name", 100)?;
    password::validate(&body.password)?;
    let hash = password::hash(body.password).await?;
    let role = if state.config.admin_emails.contains(&email) { "admin" } else { "listener" };
    let locale = normalize_locale(body.locale.as_deref());

    let user_id = sqlx::query_scalar!(
        "INSERT INTO users (email, name, password_hash, role, locale) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (email) DO NOTHING RETURNING id",
        email,
        name,
        hash,
        role,
        locale
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::conflict("email_taken", "email is already registered"))?;

    let response = session_response(&state, user_id).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

#[utoipa::path(
    post, path = "/auth/login", tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, body = AuthResponse),
        (status = 401, description = "Email atau password salah (`invalid_credentials`)", body = crate::error::ErrorBody),
    )
)]
async fn login(State(state): State<AppState>, ApiJson(body): ApiJson<LoginRequest>) -> ApiResult<Json<AuthResponse>> {
    let invalid = || ApiError::unauthorized("invalid_credentials", "invalid email or password");
    let email = normalize_email(&body.email).map_err(|_| invalid())?;
    let row =
        sqlx::query!("SELECT id, password_hash FROM users WHERE email = $1", email).fetch_optional(&state.db).await?;
    // Tetap jalankan verifikasi pada akun yang tidak ada agar waktu respons tidak membocorkan
    // email mana yang terdaftar.
    let (user_id, stored) = match row {
        Some(r) => (Some(r.id), r.password_hash),
        None => (None, None),
    };
    let stored = stored.unwrap_or_else(|| DUMMY_HASH.to_string());
    let ok = password::verify(body.password, stored).await?;
    let user_id = user_id.filter(|_| ok).ok_or_else(invalid)?;

    if state.config.admin_emails.contains(&email) {
        sqlx::query!("UPDATE users SET role = 'admin' WHERE id = $1 AND role <> 'admin'", user_id)
            .execute(&state.db)
            .await?;
    }
    Ok(Json(session_response(&state, user_id).await?))
}

/// Hash Argon2 dari string acak, dipakai untuk menyamakan waktu respons login.
const DUMMY_HASH: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$bmFkYS1kdW1teS1zYWx0$jkT7lO9zbsH1y2ywYLW1P4cTKX5yC4n5U1hSrLw8D8I";

#[utoipa::path(
    post, path = "/auth/refresh", tag = "auth",
    request_body = RefreshRequest,
    responses(
        (status = 200, body = TokensDto),
        (status = 401, description = "Refresh token tidak valid, kedaluwarsa, atau sudah dipakai", body = crate::error::ErrorBody),
    )
)]
async fn refresh(State(state): State<AppState>, ApiJson(body): ApiJson<RefreshRequest>) -> ApiResult<Json<TokensDto>> {
    let invalid = || ApiError::unauthorized("invalid_refresh_token", "invalid refresh token");
    let hash = tokens::hash_token(&body.refresh_token);
    let mut tx = state.db.begin().await?;
    let row = sqlx::query!(
        r#"SELECT rt.id, rt.user_id, rt.family_id, rt.expires_at, rt.revoked_at, rt.replaced_by, u.role,
                  EXISTS (SELECT 1 FROM refresh_tokens active
                          WHERE active.family_id = rt.family_id AND active.revoked_at IS NULL) AS "session_active!"
           FROM refresh_tokens rt JOIN users u ON u.id = rt.user_id
           WHERE rt.token_hash = $1 FOR UPDATE OF rt"#,
        hash
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(invalid)?;

    // Dua tab yang memperbarui bersamaan, atau jawaban yang hilang di jaringan seluler, membuat klien
    // sah mengirim token yang baru saja dirotasi. Itu diterima sebentar selama sesinya masih aktif.
    let just_rotated = row.session_active
        && row.replaced_by.is_some()
        && row.revoked_at.is_some_and(|at| OffsetDateTime::now_utc() - at < REFRESH_REUSE_GRACE);
    if row.revoked_at.is_some() && !just_rotated {
        // Token lama dipakai ulang: anggap bocor dan cabut seluruh sesi ini.
        sqlx::query!(
            "UPDATE refresh_tokens SET revoked_at = now() WHERE family_id = $1 AND revoked_at IS NULL",
            row.family_id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        tracing::warn!(user_id = %row.user_id, "refresh token dipakai ulang, sesi dicabut");
        return Err(invalid());
    }
    if row.expires_at < OffsetDateTime::now_utc() {
        return Err(invalid());
    }

    let (token, token_hash) = tokens::new_refresh_token();
    let expires_at = OffsetDateTime::now_utc() + state.config.refresh_ttl;
    let new_id = sqlx::query_scalar!(
        "INSERT INTO refresh_tokens (user_id, family_id, token_hash, expires_at) VALUES ($1, $2, $3, $4) RETURNING id",
        row.user_id,
        row.family_id,
        token_hash,
        expires_at
    )
    .fetch_one(&mut *tx)
    .await?;
    // `COALESCE` menjaga batas waktu tenggang tetap dihitung dari rotasi pertama.
    sqlx::query!(
        "UPDATE refresh_tokens SET revoked_at = COALESCE(revoked_at, now()), replaced_by = $2 WHERE id = $1",
        row.id,
        new_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(TokensDto {
        access_token: state.tokens.issue_access(row.user_id, &row.role)?,
        refresh_token: token,
        expires_in: state.tokens.access_ttl().as_secs(),
        token_type: "Bearer",
    }))
}

#[utoipa::path(
    post, path = "/auth/logout", tag = "auth",
    request_body = RefreshRequest,
    responses((status = 204, description = "Sesi dicabut"))
)]
async fn logout(State(state): State<AppState>, ApiJson(body): ApiJson<RefreshRequest>) -> ApiResult<StatusCode> {
    let hash = tokens::hash_token(&body.refresh_token);
    sqlx::query!(
        "UPDATE refresh_tokens SET revoked_at = now()
         WHERE family_id = (SELECT family_id FROM refresh_tokens WHERE token_hash = $1) AND revoked_at IS NULL",
        hash
    )
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/auth/oauth/{provider}", tag = "auth",
    params(("provider" = String, Path, description = "`google` atau `apple`")),
    request_body = OAuthRequest,
    responses(
        (status = 200, body = AuthResponse),
        (status = 401, description = "ID token tidak valid", body = crate::error::ErrorBody),
        (status = 409, description = "Email sudah dipakai akun lain yang belum ditautkan (`account_exists`)", body = crate::error::ErrorBody),
    )
)]
async fn oauth_login(
    State(state): State<AppState>,
    ApiPath(provider): ApiPath<String>,
    ApiJson(body): ApiJson<OAuthRequest>,
) -> ApiResult<Json<AuthResponse>> {
    let provider = Provider::parse(&provider).ok_or_else(|| ApiError::not_found("provider"))?;
    let identity = state.oauth.verify(provider, &body.id_token, body.nonce.as_deref()).await?;
    let user_id = find_or_create_oauth_user(&state, &identity, body.name.as_deref(), body.locale.as_deref()).await?;
    Ok(Json(session_response(&state, user_id).await?))
}

/// `name` dari aplikasi (Apple hanya memberinya di login pertama); nama di ID token jadi cadangan.
pub async fn find_or_create_oauth_user(
    state: &AppState,
    identity: &VerifiedIdentity,
    name: Option<&str>,
    locale: Option<&str>,
) -> ApiResult<Uuid> {
    let provider = identity.provider.as_str();
    if let Some(user_id) = sqlx::query_scalar!(
        "SELECT user_id FROM user_identities WHERE provider = $1 AND subject = $2",
        provider,
        identity.subject
    )
    .fetch_optional(&state.db)
    .await?
    {
        return Ok(user_id);
    }

    let email = identity.email.clone().ok_or_else(|| {
        ApiError::bad_request("email_required", "the identity provider did not share a verified email")
    })?;
    let mut tx = state.db.begin().await?;
    let existing =
        sqlx::query!("SELECT id, password_hash FROM users WHERE email = $1", email).fetch_optional(&mut *tx).await?;
    let user_id = match existing {
        // Akun email+password yang sudah ada tidak ditautkan otomatis: pemilik harus masuk dengan
        // password dulu, supaya akun tidak bisa diambil alih lewat email yang sama di penyedia lain.
        Some(user) if user.password_hash.is_some() => {
            return Err(ApiError::conflict("account_exists", "sign in with your password first"));
        }
        Some(user) => user.id,
        None => {
            let name = name
                .or(identity.name.as_deref())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(|n| n.chars().take(100).collect::<String>())
                .unwrap_or_else(|| email.split('@').next().unwrap_or("Pendengar").to_string());
            let role = if state.config.admin_emails.contains(&email) { "admin" } else { "listener" };
            sqlx::query_scalar!(
                "INSERT INTO users (email, name, role, locale) VALUES ($1, $2, $3, $4) RETURNING id",
                email,
                name,
                role,
                normalize_locale(locale)
            )
            .fetch_one(&mut *tx)
            .await?
        }
    };
    sqlx::query!(
        "INSERT INTO user_identities (provider, subject, user_id) VALUES ($1, $2, $3)",
        provider,
        identity.subject,
        user_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(user_id)
}

/// Buat sesi baru (family refresh token baru) dan kembalikan profil pengguna.
pub async fn session_response(state: &AppState, user_id: Uuid) -> ApiResult<AuthResponse> {
    let user = load_user(state, user_id).await?;
    let (token, hash) = tokens::new_refresh_token();
    let expires_at = OffsetDateTime::now_utc() + state.config.refresh_ttl;
    sqlx::query!(
        "INSERT INTO refresh_tokens (user_id, family_id, token_hash, expires_at) VALUES ($1, $2, $3, $4)",
        user_id,
        Uuid::new_v4(),
        hash,
        expires_at
    )
    .execute(&state.db)
    .await?;
    let tokens = TokensDto {
        access_token: state.tokens.issue_access(user_id, &user.role)?,
        refresh_token: token,
        expires_in: state.tokens.access_ttl().as_secs(),
        token_type: "Bearer",
    };
    Ok(AuthResponse { user, tokens })
}

pub async fn load_user(state: &AppState, user_id: Uuid) -> ApiResult<UserDto> {
    let row = sqlx::query!(
        r#"SELECT u.id, u.email, u.name, u.role, u.plan, u.locale, u.created_at,
                  u.password_hash IS NOT NULL AS "has_password!", a.id AS "artist_id?"
           FROM users u LEFT JOIN artists a ON a.user_id = u.id WHERE u.id = $1"#,
        user_id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::unauthorized("account_deleted", "account no longer exists"))?;
    Ok(UserDto {
        id: row.id,
        email: row.email,
        name: row.name,
        role: row.role,
        plan: row.plan,
        locale: row.locale,
        has_password: row.has_password,
        artist_id: row.artist_id,
        created_at: row.created_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_normalization() {
        assert_eq!(normalize_email("  Sari@Contoh.ID ").unwrap(), "sari@contoh.id");
        for bad in ["", "tanpa-at", "a@b", "a @b.id", "@b.id", "a@.id", "a@b."] {
            assert!(normalize_email(bad).is_err(), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn dummy_hash_is_valid_argon2() {
        assert!(!password::verify("apa saja".into(), DUMMY_HASH.into()).await.unwrap());
    }
}
