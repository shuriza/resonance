//! Pemrosesan job latar belakang. `main.rs` mengambil job dari Redis dan memanggil `Worker::handle`.
//!
//! Galat dibagi dua: penolakan permanen (berkas bukan audio, durasi tidak wajar, sidik jari sama
//! dengan karya artis lain) dicatat di lagu dan job dianggap selesai; galat sementara (jaringan,
//! storage, database) dikembalikan sebagai `Err` supaya job dicoba ulang.

pub mod ffmpeg;

use std::path::{Path, PathBuf};

use anyhow::Context;
use nada_infra::jobs::Job;
use nada_infra::media::{Rendition, TrackLayout};
use nada_infra::search::{AlbumDoc, IndexName, SearchClient, TrackDoc};
use nada_infra::storage::Storage;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::ffmpeg::{ToolError, Tools};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../server/migrations");

const MIN_DURATION_MS: u64 = 1_000;
const MAX_DURATION_MS: u64 = 30 * 60 * 1_000;

pub struct Worker {
    pub db: PgPool,
    pub storage: Storage,
    pub search: Option<SearchClient>,
    pub tools: Tools,
    pub work_dir: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Tidak ada yang perlu dilakukan (misalnya lagu sudah dihapus atau sudah diproses).
    Skipped(&'static str),
    /// Masukan ditolak permanen; alasannya disimpan agar musisi bisa melihatnya.
    Rejected(String),
}

impl Worker {
    pub async fn handle(&self, job: &Job) -> anyhow::Result<Outcome> {
        match job {
            Job::TranscodeTrack { track_id } => self.transcode(*track_id).await,
            Job::ProcessCover { album_id } => self.process_cover(*album_id).await,
            Job::PurgePrefix { prefix } => {
                let removed = self.storage.delete_prefix(prefix).await?;
                tracing::info!(prefix, removed, "objek storage dibersihkan");
                Ok(Outcome::Done)
            }
        }
    }

    /// Dipanggil setelah percobaan habis supaya lagu tidak tertahan di status `processing`.
    pub async fn give_up(&self, job: &Job, error: &str) {
        if let Job::TranscodeTrack { track_id } = job {
            let reason = format!("processing_error: {}", error.chars().take(300).collect::<String>());
            if let Err(err) = sqlx::query!(
                "UPDATE tracks SET status = 'failed', failure_reason = $2, updated_at = now() WHERE id = $1 AND status = 'processing'",
                track_id,
                reason
            )
            .execute(&self.db)
            .await
            {
                tracing::error!(%err, %track_id, "gagal menandai lagu gagal");
            }
        }
    }

    async fn reject(&self, track_id: Uuid, reason: &str) -> anyhow::Result<Outcome> {
        sqlx::query!(
            "UPDATE tracks SET status = 'failed', failure_reason = $2, updated_at = now() WHERE id = $1 AND status = 'processing'",
            track_id,
            reason
        )
        .execute(&self.db)
        .await?;
        tracing::warn!(%track_id, reason, "unggahan ditolak");
        Ok(Outcome::Rejected(reason.to_string()))
    }

    pub async fn transcode(&self, track_id: Uuid) -> anyhow::Result<Outcome> {
        let Some(track) = sqlx::query!(
            "SELECT t.status, t.source_key, t.album_id, t.artist_id FROM tracks t WHERE t.id = $1",
            track_id
        )
        .fetch_optional(&self.db)
        .await?
        else {
            return Ok(Outcome::Skipped("lagu sudah dihapus"));
        };
        if track.status != "processing" {
            return Ok(Outcome::Skipped("lagu tidak menunggu transcoding"));
        }
        let Some(source_key) = track.source_key else {
            return self.reject(track_id, "missing_source").await;
        };

        tokio::fs::create_dir_all(&self.work_dir).await?;
        let scratch = tempfile::Builder::new().prefix("nada-transcode-").tempdir_in(&self.work_dir)?;
        let source = scratch.path().join("source");
        self.storage.download_to(&source_key, &source).await.context("mengunduh berkas asli")?;

        let probe = match self.tools.probe(&source).await {
            Ok(Some(probe)) => probe,
            Ok(None) => return self.reject(track_id, "not_audio").await,
            Err(ToolError::Failed { .. }) => return self.reject(track_id, "unreadable_file").await,
            Err(other) => return Err(other.into()),
        };
        if probe.duration_ms < MIN_DURATION_MS {
            return self.reject(track_id, "too_short").await;
        }
        if probe.duration_ms > MAX_DURATION_MS {
            return self.reject(track_id, "too_long").await;
        }

        let fingerprint = match self.tools.fingerprint(&source).await {
            Ok(fp) => Some(fp),
            Err(err) => {
                tracing::warn!(%err, %track_id, "sidik jari gagal dibuat, lanjut tanpa pemeriksaan duplikat");
                None
            }
        };
        if let Some(fp) = &fingerprint {
            // Pencocokan persis: menangkap unggahan ulang berkas yang sama oleh artis lain.
            let duplicate = sqlx::query_scalar!(
                r#"SELECT EXISTS (SELECT 1 FROM tracks WHERE md5(fingerprint) = md5($1) AND fingerprint = $1
                   AND artist_id <> $2 AND status IN ('live', 'blocked')) AS "dup!""#,
                fp,
                track.artist_id
            )
            .fetch_one(&self.db)
            .await?;
            if duplicate {
                return self.reject(track_id, "duplicate_content").await;
            }
        }

