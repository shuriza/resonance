//! Infrastruktur yang dipakai bersama `nada-server` dan `nada-worker`.

pub mod jobs;
pub mod media;
pub mod search;
pub mod signing;
pub mod storage;
pub mod telemetry;

/// Waktu sekarang dalam detik Unix.
pub fn now_unix() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

/// Baca variabel lingkungan wajib dengan pesan galat yang jelas.
pub fn env_required(name: &str) -> anyhow::Result<String> {
    std::env::var(name).map_err(|_| anyhow::anyhow!("variabel lingkungan {name} wajib diisi"))
}

/// Baca variabel lingkungan opsional; string kosong dianggap tidak diisi.
pub fn env_optional(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}
