//! Masuk lewat Google dan Apple dengan alur authorization code yang ditangani server, sama untuk web,
//! desktop, dan ponsel:
//!
//! 1. Aplikasi membuka `/auth/oauth/{provider}/start` di browser, membawa PKCE miliknya.
//! 2. Server meneruskan ke penyedia; penyedia kembali ke `/auth/oauth/{provider}/callback`.
//! 3. Server menukar kode penyedia (rahasia klien tidak pernah ada di aplikasi), lalu mengembalikan
//!    kode sekali pakai ke aplikasi.
//! 4. Aplikasi menukar kode itu dengan sesi di `/auth/oauth/token`, membuktikan PKCE-nya.

use std::time::Duration;

use axum::Form;
use axum::Json;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use url::Url;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::auth::oauth::Provider;
use crate::auth::tokens;
use crate::config::{AppleWebClient, Config};
use crate::dto::AuthResponse;
use crate::error::{ApiError, ApiResult};
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::routes::auth::{find_or_create_oauth_user, session_response};
use crate::state::AppState;

/// Waktu untuk menyelesaikan layar masuk penyedia.
const FLOW_TTL_SECS: i64 = 10 * 60;
/// Waktu aplikasi menukar kode sekali pakai.
const CODE_TTL: time::Duration = time::Duration::seconds(60);
/// Path di aplikasi web dan loopback desktop yang menerima kode.
const APP_CALLBACK_PATH: &str = "/masuk/selesai";
/// Skema khusus aplikasi ponsel.
const MOBILE_REDIRECT: &str = "id.nada.player://masuk";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(providers))
        .routes(routes!(start))
        .routes(routes!(callback_get, callback_post))
        .routes(routes!(exchange))
}

#[derive(Serialize, ToSchema)]
pub struct OAuthProviders {
    pub google: bool,
    pub apple: bool,
}

#[utoipa::path(
    get, path = "/auth/oauth/providers", tag = "auth",
    responses((status = 200, description = "Penyedia yang dikonfigurasi di server ini", body = OAuthProviders))
)]
async fn providers(State(state): State<AppState>) -> Json<OAuthProviders> {
    Json(OAuthProviders { google: state.config.google_web.is_some(), apple: state.config.apple_web.is_some() })
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StartParams {
    /// Tempat aplikasi menerima kode: halaman `/masuk/selesai` di origin web terdaftar atau di
    /// `http://127.0.0.1:<port>`, atau `id.nada.player://masuk` di ponsel.
    pub redirect_uri: String,
    /// `base64url(sha256(code_verifier))` milik aplikasi.
    pub code_challenge: String,
    /// Nilai acak dari aplikasi, dikembalikan apa adanya.
    pub state: String,
    pub locale: Option<String>,
}

/// Dititipkan ke penyedia sebagai `state`, ditandatangani agar tidak bisa diubah di perjalanan.
#[derive(Serialize, Deserialize)]
struct Flow {
    provider: String,
    redirect_uri: String,
    code_challenge: String,
    app_state: String,
    locale: Option<String>,
    nonce: String,
    expires_at: i64,
}

impl Flow {
    fn seal(&self, state: &AppState) -> String {
        let body = URL_SAFE_NO_PAD.encode(serde_json::to_vec(self).expect("Flow selalu bisa diserialisasi"));
        let signature = state.flow_signer.sign(&body);
        format!("{body}.{signature}")
    }

    fn open(state: &AppState, provider: Provider, sealed: &str) -> ApiResult<Self> {
        let invalid = || ApiError::bad_request("invalid_oauth_state", "sign-in session is invalid or expired");
        let (body, signature) = sealed.split_once('.').ok_or_else(invalid)?;
        if !state.flow_signer.verify(body, signature) {
            return Err(invalid());
        }
        let flow: Self =
            URL_SAFE_NO_PAD.decode(body).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).ok_or_else(invalid)?;
        if flow.provider != provider.as_str() || flow.expires_at < nada_infra::now_unix() {
            return Err(invalid());
        }
        Ok(flow)
    }

    /// Kembali ke aplikasi dengan `code` atau `error`.
    fn back_to_app(&self, key: &str, value: &str) -> Redirect {
        let separator = if self.redirect_uri.contains('?') { '&' } else { '?' };
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair(key, value)
            .append_pair("state", &self.app_state)
            .finish();
        Redirect::to(&format!("{}{separator}{query}", self.redirect_uri))
    }
}

