//! Verifikasi ID token Google dan Apple. Klien melakukan alur login di perangkat (Google Sign-In,
//! Sign in with Apple) lalu mengirim ID token; server memeriksa tanda tangan dengan JWKS penyedia,
//! issuer, audience (client ID aplikasi kita), masa berlaku, dan nonce bila dikirim.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;
use tokio::sync::RwLock;

use crate::error::ApiError;

const JWKS_MAX_AGE: Duration = Duration::from_secs(3600);
const JWKS_MIN_REFRESH: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Provider {
    Google,
    Apple,
}

impl Provider {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "google" => Some(Self::Google),
            "apple" => Some(Self::Apple),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Apple => "apple",
        }
    }

    fn jwks_url(self) -> &'static str {
        match self {
            Self::Google => "https://www.googleapis.com/oauth2/v3/certs",
            Self::Apple => "https://appleid.apple.com/auth/keys",
        }
    }

    fn token_url(self) -> &'static str {
        match self {
            Self::Google => "https://oauth2.googleapis.com/token",
            Self::Apple => "https://appleid.apple.com/auth/token",
        }
    }

    fn issuers(self) -> &'static [&'static str] {
        match self {
            Self::Google => &["https://accounts.google.com", "accounts.google.com"],
            Self::Apple => &["https://appleid.apple.com"],
        }
    }
}

#[derive(Debug, Clone)]
pub struct VerifiedIdentity {
    pub provider: Provider,
    pub subject: String,
    /// Hanya berisi email yang sudah diverifikasi penyedia.
    pub email: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IdClaims {
    sub: String,
    email: Option<String>,
    /// Google mengirim boolean, Apple kadang mengirim string `"true"`.
    email_verified: Option<serde_json::Value>,
    name: Option<String>,
    nonce: Option<String>,
}

struct CachedKeys {
    set: JwkSet,
    fetched_at: Instant,
}

pub struct OAuthVerifier {
    http: reqwest::Client,
    audiences: HashMap<Provider, Vec<String>>,
    keys: RwLock<HashMap<Provider, CachedKeys>>,
    /// Untuk tes: kunci tetap, tanpa mengambil JWKS dari internet.
    pinned: bool,
    /// Untuk tes: server tiruan pengganti endpoint token penyedia.
    token_url_override: Option<String>,
}

impl OAuthVerifier {
    pub fn new(google_client_ids: Vec<String>, apple_client_ids: Vec<String>) -> Self {
        Self {
            http: reqwest::Client::builder().timeout(Duration::from_secs(10)).build().unwrap_or_default(),
            audiences: HashMap::from([(Provider::Google, google_client_ids), (Provider::Apple, apple_client_ids)]),
            keys: RwLock::new(HashMap::new()),
            pinned: false,
            token_url_override: None,
        }
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// Tempat menukar authorization code dengan ID token.
    pub fn token_url(&self, provider: Provider) -> &str {
        self.token_url_override.as_deref().unwrap_or(provider.token_url())
    }

    pub fn with_token_url(mut self, url: String) -> Self {
        self.token_url_override = Some(url);
        self
    }

    pub fn with_pinned_keys(
        google_client_ids: Vec<String>,
        apple_client_ids: Vec<String>,
        keys: HashMap<Provider, JwkSet>,
    ) -> Self {
        let mut verifier = Self::new(google_client_ids, apple_client_ids);
        verifier.pinned = true;
        verifier.keys =
            RwLock::new(keys.into_iter().map(|(p, set)| (p, CachedKeys { set, fetched_at: Instant::now() })).collect());
        verifier
    }

    pub async fn verify(
        &self,
        provider: Provider,
        id_token: &str,
        nonce: Option<&str>,
    ) -> Result<VerifiedIdentity, ApiError> {
        let audiences = self.audiences.get(&provider).filter(|a| !a.is_empty()).ok_or_else(|| {
            ApiError::unavailable("oauth_not_configured", format!("{} sign-in is not configured", provider.as_str()))
        })?;
        let invalid = || ApiError::unauthorized("invalid_id_token", "invalid identity token");

        let header = decode_header(id_token).map_err(|_| invalid())?;
        if header.alg != Algorithm::RS256 {
            return Err(invalid());
        }
        let kid = header.kid.ok_or_else(invalid)?;
        let key = self.decoding_key(provider, &kid).await?.ok_or_else(invalid)?;

        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(audiences);
        validation.set_issuer(provider.issuers());
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.leeway = 30;
        let claims = decode::<IdClaims>(id_token, &key, &validation)
            .map_err(|err| match err.kind() {
                jsonwebtoken::errors::ErrorKind::ExpiredSignature => {
                    ApiError::unauthorized("id_token_expired", "identity token expired")
                }
                _ => invalid(),
            })?
            .claims;

        if let Some(expected) = nonce
            && claims.nonce.as_deref() != Some(expected)
        {
            return Err(ApiError::unauthorized("invalid_nonce", "nonce mismatch"));
        }
        let verified = match &claims.email_verified {
            Some(serde_json::Value::Bool(b)) => *b,
            Some(serde_json::Value::String(s)) => s == "true",
            _ => false,
        };
        Ok(VerifiedIdentity {
            provider,
            subject: claims.sub,
            email: claims.email.filter(|_| verified).map(|e| e.to_lowercase()),
            name: claims.name.filter(|n| !n.trim().is_empty()),
        })
    }

    async fn decoding_key(&self, provider: Provider, kid: &str) -> Result<Option<DecodingKey>, ApiError> {
        {
            let keys = self.keys.read().await;
            if let Some(cached) = keys.get(&provider) {
                let fresh = self.pinned || cached.fetched_at.elapsed() < JWKS_MAX_AGE;
                if let Some(jwk) = cached.set.find(kid).filter(|_| fresh) {
                    return Ok(DecodingKey::from_jwk(jwk).ok());
                }
                // Kid tidak dikenal: mungkin penyedia baru merotasi kunci. Jangan refetch terlalu sering.
                if self.pinned || cached.fetched_at.elapsed() < JWKS_MIN_REFRESH {
                    return Ok(None);
                }
            }
        }
        let set: JwkSet = self
            .http
            .get(provider.jwks_url())
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| ApiError::unavailable("oauth_unreachable", format!("cannot fetch signing keys: {e}")))?
            .json()
            .await
            .map_err(ApiError::internal)?;
        let key = set.find(kid).and_then(|jwk| DecodingKey::from_jwk(jwk).ok());
        self.keys.write().await.insert(provider, CachedKeys { set, fetched_at: Instant::now() });
        Ok(key)
    }
}
