//! Tes worker dengan FFmpeg dan PostgreSQL sungguhan. Dilewati bila FFmpeg tidak terpasang.
//!
//! Jalankan: `DATABASE_URL=postgres://nada:nada@127.0.0.1:54329/nada cargo test -p nada-worker`

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use nada_infra::jobs::Job;
use nada_infra::media::{Rendition, TrackLayout};
use nada_infra::storage::{FsStorage, Storage};
use nada_worker::ffmpeg::Tools;
use nada_worker::{Outcome, Worker};
use sqlx::PgPool;
use uuid::Uuid;

fn ffmpeg_available() -> bool {
    std::process::Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success())
}

fn generate(args: &[&str], output: &Path) {
    std::fs::create_dir_all(output.parent().unwrap()).unwrap();
    let status = std::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .arg(output)
        .status()
        .unwrap();
    assert!(status.success(), "ffmpeg gagal membuat {output:?}");
}

struct Setup {
    worker: Worker,
    dir: tempfile::TempDir,
}

impl Setup {
    fn new(pool: PgPool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::Fs(Arc::new(FsStorage::new(dir.path().join("storage"), "http://api.test", b"rahasia")));
        let tools = Tools { ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into(), timeout: Duration::from_secs(120) };
        let worker = Worker { db: pool, storage, search: None, tools, work_dir: dir.path().join("kerja") };
        Self { worker, dir }
    }

    fn storage_path(&self, key: &str) -> std::path::PathBuf {
        self.worker.storage.as_fs().unwrap().path_for(key).unwrap()
    }

    async fn artist(&self, email: &str) -> Uuid {
        let user: Uuid = sqlx::query_scalar("INSERT INTO users (email, name) VALUES ($1, 'Musisi') RETURNING id")
            .bind(email)
            .fetch_one(&self.worker.db)
            .await
            .unwrap();
        sqlx::query_scalar("INSERT INTO artists (user_id, name) VALUES ($1, 'Musisi') RETURNING id")
            .bind(user)
            .fetch_one(&self.worker.db)
            .await
            .unwrap()
    }

    /// Album + satu lagu `processing` yang sumbernya `source_key`.
    async fn track(&self, artist: Uuid, source_key: &str, cover_key: Option<&str>) -> (Uuid, Uuid) {
        let album: Uuid = sqlx::query_scalar(
            "INSERT INTO albums (artist_id, title, album_type, cover_key, release_at) VALUES ($1, 'Album', 'single', $2, now()) RETURNING id",
        )
        .bind(artist)
        .bind(cover_key)
        .fetch_one(&self.worker.db)
        .await
        .unwrap();
        let track: Uuid = sqlx::query_scalar(
            "INSERT INTO tracks (album_id, artist_id, title, track_number, status, source_key) VALUES ($1, $2, 'Lagu', 1, 'processing', $3) RETURNING id",
        )
        .bind(album)
        .bind(artist)
        .bind(source_key)
        .fetch_one(&self.worker.db)
        .await
        .unwrap();
        (album, track)
    }

    async fn status(&self, track: Uuid) -> (String, Option<String>) {
        sqlx::query_as("SELECT status, failure_reason FROM tracks WHERE id = $1")
            .bind(track)
            .fetch_one(&self.worker.db)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrator = "nada_worker::MIGRATOR")]
