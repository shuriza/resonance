//! Dekoder Symphonia yang dibungkus sebagai `rodio::Source`. Dipakai untuk file lokal (MP3, FLAC,
//! AAC/M4A, OGG Vorbis, Opus, WAV) maupun stream fMP4 dari server.

use std::io::{Read, Seek, SeekFrom};
use std::num::NonZero;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, SampleRate, Source};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase, Timestamp};

#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("format audio tidak dikenali: {0}")]
    Unsupported(String),
    #[error("berkas tidak berisi trek audio")]
    NoAudioTrack,
    #[error("gagal membaca audio: {0}")]
    Read(String),
}

/// Registri codec bawaan Symphonia ditambah Opus lewat libopus.
fn codecs() -> &'static CodecRegistry {
    static REGISTRY: OnceLock<CodecRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut registry = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut registry);
        registry.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
        registry
    })
}

pub struct TrackDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    buffer: Vec<f32>,
    pos: usize,
    channels: ChannelCount,
    sample_rate: SampleRate,
    duration: Option<Duration>,
    /// Timestamp tujuan seek. Format seperti fMP4 hanya bisa seek ke awal fragmen, jadi paket
    /// sebelum titik ini didekode (agar state dekoder tetap benar) lalu sampelnya dibuang.
    seek_target: Option<i64>,
    finished: bool,
}

impl TrackDecoder {
    /// `duration_hint` dipakai bila diketahui dari metadata (misalnya API): durasi dari kontainer
    /// fMP4 hanya mencakup fragmen pertama sehingga tidak bisa dipercaya.
    pub fn open(
        source: Box<dyn MediaSource>,
        extension: Option<&str>,
        duration_hint: Option<Duration>,
    ) -> Result<Self, DecodeError> {
        let stream = MediaSourceStream::new(source, Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = extension {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| DecodeError::Unsupported(e.to_string()))?;
        let track = format.default_track(TrackType::Audio).ok_or(DecodeError::NoAudioTrack)?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(DecodeError::NoAudioTrack)?;
        let decoder = codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| DecodeError::Unsupported(e.to_string()))?;
        let track_id = track.id;
        let time_base = track.time_base;
        let container_duration = match (track.num_frames, time_base) {
            (Some(frames), Some(tb)) => {
                tb.calc_time(Timestamp::new(frames as i64)).map(|t| Duration::from_secs_f64(t.as_secs_f64().max(0.0)))
            }
            _ => None,
        };
        let duration = duration_hint.or(container_duration);
        let channels = params
            .channels
            .as_ref()
            .and_then(|c| u16::try_from(c.count()).ok())
            .and_then(NonZero::new)
            .unwrap_or(NonZero::new(2).expect("2 bukan nol"));
        let sample_rate =
            params.sample_rate.and_then(NonZero::new).unwrap_or(NonZero::new(44_100).expect("44100 bukan nol"));

        let mut decoder = Self {
            format,
            decoder,
            track_id,
            time_base,
            buffer: Vec::new(),
            pos: 0,
            channels,
            sample_rate,
            duration,
            seek_target: None,
            finished: false,
        };
        // Dekode paket pertama sekarang: spesifikasi audio yang sebenarnya baru pasti setelah ini,
        // dan galat format langsung ketahuan sebelum pemutaran dimulai.
        if !decoder.refill() {
            return Err(DecodeError::Read("tidak ada sampel audio yang bisa didekode".into()));
        }
        Ok(decoder)
    }

    /// Isi buffer dengan paket berikutnya. `false` bila stream habis.
    fn refill(&mut self) -> bool {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    self.finished = true;
                    return false;
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(err) => {
                    log::warn!("pembacaan paket berhenti: {err}");
                    self.finished = true;
                    return false;
                }
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(audio) => {
                    let frames = audio.frames() as u64;
                    if frames == 0 {
                        continue;
                    }
                    if let Some(rate) = NonZero::new(audio.spec().rate()) {
                        self.sample_rate = rate;
                    }
                    if let Some(ch) = u16::try_from(audio.spec().channels().count()).ok().and_then(NonZero::new) {
                        self.channels = ch;
                    }
                    self.buffer.resize(audio.samples_interleaved(), 0.0);
                    audio.copy_to_slice_interleaved(&mut self.buffer);
                    self.pos = 0;
                    if let Some(target) = self.seek_target {
                        let start = packet.pts.get();
                        let end = start + packet.dur.get() as i64;
                        if end <= target {
                            continue;
                        }
                        self.seek_target = None;
                        let skip = self.ts_to_frames(target - start).min(frames);
                        self.pos = (skip as usize) * usize::from(self.channels.get());
                        if self.pos >= self.buffer.len() {
                            continue;
                        }
                    }
                    return true;
                }
                // Paket rusak dilewati saja, seperti pemutar pada umumnya.
                Err(SymphoniaError::DecodeError(err)) => {
                    log::debug!("paket rusak dilewati: {err}");
                    continue;
                }
                Err(err) => {
                    log::warn!("dekode berhenti: {err}");
                    self.finished = true;
                    return false;
                }
            }
        }
    }
}

impl TrackDecoder {
    /// Ubah selisih timestamp (satuan time base trek) menjadi jumlah frame audio.
    fn ts_to_frames(&self, ts: i64) -> u64 {
        if ts <= 0 {
            return 0;
        }
        match self.time_base.and_then(|tb| tb.calc_time(Timestamp::new(ts))) {
            Some(time) => (time.as_secs_f64() * f64::from(self.sample_rate.get())).round() as u64,
            None => ts as u64,
        }
    }
}

