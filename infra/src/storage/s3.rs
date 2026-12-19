//! Klien S3 minimal di atas URL presigned (AWS Signature Version 4, otentikasi via query string).
//! Semua operasi server dan worker juga memakai URL presigned, jadi hanya satu jalur penandatanganan
//! yang perlu benar. Kompatibel dengan AWS S3, Cloudflare R2, dan layanan kompatibel S3 lain.

use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use bytes::Bytes;
use futures::StreamExt;
use hmac::{Hmac, KeyInit, Mac};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use time::macros::format_description;
use tokio::io::AsyncWriteExt;
use url::Url;

use super::StorageError;

/// Karakter yang tidak di-encode menurut SigV4: huruf, angka, `-`, `_`, `.`, `~`.
const SIGV4: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

#[derive(Clone, Debug)]
pub struct S3Config {
    /// Contoh: `https://<akun>.r2.cloudflarestorage.com` atau `http://localhost:7070`.
    pub endpoint: String,
    /// `auto` untuk R2.
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    /// `true`: `endpoint/bucket/kunci`. `false`: `bucket.endpoint/kunci`.
    pub path_style: bool,
    /// URL CDN untuk objek `public/`. Bila kosong, URL presigned 7 hari dipakai sebagai gantinya.
    pub public_base_url: Option<String>,
}

pub struct S3Storage {
    config: S3Config,
    endpoint: Url,
    http: reqwest::Client,
}