/// Hanya tujuan milik aplikasi sendiri, supaya kode tidak bisa dikirim ke situs lain.
fn allowed_redirect(config: &Config, redirect_uri: &str) -> bool {
    if redirect_uri == MOBILE_REDIRECT {
        return true;
    }
    let Ok(url) = Url::parse(redirect_uri) else { return false };
    if url.path() != APP_CALLBACK_PATH
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
    {
        return false;
    }
    let loopback = url.scheme() == "http" && url.host_str() == Some("127.0.0.1") && url.port().is_some();
    loopback || config.http.cors_origins.contains(&url.origin().ascii_serialization())
}

fn callback_url(config: &Config, provider: Provider) -> String {
    format!("{}/v1/auth/oauth/{}/callback", config.public_base_url, provider.as_str())
}

fn parse_provider(name: &str) -> ApiResult<Provider> {
    Provider::parse(name).ok_or_else(|| ApiError::not_found("provider"))
}

fn not_configured(provider: Provider) -> ApiError {
    ApiError::unavailable("oauth_not_configured", format!("{} sign-in is not configured", provider.as_str()))
}

#[utoipa::path(
    get, path = "/auth/oauth/{provider}/start", tag = "auth",
    params(("provider" = String, Path, description = "`google` atau `apple`"), StartParams),
    responses(
        (status = 303, description = "Diteruskan ke layar masuk penyedia"),
        (status = 400, body = crate::error::ErrorBody),
        (status = 503, description = "Penyedia belum dikonfigurasi (`oauth_not_configured`)", body = crate::error::ErrorBody),
    )
)]
async fn start(
    State(state): State<AppState>,
    ApiPath(provider): ApiPath<String>,
    ApiQuery(params): ApiQuery<StartParams>,
) -> ApiResult<Redirect> {
    let provider = parse_provider(&provider)?;
    if !allowed_redirect(&state.config, &params.redirect_uri) {
        return Err(ApiError::bad_request("invalid_redirect", "redirect_uri is not allowed"));
    }
    let challenge_ok = URL_SAFE_NO_PAD.decode(&params.code_challenge).is_ok_and(|raw| raw.len() == 32);
    if !challenge_ok || params.state.is_empty() || params.state.len() > 128 {
        return Err(ApiError::bad_request("invalid_input", "invalid code_challenge or state"));
    }
    let (client_id, endpoint, scope) = match provider {
        Provider::Google => {
            let client = state.config.google_web.as_ref().ok_or_else(|| not_configured(provider))?;
            (&client.client_id, "https://accounts.google.com/o/oauth2/v2/auth", "openid email profile")
        }
        Provider::Apple => {
            let client = state.config.apple_web.as_ref().ok_or_else(|| not_configured(provider))?;
            (&client.client_id, "https://appleid.apple.com/auth/authorize", "name email")
        }
    };
    let flow = Flow {
        provider: provider.as_str().into(),
        redirect_uri: params.redirect_uri,
        code_challenge: params.code_challenge,
        app_state: params.state,
        locale: params.locale,
        nonce: tokens::random_token(),
        expires_at: nada_infra::now_unix() + FLOW_TTL_SECS,
    };
    let mut url = Url::parse(endpoint).expect("alamat penyedia statis");
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &callback_url(&state.config, provider))
        .append_pair("response_type", "code")
        .append_pair("scope", scope)
        .append_pair("nonce", &flow.nonce)
        .append_pair("state", &flow.seal(&state));
    match provider {
        Provider::Google => url.query_pairs_mut().append_pair("prompt", "select_account"),
        // Apple hanya mengirim nama dan email lewat form_post.
        Provider::Apple => url.query_pairs_mut().append_pair("response_mode", "form_post"),
    };
    Ok(Redirect::to(url.as_str()))
}

