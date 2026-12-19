//! Mesin audio desktop. Satu thread khusus memegang perangkat output rodio (tidak boleh berpindah
//! thread di beberapa platform) dan menerima perintah lewat channel.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rodio::source::UniformSourceIterator;
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, Player, SampleRate, Source};

use super::Status;
use super::decoder::TrackDecoder;

/// Lagu yang siap diputar.
pub type Media = Box<TrackDecoder>;

/// Dekoder berikutnya dibuka menjelang akhir lagu, supaya berkas yang tidak jadi diputar tidak
/// terlanjur diunduh.
pub const PREPARE_BEFORE_END: Option<Duration> = Some(Duration::from_secs(15));

/// Jeda antarpercobaan membuka perangkat output.
const REOPEN_DELAY: Duration = Duration::from_secs(1);

/// Lagu berikutnya disambungkan ke antrean rodio saat sisa lagu tinggal segini. Setelah tersambung ia
/// tidak bisa dibatalkan tanpa menghentikan lagu sekarang, jadi ditunda sampai hampir habis.
const JOIN_BEFORE_END: Duration = Duration::from_millis(1500);

pub enum Command {
    Start {
        media: Media,
        token: u64,
        start: Duration,
        autoplay: bool,
    },
    /// Lagu yang menyambung otomatis setelah lagu sekarang habis.
    SetNext(Option<(Media, u64)>),
    SkipToNext {
        autoplay: bool,
    },
    Play,
    Pause,
    Seek(Duration),
    Volume(f32),
    Stop,
}

pub struct Engine {
    tx: mpsc::Sender<Command>,
    status: Arc<Mutex<Status>>,
}

impl Engine {
    pub fn spawn(_app: &tauri::AppHandle) -> Self {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(Status { paused: true, ..Default::default() }));
        let shared = status.clone();
        thread::Builder::new()
            .name("nada-audio".into())
            .spawn(move || run(rx, shared, Output::open))
            .expect("thread audio bisa dibuat");
        Self { tx, status }
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

struct Output {
    /// Harus tetap hidup selama `player` dipakai. Kosong di tes, yang tidak memakai perangkat nyata.
    _sink: Option<MixerDeviceSink>,
    player: Player,
    /// Format perangkat, lihat `append`.
    format: (ChannelCount, SampleRate),
    /// Dinyalakan oleh thread audio saat perangkat hilang.
    lost: Arc<AtomicBool>,
}

impl Output {
    fn open(volume: f32) -> Result<Self, rodio::DeviceSinkError> {
        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        let mut sink = DeviceSinkBuilder::from_default_device()?
            .with_error_callback(move |err: rodio::cpal::Error| {
                log::warn!("perangkat audio bermasalah: {err}");
                flag.store(true, Ordering::Relaxed);
            })
            .open_sink_or_fallback()?;
        sink.log_on_drop(false);
        let player = Player::connect_new(sink.mixer());
        player.set_volume(loudness(volume));
        let format = (sink.config().channel_count(), sink.config().sample_rate());
        Ok(Self { _sink: Some(sink), player, format, lost })
    }