impl S3Storage {
    pub fn new(config: S3Config) -> anyhow::Result<Self> {
        let endpoint = Url::parse(config.endpoint.trim_end_matches('/'))?;
        anyhow::ensure!(endpoint.host_str().is_some(), "S3_ENDPOINT harus berisi host");
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(600))
            .build()?;
        Ok(Self { config, endpoint, http })
    }

    /// URL presigned untuk `method` pada `key`. `extra` berisi parameter query tambahan yang ikut
    /// ditandatangani (misalnya `list-type=2`). `key` kosong berarti operasi pada bucket.
    pub fn presign(&self, method: &str, key: &str, ttl: Duration, extra: &[(&str, &str)]) -> String {
        self.presign_at(method, key, ttl, extra, OffsetDateTime::now_utc())
    }

    fn presign_at(
        &self,
        method: &str,
        key: &str,
        ttl: Duration,
        extra: &[(&str, &str)],
        now: OffsetDateTime,
    ) -> String {
        let (host, path) = self.host_and_path(key);
        let datetime = now
            .format(format_description!("[year][month][day]T[hour][minute][second]Z"))
            .expect("format tanggal statis");
        let date = &datetime[..8];
        let scope = format!("{date}/{}/s3/aws4_request", self.config.region);
        let expires = ttl.as_secs().clamp(1, 604_800).to_string();
        let credential = format!("{}/{scope}", self.config.access_key);

        let mut params: Vec<(String, String)> = vec![
            ("X-Amz-Algorithm".into(), "AWS4-HMAC-SHA256".into()),
            ("X-Amz-Credential".into(), credential),
            ("X-Amz-Date".into(), datetime.clone()),
            ("X-Amz-Expires".into(), expires),
            ("X-Amz-SignedHeaders".into(), "host".into()),
        ];
        params.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let mut encoded: Vec<(String, String)> = params.iter().map(|(k, v)| (encode(k), encode(v))).collect();
        encoded.sort();
        let query = encoded.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");

        let canonical_request = format!("{method}\n{path}\n{query}\nhost:{host}\n\nhost\nUNSIGNED-PAYLOAD");
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{datetime}\n{scope}\n{}",
            hex::encode(Sha256::digest(canonical_request.as_bytes()))
        );
        let mut key_bytes = hmac(format!("AWS4{}", self.config.secret_key).as_bytes(), date.as_bytes());
        for part in [self.config.region.as_bytes(), b"s3", b"aws4_request"] {
            key_bytes = hmac(&key_bytes, part);
        }
        let signature = hex::encode(hmac(&key_bytes, string_to_sign.as_bytes()));
        format!("{}://{host}{path}?{query}&X-Amz-Signature={signature}", self.endpoint.scheme())
    }

    fn host_and_path(&self, key: &str) -> (String, String) {
        let base_host = match self.endpoint.port() {
            Some(port) => format!("{}:{port}", self.endpoint.host_str().unwrap_or_default()),
            None => self.endpoint.host_str().unwrap_or_default().to_string(),
        };
        let encoded_key: String = key.split('/').map(encode).collect::<Vec<_>>().join("/");
        let base_path = self.endpoint.path().trim_end_matches('/');
        if self.config.path_style {
            let path = if key.is_empty() {
                format!("{base_path}/{}", self.config.bucket)
            } else {
                format!("{base_path}/{}/{encoded_key}", self.config.bucket)
            };
            (base_host, path)
        } else {
            (format!("{}.{base_host}", self.config.bucket), format!("{base_path}/{encoded_key}"))
        }
    }

    pub fn public_url(&self, key: &str) -> String {
        match &self.config.public_base_url {
            Some(base) => format!("{}/{key}", base.trim_end_matches('/')),
            None => self.presign("GET", key, Duration::from_secs(604_800), &[]),
        }
    }

    pub async fn put_bytes(&self, key: &str, body: Bytes, content_type: &str) -> Result<(), StorageError> {
        let url = self.presign("PUT", key, Duration::from_secs(900), &[]);
        let response = self
            .http
            .put(url)
            .header(reqwest::header::CONTENT_TYPE, content_type)
            .header(reqwest::header::CONTENT_LENGTH, body.len())
            .body(body)
            .send()
            .await?;
        check(response, key).await.map(|_| ())
    }

    pub async fn get_bytes(&self, key: &str) -> Result<Bytes, StorageError> {
        let url = self.presign("GET", key, Duration::from_secs(900), &[]);
        let response = check(self.http.get(url).send().await?, key).await?;
        Ok(response.bytes().await?)
    }

    pub async fn download_to(&self, key: &str, path: &Path) -> Result<u64, StorageError> {
        let url = self.presign("GET", key, Duration::from_secs(3_600), &[]);
        let response = check(self.http.get(url).send().await?, key).await?;
        let mut file = tokio::fs::File::create(path).await?;
        let mut stream = response.bytes_stream();
        let mut written = 0u64;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            written += chunk.len() as u64;
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        Ok(written)
    }

    pub async fn head(&self, key: &str) -> Result<Option<u64>, StorageError> {
        let url = self.presign("HEAD", key, Duration::from_secs(300), &[]);
        let response = self.http.head(url).send().await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = check(response, key).await?;
        Ok(response
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok()))
    }

    pub async fn delete(&self, key: &str) -> Result<(), StorageError> {
        let url = self.presign("DELETE", key, Duration::from_secs(300), &[]);
        let response = self.http.delete(url).send().await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(());
        }
        check(response, key).await.map(|_| ())
    }

    pub async fn delete_prefix(&self, prefix: &str) -> Result<usize, StorageError> {
        let keys = self.list(prefix).await?;
        for key in &keys {
            self.delete(key).await?;
        }
        Ok(keys.len())
    }

    /// ListObjectsV2 dengan paginasi.
    pub async fn list(&self, prefix: &str) -> Result<Vec<String>, StorageError> {
        let mut keys = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let mut extra = vec![("list-type", "2"), ("prefix", prefix)];
            if let Some(t) = token.as_deref() {
                extra.push(("continuation-token", t));
            }
            let url = self.presign("GET", "", Duration::from_secs(300), &extra);
            let body = check(self.http.get(url).send().await?, prefix).await?.text().await?;
            keys.extend(xml_values(&body, "Key"));
            token = xml_values(&body, "NextContinuationToken").into_iter().next();
            if token.is_none() {
                break;
            }
        }
        Ok(keys)
    }
}

