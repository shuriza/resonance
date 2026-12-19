//! Hash password dengan Argon2id. Dijalankan di thread blocking karena sengaja berat.

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};

use crate::error::ApiError;

pub const MIN_LENGTH: usize = 8;
pub const MAX_LENGTH: usize = 256;

pub fn validate(password: &str) -> Result<(), ApiError> {
    let len = password.chars().count();
    if len < MIN_LENGTH {
        return Err(ApiError::bad_request(
            "weak_password",
            format!("password must be at least {MIN_LENGTH} characters"),
        ));
    }
    if len > MAX_LENGTH {
        return Err(ApiError::bad_request("invalid_input", "password is too long"));
    }
    Ok(())
}

pub async fn hash(password: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || {
        Argon2::default().hash_password(password.as_bytes()).map(|h| h.to_string()).map_err(ApiError::internal)
    })
    .await
    .map_err(ApiError::internal)?
}

pub async fn verify(password: String, stored: String) -> Result<bool, ApiError> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&stored).map_err(ApiError::internal)?;
        Ok(Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
    })
    .await
    .map_err(ApiError::internal)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn hashes_and_verifies() {
        let stored = hash("kata-sandi-panjang".into()).await.unwrap();
        assert!(stored.starts_with("$argon2id$"));
        assert!(verify("kata-sandi-panjang".into(), stored.clone()).await.unwrap());
        assert!(!verify("salah".into(), stored).await.unwrap());
    }

    #[test]
    fn rejects_short_passwords() {
        assert!(validate("pendek").is_err());
        assert!(validate("cukup-panjang").is_ok());
    }
}
