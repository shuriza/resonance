use std::collections::HashMap;
use std::ops::Deref;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::FromRef;
use nada_infra::jobs::{Job, JobQueue};
use nada_infra::search::SearchClient;
use nada_infra::signing::UrlSigner;
use nada_infra::storage::Storage;
use sqlx::PgPool;

use crate::auth::oauth::OAuthVerifier;
use crate::auth::tokens::TokenService;
use crate::config::Config;
use crate::error::ApiError;
use crate::routes::youtube::CatalogState;
use crate::sync::SyncHub;

#[derive(Clone)]
pub struct AppState(Arc<AppInner>);

pub struct AppInner {
    pub config: Config,
    pub db: PgPool,
    pub storage: Storage,
    pub jobs: JobSink,
    pub search: Option<SearchClient>,
    pub redis: Option<redis::aio::ConnectionManager>,
    pub tokens: TokenService,
    pub hls_signer: UrlSigner,
    /// Menandatangani `state` OAuth yang dititipkan ke penyedia.
    pub flow_signer: UrlSigner,
    pub oauth: OAuthVerifier,
    pub sync: SyncHub,
    pub playlist_cache: TextCache,
    pub catalog: CatalogState,
}

impl Deref for AppState {
    type Target = AppInner;
    fn deref(&self) -> &AppInner {
        &self.0
    }
}

pub struct Services {
    pub storage: Storage,
    pub jobs: JobSink,
    pub search: Option<SearchClient>,
    pub redis: Option<redis::aio::ConnectionManager>,
    pub oauth: OAuthVerifier,
    pub catalog: nada_ytmusic::Client,
}

impl FromRef<AppState> for CatalogState {
    fn from_ref(state: &AppState) -> Self {
        state.catalog.clone()
    }
}

impl AppState {
    pub fn new(config: Config, db: PgPool, services: Services) -> anyhow::Result<Self> {
        let tokens = TokenService::new(config.jwt_secret.as_bytes(), config.access_ttl)?;
        // Kunci tanda tangan diturunkan dari JWT_SECRET agar tidak perlu rahasia tambahan; awalannya
        // membuat tanda tangan satu kegunaan tidak berlaku untuk yang lain.
        let hls_signer = UrlSigner::new(format!("hls:{}", config.jwt_secret));
        let flow_signer = UrlSigner::new(format!("oauth:{}", config.jwt_secret));
        let sync = SyncHub::new(services.redis.clone(), config.redis_url.clone());
        Ok(Self(Arc::new(AppInner {
            config,
            db,
            storage: services.storage,
            jobs: services.jobs,
            search: services.search,
            redis: services.redis,
            tokens,
            hls_signer,
            flow_signer,
            oauth: services.oauth,
            sync,
            playlist_cache: TextCache::new(Duration::from_secs(600), 2_000),
            catalog: CatalogState::new(services.catalog),
        })))
    }
}

/// Tujuan job latar belakang. `Memory` dipakai tes untuk memeriksa job yang dikirim.
#[derive(Clone)]
pub enum JobSink {
    Redis(Arc<JobQueue>),
    Memory(Arc<Mutex<Vec<Job>>>),
}

impl JobSink {
    pub async fn push(&self, job: Job) -> Result<(), ApiError> {
        match self {
            Self::Redis(queue) => {
                queue.push(job).await?;
            }
            Self::Memory(jobs) => jobs.lock().expect("mutex tidak pernah poisoned").push(job),
        }
        Ok(())
    }
}

/// Cache teks kecil dengan masa berlaku, untuk playlist HLS yang sering diminta.
pub struct TextCache {
    ttl: Duration,
    capacity: usize,
    entries: Mutex<HashMap<String, (Instant, Arc<str>)>>,
}

impl TextCache {
    pub fn new(ttl: Duration, capacity: usize) -> Self {
        Self { ttl, capacity, entries: Mutex::new(HashMap::new()) }
    }

    pub fn get(&self, key: &str) -> Option<Arc<str>> {
        let entries = self.entries.lock().ok()?;
        entries.get(key).filter(|(at, _)| at.elapsed() < self.ttl).map(|(_, v)| v.clone())
    }

    pub fn put(&self, key: String, value: Arc<str>) {
        if let Ok(mut entries) = self.entries.lock() {
            if entries.len() >= self.capacity {
                let ttl = self.ttl;
                entries.retain(|_, (at, _)| at.elapsed() < ttl);
                if entries.len() >= self.capacity {
                    entries.clear();
                }
            }
            entries.insert(key, (Instant::now(), value));
        }
    }
}
