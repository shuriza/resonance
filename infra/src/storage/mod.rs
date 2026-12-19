//! Object storage. Produksi memakai layanan kompatibel S3 (Cloudflare R2, AWS S3, MinIO, dsb.);
//! pengembangan lokal boleh memakai folder biasa yang dilayani server lewat URL bertanda tangan.
//!
//! Klien tidak pernah menerima kredensial storage: unggahan dan unduhan memakai URL presigned
//! yang kedaluwarsa. Kunci di bawah `public/` (sampul, avatar) boleh diakses tanpa tanda tangan.

mod fs;
mod s3;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;

pub use fs::FsStorage;
pub use s3::{S3Config, S3Storage};

use crate::{env_optional, env_required};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("objek tidak ditemukan: {0}")]
    NotFound(String),
    #[error("kunci objek tidak valid: {0}")]
    InvalidKey(String),
    #[error("storage membalas {status}: {body}")]
    Remote { status: u16, body: String },
    #[error("gagal menghubungi storage: {0}")]
    Http(#[from] reqwest::Error),
    #[error("I/O storage: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone)]
pub enum Storage {
    S3(Arc<S3Storage>),
    Fs(Arc<FsStorage>),
}

impl Storage {
    /// Konfigurasi dari variabel lingkungan `STORAGE_BACKEND` (`s3` atau `fs`, bawaan `fs`).
    ///
    /// - `s3`: `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY`, `S3_SECRET_KEY`,
    ///   `S3_PATH_STYLE` (bawaan `true`), `PUBLIC_ASSET_BASE_URL` (URL CDN untuk `public/`).
    /// - `fs`: `STORAGE_DIR`, `PUBLIC_BASE_URL` (URL server), `STORAGE_SIGNING_SECRET`.
    pub fn from_env() -> anyhow::Result<Self> {
        let backend = env_optional("STORAGE_BACKEND").unwrap_or_else(|| "fs".into());
        match backend.as_str() {
            "s3" => {
                let config = S3Config {
                    endpoint: env_required("S3_ENDPOINT")?,
                    region: env_optional("S3_REGION").unwrap_or_else(|| "auto".into()),
                    bucket: env_required("S3_BUCKET")?,
                    access_key: env_required("S3_ACCESS_KEY")?,
                    secret_key: env_required("S3_SECRET_KEY")?,
                    path_style: env_optional("S3_PATH_STYLE").is_none_or(|v| v != "false"),
                    public_base_url: env_optional("PUBLIC_ASSET_BASE_URL"),
                };
                Ok(Self::S3(Arc::new(S3Storage::new(config)?)))
            }
            "fs" => {
                let dir = env_optional("STORAGE_DIR").unwrap_or_else(|| "./data/storage".into());
                let base = env_optional("PUBLIC_BASE_URL").unwrap_or_else(|| "http://localhost:8080".into());
                let secret = env_required("STORAGE_SIGNING_SECRET")?;
                Ok(Self::Fs(Arc::new(FsStorage::new(dir, base, secret.as_bytes()))))
            }
            other => anyhow::bail!("STORAGE_BACKEND tidak dikenal: {other} (pilih s3 atau fs)"),
        }
    }

    pub async fn put_bytes(&self, key: &str, body: Bytes, content_type: &str) -> Result<(), StorageError> {
        validate_key(key)?;
        match self {
            Self::S3(s) => s.put_bytes(key, body, content_type).await,
            Self::Fs(s) => s.put_bytes(key, &body).await,
        }
    }

    pub async fn put_file(&self, key: &str, path: &Path, content_type: &str) -> Result<(), StorageError> {
        let body = tokio::fs::read(path).await?;
        self.put_bytes(key, Bytes::from(body), content_type).await
    }

    pub async fn get_bytes(&self, key: &str) -> Result<Bytes, StorageError> {
        validate_key(key)?;
        match self {
            Self::S3(s) => s.get_bytes(key).await,
            Self::Fs(s) => s.get_bytes(key).await,
        }
    }

    /// Unduh ke berkas lokal secara streaming (berkas asli bisa ratusan MB).
    pub async fn download_to(&self, key: &str, path: &Path) -> Result<u64, StorageError> {
        validate_key(key)?;
        match self {
            Self::S3(s) => s.download_to(key, path).await,
            Self::Fs(s) => s.download_to(key, path).await,
        }
    }

    /// Ukuran objek, atau `None` bila tidak ada.
    pub async fn head(&self, key: &str) -> Result<Option<u64>, StorageError> {
        validate_key(key)?;
        match self {
            Self::S3(s) => s.head(key).await,
            Self::Fs(s) => s.head(key).await,
        }
    }

    pub async fn delete(&self, key: &str) -> Result<(), StorageError> {
        validate_key(key)?;
        match self {
            Self::S3(s) => s.delete(key).await,
            Self::Fs(s) => s.delete(key).await,
        }
    }

    /// Hapus semua objek dengan awalan tertentu. Mengembalikan jumlah objek yang dihapus.
    pub async fn delete_prefix(&self, prefix: &str) -> Result<usize, StorageError> {
        validate_key(prefix.trim_end_matches('/'))?;
        match self {
            Self::S3(s) => s.delete_prefix(prefix).await,
            Self::Fs(s) => s.delete_prefix(prefix).await,
        }
    }

    pub fn presign_get(&self, key: &str, ttl: Duration) -> String {
        match self {
            Self::S3(s) => s.presign("GET", key, ttl, &[]),
            Self::Fs(s) => s.presign("GET", key, ttl),
        }
    }

    pub fn presign_put(&self, key: &str, ttl: Duration) -> String {
        match self {
            Self::S3(s) => s.presign("PUT", key, ttl, &[]),
            Self::Fs(s) => s.presign("PUT", key, ttl),
        }
    }

    /// URL permanen untuk kunci di bawah `public/`.
    pub fn public_url(&self, key: &str) -> String {
        debug_assert!(key.starts_with("public/"), "hanya kunci public/ yang boleh punya URL publik");
        match self {
            Self::S3(s) => s.public_url(key),
            Self::Fs(s) => s.public_url(key),
        }
    }

    pub fn as_fs(&self) -> Option<&FsStorage> {
        match self {
            Self::Fs(s) => Some(s),
            Self::S3(_) => None,
        }
    }
}

/// Kunci hanya boleh berisi huruf, angka, `-`, `_`, `.`, dan `/`, tanpa segmen kosong atau `..`.
/// Ini mencegah path traversal pada backend berkas dan masalah encoding pada S3.
pub fn validate_key(key: &str) -> Result<(), StorageError> {
    let ok = !key.is_empty()
        && key.len() <= 512
        && key.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'));
    if ok { Ok(()) } else { Err(StorageError::InvalidKey(key.to_string())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_validation() {
        assert!(validate_key("tracks/0b8f/hls/low.mp4").is_ok());
        assert!(validate_key("public/covers/a_b-c.jpg").is_ok());
        for bad in ["", "../etc/passwd", "a//b", "/abs", "a/./b", "spasi di sini", "a\\b", "tanya?"] {
            assert!(validate_key(bad).is_err(), "{bad:?} seharusnya ditolak");
        }
    }
}
