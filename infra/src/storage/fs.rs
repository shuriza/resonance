//! Backend storage berkas lokal untuk pengembangan. Server melayani `/v1/storage/{kunci}` (unduh
//! dan unggah dengan tanda tangan) dan `/v1/files/public/...` (tanpa tanda tangan).

use std::path::{Path, PathBuf};
use std::time::Duration;

use bytes::Bytes;

use super::{StorageError, validate_key};
use crate::now_unix;
use crate::signing::{SignatureError, UrlSigner};

pub struct FsStorage {
    root: PathBuf,
    base_url: String,
    signer: UrlSigner,
}

impl FsStorage {
    pub fn new(root: impl Into<PathBuf>, base_url: impl Into<String>, secret: &[u8]) -> Self {
        Self {
            root: root.into(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            signer: UrlSigner::new(secret),
        }
    }

    /// Path berkas untuk sebuah kunci. Kunci sudah divalidasi sehingga tidak bisa keluar dari root.
    pub fn path_for(&self, key: &str) -> Result<PathBuf, StorageError> {
        validate_key(key)?;
        Ok(key.split('/').fold(self.root.clone(), |p, seg| p.join(seg)))
    }

    pub fn url_path(key: &str) -> String {
        format!("/v1/storage/{key}")
    }

    pub fn presign(&self, method: &str, key: &str, ttl: Duration) -> String {
        let expires_at = now_unix() + ttl.as_secs() as i64;
        let path = Self::url_path(key);
        format!("{}{path}?{}", self.base_url, self.signer.signed_query(method, &path, expires_at))
    }

    pub fn verify(&self, method: &str, key: &str, expires_at: i64, signature: &str) -> Result<(), SignatureError> {
        self.signer.verify_query(method, &Self::url_path(key), expires_at, signature, now_unix())
    }

    pub fn public_url(&self, key: &str) -> String {
        format!("{}/v1/files/{key}", self.base_url)
    }

    pub async fn put_bytes(&self, key: &str, body: &[u8]) -> Result<(), StorageError> {
        let path = self.path_for(key)?;
        write_atomic(&path, body).await
    }

    pub async fn get_bytes(&self, key: &str) -> Result<Bytes, StorageError> {
        let path = self.path_for(key)?;
        match tokio::fs::read(&path).await {
            Ok(data) => Ok(Bytes::from(data)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(StorageError::NotFound(key.into())),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn download_to(&self, key: &str, target: &Path) -> Result<u64, StorageError> {
        let path = self.path_for(key)?;
        match tokio::fs::copy(&path, target).await {
            Ok(n) => Ok(n),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(StorageError::NotFound(key.into())),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn head(&self, key: &str) -> Result<Option<u64>, StorageError> {
        let path = self.path_for(key)?;
        match tokio::fs::metadata(&path).await {
            Ok(meta) if meta.is_file() => Ok(Some(meta.len())),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn delete(&self, key: &str) -> Result<(), StorageError> {
        let path = self.path_for(key)?;
        match tokio::fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn delete_prefix(&self, prefix: &str) -> Result<usize, StorageError> {
        let dir = self.path_for(prefix.trim_end_matches('/'))?;
        let count = count_files(&dir);
        match tokio::fs::remove_dir_all(&dir).await {
            Ok(()) => Ok(count),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(e) => Err(e.into()),
        }
    }
}

/// Tulis ke berkas sementara lalu rename, supaya pembaca tidak pernah melihat berkas setengah jadi.
pub(crate) async fn write_atomic(path: &Path, body: &[u8]) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let tmp = path.with_extension(format!("part-{}", uuid::Uuid::new_v4().simple()));
    tokio::fs::write(&tmp, body).await?;
    if let Err(e) = tokio::fs::rename(&tmp, path).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e.into());
    }
    Ok(())
}

fn count_files(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| {
                    let p = e.path();
                    if p.is_dir() { count_files(&p) } else { 1 }
                })
                .sum()
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trip_and_signed_urls() {
        let dir = tempfile::tempdir().unwrap();
        let fs = FsStorage::new(dir.path(), "http://localhost:8080/", b"rahasia");
        fs.put_bytes("tracks/a/hls/low.m3u8", b"#EXTM3U").await.unwrap();
        assert_eq!(fs.head("tracks/a/hls/low.m3u8").await.unwrap(), Some(7));
        assert_eq!(&fs.get_bytes("tracks/a/hls/low.m3u8").await.unwrap()[..], b"#EXTM3U");
        assert!(matches!(fs.get_bytes("tidak/ada").await, Err(StorageError::NotFound(_))));
        assert!(fs.path_for("../luar").is_err());

        let url = fs.presign("GET", "tracks/a/hls/low.m3u8", Duration::from_secs(60));
        assert!(url.starts_with("http://localhost:8080/v1/storage/tracks/a/hls/low.m3u8?exp="));
        let query = url::Url::parse(&url).unwrap();
        let params: std::collections::HashMap<_, _> = query.query_pairs().into_owned().collect();
        let exp: i64 = params["exp"].parse().unwrap();
        assert!(fs.verify("GET", "tracks/a/hls/low.m3u8", exp, &params["sig"]).is_ok());
        assert!(fs.verify("PUT", "tracks/a/hls/low.m3u8", exp, &params["sig"]).is_err());

        fs.put_bytes("tracks/a/hls/low.mp4", b"x").await.unwrap();
        assert_eq!(fs.delete_prefix("tracks/a/").await.unwrap(), 2);
        assert_eq!(fs.head("tracks/a/hls/low.mp4").await.unwrap(), None);
        assert_eq!(fs.delete_prefix("tracks/a/").await.unwrap(), 0);
        fs.delete("tracks/a/hls/low.mp4").await.unwrap();
        assert_eq!(fs.public_url("public/covers/x.jpg"), "http://localhost:8080/v1/files/public/covers/x.jpg");
    }
}