async fn transcodes_upload_into_three_hls_renditions(pool: PgPool) {
    if !ffmpeg_available() {
        eprintln!("FFmpeg tidak ditemukan, tes dilewati");
        return;
    }
    let setup = Setup::new(pool);
    let artist = setup.artist("a@contoh.id").await;
    let key = "uploads/u1/lagu.flac";
    generate(
        &["-f", "lavfi", "-i", "sine=frequency=523:duration=8:sample_rate=44100", "-ac", "2"],
        &setup.storage_path(key),
    );
    let (_, track) = setup.track(artist, key, None).await;

    assert_eq!(setup.worker.handle(&Job::TranscodeTrack { track_id: track }).await.unwrap(), Outcome::Done);
    let (status, reason) = setup.status(track).await;
    assert_eq!(status, "live");
    assert_eq!(reason, None);

    let (duration, fingerprint, master_key): (Option<i32>, Option<String>, Option<String>) =
        sqlx::query_as("SELECT duration_ms, fingerprint, hls_master_key FROM tracks WHERE id = $1")
            .bind(track)
            .fetch_one(&setup.worker.db)
            .await
            .unwrap();
    assert!((7_900..=8_100).contains(&duration.unwrap()), "durasi {duration:?}");
    assert!(fingerprint.is_some_and(|f| f.len() > 20), "sidik jari Chromaprint tersimpan");
    let layout = TrackLayout::new(track);
    assert_eq!(master_key.as_deref(), Some(layout.master_playlist().as_str()));

    let assets: Vec<(String, String, i32, i64)> = sqlx::query_as(
        "SELECT quality, codec, bitrate_kbps, size_bytes FROM track_assets WHERE track_id = $1 ORDER BY bitrate_kbps",
    )
    .bind(track)
    .fetch_all(&setup.worker.db)
    .await
    .unwrap();
    assert_eq!(
        assets.iter().map(|a| (a.0.as_str(), a.1.as_str(), a.2)).collect::<Vec<_>>(),
        vec![("low", "opus", 64), ("normal", "aac", 128), ("high", "aac", 256)]
    );
    assert!(assets.iter().all(|a| a.3 > 1_000));

    let master = std::fs::read_to_string(setup.storage_path(&layout.master_playlist())).unwrap();
    assert_eq!(master.matches("#EXT-X-STREAM-INF").count(), 3);
    assert!(master.contains("CODECS=\"opus\""));
    assert!(master.contains("CODECS=\"mp4a.40.2\""));
    for r in Rendition::ALL {
        let playlist = std::fs::read_to_string(setup.storage_path(&layout.media_playlist(r))).unwrap();
        assert!(playlist.contains("#EXT-X-BYTERANGE"), "{}: segmen byte range", r.name());
        assert!(playlist.contains(&format!("#EXT-X-MAP:URI=\"{}.mp4\"", r.name())));
        assert!(playlist.trim_end().ends_with("#EXT-X-ENDLIST"));
        assert!(setup.storage_path(&layout.media_file(r)).exists());
    }

    // Berkas fMP4 AAC bisa dibaca sebagai berkas utuh (dipakai pemutar desktop).
    let probe =
        setup.worker.tools.probe(&setup.storage_path(&layout.media_file(Rendition::Normal))).await.unwrap().unwrap();
    assert_eq!(probe.codec, "aac");
    assert!((7_500..=8_500).contains(&probe.duration_ms));

    assert_eq!(
        setup.worker.handle(&Job::TranscodeTrack { track_id: track }).await.unwrap(),
        Outcome::Skipped("lagu tidak menunggu transcoding"),
        "job ganda tidak memproses ulang"
    );

    // Artis lain mengunggah berkas yang sama persis: ditolak sebagai duplikat.
    let other = setup.artist("peniru@contoh.id").await;
    let copy_key = "uploads/u2/salinan.flac";
    std::fs::create_dir_all(setup.storage_path(copy_key).parent().unwrap()).unwrap();
    std::fs::copy(setup.storage_path(key), setup.storage_path(copy_key)).unwrap();
    let (_, copy) = setup.track(other, copy_key, None).await;
    assert_eq!(
        setup.worker.handle(&Job::TranscodeTrack { track_id: copy }).await.unwrap(),
        Outcome::Rejected("duplicate_content".into())
    );
    assert_eq!(setup.status(copy).await, ("failed".to_string(), Some("duplicate_content".to_string())));

    assert_eq!(setup.worker.handle(&Job::PurgePrefix { prefix: layout.prefix() }).await.unwrap(), Outcome::Done);
    assert!(!setup.storage_path(&layout.master_playlist()).exists());
}

