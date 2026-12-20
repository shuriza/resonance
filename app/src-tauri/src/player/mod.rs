//! Layanan pemutar aplikasi Tauri. Antrean memakai `nada_core::PlayQueue` (logika yang sama dengan
//! klien web lewat WebAssembly), suaranya dikerjakan mesin audio per platform: rodio dan Symphonia di
//! desktop, Media3 di Android, AVPlayer di iOS. Status dikirim ke UI lewat event `player://state` dan
//! `player://queue`.
//!
//! Mesin audio memegang lagu sekarang dan lagu berikutnya, lalu berpindah sendiri saat lagu habis.
//! Layanan ini mengenali perpindahan itu dari tanda (`token`) lagu yang sedang berbunyi.

#[cfg(desktop)]
mod decoder;
#[cfg(desktop)]
mod engine;
#[cfg(mobile)]
#[path = "mobile.rs"]
mod engine;
#[cfg(desktop)]
pub mod media_controls;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nada_core::store::LocalStore;
use nada_core::{PlayQueue, QueueItem, QueueView, RepeatMode, Step, TrackRef, TrackSource};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::api::Api;
use engine::{Command, Engine, Media};

/// Kode galat yang diterjemahkan UI ke bahasa pengguna.
pub mod codes {
    #[cfg(desktop)]
    pub const FILE_MISSING: &str = "file_missing";
    pub const UNSUPPORTED_FORMAT: &str = "unsupported_format";
    pub const STREAM_UNAVAILABLE: &str = "stream_unavailable";
    #[cfg(desktop)]
    pub const NETWORK: &str = "network";
    pub const NO_AUDIO_DEVICE: &str = "no_audio_device";
    /// Hanya dari mesin audio ponsel: URL bertanda tangan sudah tidak berlaku.
    pub const EXPIRED: &str = "expired";
}

