//! Server API Nada (Axum). `main.rs` hanya membaca konfigurasi lalu memanggil `bootstrap`.

pub mod auth;
pub mod config;
pub mod dto;
pub mod error;
pub mod extract;
pub mod indexing;
pub mod ratelimit;
pub mod routes;
pub mod state;
pub mod sync;

use std::sync::Arc;
use std::time::Duration;

use nada_infra::jobs::JobQueue;
use nada_infra::search::SearchClient;
use nada_infra::storage::Storage;
use sqlx::postgres::PgPoolOptions;

use crate::auth::oauth::OAuthVerifier;
use crate::config::Config;
use crate::state::{AppState, JobSink, Services};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Sambungkan semua layanan dan jalankan migrasi database.
pub async fn bootstrap(config: Config) -> anyhow::Result<AppState> {
    let db = PgPoolOptions::new()
        .max_connections(20)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&config.database_url)
        .await?;
    MIGRATOR.run(&db).await?;

    let storage = Storage::from_env()?;
    let (redis, jobs) = match &config.redis_url {
        Some(url) => {
            let client = redis::Client::open(url.as_str())?;
            let conn = redis::aio::ConnectionManager::new(client).await?;
            let queue = JobQueue::connect(url, "nada").await?;
            (Some(conn), JobSink::Redis(Arc::new(queue)))
        }
        None => {
            tracing::warn!("REDIS_URL kosong: job transcoding tidak akan diproses worker");
            (None, JobSink::Memory(Default::default()))
        }
    };
    let search = match &config.meili_url {
        Some(url) => {
            let client = SearchClient::new(url, config.meili_key.clone(), &config.meili_prefix)?;
            match client.configure().await {
                Ok(_) => tracing::info!("indeks Meilisearch siap"),
                Err(err) => tracing::warn!(%err, "Meilisearch belum siap, pencarian memakai Postgres bila perlu"),
            }
            Some(client)
        }
        None => None,
    };
    let (google_audiences, apple_audiences) = config.oauth_audiences();
    let oauth = OAuthVerifier::new(google_audiences, apple_audiences);
    let catalog = nada_ytmusic::Client::default();
    AppState::new(config, db, Services { storage, jobs, search, redis, oauth, catalog })
}