impl Iterator for TrackDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.buffer.len() && (self.finished || !self.refill()) {
            return None;
        }
        let sample = self.buffer[self.pos];
        self.pos += 1;
        Some(sample)
    }
}

impl Source for TrackDecoder {
    fn current_span_len(&self) -> Option<usize> {
        // Format dianggap tetap sepanjang lagu.
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let time = Time::try_from_secs_f64(pos.as_secs_f64()).unwrap_or(Time::ZERO);
        self.format
            .seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track_id) })
            .map_err(|e| SeekError::Other(std::sync::Arc::new(std::io::Error::other(e.to_string()))))?;
        self.decoder.reset();
        self.buffer.clear();
        self.pos = 0;
        self.finished = false;
        self.seek_target = self.time_base.and_then(|tb| tb.calc_timestamp(time)).map(Timestamp::get);
        Ok(())
    }
}

/// `StreamDownload` tidak `Sync`, sedangkan Symphonia mensyaratkannya. Mutex membuatnya aman
/// dibagikan tanpa mengubah perilaku baca dan seek.
pub struct SyncReader<R: Read + Seek + Send> {
    inner: Mutex<R>,
    len: Option<u64>,
}

impl<R: Read + Seek + Send> SyncReader<R> {
    pub fn new(inner: R, len: Option<u64>) -> Self {
        Self { inner: Mutex::new(inner), len }
    }
}

impl<R: Read + Seek + Send> Read for SyncReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.get_mut().map_err(|_| std::io::Error::other("reader poisoned"))?.read(buf)
    }
}

impl<R: Read + Seek + Send> Seek for SyncReader<R> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.get_mut().map_err(|_| std::io::Error::other("reader poisoned"))?.seek(pos)
    }
}

impl<R: Read + Seek + Send> MediaSource for SyncReader<R> {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.len
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn fixture(name: &str) -> Box<dyn MediaSource> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/tests/fixtures/library").join(name);
        Box::new(std::fs::File::open(path).unwrap())
    }

    #[test]
    fn decodes_every_supported_format() {
        for (name, ext) in [
            ("album/02-ombak.mp3", "mp3"),
            ("album/01-karang.flac", "flac"),
            ("album/03-pasang.m4a", "m4a"),
            ("loose/senja.ogg", "ogg"),
            ("loose/fajar.opus", "opus"),
            ("loose/rekaman-tanpa-tag.wav", "wav"),
        ] {
            let decoder = TrackDecoder::open(fixture(name), Some(ext), None).unwrap_or_else(|e| panic!("{name}: {e}"));
            let rate = decoder.sample_rate().get();
            let channels = decoder.channels().get();
            let samples = decoder.count();
            let seconds = samples as f64 / f64::from(rate) / f64::from(channels);
            assert!(seconds > 0.2, "{name}: hanya {seconds:.2} detik audio");
        }
    }

    #[test]
    fn seeking_skips_ahead() {
        let mut decoder = TrackDecoder::open(fixture("album/01-karang.flac"), Some("flac"), None).unwrap();
        let total = decoder.total_duration().expect("FLAC punya durasi");
        assert!(total >= Duration::from_millis(900));
        decoder.try_seek(Duration::from_millis(600)).unwrap();
        let remaining = decoder.count() as f64 / 8_000.0;
        assert!((0.3..0.5).contains(&remaining), "sisa {remaining:.3} detik setelah seek ke 0,6 dari 1,0");
    }

    /// Berkas fMP4 satu-berkas hasil worker (HLS byte range) harus bisa diputar dan di-seek desktop.
    #[test]
    fn decodes_worker_fmp4_output() {
        let dir = tempfile_dir();
        let status = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=14"])
            .args(["-map", "0:a:0", "-c:a", "aac", "-b:a", "128k", "-ac", "2", "-f", "hls", "-hls_time", "6"])
            .args(["-hls_playlist_type", "vod", "-hls_segment_type", "fmp4", "-hls_flags", "single_file"])
            .arg("-hls_segment_filename")
            .arg(dir.join("normal.mp4"))
            .arg(dir.join("normal.m3u8"))
            .status();
        let Ok(status) = status else {
            eprintln!("FFmpeg tidak ada, tes dilewati");
            return;
        };
        assert!(status.success());
        let open = || {
            TrackDecoder::open(
                Box::new(std::fs::File::open(dir.join("normal.mp4")).unwrap()),
                Some("mp4"),
                Some(Duration::from_secs(14)),
            )
            .unwrap()
        };
        let decoder = open();
        let seconds = decoder.count() as f64 / 44_100.0 / 2.0;
        assert!((13.5..14.5).contains(&seconds), "{seconds:.2} detik");
        let mut decoder = open();
        decoder.try_seek(Duration::from_secs(10)).unwrap();
        let remaining = decoder.count() as f64 / 44_100.0 / 2.0;
        assert!((3.0..5.0).contains(&remaining), "sisa {remaining:.2} detik setelah seek ke detik 10");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn tempfile_dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("nada-decoder-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_non_audio() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/tests/fixtures/library/loose/rusak.mp3");
        assert!(TrackDecoder::open(Box::new(std::fs::File::open(path).unwrap()), Some("mp3"), None).is_err());
    }
}