/// Yang dilaporkan mesin audio. Bentuknya sama di semua platform.
#[derive(Clone, Debug, Default)]
pub struct Status {
    /// Tanda lagu yang sedang ada di perangkat output.
    pub token: u64,
    pub loaded: bool,
    pub paused: bool,
    /// Menunggu data, hanya dilaporkan mesin ponsel.
    pub buffering: bool,
    pub position: Duration,
    pub duration: Option<Duration>,
    /// Lagu habis dan tidak ada lagu berikutnya yang menyambung.
    pub ended: bool,
    /// Kode galat pemutaran dari mesin ponsel.
    pub error: Option<String>,
    pub device_error: Option<String>,
    /// Berapa kali perangkat output dibuka ulang, misalnya karena headphone dicabut. Lagu yang sedang
    /// dimuat ikut hilang bersama perangkat lama, jadi harus dimuat lagi.
    pub device_epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaybackStatus {
    Idle,
    Loading,
    Playing,
    Paused,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSnapshot {
    pub status: PlaybackStatus,
    pub current: Option<QueueItem>,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub queue_revision: u64,
    pub queue_length: usize,
    pub error: Option<String>,
}

/// Lagu berikutnya yang sedang disiapkan atau sudah diserahkan ke mesin audio.
struct Upcoming {
    uid: String,
    token: u64,
    ready: bool,
}

struct State {
    queue: PlayQueue,
    /// Tanda lagu aktif. Hasil pemuatan dengan tanda lain berarti sudah tersusul dan dibuang.
    token: u64,
    last_token: u64,
    loading: bool,
    /// Keinginan terakhir pengguna: menjeda selagi memuat harus menang atas pemuatan yang selesai
    /// belakangan.
    want_play: bool,
    /// Lagu aktif belum dimuat ke mesin audio (antrean dipulihkan, atau antrean selesai).
    needs_load: bool,
    resume_at: Duration,
    upcoming: Option<Upcoming>,
    /// URL yang kedaluwarsa sudah diminta ulang sekali untuk lagu ini.
    renewed: bool,
    error: Option<String>,
    volume: f32,
    listened: Duration,
    last_tick: Instant,
    /// Lihat `Status::device_epoch`.
    device_epoch: u64,
    last_snapshot: Option<PlayerSnapshot>,
    emitted_revision: u64,
    saved_revision: u64,
    last_save: Instant,
    /// UI sedang terlihat. Di ponsel, event tidak dikirim ke WebView yang tertidur.
    ui_visible: bool,
}

impl State {
    fn new(queue: PlayQueue, resume_at: Duration, volume: f32) -> Self {
        Self {
            token: 0,
            last_token: 0,
            loading: false,
            want_play: false,
            needs_load: queue.current().is_some(),
            resume_at,
            upcoming: None,
            renewed: false,
            error: None,
            volume,
            listened: Duration::ZERO,
            last_tick: Instant::now(),
            device_epoch: 0,
            last_snapshot: None,
            emitted_revision: 0,
            saved_revision: queue.revision(),
            last_save: Instant::now(),
            ui_visible: true,
            queue,
        }
    }

    /// Tanda selalu naik, jadi tanda yang lebih besar selalu berarti lagu yang lebih baru.
    fn new_token(&mut self) -> u64 {
        self.last_token += 1;
        self.last_token
    }

    /// Pemutaran lagu aktif yang cukup lama untuk dicatat: 30 detik, atau separuh lagu untuk lagu
    /// pendek. Penghitungnya dikosongkan.
    fn take_listen(&mut self) -> Option<Listen> {
        let listened = std::mem::take(&mut self.listened);
        let item = self.queue.current()?;
        let TrackSource::Remote { track_id } = &item.track.source else { return None };
        let limit = Duration::from_secs(30);
        let threshold = item.track.duration_ms.map_or(limit, |d| Duration::from_millis(d / 2).min(limit));
        if listened.is_zero() || listened < threshold {
            return None;
        }
        // Waktu dihitung dari jam, jadi bisa sedikit melebihi panjang lagu saat berpindah.
        let played_ms = (listened.as_millis() as u64).min(item.track.duration_ms.unwrap_or(u64::MAX));
        Some(Listen { track_id: track_id.clone(), played_ms })
    }

    /// Posisi lagu aktif. Bila mesin audio belum atau tidak lagi memegangnya (sedang memuat, atau
    /// layanan Android sedang ditutup), dipakai posisi terakhir yang diketahui.
    fn position(&self, status: &Status) -> Duration {
        let held = !self.needs_load && !self.loading && status.token == self.token;
        if held { status.position } else { self.resume_at }
    }

    /// Tentukan langkah berikutnya dari laporan mesin audio.
    fn react(&mut self, status: &Status) -> (Reaction, Option<Listen>) {
        // Perangkat output hilang atau baru tersedia lagi (desktop).
        if status.device_error.is_some() {
            self.error.get_or_insert_with(|| codes::NO_AUDIO_DEVICE.into());
            return (Reaction::None, None);
        }
        if status.device_epoch != self.device_epoch {
            let first_open = self.device_epoch == 0;
            let recovered = self.error.as_deref() == Some(codes::NO_AUDIO_DEVICE);
            self.device_epoch = status.device_epoch;
            if recovered {
                self.error = None;
            }
            if recovered || (!first_open && !self.needs_load && !self.loading) {
                let position = self.last_snapshot.as_ref().map_or(0, |s| s.position_ms);
                let position = Duration::from_millis(position);
                return (Reaction::Reload { autoplay: self.want_play, position }, None);
            }
        }
        if self.loading || self.needs_load || status.token < self.token {
            return (Reaction::None, None);
        }
        if status.token > self.token {
            // Mesin audio pindah sendiri ke lagu berikutnya.
            let listen = self.take_listen();
            let step = self.queue.advance(false);
            let current = self.queue.current().map(|item| &item.uid);
            let expected = self.upcoming.as_ref().filter(|next| next.token == status.token).map(|next| &next.uid);
            if expected.is_none() || expected != current {
                // Antrean diubah setelah lagu itu terlanjur disambungkan: muat lagu yang benar.
                return (Reaction::Apply(step), listen);
            }
            self.upcoming = None;
            self.token = status.token;
            self.resume_at = status.position;
            self.renewed = false;
            return (Reaction::Changed, listen);
        }
        // Di ponsel, jeda bisa datang dari layar kunci, headset, atau panggilan telepon.
        #[cfg(mobile)]
        if status.loaded {
            self.want_play = !status.paused;
        }
        if let Some(code) = &status.error {
            self.resume_at = status.position;
            if code == codes::EXPIRED && !self.renewed {
                self.renewed = true;
                return (Reaction::Reload { autoplay: self.want_play, position: status.position }, None);
            }
            let code = if code == codes::EXPIRED { codes::STREAM_UNAVAILABLE } else { code };
            self.error = Some(code.into());
            self.needs_load = true;
            return (Reaction::Changed, None);
        }
        if status.ended {
            let listen = self.take_listen();
            return (Reaction::Apply(self.queue.advance(false)), listen);
        }
        (Reaction::None, None)
    }
}

/// Satu pemutaran yang dicatat untuk statistik musisi.
#[derive(Debug, PartialEq, Eq)]
struct Listen {
    track_id: String,
    played_ms: u64,
}

/// Yang harus dilakukan setelah membaca status mesin audio.
#[derive(Debug, PartialEq)]
enum Reaction {
    None,
    /// Keadaan berubah tanpa perlu memuat apa pun, misalnya mesin pindah sendiri ke lagu berikutnya.
    Changed,
    /// Muat ulang lagu aktif mulai dari posisi ini.
    Reload {
        autoplay: bool,
        position: Duration,
    },
    Apply(Step),
}

pub struct PlayerService {
    app: AppHandle,
    engine: Engine,
    state: tokio::sync::Mutex<State>,
    api: Arc<Api>,
    store: Arc<Mutex<LocalStore>>,
}

impl PlayerService {
    pub fn new(app: AppHandle, store: Arc<Mutex<LocalStore>>, api: Arc<Api>) -> Arc<Self> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let device = format!("d{:x}", now & 0xFFFF_FFFF);
        let (restored, volume) = match store.lock() {
            Ok(store) => {
                let volume = store.setting("volume").ok().flatten().and_then(|v| v.parse().ok());
                (store.load_playback().ok().flatten(), volume.unwrap_or(0.8))
            }
            Err(_) => (None, 0.8),
        };
        let (queue, resume_at) = match restored {
            Some((mut queue, position)) => {
                queue.set_uid_prefix(device);
                (queue, Duration::from_millis(position))
            }
            None => (PlayQueue::new(device, now), Duration::ZERO),
        };
        let engine = Engine::spawn(&app);
        engine.send(Command::Volume(volume));
        Arc::new(Self { app, engine, state: tokio::sync::Mutex::new(State::new(queue, resume_at, volume)), api, store })
    }

    /// Detak 4 kali per detik: ikuti mesin audio, kirim posisi ke UI, simpan antrean.
    pub fn spawn_ticker(self: &Arc<Self>) {
        let service = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(250));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                interval.tick().await;
                service.tick().await;
            }
        });
    }

    pub async fn snapshot(&self) -> PlayerSnapshot {
        let st = self.state.lock().await;
        self.build_snapshot(&st)
    }

    pub async fn queue_view(&self) -> QueueView {
        self.state.lock().await.queue.view()
    }

    /// Antrean lengkap (termasuk urutan acak) untuk dibagikan ke perangkat lain lewat sinkronisasi.
    pub async fn queue_snapshot(&self) -> PlayQueue {
        self.state.lock().await.queue.clone()
    }

    pub async fn set_ui_visible(&self, visible: bool) {
        self.state.lock().await.ui_visible = visible;
        if visible {
            self.emit_state(true).await;
        }
    }

    pub async fn set_queue(self: &Arc<Self>, tracks: Vec<TrackRef>, start: usize, autoplay: bool) {
        {
            let mut st = self.state.lock().await;
            self.record(st.take_listen());
            st.queue.replace(tracks, start);
        }
        self.load_current(autoplay, Duration::ZERO).await;
    }

    pub async fn play_next(self: &Arc<Self>, tracks: Vec<TrackRef>) {
        self.add(|queue| queue.play_next(tracks)).await;
    }

    pub async fn append(self: &Arc<Self>, tracks: Vec<TrackRef>) {
        self.add(|queue| queue.append(tracks)).await;
    }

    async fn add(self: &Arc<Self>, change: impl FnOnce(&mut PlayQueue) -> Vec<String>) {
        let was_empty = {
            let mut st = self.state.lock().await;
            let was_empty = st.queue.is_empty();
            change(&mut st.queue);
            was_empty
        };
        if was_empty {
            self.load_current(true, Duration::ZERO).await;
        }
        self.emit_state(true).await;
    }

    pub async fn remove(self: &Arc<Self>, uid: String) {
        let (current_changed, playing) = {
            let mut st = self.state.lock().await;
            let playing = self.is_playing(&st);
            (st.queue.remove(&uid) == Some(true), playing)
        };
        if current_changed {
            self.load_current(playing, Duration::ZERO).await;
        }
        self.emit_state(true).await;
    }

    pub async fn move_item(self: &Arc<Self>, from: usize, to: usize) {
        self.state.lock().await.queue.move_item(from, to);
        self.emit_state(true).await;
    }

    pub async fn clear_upcoming(self: &Arc<Self>) {
        self.state.lock().await.queue.clear_upcoming();
        self.emit_state(true).await;
    }

    pub async fn set_shuffle(self: &Arc<Self>, on: bool) {
        self.state.lock().await.queue.set_shuffle(on);
        self.emit_state(true).await;
    }

    pub async fn set_repeat(self: &Arc<Self>, mode: RepeatMode) {
        self.state.lock().await.queue.set_repeat(mode);
        self.emit_state(true).await;
    }

    pub async fn jump(self: &Arc<Self>, uid: String) {
        let found = {
            let mut st = self.state.lock().await;
            self.record(st.take_listen());
            st.queue.jump_to(&uid).is_some()
        };
        if found {
            self.load_current(true, Duration::ZERO).await;
        }
    }

    pub async fn play(self: &Arc<Self>) {
        let (needs_load, loading, resume) = {
            let mut st = self.state.lock().await;
            st.want_play = true;
            (st.needs_load || st.error.is_some(), st.loading, st.resume_at)
        };
        if needs_load && !loading {
            self.load_current(true, resume).await;
            return;
        }
        if !loading {
            self.engine.send(Command::Play);
        }
        self.emit_state(true).await;
    }

    pub async fn pause(self: &Arc<Self>) {
        self.state.lock().await.want_play = false;
        self.engine.send(Command::Pause);
        self.emit_state(true).await;
    }

    pub async fn toggle(self: &Arc<Self>) {
        let playing = {
            let st = self.state.lock().await;
            self.is_playing(&st)
        };
        if playing { self.pause().await } else { self.play().await }
    }

    pub async fn next(self: &Arc<Self>) {
        let step = {
            let mut st = self.state.lock().await;
            self.record(st.take_listen());
            st.queue.advance(true)
        };
        self.apply_step(step).await;
    }

    pub async fn previous(self: &Arc<Self>) {
        let step = {
            let mut st = self.state.lock().await;
            let position = st.position(&self.engine.status());
            st.queue.previous(position.as_millis() as u64)
        };
        match step {
            Step::Restart(_) => self.seek(0).await,
            other => {
                {
                    let mut st = self.state.lock().await;
                    self.record(st.take_listen());
                }
                self.apply_step(other).await;
            }
        }
    }

    pub async fn seek(self: &Arc<Self>, position_ms: u64) {
        let target = Duration::from_millis(position_ms);
        let needs_load = {
            let mut st = self.state.lock().await;
            if st.needs_load {
                st.resume_at = target;
            }
            st.needs_load
        };
        if !needs_load {
            self.engine.send(Command::Seek(target));
        }
        self.emit_state(true).await;
    }

    pub async fn set_volume(self: &Arc<Self>, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        self.state.lock().await.volume = volume;
        self.engine.send(Command::Volume(volume));
        if let Ok(store) = self.store.lock() {
            let _ = store.set_setting("volume", &volume.to_string());
        }
        self.emit_state(true).await;
    }

    #[cfg(desktop)]
    pub async fn handle_media_event(self: &Arc<Self>, event: souvlaki::MediaControlEvent) {
        use souvlaki::{MediaControlEvent as E, SeekDirection};
        match event {
            E::Play => self.play().await,
            E::Pause => self.pause().await,
            E::Toggle => self.toggle().await,
            E::Next => self.next().await,
            E::Previous => self.previous().await,
            E::Stop => self.pause().await,
            E::SetPosition(p) => self.seek(p.0.as_millis() as u64).await,
            E::Seek(direction) | E::SeekBy(direction, _) => {
                let step = match event {
                    E::SeekBy(_, amount) => amount,
                    _ => Duration::from_secs(10),
                };
                let now = {
                    let st = self.state.lock().await;
                    st.position(&self.engine.status())
                };
                let target = match direction {
                    SeekDirection::Forward => now + step,
                    SeekDirection::Backward => now.saturating_sub(step),
                };
                self.seek(target.as_millis() as u64).await;
            }
            E::SetVolume(v) => self.set_volume(v as f32).await,
            _ => {}
        }
    }

    fn is_playing(&self, st: &State) -> bool {
        if st.needs_load || st.loading {
            return st.loading && st.want_play;
        }
        let status = self.engine.status();
        status.loaded && !status.paused
    }

    async fn apply_step(self: &Arc<Self>, step: Step) {
        match step {
            Step::Track(_) | Step::Restart(_) => self.load_current(true, Duration::ZERO).await,
            Step::Finished(_) => {
                {
                    let mut st = self.state.lock().await;
                    st.token = st.new_token();
                    st.upcoming = None;
                    st.want_play = false;
                    st.needs_load = true;
                    st.resume_at = Duration::ZERO;
                }
                self.engine.send(Command::Stop);
                self.emit_state(true).await;
            }
        }
    }

    /// Muat lagu aktif ke mesin audio. Pemuatan yang tersusul pemuatan lain dibuang.
    async fn load_current(self: &Arc<Self>, autoplay: bool, start: Duration) {
        let pending = {
            let mut st = self.state.lock().await;
            st.error = None;
            st.needs_load = false;
            st.renewed = false;
            st.want_play = autoplay;
            st.listened = Duration::ZERO;
            st.resume_at = start;
            let prepared = st.upcoming.take().filter(|next| next.ready);
            match st.queue.current().cloned() {
                None => {
                    st.loading = false;
                    st.token = st.new_token();
                    self.engine.send(Command::Stop);
                    None
                }
                Some(item) => match prepared {
                    // Sudah siap di mesin audio: pindah tanpa membuka ulang.
                    Some(next) if next.uid == item.uid && start.is_zero() => {
                        st.loading = false;
                        st.token = next.token;
                        self.engine.send(Command::SkipToNext { autoplay });
                        None
                    }
                    _ => {
                        st.loading = true;
                        st.token = st.new_token();
                        Some((item, st.token))
                    }
                },
            }
        };
        if let Some((item, token)) = pending {
            self.emit_state(true).await;
            let result = self.open(&item).await;
            let mut st = self.state.lock().await;
            if st.token != token {
                return;
            }
            st.loading = false;
            match result {
                Ok(media) => self.engine.send(Command::Start { media, token, start, autoplay: st.want_play }),
                Err(code) => {
                    log::warn!("gagal memuat {:?}: {code}", item.track.source);
                    st.error = Some(code);
                    st.needs_load = true;
                }
            }
        }
        // Beri mesin audio waktu menerapkan perintah sebelum status dibaca ulang.
        tokio::time::sleep(Duration::from_millis(60)).await;
        self.emit_state(true).await;
    }

    #[cfg(desktop)]
    async fn open(&self, item: &QueueItem) -> Result<Media, String> {
        use stream_download::storage::temp::TempStorageProvider;
        use stream_download::{Settings, StreamDownload};
        let hint = item.track.duration_ms.map(Duration::from_millis);
        match &item.track.source {
            TrackSource::Local { path } => {
                let path = std::path::PathBuf::from(path);
                let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
                tokio::task::spawn_blocking(move || {
                    let file = std::fs::File::open(&path).map_err(|_| codes::FILE_MISSING.to_string())?;
                    decoder::TrackDecoder::open(Box::new(file), extension.as_deref(), hint)
                        .map(Box::new)
                        .map_err(|_| codes::UNSUPPORTED_FORMAT.to_string())
                })
                .await
                .map_err(|e| e.to_string())?
            }
            TrackSource::Remote { track_id } => {
                let url = self.api.stream_url(track_id, "file").await.map_err(|err| err.code().to_string())?;
                let parsed = url.parse().map_err(|_| codes::STREAM_UNAVAILABLE.to_string())?;
                let reader = StreamDownload::new_http(parsed, TempStorageProvider::new(), Settings::default())
                    .await
                    .map_err(|_| codes::NETWORK.to_string())?;
                let length = reader.content_length();
                tokio::task::spawn_blocking(move || {
                    decoder::TrackDecoder::open(Box::new(decoder::SyncReader::new(reader, length)), Some("mp4"), hint)
                        .map(Box::new)
                        .map_err(|_| codes::STREAM_UNAVAILABLE.to_string())
                })
                .await
                .map_err(|e| e.to_string())?
            }
            TrackSource::Youtube { .. } | TrackSource::Audius { .. } => Err(codes::UNSUPPORTED_FORMAT.to_string()),
        }
    }

    #[cfg(mobile)]
    async fn open(&self, item: &QueueItem) -> Result<Media, String> {
        match &item.track.source {
            // File lokal di ponsel belum didukung (fase 2).
            TrackSource::Local { .. } | TrackSource::Youtube { .. } | TrackSource::Audius { .. } => {
                Err(codes::UNSUPPORTED_FORMAT.to_string())
            }
            TrackSource::Remote { track_id } => {
                let url = self.api.stream_url(track_id, "hls").await.map_err(|err| err.code().to_string())?;
                Ok(Media::new(url, &item.track))
            }
        }
    }

    async fn tick(self: &Arc<Self>) {
        let status = self.engine.status();
        let reaction = {
            let mut st = self.state.lock().await;
            let now = Instant::now();
            if status.token == st.token && status.loaded && !status.paused && !status.buffering {
                let elapsed = now - st.last_tick;
                st.listened += elapsed;
            }
            st.last_tick = now;
            st.resume_at = st.position(&status);
            let (reaction, listen) = st.react(&status);
            self.record(listen);
            if matches!(reaction, Reaction::None | Reaction::Changed) {
                self.prepare_next(&mut st, &status);
            }
            reaction
        };
        match reaction {
            Reaction::None => self.emit_state(false).await,
            Reaction::Changed => self.emit_state(true).await,
            Reaction::Reload { autoplay, position } => {
                let renewed = self.state.lock().await.renewed;
                self.load_current(autoplay, position).await;
                self.state.lock().await.renewed = renewed;
            }
            Reaction::Apply(step) => self.apply_step(step).await,
        }
        self.persist(false).await;
    }

    /// Serahkan lagu berikutnya ke mesin audio, dan perbarui bila antrean berubah.
    fn prepare_next(self: &Arc<Self>, st: &mut State, status: &Status) {
        if st.loading || st.needs_load || !status.loaded || status.token != st.token {
            return;
        }
        let wanted = st.queue.peek_next().cloned();
        if st.upcoming.as_ref().map(|next| &next.uid) == wanted.as_ref().map(|item| &item.uid) {
            return;
        }
        if st.upcoming.take().is_some() {
            self.engine.send(Command::SetNext(None));
        }
        let Some(item) = wanted else { return };
        if let Some(window) = engine::PREPARE_BEFORE_END {
            let remaining = status.duration.and_then(|d| d.checked_sub(status.position));
            if remaining.is_none_or(|r| r > window) {
                return;
            }
        }
        let token = st.new_token();
        st.upcoming = Some(Upcoming { uid: item.uid.clone(), token, ready: false });
        let service = self.clone();
        tauri::async_runtime::spawn(async move {
            let result = service.open(&item).await;
            let mut st = service.state.lock().await;
            // Bila gagal, lagu dibuka ulang saat gilirannya dan galatnya tampil saat itu juga.
            if let Some(next) = st.upcoming.as_mut().filter(|next| next.token == token)
                && let Ok(media) = result
            {
                next.ready = true;
                service.engine.send(Command::SetNext(Some((media, token))));
            }
        });
    }

    fn record(&self, listen: Option<Listen>) {
        if let Some(Listen { track_id, played_ms }) = listen {
            let api = self.api.clone();
            tauri::async_runtime::spawn(async move { api.record_play(&track_id, played_ms).await });
        }
    }

    fn build_snapshot(&self, st: &State) -> PlayerSnapshot {
        let current = st.queue.current().cloned();
        let mut snapshot = PlayerSnapshot {
            status: PlaybackStatus::Idle,
            position_ms: st.resume_at.as_millis() as u64,
            duration_ms: current.as_ref().and_then(|c| c.track.duration_ms),
            volume: st.volume,
            shuffle: st.queue.shuffle(),
            repeat: st.queue.repeat(),
            queue_revision: st.queue.revision(),
            queue_length: st.queue.len(),
            error: st.error.clone(),
            current,
        };
        snapshot.status = if st.error.is_some() {
            PlaybackStatus::Error
        } else if st.loading {
            if st.want_play { PlaybackStatus::Loading } else { PlaybackStatus::Paused }
        } else if snapshot.current.is_none() {
            PlaybackStatus::Idle
        } else if st.needs_load {
            PlaybackStatus::Paused
        } else {
            let status = self.engine.status();
            snapshot.position_ms = st.position(&status).as_millis() as u64;
            if snapshot.duration_ms.is_none() {
                snapshot.duration_ms = status.duration.map(|d| d.as_millis() as u64);
            }
            match (status.loaded && !status.paused, status.buffering) {
                (true, true) => PlaybackStatus::Loading,
                (true, false) => PlaybackStatus::Playing,
                (false, _) => PlaybackStatus::Paused,
            }
        };
        snapshot
    }

    async fn emit_state(&self, force: bool) {
        let mut st = self.state.lock().await;
        let snapshot = self.build_snapshot(&st);
        let changed = st.last_snapshot.as_ref().is_none_or(|prev| {
            prev.position_ms.abs_diff(snapshot.position_ms) >= 200
                || PlayerSnapshot { position_ms: snapshot.position_ms, ..prev.clone() } != snapshot
        });
        if !force && !changed {
            return;
        }
        #[cfg(desktop)]
        let media_changed = st.last_snapshot.as_ref().is_none_or(|prev| {
            prev.status != snapshot.status
                || prev.current.as_ref().map(|c| &c.uid) != snapshot.current.as_ref().map(|c| &c.uid)
        });
        st.last_snapshot = Some(snapshot.clone());
        if st.ui_visible {
            if st.emitted_revision != snapshot.queue_revision {
                st.emitted_revision = snapshot.queue_revision;
                let _ = self.app.emit("player://queue", st.queue.view());
            }
            let _ = self.app.emit("player://state", &snapshot);
        }
        drop(st);
        #[cfg(desktop)]
        if media_changed {
            self.update_media_controls(&snapshot);
        }
    }

    #[cfg(desktop)]
    fn update_media_controls(&self, snapshot: &PlayerSnapshot) {
        use media_controls::{NowPlaying, Playback};
        let position = Duration::from_millis(snapshot.position_ms);
        let playback = match snapshot.status {
            PlaybackStatus::Playing | PlaybackStatus::Loading => Playback::Playing(position),
            PlaybackStatus::Paused | PlaybackStatus::Error => Playback::Paused(position),
            PlaybackStatus::Idle => Playback::Stopped,
        };
        let now = snapshot.current.as_ref().map(|item| NowPlaying {
            title: item.track.title.clone(),
            artist: item.track.artist.clone(),
            album: item.track.album.clone(),
            cover_url: item
                .track
                .artwork_url
                .as_ref()
                .map(|url| if url.starts_with("http") { url.clone() } else { format!("file://{url}") }),
            duration: snapshot.duration_ms.map(Duration::from_millis),
        });
        media_controls::update(&self.app, now, playback);
    }

    async fn persist(&self, force: bool) {
        let mut st = self.state.lock().await;
        let revision = st.queue.revision();
        let due = st.last_save.elapsed() >= Duration::from_secs(10);
        if !force && revision == st.saved_revision && !due {
            return;
        }
        let position = st.position(&self.engine.status());
        let snapshot = st.queue.clone();
        st.saved_revision = revision;
        st.last_save = Instant::now();
        drop(st);
        if let Ok(store) = self.store.lock()
            && let Err(err) = store.save_playback(&snapshot, position.as_millis() as u64)
        {
            log::warn!("antrean gagal disimpan: {err}");
        }
    }

    pub async fn flush(&self) {
        self.persist(true).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(titles: &[&str]) -> State {
        let mut queue = PlayQueue::new("uji", 1);
        let tracks = titles.iter().map(|title| {
            let mut track = TrackRef::remote(format!("id-{title}"), *title, "Artis");
            track.duration_ms = Some(60_000);
            track
        });
        queue.replace(tracks.collect(), 0);
        let mut state = State::new(queue, Duration::ZERO, 0.8);
        state.needs_load = false;
        state.want_play = true;
        state.token = state.new_token();
        state
    }

    fn title(state: &State) -> &str {
        &state.queue.current().unwrap().track.title
    }

    /// Seperti `prepare_next` yang sudah selesai.
    fn prepare(state: &mut State) -> u64 {
        let uid = state.queue.peek_next().unwrap().uid.clone();
        let token = state.new_token();
        state.upcoming = Some(Upcoming { uid, token, ready: true });
        token
    }

    fn playing(token: u64) -> Status {
        Status { token, loaded: true, ..Default::default() }
    }

    #[test]
    fn follows_the_engine_to_the_next_track() {
        let mut st = state(&["A", "B"]);
        st.listened = Duration::from_secs(61);
        let next = prepare(&mut st);
        assert_eq!(st.react(&playing(1)), (Reaction::None, None));
        let (reaction, listen) = st.react(&playing(next));
        assert_eq!((reaction, title(&st), st.token), (Reaction::Changed, "B", next));
        assert_eq!(listen, Some(Listen { track_id: "id-A".into(), played_ms: 60_000 }));
        assert!(st.upcoming.is_none(), "lagu sesudahnya disiapkan lagi");
    }

    #[test]
    fn corrects_the_engine_when_the_queue_changed_too_late() {
        let mut st = state(&["A", "B", "C"]);
        let joined = prepare(&mut st);
        // B sudah disambungkan di mesin audio, lalu pengguna menaruh C di depannya.
        st.queue.move_item(2, 1);
        let right = prepare(&mut st);
        let (reaction, _) = st.react(&playing(joined));
        assert!(matches!(reaction, Reaction::Apply(Step::Track(item)) if item.track.title == "C"));
        assert_eq!(title(&st), "C");
        assert_eq!(st.upcoming.as_ref().map(|next| next.token), Some(right), "dekoder yang benar tetap dipakai");
    }

    #[test]
    fn ignores_reports_about_the_previous_track() {
        let mut st = state(&["A", "B"]);
        st.token = st.new_token();
        assert_eq!(st.react(&Status { ended: true, ..playing(1) }), (Reaction::None, None));
        assert_eq!(title(&st), "A");
    }

    #[test]
    fn advances_when_nothing_was_prepared() {
        let mut st = state(&["A", "B"]);
        let ended = Status { token: 1, ended: true, ..Default::default() };
        assert!(matches!(st.react(&ended).0, Reaction::Apply(Step::Track(item)) if item.track.title == "B"));
        let mut last = state(&["A"]);
        assert!(matches!(last.react(&ended).0, Reaction::Apply(Step::Finished(_))));
    }

    #[test]
    fn renews_an_expired_url_once() {
        let mut st = state(&["A"]);
        let position = Duration::from_secs(40);
        let expired = Status { token: 1, position, error: Some(codes::EXPIRED.into()), ..Default::default() };
        assert_eq!(st.react(&expired).0, Reaction::Reload { autoplay: true, position });
        assert_eq!(st.react(&expired).0, Reaction::Changed);
        assert_eq!(st.error.as_deref(), Some(codes::STREAM_UNAVAILABLE));
        assert_eq!(st.resume_at, position, "bisa dilanjutkan dari posisi yang sama");
    }

    #[test]
    fn reloads_after_the_output_device_changes() {
        let mut st = state(&["A"]);
        let on = |epoch| Status { device_epoch: epoch, ..playing(1) };
        assert_eq!(st.react(&on(1)).0, Reaction::None, "pembukaan pertama bukan pergantian");
        let missing = Status { device_error: Some("tidak ada".into()), ..on(1) };
        assert_eq!(st.react(&missing).0, Reaction::None);
        assert_eq!(st.error.as_deref(), Some(codes::NO_AUDIO_DEVICE));
        assert!(matches!(st.react(&on(2)).0, Reaction::Reload { autoplay: true, .. }));
        assert_eq!(st.error, None);
    }

    #[test]
    fn keeps_the_last_position_when_the_engine_lets_go() {
        let mut st = state(&["A"]);
        let at = Duration::from_secs(14);
        st.resume_at = st.position(&Status { position: at, ..playing(1) });
        assert_eq!(st.position(&Status::default()), at, "mesin sudah dikosongkan");
        st.loading = true;
        st.resume_at = Duration::from_secs(3);
        assert_eq!(st.position(&playing(1)), Duration::from_secs(3), "sedang memuat dari posisi lain");
    }

    #[test]
    fn short_listens_are_not_counted() {
        let mut st = state(&["A"]);
        st.listened = Duration::from_secs(29);
        assert_eq!(st.take_listen(), None);
        st.listened = Duration::from_secs(30);
        assert_eq!(st.take_listen(), Some(Listen { track_id: "id-A".into(), played_ms: 30_000 }));
        assert_eq!(st.take_listen(), None, "tidak dihitung dua kali");
    }
}