#[derive(Deserialize, ToSchema)]
pub struct CallbackParams {
    state: String,
    code: Option<String>,
    error: Option<String>,
    /// JSON dari Apple berisi nama, hanya pada login pertama.
    user: Option<String>,
}

#[utoipa::path(
    get, path = "/auth/oauth/{provider}/callback", tag = "auth",
    params(("provider" = String, Path)),
    responses((status = 303, description = "Kembali ke aplikasi dengan `code` atau `error`"))
)]
async fn callback_get(
    State(state): State<AppState>,
    ApiPath(provider): ApiPath<String>,
    Query(params): Query<CallbackParams>,
) -> ApiResult<Response> {
    callback(state, &provider, params).await
}

#[utoipa::path(
    post, path = "/auth/oauth/{provider}/callback", tag = "auth",
    params(("provider" = String, Path)),
    request_body(content = CallbackParams, content_type = "application/x-www-form-urlencoded"),
    responses((status = 303, description = "Kembali ke aplikasi dengan `code` atau `error`"))
)]
async fn callback_post(
    State(state): State<AppState>,
    ApiPath(provider): ApiPath<String>,
    Form(params): Form<CallbackParams>,
) -> ApiResult<Response> {
    callback(state, &provider, params).await
}

async fn callback(state: AppState, provider: &str, params: CallbackParams) -> ApiResult<Response> {
    let provider = parse_provider(provider)?;
    let flow = Flow::open(&state, provider, &params.state)?;
    let Some(code) = params.code.filter(|_| params.error.is_none()) else {
        return Ok(flow.back_to_app("error", "oauth_cancelled").into_response());
    };
    let result = async {
        let id_token = exchange_provider_code(&state, provider, &code).await?;
        let identity = state.oauth.verify(provider, &id_token, Some(&flow.nonce)).await?;
        let name = params.user.as_deref().and_then(apple_name);
        let user_id = find_or_create_oauth_user(&state, &identity, name.as_deref(), flow.locale.as_deref()).await?;
        issue_app_code(&state, user_id, &flow.code_challenge).await
    }
    .await;
    Ok(match result {
        Ok(code) => flow.back_to_app("code", &code),
        Err(err) => {
            tracing::warn!(provider = provider.as_str(), code = err.code, message = %err.message, "masuk lewat penyedia gagal");
            // Kode galat yang punya penjelasan sendiri di aplikasi diteruskan, sisanya umum.
            flow.back_to_app("error", if err.code == "account_exists" { "account_exists" } else { "oauth_failed" })
        }
    }
    .into_response())
}

/// `{"name":{"firstName":"Bayu","lastName":"Aji"}}`
fn apple_name(user: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(user).ok()?;
    let part = |key: &str| value["name"][key].as_str().unwrap_or_default().trim().to_string();
    let name = format!("{} {}", part("firstName"), part("lastName")).trim().to_string();
    (!name.is_empty()).then_some(name)
}

async fn exchange_provider_code(state: &AppState, provider: Provider, code: &str) -> ApiResult<String> {
    let (client_id, client_secret) = match provider {
        Provider::Google => {
            let client = state.config.google_web.as_ref().ok_or_else(|| not_configured(provider))?;
            (client.client_id.clone(), client.client_secret.clone())
        }
        Provider::Apple => {
            let client = state.config.apple_web.as_ref().ok_or_else(|| not_configured(provider))?;
            (client.client_id.clone(), apple_client_secret(client)?)
        }
    };
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "authorization_code")
        .append_pair("code", code)
        .append_pair("redirect_uri", &callback_url(&state.config, provider))
        .append_pair("client_id", &client_id)
        .append_pair("client_secret", &client_secret)
        .finish();
    #[derive(Deserialize)]
    struct TokenResponse {
        id_token: String,
    }
    let response = state
        .oauth
        .http()
        .post(state.oauth.token_url(provider))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| ApiError::unavailable("oauth_unreachable", format!("token endpoint unreachable: {e}")))?;
    let status = response.status();
    if !status.is_success() {
        let detail = response.text().await.unwrap_or_default();
        return Err(ApiError::unauthorized("oauth_exchange_failed", format!("{status}: {detail:.200}")));
    }
    Ok(response.json::<TokenResponse>().await.map_err(ApiError::internal)?.id_token)
}