#[sqlx::test(migrator = "nada_worker::MIGRATOR")]
async fn rejects_files_that_are_not_usable_audio(pool: PgPool) {
    if !ffmpeg_available() {
        eprintln!("FFmpeg tidak ditemukan, tes dilewati");
        return;
    }
    let setup = Setup::new(pool);
    let artist = setup.artist("b@contoh.id").await;

    let image = "uploads/u/gambar.flac";
    generate(
        &["-f", "lavfi", "-i", "color=c=blue:s=32x32", "-frames:v", "1", "-f", "image2", "-c:v", "png"],
        &setup.storage_path(image),
    );
    let (_, not_audio) = setup.track(artist, image, None).await;
    let outcome = setup.worker.transcode(not_audio).await.unwrap();
    assert!(matches!(outcome, Outcome::Rejected(ref r) if r == "not_audio" || r == "unreadable_file"), "{outcome:?}");

    let short = "uploads/u/pendek.wav";
    generate(&["-f", "lavfi", "-i", "sine=duration=0.3"], &setup.storage_path(short));
    let (_, too_short) = setup.track(artist, short, None).await;
    assert_eq!(setup.worker.transcode(too_short).await.unwrap(), Outcome::Rejected("too_short".into()));

    let garbage = "uploads/u/acak.mp3";
    std::fs::write(setup.storage_path(garbage), b"bukan audio sama sekali").unwrap();
    let (_, broken) = setup.track(artist, garbage, None).await;
    assert!(matches!(setup.worker.transcode(broken).await.unwrap(), Outcome::Rejected(_)));

    let (_, missing) = setup.track(artist, "uploads/u/tidak-ada.flac", None).await;
    assert!(setup.worker.transcode(missing).await.is_err(), "berkas hilang = galat sementara, dicoba ulang");
    setup.worker.give_up(&Job::TranscodeTrack { track_id: missing }, "storage tidak bisa dihubungi").await;
    let (status, reason) = setup.status(missing).await;
    assert_eq!(status, "failed");
    assert!(reason.unwrap().starts_with("processing_error"));

    assert_eq!(setup.worker.transcode(Uuid::new_v4()).await.unwrap(), Outcome::Skipped("lagu sudah dihapus"));
    drop(setup.dir);
}

#[sqlx::test(migrator = "nada_worker::MIGRATOR")]
async fn covers_are_cropped_to_square_and_published(pool: PgPool) {
    if !ffmpeg_available() {
        eprintln!("FFmpeg tidak ditemukan, tes dilewati");
        return;
    }
    let setup = Setup::new(pool);
    let artist = setup.artist("c@contoh.id").await;
    let upload = "uploads/u/sampul.png";
    generate(&["-f", "lavfi", "-i", "color=c=0x14213d:s=1200x800", "-frames:v", "1"], &setup.storage_path(upload));
    let (album, _) = setup.track(artist, "uploads/u/x.flac", Some(upload)).await;

    assert_eq!(setup.worker.handle(&Job::ProcessCover { album_id: album }).await.unwrap(), Outcome::Done);
    let key: String = sqlx::query_scalar("SELECT cover_key FROM albums WHERE id = $1")
        .bind(album)
        .fetch_one(&setup.worker.db)
        .await
        .unwrap();
    assert!(key.starts_with(&format!("public/covers/{album}/")) && key.ends_with("-640.jpg"), "{key}");

    let output = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0"])
        .arg(setup.storage_path(&key))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "640,640");
    assert_eq!(setup.worker.process_cover(album).await.unwrap(), Outcome::Skipped("sampul sudah diproses"));

    let bad = "uploads/u/rusak.png";
    std::fs::write(setup.storage_path(bad), b"bukan gambar").unwrap();
    let (bad_album, _) = setup.track(artist, "uploads/u/y.flac", Some(bad)).await;
    assert_eq!(setup.worker.process_cover(bad_album).await.unwrap(), Outcome::Rejected("invalid_image".into()));
    let cleared: Option<String> = sqlx::query_scalar("SELECT cover_key FROM albums WHERE id = $1")
        .bind(bad_album)
        .fetch_one(&setup.worker.db)
        .await
        .unwrap();
    assert_eq!(cleared, None);
}
