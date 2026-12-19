use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nada_infra::jobs::{JobQueue, RetryOutcome};
use nada_infra::search::SearchClient;
use nada_infra::storage::Storage;
use nada_infra::{env_optional, env_required, telemetry};
use nada_worker::ffmpeg::Tools;
use nada_worker::{Outcome, Worker};
use sqlx::postgres::PgPoolOptions;
use tracing::Instrument;

const MAX_ATTEMPTS: u32 = 3;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let _telemetry = telemetry::init("nada-worker")?;

    let db = PgPoolOptions::new().max_connections(5).connect(&env_required("DATABASE_URL")?).await?;
    nada_worker::MIGRATOR.run(&db).await?;
    let queue = Arc::new(JobQueue::connect(&env_required("REDIS_URL")?, "nada").await?);
    let search = match env_optional("MEILI_URL") {
        Some(url) => Some(SearchClient::new(
            &url,
            env_optional("MEILI_KEY"),
            &env_optional("MEILI_INDEX_PREFIX").unwrap_or_else(|| "nada".into()),
        )?),
        None => None,
    };
    let tools = Tools {
        ffmpeg: env_optional("FFMPEG_PATH").unwrap_or_else(|| "ffmpeg".into()).into(),
        ffprobe: env_optional("FFPROBE_PATH").unwrap_or_else(|| "ffprobe".into()).into(),
        timeout: Duration::from_secs(
            env_optional("TRANSCODE_TIMEOUT_SECS").and_then(|v| v.parse().ok()).unwrap_or(900),
        ),
    };
    let worker = Arc::new(Worker {
        db,
        storage: Storage::from_env()?,
        search,
        tools,
        work_dir: PathBuf::from(
            env_optional("WORK_DIR")
                .unwrap_or_else(|| std::env::temp_dir().join("nada-worker").to_string_lossy().into_owned()),
        ),
    });

    let base_id = env_optional("WORKER_ID").unwrap_or_else(|| {
        std::env::var("HOSTNAME").or_else(|_| std::env::var("COMPUTERNAME")).unwrap_or_else(|_| "worker".into())
    });
    let concurrency: usize = env_optional("WORKER_CONCURRENCY").and_then(|v| v.parse().ok()).unwrap_or(2).max(1);
    let stopping = Arc::new(AtomicBool::new(false));

    let mut tasks = Vec::new();
    for slot in 0..concurrency {
        let worker_id = format!("{base_id}-{slot}");
        let recovered = queue.recover(&worker_id).await?;
        if recovered > 0 {
            tracing::warn!(worker_id, recovered, "job yang tertinggal dikembalikan ke antrean");
        }
        tasks.push(tokio::spawn(run_slot(worker_id, queue.clone(), worker.clone(), stopping.clone())));
    }
    tracing::info!(concurrency, "worker Nada berjalan");

    telemetry::shutdown_signal().await;
    tracing::info!("berhenti setelah job yang sedang berjalan selesai");
    stopping.store(true, Ordering::SeqCst);
    for task in tasks {
        let _ = task.await;
    }
    Ok(())
}

async fn run_slot(worker_id: String, queue: Arc<JobQueue>, worker: Arc<Worker>, stopping: Arc<AtomicBool>) {
    while !stopping.load(Ordering::SeqCst) {
        let reservation = match queue.reserve(&worker_id, Duration::from_secs(5)).await {
            Ok(Some(r)) => r,
            Ok(None) => continue,
            Err(err) => {
                tracing::error!(%err, "gagal mengambil job, mencoba lagi");
                tokio::time::sleep(Duration::from_secs(3)).await;
                continue;
            }
        };
        let job = reservation.envelope.job.clone();
        let attempt = reservation.envelope.attempt;
        let started = std::time::Instant::now();
        let span = tracing::info_span!("job", ?job, attempt);
        match worker.handle(&job).instrument(span).await {
            Ok(outcome) => {
                match &outcome {
                    Outcome::Done => {
                        tracing::info!(?job, elapsed_ms = started.elapsed().as_millis() as u64, "job selesai")
                    }
                    Outcome::Skipped(why) => tracing::info!(?job, why, "job dilewati"),
                    Outcome::Rejected(reason) => tracing::warn!(?job, reason, "masukan job ditolak"),
                }
                if let Err(err) = queue.ack(&reservation).await {
                    tracing::error!(%err, ?job, "gagal menandai job selesai");
                }
            }
            Err(err) => {
                tracing::error!(error = format!("{err:#}"), ?job, attempt, "job gagal");
                // Jeda bertahap sebelum dicoba lagi agar gangguan sementara sempat pulih.
                tokio::time::sleep(Duration::from_secs(u64::from(attempt + 1) * 5)).await;
                match queue.retry(reservation, MAX_ATTEMPTS).await {
                    Ok(RetryOutcome::Requeued { attempt }) => tracing::info!(?job, attempt, "job dijadwalkan ulang"),
                    Ok(RetryOutcome::DeadLettered) => worker.give_up(&job, &format!("{err:#}")).await,
                    Err(redis_err) => tracing::error!(%redis_err, ?job, "gagal menjadwalkan ulang job"),
                }
            }
        }
    }
}
