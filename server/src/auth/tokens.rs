//! Access token JWT berumur pendek dan refresh token acak yang disimpan dalam bentuk hash.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::ApiError;

const ISSUER: &str = "nada";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub role: String,
    pub iat: i64,
    pub exp: i64,
    pub iss: String,
}

pub struct TokenService {
    encoding: EncodingKey,
    decoding: DecodingKey,
    validation: Validation,
    access_ttl: Duration,
}

impl TokenService {
    pub fn new(secret: &[u8], access_ttl: Duration) -> anyhow::Result<Self> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.set_issuer(&[ISSUER]);
        validation.set_required_spec_claims(&["exp", "sub", "iss"]);
        validation.leeway = 5;
        Ok(Self {
            encoding: EncodingKey::from_secret(secret)?,
            decoding: DecodingKey::from_secret(secret)?,
            validation,
            access_ttl,
        })
    }

    pub fn access_ttl(&self) -> Duration {
        self.access_ttl
    }

    pub fn issue_access(&self, user_id: Uuid, role: &str) -> Result<String, ApiError> {
        let now = nada_infra::now_unix();
        let claims = Claims {
            sub: user_id,
            role: role.to_string(),
            iat: now,
            exp: now + self.access_ttl.as_secs() as i64,
            iss: ISSUER.to_string(),
        };
        encode(&Header::new(Algorithm::HS256), &claims, &self.encoding).map_err(ApiError::internal)
    }

    pub fn verify_access(&self, token: &str) -> Result<Claims, ApiError> {
        decode::<Claims>(token, &self.decoding, &self.validation).map(|data| data.claims).map_err(|err| {
            match err.kind() {
                jsonwebtoken::errors::ErrorKind::ExpiredSignature => {
                    ApiError::unauthorized("token_expired", "access token expired")
                }
                _ => ApiError::unauthorized("invalid_token", "invalid access token"),
            }
        })
    }
}

/// 32 byte acak dalam base64url.
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::fill(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Refresh token baru: nilai acak (dikirim ke klien) dan hash-nya (disimpan di database).
pub fn new_refresh_token() -> (String, Vec<u8>) {
    let token = random_token();
    let hash = hash_token(&token);
    (token, hash)
}

pub fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> TokenService {
        TokenService::new(b"rahasia-tes-yang-panjangnya-lebih-dari-32-karakter", Duration::from_secs(60)).unwrap()
    }

    #[test]
    fn access_token_round_trip() {
        let svc = service();
        let id = Uuid::new_v4();
        let token = svc.issue_access(id, "artist").unwrap();
        let claims = svc.verify_access(&token).unwrap();
        assert_eq!(claims.sub, id);
        assert_eq!(claims.role, "artist");
    }

    #[test]
    fn rejects_foreign_and_tampered_tokens() {
        let svc = service();
        let other =
            TokenService::new(b"kunci-lain-yang-juga-lebih-dari-32-karakter!!", Duration::from_secs(60)).unwrap();
        let token = other.issue_access(Uuid::new_v4(), "admin").unwrap();
        assert_eq!(svc.verify_access(&token).unwrap_err().code, "invalid_token");
        assert_eq!(svc.verify_access("bukan.jwt.sama-sekali").unwrap_err().code, "invalid_token");
    }

    #[test]
    fn refresh_tokens_are_random_and_hashed() {
        let (a, hash_a) = new_refresh_token();
        let (b, _) = new_refresh_token();
        assert_ne!(a, b);
        assert_eq!(hash_token(&a), hash_a);
        assert_eq!(a.len(), 43);
    }
}
