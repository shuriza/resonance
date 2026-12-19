//! Penyimpanan lokal SQLite untuk aplikasi Tauri: folder musik, hasil pindaian, antrean terakhir,
//! dan pengaturan. Lagu disimpan sebagai JSON agar penambahan kolom tidak butuh migrasi.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::library::LocalTrack;
use crate::queue::{PlayQueue, QueueError};
use crate::scan::{KnownFiles, ScanReport};

const MIGRATIONS: &[&str] = &[r#"
    CREATE TABLE folders (
        path TEXT PRIMARY KEY,
        added_at INTEGER NOT NULL
    );
    CREATE TABLE local_tracks (
        path TEXT PRIMARY KEY,
        data TEXT NOT NULL,
        file_size INTEGER NOT NULL,
        modified_ms INTEGER NOT NULL
    );
    CREATE TABLE settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    CREATE TABLE playback (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        queue TEXT NOT NULL,
        position_ms INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
"#];

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database lokal: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("data lagu lokal rusak: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Queue(#[from] QueueError),
}

pub struct LocalStore {
    conn: Connection,
}

impl LocalStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, StoreError> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version.max(0) as usize) {
            conn.execute_batch(sql)?;
            conn.pragma_update(None, "user_version", (i + 1) as i64)?;
        }
        Ok(Self { conn })
    }

    pub fn folders(&self) -> Result<Vec<String>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT path FROM folders ORDER BY added_at, path")?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Mengembalikan `false` bila folder sudah terdaftar.
    pub fn add_folder(&self, path: &str) -> Result<bool, StoreError> {
        let changed = self
            .conn
            .execute("INSERT OR IGNORE INTO folders (path, added_at) VALUES (?1, ?2)", params![path, now_ms()])?;
        Ok(changed > 0)
    }

    /// Hapus folder beserta lagu di dalamnya. Mengembalikan jumlah lagu yang ikut terhapus.
    pub fn remove_folder(&mut self, path: &str) -> Result<usize, StoreError> {
        let folder = Path::new(path);
        let tx = self.conn.transaction()?;
        let inside: Vec<String> = {
            let mut stmt = tx.prepare("SELECT path FROM local_tracks")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.filter_map(Result::ok).filter(|p| Path::new(p).starts_with(folder)).collect()
        };
        {
            let mut delete = tx.prepare("DELETE FROM local_tracks WHERE path = ?1")?;
            for track in &inside {
                delete.execute([track])?;
            }
        }
        tx.execute("DELETE FROM folders WHERE path = ?1", [path])?;
        tx.commit()?;
        Ok(inside.len())
    }

    pub fn tracks(&self) -> Result<Vec<LocalTrack>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT data FROM local_tracks")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut tracks = Vec::new();
        for row in rows {
            tracks.push(serde_json::from_str(&row?)?);
        }
        Ok(tracks)
    }

    pub fn track(&self, path: &str) -> Result<Option<LocalTrack>, StoreError> {
        let data: Option<String> = self
            .conn
            .query_row("SELECT data FROM local_tracks WHERE path = ?1", [path], |row| row.get(0))
            .optional()?;
        Ok(data.map(|d| serde_json::from_str(&d)).transpose()?)
    }

    pub fn known_files(&self) -> Result<KnownFiles, StoreError> {
        let mut stmt = self.conn.prepare("SELECT path, file_size, modified_ms FROM local_tracks")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, (row.get::<_, i64>(1)? as u64, row.get::<_, i64>(2)? as u64)))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Terapkan hasil pindaian dalam satu transaksi.
    pub fn apply_scan(&mut self, report: &ScanReport) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        {
            let mut upsert = tx.prepare(
                "INSERT INTO local_tracks (path, data, file_size, modified_ms) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (path) DO UPDATE SET data = excluded.data, file_size = excluded.file_size,
                 modified_ms = excluded.modified_ms",
            )?;
            for track in &report.upserted {
                upsert.execute(params![
                    track.path,
                    serde_json::to_string(track)?,
                    track.file_size as i64,
                    track.modified_ms as i64
                ])?;
            }
            let mut delete = tx.prepare("DELETE FROM local_tracks WHERE path = ?1")?;
            for path in &report.removed {
                delete.execute([path])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn save_playback(&self, queue: &PlayQueue, position_ms: u64) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO playback (id, queue, position_ms, updated_at) VALUES (1, ?1, ?2, ?3)
             ON CONFLICT (id) DO UPDATE SET queue = excluded.queue, position_ms = excluded.position_ms,
             updated_at = excluded.updated_at",
            params![queue.to_json(), position_ms as i64, now_ms()],
        )?;
        Ok(())
    }

    /// Antrean terakhir. Snapshot yang rusak dibuang dan dianggap tidak ada.
    pub fn load_playback(&self) -> Result<Option<(PlayQueue, u64)>, StoreError> {
        let row: Option<(String, i64)> = self
            .conn
            .query_row("SELECT queue, position_ms FROM playback WHERE id = 1", [], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        Ok(row.and_then(|(json, position)| PlayQueue::from_json(&json).ok().map(|q| (q, position.max(0) as u64))))
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self.conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| row.get(0)).optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AudioFormat, TrackRef};

    fn track(path: &str) -> LocalTrack {
        LocalTrack {
            path: path.into(),
            title: "Judul".into(),
            artist: "Artis".into(),
            album: "Album".into(),
            album_artist: None,
            track_number: Some(1),
            disc_number: None,
            year: Some(2020),
            genre: None,
            duration_ms: 1_000,
            format: AudioFormat::Mp3,
            bitrate_kbps: Some(320),
            sample_rate: Some(44_100),
            bit_depth: None,
            channels: Some(2),
            file_size: 10,
            modified_ms: 20,
            artwork: None,
        }
    }

    fn sep(parts: &[&str]) -> String {
        parts.iter().collect::<std::path::PathBuf>().to_string_lossy().into_owned()
    }

    #[test]
    fn applies_scans_and_removes_folders() {
        let mut store = LocalStore::open_in_memory().unwrap();
        let musik = sep(&["/", "musik"]);
        let a = sep(&["/", "musik", "a.mp3"]);
        let b = sep(&["/", "musik", "sub", "b.mp3"]);
        let c = sep(&["/", "musik-lain", "c.mp3"]);
        assert!(store.add_folder(&musik).unwrap());
        assert!(!store.add_folder(&musik).unwrap());
        store.add_folder(&sep(&["/", "musik-lain"])).unwrap();

        let report = ScanReport { upserted: vec![track(&a), track(&b), track(&c)], ..Default::default() };
        store.apply_scan(&report).unwrap();
        assert_eq!(store.tracks().unwrap().len(), 3);
        assert_eq!(store.known_files().unwrap().get(&a), Some(&(10, 20)));
        assert_eq!(store.track(&b).unwrap().unwrap().bitrate_kbps, Some(320));

        let mut changed = track(&a);
        changed.title = "Baru".into();
        let report = ScanReport { upserted: vec![changed], removed: vec![b.clone()], ..Default::default() };
        store.apply_scan(&report).unwrap();
        assert_eq!(store.track(&a).unwrap().unwrap().title, "Baru");
        assert!(store.track(&b).unwrap().is_none());

        let removed = store.remove_folder(&musik).unwrap();
        assert_eq!(removed, 1, "hanya lagu di dalam folder; folder bernama mirip tidak ikut");
        assert_eq!(store.folders().unwrap(), vec![sep(&["/", "musik-lain"])]);
        assert_eq!(store.tracks().unwrap().len(), 1);
    }

    #[test]
    fn playback_and_settings_round_trip() {
        let store = LocalStore::open_in_memory().unwrap();
        assert!(store.load_playback().unwrap().is_none());
        let mut queue = PlayQueue::new("d", 9);
        queue.replace(vec![TrackRef::local("/m/a.flac", "A", "B")], 0, None);
        store.save_playback(&queue, 4_200).unwrap();
        let (loaded, position) = store.load_playback().unwrap().unwrap();
        assert_eq!(loaded, queue);
        assert_eq!(position, 4_200);

        assert_eq!(store.setting("bahasa").unwrap(), None);
        store.set_setting("bahasa", "id").unwrap();
        store.set_setting("bahasa", "en").unwrap();
        assert_eq!(store.setting("bahasa").unwrap().as_deref(), Some("en"));
    }

    #[test]
    fn corrupt_playback_snapshot_is_ignored() {
        let store = LocalStore::open_in_memory().unwrap();
        store
            .conn
            .execute("INSERT INTO playback (id, queue, position_ms, updated_at) VALUES (1, '{\"x\":1}', 0, 0)", [])
            .unwrap();
        assert!(store.load_playback().unwrap().is_none());
    }

    #[test]
    fn reopening_file_keeps_data_and_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nada.db");
        {
            let store = LocalStore::open(&path).unwrap();
            store.add_folder("/musik").unwrap();
        }
        let store = LocalStore::open(&path).unwrap();
        assert_eq!(store.folders().unwrap(), vec!["/musik".to_string()]);
    }
}