async fn check(response: reqwest::Response, key: &str) -> Result<reqwest::Response, StorageError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(StorageError::NotFound(key.to_string()));
    }
    let body = response.text().await.unwrap_or_default();
    Err(StorageError::Remote { status: status.as_u16(), body: body.chars().take(500).collect() })
}

fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC menerima kunci berapa pun panjangnya");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn encode(value: &str) -> String {
    utf8_percent_encode(value, SIGV4).to_string()
}

/// Ambil isi elemen XML sederhana `<tag>...</tag>` dari respons S3, lengkap dengan dekode entitas.
fn xml_values(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        let Some(end) = after.find(&close) else { break };
        let mut value = String::new();
        let raw = &after[..end];
        let mut chars = raw.split('&');
        if let Some(first) = chars.next() {
            value.push_str(first);
        }
        for part in chars {
            let (entity, tail) = part.split_once(';').unwrap_or((part, ""));
            match entity {
                "amp" => value.push('&'),
                "lt" => value.push('<'),
                "gt" => value.push('>'),
                "quot" => value.push('"'),
                "apos" => value.push('\''),
                other => {
                    let _ = write!(value, "&{other};");
                }
            }
            value.push_str(tail);
        }
        out.push(value);
        rest = &after[end + close.len()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    fn aws_example(path_style: bool) -> S3Storage {
        S3Storage::new(S3Config {
            endpoint: "https://s3.amazonaws.com".into(),
            region: "us-east-1".into(),
            bucket: "examplebucket".into(),
            access_key: "AKIAIOSFODNN7EXAMPLE".into(),
            secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
            path_style,
            public_base_url: None,
        })
        .unwrap()
    }

    /// Contoh resmi "Authenticating Requests: Using Query Parameters" dari dokumentasi AWS.
    #[test]
    fn matches_aws_documented_presigned_url() {
        let url = aws_example(false).presign_at(
            "GET",
            "test.txt",
            Duration::from_secs(86_400),
            &[],
            datetime!(2013-05-24 00:00:00 UTC),
        );
        assert!(url.starts_with("https://examplebucket.s3.amazonaws.com/test.txt?X-Amz-Algorithm=AWS4-HMAC-SHA256"));
        assert!(url.contains("X-Amz-Credential=AKIAIOSFODNN7EXAMPLE%2F20130524%2Fus-east-1%2Fs3%2Faws4_request"));
        assert!(url.ends_with("X-Amz-Signature=aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404"));
    }

    #[test]
    fn path_style_includes_port_and_bucket() {
        let s = S3Storage::new(S3Config {
            endpoint: "http://localhost:7070".into(),
            region: "auto".into(),
            bucket: "nada".into(),
            access_key: "a".into(),
            secret_key: "b".into(),
            path_style: true,
            public_base_url: Some("https://cdn.contoh.id/".into()),
        })
        .unwrap();
        let url = s.presign("PUT", "tracks/x/hls/low.mp4", Duration::from_secs(60), &[]);
        assert!(url.starts_with("http://localhost:7070/nada/tracks/x/hls/low.mp4?"));
        let list = s.presign("GET", "", Duration::from_secs(60), &[("list-type", "2"), ("prefix", "tracks/x/")]);
        assert!(list.contains("/nada?"));
        assert!(list.contains("prefix=tracks%2Fx%2F"));
        assert_eq!(s.public_url("public/covers/a.jpg"), "https://cdn.contoh.id/public/covers/a.jpg");
    }

    #[test]
    fn parses_list_response() {
        let xml = "<ListBucketResult><Contents><Key>a&amp;b.txt</Key></Contents><Contents><Key>c</Key></Contents><NextContinuationToken>tok</NextContinuationToken></ListBucketResult>";
        assert_eq!(xml_values(xml, "Key"), vec!["a&b.txt", "c"]);
        assert_eq!(xml_values(xml, "NextContinuationToken"), vec!["tok"]);
    }
}
