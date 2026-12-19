//! Pemindaian folder musik lokal: menemukan file audio, membaca tag, dan mengekstrak sampul.
//! File yang ukuran dan waktu modifikasinya tidak berubah dilewati, sehingga pindai ulang cepat.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use lofty::file::FileType;
use lofty::picture::{MimeType, PictureType};
use lofty::prelude::*;
use lofty::tag::Tag;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::library::LocalTrack;
use crate::model::AudioFormat;

pub const SUPPORTED_EXTENSIONS: &[&str] = &["mp3", "flac", "m4a", "aac", "mp4", "ogg", "oga", "opus", "wav"];

/// Nama berkas sampul yang lazim di folder album, dicari bila file tidak punya sampul tertanam.
const FOLDER_ART: &[&str] = &["cover", "folder", "front", "albumart"];
const FOLDER_ART_EXT: &[&str] = &["jpg", "jpeg", "png", "webp"];

/// Ukuran dan waktu modifikasi (milidetik) file yang sudah ada di library, per path.
pub type KnownFiles = HashMap<String, (u64, u64)>;

#[derive(Clone, Debug, Default)]
pub struct ScanOptions {
    /// Folder cache tujuan ekstraksi sampul. `None` berarti sampul tidak diekstrak.
    pub artwork_dir: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    /// Lagu baru atau yang berubah sejak pindaian terakhir.
    pub upserted: Vec<LocalTrack>,
    /// Path yang tercatat di library tetapi sudah tidak ada di folder yang dipindai.
    pub removed: Vec<String>,
    pub unchanged: usize,
    pub errors: Vec<ScanError>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanError {
    pub path: String,
    pub message: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub discovered: usize,
    pub processed: usize,
}

struct Candidate {
    path: PathBuf,
    key: String,
    size: u64,
    modified_ms: u64,
}

/// Pindai `roots`. `known` adalah isi library saat ini; hanya path di bawah `roots` yang bisa
/// masuk daftar `removed`. `progress` dipanggil dari beberapa thread.
pub fn scan(
    roots: &[PathBuf],
    known: &KnownFiles,
    options: &ScanOptions,
    progress: &(dyn Fn(ScanProgress) + Sync),
) -> ScanReport {
    let mut report = ScanReport::default();
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();

    for root in roots {
        let walker = walkdir::WalkDir::new(root).follow_links(true).into_iter();
        for entry in walker.filter_entry(|e| e.depth() == 0 || !is_hidden_name(e.file_name())) {
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    report
                        .errors
                        .push(ScanError { path: root.to_string_lossy().into_owned(), message: err.to_string() });
                    continue;
                }
            };
            if !entry.file_type().is_file() || !has_supported_extension(entry.path()) {
                continue;
            }
            let key = entry.path().to_string_lossy().into_owned();
            if !seen.insert(key.clone()) {
                continue;
            }
            let (size, modified_ms) = match entry.metadata() {
                Ok(meta) => (meta.len(), meta.modified().ok().map_or(0, system_time_ms)),
                Err(err) => {
                    report.errors.push(ScanError { path: key, message: err.to_string() });
                    continue;
                }
            };
            candidates.push(Candidate { path: entry.into_path(), key, size, modified_ms });
        }
    }

    report.removed = known
        .keys()
        .filter(|path| !seen.contains(*path) && roots.iter().any(|root| Path::new(path).starts_with(root)))
        .cloned()
        .collect();
    report.removed.sort();

    let discovered = candidates.len();
    let (unchanged, to_read): (Vec<Candidate>, Vec<Candidate>) =
        candidates.into_iter().partition(|c| known.get(&c.key) == Some(&(c.size, c.modified_ms)));
    report.unchanged = unchanged.len();

    let processed = AtomicUsize::new(report.unchanged);
    progress(ScanProgress { discovered, processed: report.unchanged });
    let folder_art_cache = Mutex::new(HashMap::new());

    let results: Vec<Result<LocalTrack, ScanError>> = to_read
        .par_iter()
        .map(|c| {
            let result = read_track_with_cache(&c.path, c.size, c.modified_ms, options, &folder_art_cache)
                .map_err(|message| ScanError { path: c.key.clone(), message });
            let done = processed.fetch_add(1, Ordering::Relaxed) + 1;
            if done.is_multiple_of(25) || done == discovered {
                progress(ScanProgress { discovered, processed: done });
            }
            result
        })
        .collect();

    for result in results {
        match result {
            Ok(track) => report.upserted.push(track),
            Err(err) => report.errors.push(err),
        }
    }
    report.upserted.sort_by(|a, b| a.path.cmp(&b.path));
    report
}

/// Baca satu file audio. Gagal bila format tidak dikenali atau file rusak.
pub fn read_track(path: &Path, options: &ScanOptions) -> Result<LocalTrack, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let modified_ms = meta.modified().ok().map_or(0, system_time_ms);
    read_track_with_cache(path, meta.len(), modified_ms, options, &Mutex::new(HashMap::new()))
}

