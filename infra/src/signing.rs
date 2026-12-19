//! URL bertanda tangan HMAC-SHA256 dengan masa berlaku. Dipakai untuk playlist HLS yang dilayani
//! server dan untuk penyimpanan berkas lokal saat pengembangan.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

#[derive(Clone)]
pub struct UrlSigner {
    key: Vec<u8>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SignatureError {
    #[error("tautan sudah kedaluwarsa")]
    Expired,
    #[error("tanda tangan tidak valid")]
    Invalid,
}

impl UrlSigner {
    pub fn new(secret: impl AsRef<[u8]>) -> Self {
        Self { key: secret.as_ref().to_vec() }
    }

    fn mac(&self) -> Hmac<Sha256> {
        Hmac::<Sha256>::new_from_slice(&self.key).expect("HMAC menerima kunci berapa pun panjangnya")
    }

    pub fn sign(&self, message: &str) -> String {
        let mut mac = self.mac();
        mac.update(message.as_bytes());
        URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
    }

    /// Perbandingan waktu-konstan.
    pub fn verify(&self, message: &str, signature: &str) -> bool {
        let Ok(tag) = URL_SAFE_NO_PAD.decode(signature) else {
            return false;
        };
        let mut mac = self.mac();
        mac.update(message.as_bytes());
        mac.verify_slice(&tag).is_ok()
    }

    /// Query string `exp=...&sig=...` yang mengikat metode HTTP, path, dan waktu kedaluwarsa.
    pub fn signed_query(&self, method: &str, path: &str, expires_at: i64) -> String {
        let sig = self.sign(&canonical(method, path, expires_at));
        format!("exp={expires_at}&sig={sig}")
    }

    pub fn verify_query(
        &self,
        method: &str,
        path: &str,
        expires_at: i64,
        signature: &str,
        now: i64,
    ) -> Result<(), SignatureError> {
        if !self.verify(&canonical(method, path, expires_at), signature) {
            return Err(SignatureError::Invalid);
        }
        if now > expires_at {
            return Err(SignatureError::Expired);
        }
        Ok(())
    }
}

fn canonical(method: &str, path: &str, expires_at: i64) -> String {
    format!("{}\n{path}\n{expires_at}", method.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_query_verifies_until_expiry() {
        let signer = UrlSigner::new("rahasia");
        let query = signer.signed_query("GET", "/v1/hls/abc/master.m3u8", 1_000);
        let sig = query.split("sig=").nth(1).unwrap();
        assert!(query.starts_with("exp=1000&sig="));
        assert_eq!(signer.verify_query("get", "/v1/hls/abc/master.m3u8", 1_000, sig, 999), Ok(()));
        assert_eq!(
            signer.verify_query("GET", "/v1/hls/abc/master.m3u8", 1_000, sig, 1_001),
            Err(SignatureError::Expired)
        );
    }

    #[test]
    fn tampering_is_rejected() {
        let signer = UrlSigner::new("rahasia");
        let query = signer.signed_query("GET", "/a", 50);
        let sig = query.split("sig=").nth(1).unwrap();
        assert_eq!(signer.verify_query("GET", "/b", 50, sig, 0), Err(SignatureError::Invalid));
        assert_eq!(signer.verify_query("PUT", "/a", 50, sig, 0), Err(SignatureError::Invalid));
        assert_eq!(signer.verify_query("GET", "/a", 51, sig, 0), Err(SignatureError::Invalid));
        assert_eq!(signer.verify_query("GET", "/a", 50, "bukan-base64!", 0), Err(SignatureError::Invalid));
        assert!(!UrlSigner::new("lain").verify("GET\n/a\n50", sig));
    }
}
