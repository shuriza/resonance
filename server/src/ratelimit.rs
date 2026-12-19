//! Pembatas laju berjendela tetap per alamat IP. Batas login dibagi semua instance lewat Redis bila ada;
//! selain itu dihitung per instance di memori.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::config::HttpConfig;
use crate::error::ApiError;

#[derive(Default)]
struct MemoryLimiter {
    windows: Mutex<HashMap<String, (u32, Instant)>>,
}

impl MemoryLimiter {
    fn hit(&self, key: &str, window: Duration) -> u32 {
        let Ok(mut windows) = self.windows.lock() else { return 0 };
        if windows.len() > 50_000 {
            windows.retain(|_, (_, started)| started.elapsed() < window);
        }
        let entry = windows.entry(key.to_string()).or_insert((0, Instant::now()));
        if entry.1.elapsed() >= window {
            *entry = (0, Instant::now());
        }
        entry.0 += 1;
        entry.0
    }
}

/// Alamat klien. Di belakang proxy, `X-Forwarded-For` dibaca dari kanan sebanyak proxy tepercaya:
/// entri paling kiri dikirim klien sendiri dan bisa dipalsukan untuk lolos dari batas.
fn client_ip(hops: usize, request: &Request) -> String {
    if hops > 0
        && let Some(forwarded) = request.headers().get("x-forwarded-for").and_then(|v| v.to_str().ok())
    {
        let entries: Vec<&str> = forwarded.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if let Some(address) = entries.get(entries.len().saturating_sub(hops)) {
            return address.to_string();
        }
    }
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip().to_canonical().to_string())
        .unwrap_or_else(|| "unknown".into())
}

const WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct RateLimits {
    memory: Arc<MemoryLimiter>,
    redis: Option<redis::aio::ConnectionManager>,
    auth: u32,
    catalog: u32,
    trusted_proxies: usize,
}

impl RateLimits {
    pub fn new(http: &HttpConfig, redis: Option<redis::aio::ConnectionManager>) -> Self {
        Self {
            memory: Arc::default(),
            redis,
            auth: http.auth_rate_limit,
            catalog: http.catalog_rate_limit,
            trusted_proxies: http.trusted_proxies,
        }
    }

    /// Login dibatasi agar tebakan password massal tidak praktis; katalog agar satu alamat tidak
    /// menghabiskan jatah server ini di YouTube Music.
    async fn allows(&self, path: &str, ip: &str) -> bool {
        if path.starts_with("/v1/auth/") {
            let count = match self.count_shared(ip).await {
                Some(count) => count,
                None => self.memory.hit(&format!("auth:{ip}"), WINDOW),
            };
            return count <= self.auth;
        }
        !path.starts_with("/v1/yt/") || self.memory.hit(&format!("yt:{ip}"), WINDOW) <= self.catalog
    }

    async fn count_shared(&self, ip: &str) -> Option<u32> {
        let mut conn = self.redis.clone()?;
        let bucket = nada_infra::now_unix() / WINDOW.as_secs() as i64;
        let key = format!("nada:rl:auth:{ip}:{bucket}");
        let result: redis::RedisResult<(u32,)> = redis::pipe()
            .atomic()
            .incr(&key, 1)
            .expire(&key, WINDOW.as_secs() as i64)
            .ignore()
            .query_async(&mut conn)
            .await;
        match result {
            Ok((count,)) => Some(count),
            Err(err) => {
                // Redis bermasalah: jangan kunci semua orang, pakai batas lokal.
                tracing::warn!(%err, "pembatas laju Redis gagal");
                None
            }
        }
    }
}

pub async fn enforce(State(limits): State<RateLimits>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_string();
    let ip = client_ip(limits.trusted_proxies, &request);
    if limits.allows(&path, &ip).await {
        return next.run(request).await;
    }
    let mut response =
        ApiError::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited", "too many attempts, try again in a minute")
            .into_response();
    response.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_window_resets() {
        let limiter = MemoryLimiter::default();
        assert_eq!(limiter.hit("a", Duration::from_secs(60)), 1);
        assert_eq!(limiter.hit("a", Duration::from_secs(60)), 2);
        assert_eq!(limiter.hit("b", Duration::from_secs(60)), 1);
        assert_eq!(limiter.hit("a", Duration::ZERO), 1, "jendela habis, hitungan mulai lagi");
    }
}