fn read_track_with_cache(
    path: &Path,
    size: u64,
    modified_ms: u64,
    options: &ScanOptions,
    folder_art_cache: &Mutex<HashMap<PathBuf, Option<String>>>,
) -> Result<LocalTrack, String> {
    let tagged = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    let props = tagged.properties();
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());

    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let format = match tagged.file_type() {
        FileType::Opus => AudioFormat::Opus,
        FileType::Vorbis => AudioFormat::Vorbis,
        FileType::Flac => AudioFormat::Flac,
        FileType::Mpeg => AudioFormat::Mp3,
        FileType::Wav => AudioFormat::Wav,
        FileType::Aac | FileType::Mp4 => AudioFormat::Aac,
        _ => AudioFormat::from_extension(extension),
    };

    let text = |value: Option<std::borrow::Cow<'_, str>>| value.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let title = text(tag.and_then(|t| t.title()))
        .unwrap_or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());

    let artwork = match &options.artwork_dir {
        Some(dir) => embedded_artwork(tag, dir).or_else(|| folder_artwork(path, dir, folder_art_cache)),
        None => None,
    };

    Ok(LocalTrack {
        path: path.to_string_lossy().into_owned(),
        title,
        artist: text(tag.and_then(|t| t.artist())).unwrap_or_default(),
        album: text(tag.and_then(|t| t.album())).unwrap_or_default(),
        album_artist: tag
            .and_then(|t| t.get_string(ItemKey::AlbumArtist))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        track_number: tag.and_then(|t| t.track()),
        disc_number: tag.and_then(|t| t.disk()),
        year: tag.and_then(|t| t.date()).map(|d| d.year).filter(|y| *y > 0),
        genre: text(tag.and_then(|t| t.genre())),
        duration_ms: u64::try_from(props.duration().as_millis()).unwrap_or(u64::MAX),
        format,
        bitrate_kbps: props.audio_bitrate().filter(|b| *b > 0),
        sample_rate: props.sample_rate(),
        bit_depth: props.bit_depth(),
        channels: props.channels(),
        file_size: size,
        modified_ms,
        artwork,
    })
}

fn embedded_artwork(tag: Option<&Tag>, dir: &Path) -> Option<String> {
    let tag = tag?;
    let picture = tag.get_picture_type(PictureType::CoverFront).or_else(|| tag.pictures().first())?;
    let ext = match picture.mime_type() {
        Some(MimeType::Png) => "png",
        Some(MimeType::Jpeg) => "jpg",
        Some(MimeType::Gif) => "gif",
        Some(MimeType::Bmp) => "bmp",
        _ => sniff_image(picture.data())?,
    };
    store_artwork(picture.data(), ext, dir)
}

/// Sampul dari berkas seperti `cover.jpg` di folder yang sama, disalin ke cache agar aplikasi
/// cukup diberi izin membaca folder cache.
fn folder_artwork(audio_path: &Path, dir: &Path, cache: &Mutex<HashMap<PathBuf, Option<String>>>) -> Option<String> {
    let folder = audio_path.parent()?.to_path_buf();
    if let Some(hit) = cache.lock().ok()?.get(&folder) {
        return hit.clone();
    }
    let found = std::fs::read_dir(&folder).ok().and_then(|entries| {
        entries.filter_map(Result::ok).map(|e| e.path()).find(|p| {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
            FOLDER_ART.contains(&stem.as_str()) && FOLDER_ART_EXT.contains(&ext.as_str())
        })
    });
    let stored = found.and_then(|p| {
        let data = std::fs::read(&p).ok()?;
        let ext = sniff_image(&data)?;
        store_artwork(&data, ext, dir)
    });
    if let Ok(mut map) = cache.lock() {
        map.insert(folder, stored.clone());
    }
    stored
}

/// Simpan gambar dengan nama berdasarkan hash isi, sehingga satu sampul album hanya disimpan sekali.
fn store_artwork(data: &[u8], ext: &str, dir: &Path) -> Option<String> {
    let digest = Sha256::digest(data);
    let name = format!("{}.{ext}", hex::encode(&digest[..12]));
    let target = dir.join(name);
    if !target.exists() {
        std::fs::create_dir_all(dir).ok()?;
        let tmp = target.with_extension(format!("{ext}.tmp{}", std::process::id()));
        std::fs::write(&tmp, data).ok()?;
        if std::fs::rename(&tmp, &target).is_err() {
            let _ = std::fs::remove_file(&tmp);
            if !target.exists() {
                return None;
            }
        }
    }
    Some(target.to_string_lossy().into_owned())
}

fn sniff_image(data: &[u8]) -> Option<&'static str> {
    match data {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        [b'B', b'M', ..] => Some("bmp"),
        _ => None,
    }
}

fn has_supported_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| SUPPORTED_EXTENSIONS.iter().any(|s| s.eq_ignore_ascii_case(ext)))
}