/// Apple memakai JWT ES256 berumur pendek sebagai rahasia klien.
fn apple_client_secret(client: &AppleWebClient) -> ApiResult<String> {
    let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::ES256);
    header.kid = Some(client.key_id.clone());
    let now = nada_infra::now_unix();
    let claims = serde_json::json!({
        "iss": client.team_id, "sub": client.client_id, "aud": "https://appleid.apple.com", "iat": now, "exp": now + 300,
    });
    let key = jsonwebtoken::EncodingKey::from_ec_pem(client.private_key.as_bytes()).map_err(ApiError::internal)?;
    jsonwebtoken::encode(&header, &claims, &key).map_err(ApiError::internal)
}

async fn issue_app_code(state: &AppState, user_id: uuid::Uuid, code_challenge: &str) -> ApiResult<String> {
    let code = tokens::random_token();
    let mut tx = state.db.begin().await?;
    sqlx::query!("DELETE FROM oauth_codes WHERE expires_at < now()").execute(&mut *tx).await?;
    sqlx::query!(
        "INSERT INTO oauth_codes (code_hash, user_id, code_challenge, expires_at) VALUES ($1, $2, $3, $4)",
        tokens::hash_token(&code),
        user_id,
        code_challenge,
        OffsetDateTime::now_utc() + CODE_TTL
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(code)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeRequest {
    pub code: String,
    pub code_verifier: String,
}

#[utoipa::path(
    post, path = "/auth/oauth/token", tag = "auth",
    request_body = ExchangeRequest,
    responses(
        (status = 200, body = AuthResponse),
        (status = 401, description = "Kode salah, sudah dipakai, atau kedaluwarsa (`invalid_code`)", body = crate::error::ErrorBody),
    )
)]
async fn exchange(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<ExchangeRequest>,
) -> ApiResult<Json<AuthResponse>> {
    let invalid = || ApiError::unauthorized("invalid_code", "code is invalid or expired");
    // Dihapus saat dibaca: percobaan dengan verifier salah pun menghanguskan kodenya.
    let row = sqlx::query!(
        "DELETE FROM oauth_codes WHERE code_hash = $1 RETURNING user_id, code_challenge, expires_at",
        tokens::hash_token(&body.code)
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(invalid)?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(body.code_verifier.as_bytes()));
    if row.expires_at < OffsetDateTime::now_utc() || challenge != row.code_challenge {
        return Err(invalid());
    }
    Ok(Json(session_response(&state, row.user_id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_own_redirects_are_allowed() {
        let mut config = Config::for_tests("unused".into());
        config.http.cors_origins = vec!["https://nada.id".into(), "http://localhost:5173".into()];
        for ok in [
            "https://nada.id/masuk/selesai",
            "http://localhost:5173/masuk/selesai",
            "http://127.0.0.1:49152/masuk/selesai",
            "id.nada.player://masuk",
        ] {
            assert!(allowed_redirect(&config, ok), "{ok}");
        }
        for bad in [
            "https://jahat.id/masuk/selesai",
            "https://nada.id/lain",
            "https://nada.id.jahat.id/masuk/selesai",
            "https://nada.id@jahat.id/masuk/selesai",
            "https://orang@nada.id/masuk/selesai",
            "https://nada.id/masuk/selesai?lanjut=https://jahat.id",
            "https://127.0.0.1:1/masuk/selesai",
            "http://127.0.0.1.jahat.id:80/masuk/selesai",
            "javascript:alert(1)",
            "",
        ] {
            assert!(!allowed_redirect(&config, bad), "{bad}");
        }
    }

    #[test]
    fn apple_name_is_joined() {
        assert_eq!(apple_name(r#"{"name":{"firstName":"Bayu","lastName":"Aji"}}"#).as_deref(), Some("Bayu Aji"));
        assert_eq!(apple_name(r#"{"name":{"firstName":"Bayu"}}"#).as_deref(), Some("Bayu"));
        assert_eq!(apple_name(r#"{"email":"x@y.id"}"#), None);
        assert_eq!(apple_name("bukan json"), None);
    }
}
