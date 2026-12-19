use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use nada_infra::{env_optional, env_required};

/// Klien OAuth "Web application" di Google Cloud Console.
#[derive(Clone, Debug)]
pub struct GoogleWebClient {
    pub client_id: String,
    pub client_secret: String,
}

/// Services ID dan kunci "Sign in with Apple" di Apple Developer.
#[derive(Clone, Debug)]
pub struct AppleWebClient {
    pub client_id: String,
    pub team_id: String,
    pub key_id: String,
    /// Isi berkas `.p8` (PEM). Baris baru boleh ditulis sebagai `\n`.
    pub private_key: String,
}

/// Pengaturan yang berlaku di semua mode, termasuk saat server berjalan tanpa database.
#[derive(Clone, Debug)]
pub struct HttpConfig {
    pub bind: SocketAddr,
    pub cors_origins: Vec<String>,
    /// Jumlah proxy tepercaya di depan server. 0 berarti `X-Forwarded-For` dan `CF-IPCountry` diabaikan.
    pub trusted_proxies: usize,
    /// Percobaan login/daftar per IP per menit.
    pub auth_rate_limit: u32,
    /// Permintaan katalog YouTube Music per IP per menit.
    pub catalog_rate_limit: u32,
    /// Folder hasil `pnpm build`. Bila diisi, server ini juga melayani aplikasi webnya.
    pub web_dir: Option<PathBuf>,
}

/// Konfigurasi server dari variabel lingkungan. Lihat `.env.example` di root repo.
#[derive(Clone, Debug)]
pub struct Config {
    pub http: HttpConfig,
    pub database_url: String,
    pub redis_url: Option<String>,
    pub meili_url: Option<String>,
    pub meili_key: Option<String>,
    pub meili_prefix: String,
    /// URL publik server ini, dipakai untuk membangun URL playlist HLS bertanda tangan.
    pub public_base_url: String,
    pub jwt_secret: String,
    pub access_ttl: Duration,
    pub refresh_ttl: Duration,
    pub stream_url_ttl: Duration,
    pub upload_url_ttl: Duration,
    pub max_audio_bytes: i64,
    pub max_artwork_bytes: i64,
    /// Audience ID token yang diterima selain klien web, misalnya bundle ID aplikasi iOS.
    pub google_client_ids: Vec<String>,
    pub apple_client_ids: Vec<String>,
    pub google_web: Option<GoogleWebClient>,
    pub apple_web: Option<AppleWebClient>,
    /// Email yang otomatis menjadi admin saat masuk. Untuk bootstrap moderator pertama.
    pub admin_emails: Vec<String>,
}

fn list(name: &str) -> Vec<String> {
    env_optional(name)
        .map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

fn secs(name: &str, default: u64) -> anyhow::Result<Duration> {
    Ok(Duration::from_secs(match env_optional(name) {
        Some(v) => v.parse().map_err(|_| anyhow::anyhow!("{name} harus berupa jumlah detik"))?,
        None => default,
    }))
}

fn google_web_client() -> anyhow::Result<Option<GoogleWebClient>> {
    let Some(client_id) = env_optional("GOOGLE_WEB_CLIENT_ID") else { return Ok(None) };
    Ok(Some(GoogleWebClient { client_id, client_secret: env_required("GOOGLE_WEB_CLIENT_SECRET")? }))
}

fn apple_web_client() -> anyhow::Result<Option<AppleWebClient>> {
    let Some(client_id) = env_optional("APPLE_WEB_CLIENT_ID") else { return Ok(None) };
    Ok(Some(AppleWebClient {
        client_id,
        team_id: env_required("APPLE_TEAM_ID")?,
        key_id: env_required("APPLE_KEY_ID")?,
        private_key: env_required("APPLE_PRIVATE_KEY")?.replace("\\n", "\n"),
    }))
}

fn number<T: std::str::FromStr>(name: &str, default: T) -> anyhow::Result<T> {
    match env_optional(name) {
        Some(value) => value.parse().map_err(|_| anyhow::anyhow!("{name} harus berupa angka")),
        None => Ok(default),
    }
}

impl HttpConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            bind: match env_optional("BIND_ADDR") {
                Some(address) => address.parse()?,
                // Railway dan Fly menentukan port lewat `PORT`.
                None => format!("[::]:{}", env_optional("PORT").unwrap_or_else(|| "8080".into())).parse()?,
            },
            cors_origins: list("CORS_ORIGINS"),
            trusted_proxies: number("TRUSTED_PROXIES", 0)?,
            auth_rate_limit: number("AUTH_RATE_LIMIT", 20)?,
            catalog_rate_limit: number("CATALOG_RATE_LIMIT", 300)?,
            web_dir: env_optional("WEB_DIR").map(Into::into),
        })
    }
}

