//! Antrean job di Redis dengan pola reliable queue: `BLMOVE` memindahkan job dari antrean utama ke
//! daftar "sedang diproses" milik worker, lalu job baru dihapus setelah selesai (`ack`). Bila
//! worker mati di tengah jalan, job di daftarnya dikembalikan ke antrean saat worker hidup lagi.

use std::time::Duration;

use redis::aio::{ConnectionManager, MultiplexedConnection};
use redis::{AsyncCommands, Client, Direction};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::now_unix;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Job {
    /// Ubah unggahan asli menjadi HLS beberapa bitrate lalu tandai lagu sebagai live.
    TranscodeTrack { track_id: Uuid },
    /// Ubah ukuran sampul album yang baru diunggah.
    ProcessCover { album_id: Uuid },
    /// Hapus objek storage dengan awalan tertentu (lagu atau akun yang dihapus).
    PurgePrefix { prefix: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    pub id: Uuid,
    pub job: Job,
    pub attempt: u32,
    pub enqueued_at: i64,
}

/// Job yang sedang dipegang worker. Wajib diakhiri dengan `ack` atau `retry`.
#[derive(Debug)]
pub struct Reservation {
    pub envelope: Envelope,
    raw: String,
    processing_key: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RetryOutcome {
    Requeued { attempt: u32 },
    DeadLettered,
}

pub struct JobQueue {
    client: Client,
    conn: ConnectionManager,
    blocking: Mutex<Option<MultiplexedConnection>>,
    queue_key: String,
    dead_key: String,
    namespace: String,
}

impl JobQueue {
    pub async fn connect(redis_url: &str, namespace: &str) -> redis::RedisResult<Self> {
        let client = Client::open(redis_url)?;
        let conn = ConnectionManager::new(client.clone()).await?;
        Ok(Self {
            client,
            conn,
            blocking: Mutex::new(None),
            queue_key: format!("{namespace}:jobs"),
            dead_key: format!("{namespace}:jobs:dead"),
            namespace: namespace.to_string(),
        })
    }

    fn processing_key(&self, worker_id: &str) -> String {
        format!("{}:jobs:processing:{worker_id}", self.namespace)
    }

    pub async fn push(&self, job: Job) -> redis::RedisResult<Uuid> {
        let envelope = Envelope { id: Uuid::new_v4(), job, attempt: 0, enqueued_at: now_unix() };
        let raw = serde_json::to_string(&envelope).expect("Envelope selalu bisa diserialisasi");
        let mut conn = self.conn.clone();
        let _: usize = conn.lpush(&self.queue_key, raw).await?;
        Ok(envelope.id)
    }

    /// Tunggu job hingga `timeout`. Memakai koneksi terpisah tanpa batas waktu respons karena
    /// perintah blocking akan melewati batas bawaan klien (500 ms).
    pub async fn reserve(&self, worker_id: &str, timeout: Duration) -> redis::RedisResult<Option<Reservation>> {
        let processing_key = self.processing_key(worker_id);
        let mut guard = self.blocking.lock().await;
        if guard.is_none() {
            let config = redis::AsyncConnectionConfig::new().set_response_timeout(None);
            *guard = Some(self.client.get_multiplexed_async_connection_with_config(&config).await?);
        }
        let conn = guard.as_mut().expect("baru saja diisi");
        let raw: Option<String> = match conn
            .blmove(&self.queue_key, &processing_key, Direction::Right, Direction::Left, timeout.as_secs_f64())
            .await
        {
            Ok(raw) => raw,
            Err(err) => {
                *guard = None;
                return Err(err);
            }
        };
        drop(guard);
        let Some(raw) = raw else { return Ok(None) };
        match serde_json::from_str::<Envelope>(&raw) {
            Ok(envelope) => Ok(Some(Reservation { envelope, raw, processing_key })),
            Err(err) => {
                tracing::error!(%err, raw, "job tidak bisa dibaca, dipindah ke dead letter");
                let mut conn = self.conn.clone();
                let _: usize = conn.lrem(&processing_key, 1, &raw).await?;
                let _: usize = conn.lpush(&self.dead_key, &raw).await?;
                Ok(None)
            }
        }
    }

    pub async fn ack(&self, reservation: &Reservation) -> redis::RedisResult<()> {
        let mut conn = self.conn.clone();
        let _: usize = conn.lrem(&reservation.processing_key, 1, &reservation.raw).await?;
        Ok(())
    }

    /// Kembalikan job ke antrean dengan percobaan berikutnya, atau pindahkan ke dead letter bila
    /// sudah mencapai `max_attempts`.
    pub async fn retry(&self, reservation: Reservation, max_attempts: u32) -> redis::RedisResult<RetryOutcome> {
        let mut envelope = reservation.envelope.clone();
        envelope.attempt += 1;
        let raw = serde_json::to_string(&envelope).expect("Envelope selalu bisa diserialisasi");
        let target = if envelope.attempt >= max_attempts { &self.dead_key } else { &self.queue_key };
        let mut conn = self.conn.clone();
        let _: () = redis::pipe()
            .atomic()
            .lrem(&reservation.processing_key, 1, &reservation.raw)
            .ignore()
            .lpush(target, raw)
            .ignore()
            .query_async(&mut conn)
            .await?;
        Ok(if envelope.attempt >= max_attempts {
            RetryOutcome::DeadLettered
        } else {
            RetryOutcome::Requeued { attempt: envelope.attempt }
        })
    }

    /// Kembalikan job yang tertinggal di daftar worker ini (misalnya karena worker crash).
    pub async fn recover(&self, worker_id: &str) -> redis::RedisResult<usize> {
        let processing_key = self.processing_key(worker_id);
        let mut conn = self.conn.clone();
        let mut moved = 0;
        loop {
            let item: Option<String> =
                conn.lmove(&processing_key, &self.queue_key, Direction::Right, Direction::Right).await?;
            if item.is_none() {
                break;
            }
            moved += 1;
        }
        Ok(moved)
    }

    pub async fn pending(&self) -> redis::RedisResult<usize> {
        let mut conn = self.conn.clone();
        conn.llen(&self.queue_key).await
    }

    pub async fn dead_letters(&self) -> redis::RedisResult<usize> {
        let mut conn = self.conn.clone();
        conn.llen(&self.dead_key).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_json_is_tagged() {
        let job = Job::TranscodeTrack { track_id: Uuid::nil() };
        let json = serde_json::to_string(&job).unwrap();
        assert_eq!(json, r#"{"type":"transcode_track","track_id":"00000000-0000-0000-0000-000000000000"}"#);
    }

    /// Butuh Redis: `REDIS_URL=redis://127.0.0.1:63790 cargo test -p nada-infra -- --ignored`.
    #[tokio::test]
    #[ignore = "butuh Redis"]
    async fn reserve_ack_retry_and_recover() {
        let url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:63790".into());
        let ns = format!("nada-test-{}", Uuid::new_v4().simple());
        let queue = JobQueue::connect(&url, &ns).await.unwrap();

        assert!(queue.reserve("w1", Duration::from_millis(100)).await.unwrap().is_none());

        let id = queue.push(Job::TranscodeTrack { track_id: Uuid::nil() }).await.unwrap();
        queue.push(Job::PurgePrefix { prefix: "tracks/x/".into() }).await.unwrap();
        assert_eq!(queue.pending().await.unwrap(), 2);

        let first = queue.reserve("w1", Duration::from_secs(1)).await.unwrap().unwrap();
        assert_eq!(first.envelope.id, id, "FIFO");
        queue.ack(&first).await.unwrap();

        let second = queue.reserve("w1", Duration::from_secs(1)).await.unwrap().unwrap();
        assert_eq!(queue.retry(second, 2).await.unwrap(), RetryOutcome::Requeued { attempt: 1 });
        let again = queue.reserve("w1", Duration::from_secs(1)).await.unwrap().unwrap();
        assert_eq!(again.envelope.attempt, 1);
        assert_eq!(queue.retry(again, 2).await.unwrap(), RetryOutcome::DeadLettered);
        assert_eq!(queue.dead_letters().await.unwrap(), 1);

        queue.push(Job::ProcessCover { album_id: Uuid::nil() }).await.unwrap();
        let _abandoned = queue.reserve("w2", Duration::from_secs(1)).await.unwrap().unwrap();
        assert_eq!(queue.pending().await.unwrap(), 0);
        assert_eq!(queue.recover("w2").await.unwrap(), 1);
        assert_eq!(queue.pending().await.unwrap(), 1);

        let mut conn = queue.conn.clone();
        let keys: Vec<String> = conn.keys(format!("{ns}:*")).await.unwrap();
        if !keys.is_empty() {
            let _: () = conn.del(keys).await.unwrap();
        }
    }
}