    /// Masukkan lagu ke antrean rodio dalam format perangkat. Rodio hanya membaca jumlah kanal dan
    /// sample rate dari sumber pertama lalu memakainya untuk semua sumber sesudahnya, sehingga tanpa
    /// ini lagu mono setelah lagu stereo berjalan dua kali lebih cepat.
    fn append(&self, media: TrackDecoder) {
        let (channels, rate) = self.format;
        self.player.append(UniformSourceIterator::new(media, channels, rate));
    }
}

/// Kurva kuadrat agar penggeser volume terasa linear di telinga.
fn loudness(volume: f32) -> f32 {
    volume.clamp(0.0, 1.0).powi(2)
}

/// Lagu sesudah yang sedang diputar.
#[derive(Default)]
struct Upcoming {
    /// Siap, tetapi belum disambungkan.
    waiting: Option<(Media, u64)>,
    /// Sudah ada di antrean rodio: tanda dan durasinya.
    joined: Option<(u64, Option<Duration>)>,
}

fn run<E: std::fmt::Display>(
    rx: mpsc::Receiver<Command>,
    status: Arc<Mutex<Status>>,
    open: impl Fn(f32) -> Result<Output, E>,
) {
    let mut volume = 0.8;
    let mut output: Option<Output> = None;
    let mut retry_at = Instant::now();
    let mut upcoming = Upcoming::default();
    loop {
        if output.as_ref().is_some_and(|o| o.lost.load(Ordering::Relaxed)) {
            output = None;
            retry_at = Instant::now() + Duration::from_millis(300);
        }
        if output.is_none() && Instant::now() >= retry_at {
            match open(volume) {
                Ok(opened) => {
                    output = Some(opened);
                    upcoming = Upcoming::default();
                    if let Ok(mut st) = status.lock() {
                        st.device_error = None;
                        st.device_epoch += 1;
                        st.loaded = false;
                        st.ended = false;
                    }
                }
                Err(err) => {
                    log::error!("perangkat audio tidak bisa dibuka: {err}");
                    retry_at = Instant::now() + REOPEN_DELAY;
                    if let Ok(mut st) = status.lock() {
                        st.device_error = Some(err.to_string());
                    }
                }
            }
        }
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(command) => {
                if let Command::Volume(value) = command {
                    volume = value;
                }
                if let Some(output) = &output {
                    handle(output, command, &status, &mut upcoming);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if let (Some(output), Ok(mut st)) = (&output, status.lock()) {
            observe(output, &mut st, &mut upcoming);
        }
    }
}

fn join(output: &Output, upcoming: &mut Upcoming) {
    if let Some((media, token)) = upcoming.waiting.take() {
        upcoming.joined = Some((token, media.total_duration()));
        output.append(*media);
    }
}

/// Perbarui status dari rodio, termasuk perpindahan ke lagu yang sudah disambungkan.
fn observe(output: &Output, st: &mut Status, upcoming: &mut Upcoming) {
    let player = &output.player;
    st.paused = player.is_paused();
    if !st.loaded {
        return;
    }
    if player.len() <= 1
        && let Some((token, duration)) = upcoming.joined.take()
    {
        st.token = token;
        st.duration = duration;
    }
    st.position = player.get_pos();
    let remaining = st.duration.and_then(|d| d.checked_sub(st.position));
    if player.empty() || remaining.is_some_and(|r| r <= JOIN_BEFORE_END) {
        join(output, upcoming);
    }
    if player.empty() {
        match upcoming.joined.take() {
            Some((token, duration)) => (st.token, st.duration) = (token, duration),
            None => (st.ended, st.loaded) = (true, false),
        }
    }
}

/// Status hanya dikunci sebentar: `try_seek` bisa menunggu jaringan, dan UI membaca status terus.
fn handle(output: &Output, command: Command, status: &Mutex<Status>, upcoming: &mut Upcoming) {
    let player = &output.player;
    let update = |change: &dyn Fn(&mut Status)| {
        if let Ok(mut st) = status.lock() {
            change(&mut st);
        }
    };
    let set_playing = |on: bool| if on { player.play() } else { player.pause() };
    let start = |media: Media, token: u64, position: Duration, autoplay: bool| {
        let duration = media.total_duration();
        player.clear();
        output.append(*media);
        if !position.is_zero()
            && let Err(err) = player.try_seek(position)
        {
            log::warn!("seek awal gagal: {err}");
        }
        set_playing(autoplay);
        update(&|st| {
            *st = Status { token, loaded: true, ended: false, paused: !autoplay, position, duration, ..st.clone() };
        });
    };
    match command {
        Command::Start { media, token, start: position, autoplay } => {
            *upcoming = Upcoming::default();
            start(media, token, position, autoplay);
        }
        Command::SetNext(next) => upcoming.waiting = next,
        Command::SkipToNext { autoplay } => {
            if let Some((media, token)) = upcoming.waiting.take() {
                start(media, token, Duration::ZERO, autoplay);
            } else if upcoming.joined.is_some() {
                // Perpindahannya dicatat `observe` begitu lagu lama hilang dari antrean rodio.
                player.skip_one();
                set_playing(autoplay);
            }
        }
        Command::Play => player.play(),
        Command::Pause => player.pause(),
        Command::Seek(position) => match player.try_seek(position) {
            Ok(()) => update(&|st| st.position = position),
            Err(err) => log::warn!("seek gagal: {err}"),
        },
        Command::Volume(volume) => player.set_volume(loudness(volume)),
        Command::Stop => {
            *upcoming = Upcoming::default();
            player.clear();
            update(&|st| {
                *st = Status { loaded: false, ended: false, position: Duration::ZERO, duration: None, ..st.clone() };
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZero;
    use std::sync::atomic::AtomicUsize;

    fn wait_until(status: &Mutex<Status>, what: &str, check: impl Fn(&Status) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !check(&status.lock().unwrap()) {
            assert!(Instant::now() < deadline, "tidak tercapai: {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Nada WAV di memori dengan format apa pun.
    fn tone(channels: u16, rate: u32, length: Duration) -> Media {
        let frames = (length.as_secs_f64() * f64::from(rate)) as u32;
        let mut samples = Vec::new();
        for frame in 0..frames {
            let value = ((frame as f32 * 0.06).sin() * 8000.0) as i16;
            (0..channels).for_each(|_| samples.extend(value.to_le_bytes()));
        }
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + samples.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(channels.to_le_bytes());
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * u32::from(channels) * 2).to_le_bytes());
        wav.extend((channels * 2).to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((samples.len() as u32).to_le_bytes());
        wav.extend(samples);
        Box::new(TrackDecoder::open(Box::new(std::io::Cursor::new(wav)), Some("wav"), None).unwrap())
    }

    /// Perangkat tiruan stereo 48 kHz yang menarik sampel sesuai jam, seperti kartu suara.
    fn fake_output() -> Output {
        let (channels, rate) = (NonZero::new(2).unwrap(), NonZero::new(48_000).unwrap());
        let (mixer, mut source) = rodio::mixer::mixer(channels, rate);
        let lost = Arc::new(AtomicBool::new(false));
        let unplugged = lost.clone();
        thread::spawn(move || {
            let started = Instant::now();
            let mut pulled = 0;
            while !unplugged.load(Ordering::Relaxed) {
                let due = (started.elapsed().as_secs_f64() * 96_000.0) as u64;
                while pulled < due {
                    source.next();
                    pulled += 1;
                }
                thread::sleep(Duration::from_millis(5));
            }
        });
        Output { _sink: None, player: Player::connect_new(&mixer), format: (channels, rate), lost }
    }

    fn engine(
        open: impl Fn(f32) -> Result<Output, String> + Send + 'static,
    ) -> (mpsc::Sender<Command>, Arc<Mutex<Status>>) {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let shared = status.clone();
        thread::spawn(move || run(rx, shared, open));
        wait_until(&status, "perangkat terbuka", |s| s.device_epoch == 1);
        (tx, status)
    }

    fn start(media: Media, token: u64) -> Command {
        Command::Start { media, token, start: Duration::ZERO, autoplay: true }
    }

    #[test]
    fn every_track_plays_at_its_own_speed() {
        let (tx, status) = engine(|_| Ok(fake_output()));
        let formats = [(2, 44_100), (1, 44_100), (2, 48_000), (1, 22_050), (2, 44_100)];
        for (index, (channels, rate)) in formats.into_iter().enumerate() {
            let token = index as u64 + 1;
            tx.send(start(tone(channels, rate, Duration::from_secs(5)), token)).unwrap();
            wait_until(&status, "lagu berjalan", |s| s.token == token && s.position > Duration::from_millis(100));
            let (from, at) = (status.lock().unwrap().position, Instant::now());
            thread::sleep(Duration::from_millis(600));
            let speed = (status.lock().unwrap().position - from).as_secs_f64() / at.elapsed().as_secs_f64();
            assert!((0.85..1.15).contains(&speed), "{channels} kanal {rate} Hz berjalan {speed:.2}x");
        }
    }

    #[test]
    fn next_track_follows_without_reloading() {
        let (tx, status) = engine(|_| Ok(fake_output()));
        tx.send(start(tone(2, 44_100, Duration::from_millis(900)), 1)).unwrap();
        tx.send(Command::SetNext(Some((tone(1, 22_050, Duration::from_secs(3)), 2)))).unwrap();
        wait_until(&status, "pindah sendiri", |s| s.token == 2 && s.loaded);
        wait_until(&status, "lagu kedua berjalan", |s| s.position > Duration::from_millis(200));
        assert_eq!(status.lock().unwrap().duration, Some(Duration::from_secs(3)));

        // Tombol berikutnya selagi lagu ketiga belum disambungkan.
        tx.send(Command::SetNext(Some((tone(2, 48_000, Duration::from_millis(400)), 3)))).unwrap();
        tx.send(Command::SkipToNext { autoplay: true }).unwrap();
        wait_until(&status, "lompat", |s| s.token == 3 && s.loaded);
        wait_until(&status, "habis tanpa lagu berikutnya", |s| s.ended && !s.loaded);
    }

    /// Headphone dicabut, belum ada perangkat lain, lalu speaker tersedia lagi.
    #[test]
    fn reopens_the_output_after_the_device_disappears() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let current = Arc::new(Mutex::new(None::<Arc<AtomicBool>>));
        let (tries, opened) = (attempts.clone(), current.clone());
        let (tx, status) = engine(move |_| {
            if tries.fetch_add(1, Ordering::SeqCst) == 1 {
                return Err("tidak ada perangkat".to_string());
            }
            let output = fake_output();
            *opened.lock().unwrap() = Some(output.lost.clone());
            Ok(output)
        });
        tx.send(start(tone(2, 48_000, Duration::from_secs(3)), 1)).unwrap();
        wait_until(&status, "lagu dimuat", |s| s.loaded && s.token == 1);

        current.lock().unwrap().as_ref().unwrap().store(true, Ordering::Relaxed);
        wait_until(&status, "galat perangkat dilaporkan", |s| s.device_error.is_some());
        wait_until(&status, "perangkat dibuka ulang", |s| s.device_epoch == 2 && s.device_error.is_none());
        assert!(!status.lock().unwrap().loaded, "lagu lama hilang bersama perangkatnya, pemakai harus memuat ulang");
        tx.send(start(tone(2, 48_000, Duration::from_secs(3)), 2)).unwrap();
        wait_until(&status, "lagu dimuat ke perangkat baru", |s| s.loaded && s.token == 2);
        assert_eq!(attempts.load(Ordering::SeqCst), 3);
    }
}