impl Config {
    /// Client ID yang sah sebagai audience ID token, termasuk klien web.
    pub fn oauth_audiences(&self) -> (Vec<String>, Vec<String>) {
        let mut google = self.google_client_ids.clone();
        google.extend(self.google_web.iter().map(|c| c.client_id.clone()));
        let mut apple = self.apple_client_ids.clone();
        apple.extend(self.apple_web.iter().map(|c| c.client_id.clone()));
        (google, apple)
    }

    pub fn from_env(http: HttpConfig) -> anyhow::Result<Self> {
        let jwt_secret = env_required("JWT_SECRET")?;
        anyhow::ensure!(jwt_secret.len() >= 32, "JWT_SECRET minimal 32 karakter");
        let public_base_url = env_optional("PUBLIC_BASE_URL")
            .unwrap_or_else(|| "http://localhost:8080".into())
            .trim_end_matches('/')
            .to_string();
        Ok(Self {
            http,
            database_url: env_required("DATABASE_URL")?,
            redis_url: env_optional("REDIS_URL"),
            meili_url: env_optional("MEILI_URL"),
            meili_key: env_optional("MEILI_KEY"),
            meili_prefix: env_optional("MEILI_INDEX_PREFIX").unwrap_or_else(|| "nada".into()),
            public_base_url,
            jwt_secret,
            access_ttl: secs("ACCESS_TOKEN_TTL_SECS", 15 * 60)?,
            refresh_ttl: secs("REFRESH_TOKEN_TTL_SECS", 30 * 24 * 3600)?,
            stream_url_ttl: secs("STREAM_URL_TTL_SECS", 6 * 3600)?,
            upload_url_ttl: secs("UPLOAD_URL_TTL_SECS", 3600)?,
            max_audio_bytes: 300 * 1024 * 1024,
            max_artwork_bytes: 10 * 1024 * 1024,
            google_client_ids: list("GOOGLE_CLIENT_IDS"),
            apple_client_ids: list("APPLE_CLIENT_IDS"),
            google_web: google_web_client()?,
            apple_web: apple_web_client()?,
            admin_emails: list("ADMIN_EMAILS").into_iter().map(|e| e.to_lowercase()).collect(),
        })
    }

    /// Konfigurasi untuk tes integrasi.
    pub fn for_tests(database_url: String) -> Self {
        Self {
            http: HttpConfig {
                bind: "127.0.0.1:0".parse().expect("alamat statis"),
                cors_origins: Vec::new(),
                trusted_proxies: 1,
                auth_rate_limit: 1_000,
                catalog_rate_limit: 1_000,
                web_dir: None,
            },
            database_url,
            redis_url: None,
            meili_url: None,
            meili_key: None,
            meili_prefix: "nada_test".into(),
            public_base_url: "http://api.test".into(),
            jwt_secret: "rahasia-tes-yang-panjangnya-lebih-dari-32-karakter".into(),
            access_ttl: Duration::from_secs(900),
            refresh_ttl: Duration::from_secs(3600),
            stream_url_ttl: Duration::from_secs(3600),
            upload_url_ttl: Duration::from_secs(600),
            max_audio_bytes: 300 * 1024 * 1024,
            max_artwork_bytes: 10 * 1024 * 1024,
            google_client_ids: vec!["google-client-tes".into()],
            apple_client_ids: vec!["id.nada.player".into()],
            google_web: None,
            apple_web: None,
            admin_emails: vec!["admin@nada.test".into()],
        }
    }
}