/// Lewati file dan folder tersembunyi, termasuk berkas `._nama.mp3` buatan macOS.
fn is_hidden_name(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|n| n.starts_with('.'))
}

fn system_time_ms(time: std::time::SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("library")
    }

    fn by_name<'a>(report: &'a ScanReport, file: &str) -> &'a LocalTrack {
        report
            .upserted
            .iter()
            .find(|t| Path::new(&t.path).file_name().unwrap() == file)
            .unwrap_or_else(|| panic!("{file} tidak ditemukan"))
    }

    #[test]
    fn scans_all_supported_formats_and_reads_tags() {
        let artwork_dir = tempfile::tempdir().unwrap();
        let options = ScanOptions { artwork_dir: Some(artwork_dir.path().to_path_buf()) };
        let calls = AtomicUsize::new(0);
        let report = scan(&[fixtures()], &KnownFiles::new(), &options, &|_| {
            calls.fetch_add(1, Ordering::Relaxed);
        });

        assert_eq!(report.upserted.len(), 6, "{:?}", report.errors);
        assert!(calls.load(Ordering::Relaxed) >= 1);
        assert_eq!(report.errors.len(), 1, "hanya rusak.mp3 yang gagal: {:?}", report.errors);
        assert!(report.errors[0].path.ends_with("rusak.mp3"));

        let ombak = by_name(&report, "02-ombak.mp3");
        assert_eq!(ombak.title, "Ombak");
        assert_eq!(ombak.artist, "Arus");
        assert_eq!(ombak.album, "Pesisir");
        assert_eq!(ombak.album_artist.as_deref(), Some("Arus"));
        assert_eq!(ombak.track_number, Some(2));
        assert_eq!(ombak.year, Some(2024));
        assert_eq!(ombak.genre.as_deref(), Some("Indie"));
        assert_eq!(ombak.format, AudioFormat::Mp3);
        assert!((900..=1_200).contains(&ombak.duration_ms), "durasi {}", ombak.duration_ms);
        let art = ombak.artwork.as_deref().expect("sampul tertanam diekstrak");
        assert!(Path::new(art).exists());

        let karang = by_name(&report, "01-karang.flac");
        assert_eq!(karang.format, AudioFormat::Flac);
        assert_eq!(karang.sample_rate, Some(8_000));
        assert_eq!(karang.artwork.as_deref(), Some(art), "sampul yang sama disimpan sekali");

        assert_eq!(by_name(&report, "03-pasang.m4a").format, AudioFormat::Aac);
        assert_eq!(by_name(&report, "senja.ogg").format, AudioFormat::Vorbis);
        assert_eq!(by_name(&report, "fajar.opus").format, AudioFormat::Opus);

        let untagged = by_name(&report, "rekaman-tanpa-tag.wav");
        assert_eq!(untagged.title, "rekaman-tanpa-tag", "judul dari nama file");
        assert_eq!(untagged.artist, "");
        assert_eq!(untagged.format, AudioFormat::Wav);
    }

    #[test]
    fn rescan_skips_unchanged_and_reports_removed() {
        let first = scan(&[fixtures()], &KnownFiles::new(), &ScanOptions::default(), &|_| {});
        let mut known: KnownFiles =
            first.upserted.iter().map(|t| (t.path.clone(), (t.file_size, t.modified_ms))).collect();
        let ghost = fixtures().join("album").join("sudah-dihapus.flac").to_string_lossy().into_owned();
        known.insert(ghost.clone(), (1, 1));
        let elsewhere = "/folder/lain/lagu.mp3".to_string();
        known.insert(elsewhere.clone(), (1, 1));

        let second = scan(&[fixtures()], &known, &ScanOptions::default(), &|_| {});
        assert!(second.upserted.is_empty());
        assert_eq!(second.unchanged, 6);
        assert_eq!(second.removed, vec![ghost], "path di luar folder yang dipindai tidak dihapus");
    }

    #[test]
    fn folder_art_is_used_when_no_embedded_cover() {
        let music = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        std::fs::copy(fixtures().join("loose").join("senja.ogg"), music.path().join("senja.ogg")).unwrap();
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cover.png"),
            music.path().join("Cover.PNG"),
        )
        .unwrap();
        let options = ScanOptions { artwork_dir: Some(cache.path().to_path_buf()) };
        let report = scan(&[music.path().to_path_buf()], &KnownFiles::new(), &options, &|_| {});
        let art = report.upserted[0].artwork.as_deref().expect("cover.png dipakai");
        assert!(art.starts_with(&*cache.path().to_string_lossy()));
    }

    #[test]
    fn sniffs_common_image_types() {
        assert_eq!(sniff_image(&[0x89, b'P', b'N', b'G', 0]), Some("png"));
        assert_eq!(sniff_image(&[0xFF, 0xD8, 0xFF]), Some("jpg"));
        assert_eq!(sniff_image(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(sniff_image(b"hello"), None);
    }
}
