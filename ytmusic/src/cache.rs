use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::OnceCell;

use crate::Error;
use crate::client::Client;
use crate::op::{Locale, Op};

/// Sekitar 60 MB pada ukuran halaman rata-rata.
const CAPACITY: usize = 2_000;

/// Jawaban lama masih dipakai selama ini bila YouTube sedang tidak bisa dihubungi.
const STALE_FOR: Duration = Duration::from_secs(24 * 3600);

type Key = (Op, Locale);

#[derive(Clone)]
struct Entry {
    started: Instant,
    /// Permintaan yang sama dalam waktu bersamaan menunggu satu panggilan ke YouTube.
    cell: Arc<OnceCell<Arc<str>>>,
    /// Jawaban sebelum yang ini, sebagai cadangan.
    previous: Option<Arc<str>>,
    expired: bool,
}

impl Entry {
    fn fresh(&self, op: &Op, now: Instant) -> bool {
        !self.expired && now - self.started < op.ttl()
    }
}

/// Katalog dengan cache di memori. Satu objek dipakai bersama seluruh proses.
pub struct Catalog {
    client: Client,
    entries: Mutex<HashMap<Key, Entry>>,
}

impl Catalog {
    pub fn new(client: Client) -> Self {
        Self { client, entries: Mutex::new(HashMap::new()) }
    }

    /// Hasil `op` sebagai JSON, dari cache bila masih baru.
    pub async fn json(&self, op: Op, locale: Locale) -> Result<Arc<str>, Error> {
        let key = (op, locale);
        let entry = self.entry(&key);
        let result =
            entry.cell.get_or_try_init(|| async { self.client.json(&key.0, &key.1).await.map(Arc::<str>::from) }).await;
        match (result, entry.previous) {
            (Ok(json), _) => Ok(json.clone()),
            (Err(err), Some(previous)) if err.is_temporary() => {
                tracing::warn!(%err, op = ?key.0, "katalog gagal diperbarui, memakai jawaban lama");
                Ok(previous)
            }
            (Err(err), _) => Err(err),
        }
    }

    /// Anggap semua jawaban sudah kedaluwarsa, untuk tes.
    #[doc(hidden)]
    pub fn expire_all(&self) {
        let mut entries = self.entries.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        for entry in entries.values_mut() {
            entry.expired = true;
        }
    }

    fn entry(&self, key: &Key) -> Entry {
        let mut entries = self.entries.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let now = Instant::now();
        if let Some(entry) = entries.get(key).filter(|entry| entry.fresh(&key.0, now)) {
            return entry.clone();
        }
        if entries.len() >= CAPACITY {
            entries.retain(|(op, _), entry| entry.fresh(op, now));
            if entries.len() >= CAPACITY {
                let mut ages: Vec<Instant> = entries.values().map(|entry| entry.started).collect();
                let middle = ages.len() / 2;
                let median = *ages.select_nth_unstable(middle).1;
                entries.retain(|_, entry| entry.started > median);
            }
        }
        let previous = entries.remove(key).filter(|old| now - old.started < STALE_FOR).and_then(|old| {
            // Jawaban yang gagal diperbarui mewariskan cadangannya.
            old.cell.get().cloned().or(old.previous)
        });
        let entry = Entry { started: now, cell: Arc::default(), previous, expired: false };
        entries.insert(key.clone(), entry.clone());
        entry
    }
}