        let out_dir = scratch.path().join("hls");
        tokio::fs::create_dir_all(&out_dir).await?;
        match self.tools.transcode_hls(&source, &out_dir).await {
            Ok(()) => {}
            Err(ToolError::Failed { stderr, .. }) => {
                tracing::warn!(%track_id, stderr, "FFmpeg menolak berkas");
                return self.reject(track_id, "transcode_failed").await;
            }
            Err(other) => return Err(other.into()),
        }

        let layout = TrackLayout::new(track_id);
        upload(&self.storage, &out_dir.join("master.m3u8"), &layout.master_playlist(), "application/vnd.apple.mpegurl")
            .await?;
        let mut sizes = Vec::new();
        for r in Rendition::ALL {
            let media = out_dir.join(format!("{}.mp4", r.name()));
            let playlist = out_dir.join(format!("{}.m3u8", r.name()));
            upload(&self.storage, &media, &layout.media_file(r), "audio/mp4").await?;
            upload(&self.storage, &playlist, &layout.media_playlist(r), "application/vnd.apple.mpegurl").await?;
            sizes.push((r, tokio::fs::metadata(&media).await?.len() as i64));
        }

        let mut tx = self.db.begin().await?;
        let still_waiting = sqlx::query_scalar!("SELECT status FROM tracks WHERE id = $1 FOR UPDATE", track_id)
            .fetch_optional(&mut *tx)
            .await?
            .is_some_and(|s| s == "processing");
        if !still_waiting {
            // Lagu dihapus atau diturunkan selama diproses: jangan hidupkan kembali.
            tx.rollback().await?;
            self.storage.delete_prefix(&layout.prefix()).await?;
            return Ok(Outcome::Skipped("lagu berubah selama diproses"));
        }
        for (r, size) in &sizes {
            sqlx::query!(
                "INSERT INTO track_assets (track_id, quality, codec, bitrate_kbps, storage_key, hls_manifest_key, size_bytes)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (track_id, quality) DO UPDATE SET codec = excluded.codec, bitrate_kbps = excluded.bitrate_kbps,
                 storage_key = excluded.storage_key, hls_manifest_key = excluded.hls_manifest_key, size_bytes = excluded.size_bytes",
                track_id,
                r.name(),
                r.codec(),
                r.bitrate_kbps() as i32,
                layout.media_file(*r),
                layout.media_playlist(*r),
                size
            )
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query!(
            "UPDATE tracks SET status = 'live', duration_ms = $2, hls_master_key = $3, fingerprint = $4,
             failure_reason = NULL, updated_at = now() WHERE id = $1",
            track_id,
            probe.duration_ms as i32,
            layout.master_playlist(),
            fingerprint
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        self.reindex_album(track.album_id).await;
        tracing::info!(%track_id, duration_ms = probe.duration_ms, source_codec = probe.codec, "lagu live");
        Ok(Outcome::Done)
    }

    pub async fn process_cover(&self, album_id: Uuid) -> anyhow::Result<Outcome> {
        let Some(original) = sqlx::query_scalar!("SELECT cover_key FROM albums WHERE id = $1", album_id)
            .fetch_optional(&self.db)
            .await?
            .flatten()
        else {
            return Ok(Outcome::Skipped("album tanpa sampul"));
        };
        if original.starts_with("public/") {
            return Ok(Outcome::Skipped("sampul sudah diproses"));
        }
        tokio::fs::create_dir_all(&self.work_dir).await?;
        let scratch = tempfile::Builder::new().prefix("nada-cover-").tempdir_in(&self.work_dir)?;
        let input = scratch.path().join("cover-source");
        let output = scratch.path().join("cover.jpg");
        self.storage.download_to(&original, &input).await.context("mengunduh sampul")?;
        match self.tools.render_cover(&input, &output).await {
            Ok(()) => {}
            Err(ToolError::Failed { stderr, .. }) => {
                tracing::warn!(%album_id, stderr, "sampul tidak bisa dibaca, dibuang");
                sqlx::query!("UPDATE albums SET cover_key = NULL WHERE id = $1 AND cover_key = $2", album_id, original)
                    .execute(&self.db)
                    .await?;
                return Ok(Outcome::Rejected("invalid_image".into()));
            }
            Err(other) => return Err(other.into()),
        }
        let bytes = tokio::fs::read(&output).await?;
        let digest = hex::encode(&Sha256::digest(&bytes)[..6]);
        let key = format!("public/covers/{album_id}/{digest}-640.jpg");
        self.storage.put_bytes(&key, bytes.into(), "image/jpeg").await?;
        let updated = sqlx::query!(
            "UPDATE albums SET cover_key = $3, updated_at = now() WHERE id = $1 AND cover_key = $2",
            album_id,
            original,
            key
        )
        .execute(&self.db)
        .await?;
        if updated.rows_affected() == 0 {
            self.storage.delete(&key).await?;
            return Ok(Outcome::Skipped("sampul berubah selama diproses"));
        }
        self.reindex_album(album_id).await;
        Ok(Outcome::Done)
    }

    /// Padanan `nada_server::indexing::reindex_album` untuk lagu yang baru live.
    async fn reindex_album(&self, album_id: Uuid) {
        let Some(search) = &self.search else { return };
        let result: anyhow::Result<()> = async {
            let rows = sqlx::query!(
                r#"SELECT t.id, t.title, t.duration_ms, t.explicit, t.status,
                          al.title AS album_title, al.album_type, al.cover_key, al.release_at,
                          ar.id AS artist_id, ar.name AS artist_name
                   FROM tracks t JOIN albums al ON al.id = t.album_id JOIN artists ar ON ar.id = t.artist_id
                   WHERE al.id = $1"#,
                album_id
            )
            .fetch_all(&self.db)
            .await?;
            let Some(first) = rows.first() else { return Ok(()) };
            let cover =
                first.cover_key.as_deref().filter(|k| k.starts_with("public/")).map(|k| self.storage.public_url(k));
            let docs: Vec<TrackDoc> = rows
                .iter()
                .filter(|r| r.status == "live")
                .map(|r| TrackDoc {
                    id: r.id.to_string(),
                    title: r.title.clone(),
                    artist_id: r.artist_id.to_string(),
                    artist_name: r.artist_name.clone(),
                    album_id: album_id.to_string(),
                    album_title: r.album_title.clone(),
                    cover_url: cover.clone(),
                    duration_ms: i64::from(r.duration_ms.unwrap_or(0)),
                    explicit: r.explicit,
                    release_ts: r.release_at.unix_timestamp(),
                })
                .collect();
            if docs.is_empty() {
                return Ok(());
            }
            search.upsert(IndexName::Tracks, &docs).await?;
            let album = AlbumDoc {
                id: album_id.to_string(),
                title: first.album_title.clone(),
                artist_id: first.artist_id.to_string(),
                artist_name: first.artist_name.clone(),
                cover_url: cover,
                album_type: first.album_type.clone(),
                release_ts: first.release_at.unix_timestamp(),
            };
            search.upsert(IndexName::Albums, &[album]).await?;
            Ok(())
        }
        .await;
        if let Err(err) = result {
            tracing::warn!(%err, %album_id, "gagal memperbarui indeks pencarian");
        }
    }
}

async fn upload(storage: &Storage, path: &Path, key: &str, content_type: &str) -> anyhow::Result<()> {
    storage.put_file(key, path, content_type).await.with_context(|| format!("mengunggah {key}"))
}
