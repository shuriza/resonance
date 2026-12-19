//! Library file lokal di perangkat: folder musik, pindaian, daftar lagu, album, pencarian, lirik
//! LRC pendamping. File tidak pernah diunggah ke server.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use nada_core::library::{self, LocalAlbum, LocalTrack};
use nada_core::lrc::{self, Lyrics};
use nada_core::scan::{self, ScanError, ScanOptions, ScanProgress};
use nada_core::store::LocalStore;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

pub struct Library {
    store: Arc<Mutex<LocalStore>>,
    artwork_dir: PathBuf,
    scanning: AtomicBool,
}

impl Library {
    pub fn new(store: Arc<Mutex<LocalStore>>, artwork_dir: PathBuf) -> Self {
        Self { store, artwork_dir, scanning: AtomicBool::new(false) }
    }

    fn with_store<T>(
        &self,
        f: impl FnOnce(&mut LocalStore) -> Result<T, nada_core::store::StoreError>,
    ) -> Result<T, String> {
        let mut store = self.store.lock().map_err(|_| "database lokal terkunci".to_string())?;
        f(&mut store).map_err(|e| e.to_string())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub added_or_updated: usize,
    pub removed: usize,
    pub unchanged: usize,
    pub total: usize,
    pub errors: Vec<ScanError>,
}

type Lib<'a> = State<'a, Arc<Library>>;

#[tauri::command]
pub fn library_folders(library: Lib<'_>) -> Result<Vec<String>, String> {
    library.with_store(|s| s.folders())
}

#[tauri::command]
pub async fn library_add_folder(app: AppHandle, library: Lib<'_>, path: String) -> Result<ScanSummary, String> {
    if !Path::new(&path).is_dir() {
        return Err("folder_not_found".into());
    }
    library.with_store(|s| s.add_folder(&path))?;
    run_scan(app, library.inner().clone()).await
}

#[tauri::command]
pub fn library_remove_folder(app: AppHandle, library: Lib<'_>, path: String) -> Result<usize, String> {
    let removed = library.with_store(|s| s.remove_folder(&path))?;
    let _ = app.emit("library://changed", ());
    Ok(removed)
}

#[tauri::command]
pub async fn library_scan(app: AppHandle, library: Lib<'_>) -> Result<ScanSummary, String> {
    run_scan(app, library.inner().clone()).await
}

async fn run_scan(app: AppHandle, library: Arc<Library>) -> Result<ScanSummary, String> {
    if library.scanning.swap(true, Ordering::SeqCst) {
        return Err("scan_in_progress".into());
    }
    let worker = library.clone();
    let progress_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let folders: Vec<PathBuf> = worker.with_store(|s| s.folders())?.into_iter().map(PathBuf::from).collect();
        let known = worker.with_store(|s| s.known_files())?;
        let options = ScanOptions { artwork_dir: Some(worker.artwork_dir.clone()) };
        let report = scan::scan(&folders, &known, &options, &|p: ScanProgress| {
            let _ = progress_app.emit("library://scan-progress", p);
        });
        worker.with_store(|s| s.apply_scan(&report))?;
        let total = worker.with_store(|s| s.known_files())?.len();
        Ok::<_, String>(ScanSummary {
            added_or_updated: report.upserted.len(),
            removed: report.removed.len(),
            unchanged: report.unchanged,
            total,
            errors: report.errors,
        })
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    library.scanning.store(false, Ordering::SeqCst);
    let _ = app.emit("library://changed", ());
    result
}

#[tauri::command]
pub fn library_tracks(library: Lib<'_>) -> Result<Vec<LocalTrack>, String> {
    let mut tracks = library.with_store(|s| s.tracks())?;
    library::sort_tracks(&mut tracks, library::SortKey::Artist, false);
    Ok(tracks)
}

#[tauri::command]
pub fn library_albums(library: Lib<'_>) -> Result<Vec<LocalAlbum>, String> {
    let tracks = library.with_store(|s| s.tracks())?;
    Ok(library::group_albums(&tracks))
}

/// Path lagu yang cocok dengan kueri, urut dari yang paling relevan.
#[tauri::command]
pub fn library_search(library: Lib<'_>, query: String) -> Result<Vec<String>, String> {
    let tracks = library.with_store(|s| s.tracks())?;
    Ok(library::search_tracks(&tracks, &query).into_iter().map(|i| tracks[i].path.clone()).collect())
}

/// Lirik dari berkas `.lrc` bernama sama di samping lagu. Hanya untuk lagu yang ada di library,
/// supaya perintah ini tidak bisa dipakai membaca berkas sembarang.
#[tauri::command]
pub fn library_lyrics(library: Lib<'_>, path: String) -> Result<Option<Lyrics>, String> {
    if library.with_store(|s| s.track(&path))?.is_none() {
        return Ok(None);
    }
    let lrc_path = Path::new(&path).with_extension("lrc");
    match std::fs::read(&lrc_path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let lyrics = lrc::parse(&text);
            Ok((!lyrics.lines.is_empty()).then_some(lyrics))
        }
        Err(_) => Ok(None),
    }
}
