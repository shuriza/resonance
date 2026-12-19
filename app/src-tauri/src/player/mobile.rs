//! Mesin audio ponsel: meneruskan perintah ke plugin native (`media/`) dan merangkum laporannya
//! menjadi `Status`.

use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use nada_core::TrackRef;
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_nada_media::{Event, Item, Media as NativePlayer};

use super::{PlayerService, Status};

/// Lagu yang siap diputar: URL HLS bertanda tangan dan keterangan untuk layar kunci.
pub struct Media {
    url: String,
    track: TrackRef,
}

impl Media {
    pub fn new(url: String, track: &TrackRef) -> Self {
        Self { url, track: track.clone() }
    }

    fn into_item(self, token: u64) -> Item {
        let Self { url, track } = self;
        Item {
            token,
            url,
            title: track.title,
            artist: track.artist,
            album: track.album,
            artwork_url: track.artwork_url.filter(|u| u.starts_with("http")),
            duration_ms: track.duration_ms,
        }
    }
}

/// Lagu berikutnya diserahkan segera. Pemutar native baru mengunduhnya setelah lagu sekarang selesai
/// diunduh, dan dengan begitu pergantian lagu tidak bergantung pada Rust saat layar mati.
pub const PREPARE_BEFORE_END: Option<Duration> = None;

pub enum Command {
    Start {
        media: Media,
        token: u64,
        start: Duration,
        autoplay: bool,
    },
    SetNext(Option<(Media, u64)>),
    SkipToNext {
        autoplay: bool,
    },
    Play,
    Pause,
    Seek(Duration),
    /// Diabaikan: di ponsel volume diatur dengan tombol perangkat.
    Volume(#[allow(dead_code)] f32),
    Stop,
}

/// Laporan terakhir dan kapan diterima. Pemutar native melapor sekali per detik, posisi di antaranya
/// dihitung dari jam.
struct Report {
    status: Status,
    received: Instant,
}

pub struct Engine {
    tx: mpsc::Sender<Command>,
    report: Arc<Mutex<Report>>,
}

impl Engine {
    pub fn spawn(app: &AppHandle) -> Self {
        let report = Arc::new(Mutex::new(Report {
            status: Status { paused: true, ..Default::default() },
            received: Instant::now(),
        }));
        let (tx, rx) = mpsc::channel();
        let (app, shared) = (app.clone(), report.clone());
        // Panggilan ke plugin menunggu jawaban thread utama, jadi tidak boleh dari thread async.
        thread::Builder::new()
            .name("nada-audio".into())
            .spawn(move || {
                let native = app.state::<NativePlayer<Wry>>();
                let handle = app.clone();
                native.listen(move |event| receive(&handle, &shared, event));
                for command in rx {
                    run(&native, command);
                }
            })
            .expect("thread audio bisa dibuat");
        Self { tx, report }
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }

    pub fn status(&self) -> Status {
        let Ok(report) = self.report.lock() else { return Status::default() };
        let mut status = report.status.clone();
        if status.loaded && !status.paused && !status.buffering {
            let position = status.position + report.received.elapsed();
            status.position = status.duration.map_or(position, |d| position.min(d));
        }
        status
    }
}

fn run(native: &NativePlayer<Wry>, command: Command) {
    match command {
        Command::Start { media, token, start, autoplay } => {
            native.load(&media.into_item(token), start.as_millis() as u64, autoplay);
        }
        Command::SetNext(next) => {
            native.set_next(next.map(|(media, token)| media.into_item(token)).as_ref());
        }
        Command::SkipToNext { autoplay } => native.skip_to_next(autoplay),
        Command::Play => native.play(),
        Command::Pause => native.pause(),
        Command::Seek(position) => native.seek(position.as_millis() as u64),
        Command::Volume(_) => {}
        Command::Stop => native.stop(),
    }
}

fn receive(app: &AppHandle, report: &Mutex<Report>, event: Event) {
    let forward = |next: bool| {
        let Some(player) = app.try_state::<Arc<PlayerService>>().map(|p| p.inner().clone()) else { return };
        tauri::async_runtime::spawn(async move { if next { player.next().await } else { player.previous().await } });
    };
    match event {
        Event::Next => forward(true),
        Event::Previous => forward(false),
        Event::State { token, playing, buffering, ended, position_ms, duration_ms, error } => {
            let Ok(mut report) = report.lock() else { return };
            report.received = Instant::now();
            report.status = Status {
                token,
                loaded: token != 0 && !ended && error.is_none(),
                paused: !playing,
                buffering,
                position: Duration::from_millis(position_ms),
                duration: duration_ms.map(Duration::from_millis),
                ended,
                error,
                ..Default::default()
            };
        }
    }
}
