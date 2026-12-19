//! Antrean pemutaran.
//!
//! `items` menyimpan urutan asli (urutan album atau playlist saat antrean dibuat) dan `order`
//! menyimpan urutan putar sebagai indeks ke `items`. Selama shuffle mati, `order` selalu identitas,
//! sehingga mematikan shuffle mengembalikan urutan asli. Invarian: antrean tidak kosong jika dan
//! hanya jika `cursor` berisi `Some`.
//!
//! Lagu yang belum diputar selalu berurutan menurut asalnya: antrean pengguna dulu, lalu sisa album
//! atau playlist, lalu radio.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::model::{TrackRef, TrackSource};
use crate::rng::SplitMix64;

/// Batas jumlah item. Melindungi aplikasi dari snapshot sinkronisasi yang tidak wajar.
pub const MAX_ITEMS: usize = 20_000;

/// Tombol "sebelumnya" mengulang lagu dari awal bila posisi putar sudah melewati batas ini.
pub const RESTART_THRESHOLD_MS: u64 = 3_000;

/// Radio bisa berjalan berjam-jam. Lagu yang sudah diputar lebih jauh dari ini dilepas setiap kali
/// radio diperpanjang, supaya antrean yang disimpan tidak terus membesar.
const RADIO_HISTORY: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

/// Asal sebuah item. Urutannya adalah urutan putarnya.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum Origin {
    /// Ditambahkan pengguna lewat "Putar berikutnya" atau "Tambah ke antrean".
    User,
    /// Bagian dari album, playlist, atau daftar yang sedang diputar.
    #[default]
    Context,
    /// Lagu serupa yang menyambung setelah semuanya habis.
    Radio,
}

/// Satu entri antrean. `uid` unik di dalam antrean sehingga lagu yang sama boleh masuk dua kali.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct QueueItem {
    pub uid: String,
    pub track: TrackRef,
    #[serde(default)]
    pub origin: Origin,
}

/// Album, playlist, atau daftar tempat antrean ini berasal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct QueueContext {
    /// Pengenal stabil, misalnya `album:MPREb_x`, untuk mengenali halaman yang sedang diputar.
    pub key: String,
    pub title: String,
}

/// Hasil perpindahan lagu, dipakai pemutar untuk menentukan aksi berikutnya.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", content = "item", rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum Step {
    /// Putar lagu ini.
    Track(QueueItem),
    /// Ulangi lagu yang sedang aktif dari awal.
    Restart(QueueItem),
    /// Antrean habis: kursor kembali ke lagu pertama dan pemutaran berhenti.
    Finished(Option<QueueItem>),
}

/// Tampilan antrean untuk UI, sudah dalam urutan putar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct QueueView {
    pub items: Vec<QueueItem>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub current: Option<usize>,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub revision: u64,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub context: Option<QueueContext>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum QueueError {
    #[error("snapshot antrean tidak valid: {0}")]
    Corrupt(&'static str),
    #[error("antrean melebihi {MAX_ITEMS} item")]
    TooLarge,
    #[error("JSON antrean tidak bisa dibaca: {0}")]
    Json(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct PlayQueue {
    items: Vec<QueueItem>,
    order: Vec<usize>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    cursor: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
    /// Disimpan sebagai string karena nilai u64 penuh tidak muat di `number` JavaScript.
    #[serde(with = "u64_as_string")]
    #[cfg_attr(feature = "wasm", tsify(type = "string"))]
    rng_state: u64,
    uid_prefix: String,
    next_uid: u64,
    revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "wasm", tsify(optional))]
    context: Option<QueueContext>,
}

impl Default for PlayQueue {
    fn default() -> Self {
        Self::new("q", 0x5EED)
    }
}

impl PlayQueue {
    /// `uid_prefix` sebaiknya unik per perangkat agar antrean yang dipindah lewat sinkronisasi
    /// tidak menghasilkan uid ganda. `seed` menentukan urutan shuffle.
    pub fn new(uid_prefix: impl Into<String>, seed: u64) -> Self {
        Self {
            items: Vec::new(),
            order: Vec::new(),
            cursor: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            rng_state: seed,
            uid_prefix: uid_prefix.into(),
            next_uid: 1,
            revision: 0,
            context: None,
        }
    }

    /// Dipakai saat antrean diambil alih dari perangkat lain.
    pub fn set_uid_prefix(&mut self, prefix: impl Into<String>) {
        self.uid_prefix = prefix.into();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn context(&self) -> Option<&QueueContext> {
        self.context.as_ref()
    }

    /// Naik setiap kali isi atau urutan antrean berubah. Klien memakai nilai ini untuk tahu kapan
    /// perlu meminta ulang daftar lengkap.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Posisi lagu aktif dalam urutan putar.
    pub fn current_position(&self) -> Option<usize> {
        self.cursor
    }

    pub fn current(&self) -> Option<&QueueItem> {
        self.cursor.map(|pos| &self.items[self.order[pos]])
    }

    pub fn item_at(&self, position: usize) -> Option<&QueueItem> {
        self.order.get(position).map(|&i| &self.items[i])
    }

    /// Item dalam urutan putar.
    pub fn iter(&self) -> impl Iterator<Item = &QueueItem> {
        self.order.iter().map(|&i| &self.items[i])
    }

    pub fn view(&self) -> QueueView {
        QueueView {
            items: self.iter().cloned().collect(),
            current: self.cursor,
            shuffle: self.shuffle,
            repeat: self.repeat,
            revision: self.revision,
            context: self.context.clone(),
        }
    }

    /// Lagu yang akan diputar otomatis setelah lagu aktif selesai, untuk prefetch. `None` bila
    /// antrean akan berhenti, atau bila urutan berikutnya baru ditentukan saat shuffle diulang.
    pub fn peek_next(&self) -> Option<&QueueItem> {
        let cur = self.cursor?;
        if self.repeat == RepeatMode::One {
            return self.current();
        }
        if cur + 1 < self.len() {
            return self.item_at(cur + 1);
        }
        if self.repeat == RepeatMode::All && !self.shuffle {
            return self.item_at(0);
        }
        None
    }

    /// Putar daftar lain, misalnya sebuah album dari lagu ke-`start`. Lagu di antrean pengguna yang
    /// belum sempat diputar dipertahankan dan tetap mendapat giliran berikutnya. Daftar kosong
    /// mengosongkan semuanya.
    pub fn replace(
        &mut self,
        mut tracks: Vec<TrackRef>,
        start: usize,
        context: Option<QueueContext>,
    ) -> Option<QueueItem> {
        tracks.truncate(MAX_ITEMS);
        let waiting = if tracks.is_empty() { Vec::new() } else { self.take_waiting() };
        self.items = self.make_items(tracks, Origin::Context);
        self.order = (0..self.items.len()).collect();
        self.cursor = if self.items.is_empty() { None } else { Some(start.min(self.items.len() - 1)) };
        self.context = context.filter(|_| !self.items.is_empty());
        if self.shuffle {
            self.shuffle_keeping_current();
        }
        if let Some(cur) = self.cursor {
            self.insert_items(cur + 1, waiting);
        }
        self.touch();
        self.current().cloned()
    }

    /// Pindah ke lagu berikutnya. `by_user` membedakan tombol "berikutnya" (mengabaikan mode ulang
    /// satu) dari lagu yang selesai dengan sendirinya.
    pub fn advance(&mut self, by_user: bool) -> Step {
        let Some(cur) = self.cursor else {
            return Step::Finished(None);
        };
        if self.repeat == RepeatMode::One && !by_user {
            return Step::Restart(self.items[self.order[cur]].clone());
        }
        if cur + 1 < self.len() {
            self.cursor = Some(cur + 1);
            self.touch();
            return Step::Track(self.items[self.order[cur + 1]].clone());
        }
        let wrap = match self.repeat {
            RepeatMode::All => true,
            RepeatMode::One => by_user,
            RepeatMode::Off => false,
        };
        if wrap && self.shuffle && self.len() > 1 {
            self.reshuffle_for_new_round();
        }
        self.cursor = Some(0);
        self.touch();
        let first = self.items[self.order[0]].clone();
        if wrap { Step::Track(first) } else { Step::Finished(Some(first)) }
    }

    /// Tombol "sebelumnya". Mengulang lagu bila sudah lewat 3 detik, selain itu mundur satu lagu.
    pub fn previous(&mut self, position_ms: u64) -> Step {
        let Some(cur) = self.cursor else {
            return Step::Finished(None);
        };
        let current = self.items[self.order[cur]].clone();
        if position_ms > RESTART_THRESHOLD_MS {
            return Step::Restart(current);
        }
        let target = if cur > 0 {
            cur - 1
        } else if self.repeat == RepeatMode::All && self.len() > 1 {
            self.len() - 1
        } else {
            return Step::Restart(current);
        };
        self.cursor = Some(target);
        self.touch();
        Step::Track(self.items[self.order[target]].clone())
    }

    /// Lompat ke sebuah item. Antrean pengguna yang terlewati tetap diputar sesudahnya, kecuali bila
    /// tujuannya memang salah satu lagu di antrean itu.
    pub fn jump_to(&mut self, uid: &str) -> Option<QueueItem> {
        let pos = self.position_of(uid)?;
        let cur = self.cursor?;
        self.cursor = Some(pos);
        if pos > cur && self.item_at(pos).is_some_and(|item| item.origin != Origin::User) {
            let (skipped, rest): (Vec<usize>, Vec<usize>) =
                self.order[cur + 1..pos].iter().partition(|&&i| self.items[i].origin == Origin::User);
            if !skipped.is_empty() {
                let order = [&self.order[..=cur], &rest, &self.order[pos..=pos], &skipped, &self.order[pos + 1..]];
                let order = order.concat();
                self.cursor = Some(pos - skipped.len());
                self.reorder(order);
            }
        }
        self.touch();
        self.current().cloned()
    }

    /// Sisipkan tepat setelah lagu aktif. Pada antrean kosong, item pertama menjadi lagu aktif.
    pub fn play_next(&mut self, tracks: Vec<TrackRef>) -> Vec<String> {
        let position = self.cursor.map_or(0, |cur| cur + 1);
        self.insert_tracks(position, tracks, Origin::User)
    }

    /// Tambahkan di akhir antrean pengguna, sebelum sisa album atau playlist dilanjutkan.
    pub fn append(&mut self, tracks: Vec<TrackRef>) -> Vec<String> {
        let first = self.cursor.map_or(0, |cur| cur + 1);
        let waiting = self.iter().skip(first).take_while(|item| item.origin == Origin::User).count();
        self.insert_tracks(first + waiting, tracks, Origin::User)
    }

    /// Sambung dengan lagu serupa. Lagu yang sudah ada di antrean dilewati. Mengembalikan jumlah lagu
    /// yang benar-benar ditambahkan.
    pub fn extend_radio(&mut self, tracks: Vec<TrackRef>) -> usize {
        if self.is_empty() {
            return 0;
        }
        let mut known: HashSet<TrackSource> = self.items.iter().map(|item| item.track.source.clone()).collect();
        let fresh = tracks.into_iter().filter(|track| known.insert(track.source.clone())).collect();
        let added = self.insert_tracks(self.len(), fresh, Origin::Radio).len();
        let played = self.cursor.unwrap_or(0);
        if added > 0 && played > RADIO_HISTORY {
            self.drop_positions(0..played - RADIO_HISTORY);
        }
        added
    }

    /// Tambahkan sisa album atau playlist panjang yang baru selesai dimuat. Diabaikan bila pengguna
    /// sudah memutar daftar lain. Mengembalikan jumlah lagu yang ditambahkan.
    pub fn extend_context(&mut self, key: &str, tracks: Vec<TrackRef>) -> usize {
        let Some(cur) = self.cursor.filter(|_| self.context.as_ref().is_some_and(|c| c.key == key)) else { return 0 };
        let end = self.len() - self.waiting(Origin::Radio).len();
        let added = self.insert_tracks(end, tracks, Origin::Context).len();
        if self.shuffle && added > 0 {
            // Lagu baru ikut teracak dengan sisa daftarnya, bukan menumpuk di belakang.
            let first = cur + 1 + self.waiting(Origin::User).len();
            let mut rng = SplitMix64(self.rng_state);
            rng.shuffle(&mut self.order[first..end + added]);
            self.rng_state = rng.0;
        }
        added
    }

    /// Hapus satu item. Mengembalikan `None` bila uid tidak ada, atau `Some(true)` bila yang
    /// dihapus adalah lagu aktif sehingga pemutar perlu memuat lagu pengganti.
    pub fn remove(&mut self, uid: &str) -> Option<bool> {
        let pos = self.position_of(uid)?;
        let cur = self.cursor?;
        let idx = self.order.remove(pos);
        self.items.remove(idx);
        for i in &mut self.order {
            if *i > idx {
                *i -= 1;
            }
        }
        self.cursor = if self.items.is_empty() {
            None
        } else if pos < cur {
            Some(cur - 1)
        } else if pos == cur {
            Some(cur.min(self.items.len() - 1))
        } else {
            Some(cur)
        };
        self.touch();
        Some(pos == cur)
    }

    /// Pindahkan item dari satu posisi urutan putar ke posisi lain. Lagu aktif tetap sama. Item yang
    /// pindah ke bagian lain (misalnya dari radio ke antrean pengguna) mengikuti bagian barunya.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        let len = self.len();
        if from >= len || to >= len {
            return false;
        }
        if from == to {
            return true;
        }
        let current_uid = self.current().map(|item| item.uid.clone());
        if self.shuffle {
            let moved = self.order.remove(from);
            self.order.insert(to, moved);
        } else {
            let moved = self.items.remove(from);
            self.items.insert(to, moved);
        }
        if let Some(uid) = current_uid {
            self.cursor = self.position_of(&uid);
        }
        self.adopt_origin(to);
        self.touch();
        true
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.order.clear();
        self.cursor = None;
        self.context = None;
        self.touch();
    }

    /// Hapus lagu yang belum diputar dari satu asal, misalnya mengosongkan antrean pengguna.
    pub fn clear_upcoming(&mut self, origin: Origin) {
        let Some(cur) = self.cursor else { return };
        let positions: Vec<usize> =
            (cur + 1..self.len()).filter(|&pos| self.item_at(pos).is_some_and(|item| item.origin == origin)).collect();
        if !positions.is_empty() {
            self.drop_positions(positions);
            self.touch();
        }
    }

    /// Menyalakan shuffle mengacak antrean dengan lagu aktif di depan; antrean pengguna dan radio
    /// tetap di tempatnya. Mematikannya mengembalikan urutan asli tanpa mengganti lagu aktif.
    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        if on {
            self.shuffle_keeping_current();
        } else if let Some(cur) = self.cursor {
            let waiting = self.waiting(Origin::User);
            let current = self.order[cur];
            let mut order: Vec<usize> = (0..self.items.len()).filter(|i| !waiting.contains(i)).collect();
            let at = order.iter().position(|&i| i == current).unwrap_or(0);
            order.splice(at + 1..at + 1, waiting);
            self.cursor = Some(at);
            self.reorder(order);
        }
        self.touch();
    }

    pub fn set_repeat(&mut self, mode: RepeatMode) {
        if self.repeat != mode {
            self.repeat = mode;
            self.touch();
        }
    }

    /// Periksa snapshot dari luar (penyimpanan lokal atau perangkat lain) sebelum dipakai.
    pub fn validate(&self) -> Result<(), QueueError> {
        let n = self.items.len();
        if n > MAX_ITEMS {
            return Err(QueueError::TooLarge);
        }
        if self.order.len() != n {
            return Err(QueueError::Corrupt("panjang urutan tidak sama dengan jumlah item"));
        }
        let mut seen = vec![false; n];
        for &i in &self.order {
            if i >= n || seen[i] {
                return Err(QueueError::Corrupt("urutan putar bukan permutasi item"));
            }
            seen[i] = true;
        }
        match self.cursor {
            None if n > 0 => return Err(QueueError::Corrupt("antrean berisi tetapi tanpa lagu aktif")),
            Some(c) if c >= n => return Err(QueueError::Corrupt("posisi lagu aktif di luar antrean")),
            _ => {}
        }
        if !self.shuffle && self.order.iter().enumerate().any(|(pos, &i)| pos != i) {
            return Err(QueueError::Corrupt("urutan teracak padahal shuffle mati"));
        }
        let mut uids = HashSet::with_capacity(n);
        if !self.items.iter().all(|item| uids.insert(item.uid.as_str())) {
            return Err(QueueError::Corrupt("uid ganda"));
        }
        Ok(())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("PlayQueue selalu bisa diserialisasi")
    }

    pub fn from_json(json: &str) -> Result<Self, QueueError> {
        let queue: Self = serde_json::from_str(json).map_err(|e| QueueError::Json(e.to_string()))?;
        queue.validate()?;
        Ok(queue)
    }

    fn make_items(&mut self, tracks: Vec<TrackRef>, origin: Origin) -> Vec<QueueItem> {
        tracks
            .into_iter()
            .map(|track| {
                let uid = format!("{}-{}", self.uid_prefix, self.next_uid);
                self.next_uid += 1;
                QueueItem { uid, track, origin }
            })
            .collect()
    }

    fn insert_tracks(&mut self, position: usize, tracks: Vec<TrackRef>, origin: Origin) -> Vec<String> {
        let items = self.make_items(tracks, origin);
        let uids = self.insert_items(position, items);
        if !uids.is_empty() {
            self.touch();
        }
        uids
    }

    fn insert_items(&mut self, position: usize, mut new_items: Vec<QueueItem>) -> Vec<String> {
        new_items.truncate(MAX_ITEMS.saturating_sub(self.len()));
        if new_items.is_empty() {
            return Vec::new();
        }
        let uids = new_items.iter().map(|item| item.uid.clone()).collect();
        let count = new_items.len();
        let position = position.min(self.len());
        if self.shuffle {
            let first = self.items.len();
            self.items.extend(new_items);
            self.order.splice(position..position, first..first + count);
        } else {
            self.items.splice(position..position, new_items);
            self.order = (0..self.items.len()).collect();
        }
        self.cursor = match self.cursor {
            None => Some(position),
            Some(cur) if position <= cur => Some(cur + count),
            other => other,
        };
        uids
    }

    fn position_of(&self, uid: &str) -> Option<usize> {
        self.order.iter().position(|&i| self.items[i].uid == uid)
    }

    /// Indeks item yang belum diputar dari satu asal, dalam urutan putar.
    fn waiting(&self, origin: Origin) -> Vec<usize> {
        let first = self.cursor.map_or(0, |cur| cur + 1);
        self.order.iter().skip(first).copied().filter(|&i| self.items[i].origin == origin).collect()
    }

    /// Salinan antrean pengguna yang belum diputar, untuk dibawa ke daftar berikutnya.
    fn take_waiting(&self) -> Vec<QueueItem> {
        self.waiting(Origin::User).into_iter().map(|i| self.items[i].clone()).collect()
    }

    /// Terapkan urutan putar baru. Tanpa shuffle, urutan asli ikut berubah.
    fn reorder(&mut self, order: Vec<usize>) {
        if self.shuffle {
            self.order = order;
            return;
        }
        let mut items: Vec<Option<QueueItem>> = std::mem::take(&mut self.items).into_iter().map(Some).collect();
        self.items = order.iter().filter_map(|&i| items[i].take()).collect();
        self.order = (0..self.items.len()).collect();
    }

    /// Buang item pada posisi putar tertentu. Lagu aktif tidak boleh termasuk.
    fn drop_positions(&mut self, positions: impl IntoIterator<Item = usize>) {
        let mut keep = vec![true; self.items.len()];
        let mut before_current = 0;
        for pos in positions {
            keep[self.order[pos]] = false;
            before_current += usize::from(self.cursor.is_some_and(|cur| pos < cur));
        }
        let mut remap = vec![usize::MAX; self.items.len()];
        let mut kept = Vec::with_capacity(self.items.len());
        for (old, item) in std::mem::take(&mut self.items).into_iter().enumerate() {
            if keep[old] {
                remap[old] = kept.len();
                kept.push(item);
            }
        }
        self.items = kept;
        self.order.retain(|&i| keep[i]);
        for i in &mut self.order {
            *i = remap[*i];
        }
        self.cursor = self.cursor.map(|cur| cur - before_current);
    }

    /// Samakan asal item yang baru dipindah dengan bagian tempatnya mendarat.
    fn adopt_origin(&mut self, pos: usize) {
        let Some(cur) = self.cursor.filter(|&cur| pos > cur) else { return };
        let lowest = if pos - 1 > cur { self.items[self.order[pos - 1]].origin } else { Origin::User };
        let highest = self.item_at(pos + 1).map_or(Origin::Radio, |item| item.origin);
        let item = &mut self.items[self.order[pos]];
        item.origin = item.origin.max(lowest).min(highest);
    }

    fn shuffle_keeping_current(&mut self) {
        let Some(cur) = self.cursor else { return };
        let current = self.order[cur];
        let (user, radio) = (self.waiting(Origin::User), self.waiting(Origin::Radio));
        let mut rest: Vec<usize> =
            (0..self.items.len()).filter(|i| *i != current && !user.contains(i) && !radio.contains(i)).collect();
        let mut rng = SplitMix64(self.rng_state);
        rng.shuffle(&mut rest);
        self.order = [vec![current], user, rest, radio].concat();
        self.cursor = Some(0);
        self.rng_state = rng.0;
    }

    /// Putaran baru pada ulang-semua + shuffle. Lagu yang baru selesai tidak boleh langsung diulang.
    fn reshuffle_for_new_round(&mut self) {
        let last = self.cursor.map(|pos| self.order[pos]);
        let mut rng = SplitMix64(self.rng_state);
        let mut order: Vec<usize> = (0..self.items.len()).collect();
        rng.shuffle(&mut order);
        if order.len() > 1 && order.first().copied() == last {
            let swap_with = 1 + rng.below(order.len() - 1);
            order.swap(0, swap_with);
        }
        self.order = order;
        self.rng_state = rng.0;
    }

    fn touch(&mut self) {
        self.revision += 1;
    }
}

mod u64_as_string {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        let raw = String::deserialize(deserializer)?;
        raw.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracks(n: usize) -> Vec<TrackRef> {
        (0..n).map(|i| TrackRef::remote(format!("t{i}"), format!("Lagu {i}"), "Artis")).collect()
    }

    fn titles(q: &PlayQueue) -> Vec<String> {
        q.iter().map(|item| item.track.title.clone()).collect()
    }

    fn current_title(q: &PlayQueue) -> String {
        q.current().unwrap().track.title.clone()
    }

    fn step_title(step: &Step) -> &str {
        match step {
            Step::Track(item) | Step::Restart(item) => &item.track.title,
            Step::Finished(Some(item)) => &item.track.title,
            Step::Finished(None) => "",
        }
    }

    #[test]
    fn replace_starts_at_requested_track() {
        let mut q = PlayQueue::new("d", 1);
        let cur = q.replace(tracks(5), 2, None).unwrap();
        assert_eq!(cur.track.title, "Lagu 2");
        assert_eq!(q.current_position(), Some(2));
        assert!(q.validate().is_ok());
    }

    #[test]
    fn replace_clamps_start_and_handles_empty() {
        let mut q = PlayQueue::new("d", 1);
        assert_eq!(q.replace(tracks(3), 99, None).unwrap().track.title, "Lagu 2");
        assert!(q.replace(Vec::new(), 0, None).is_none());
        assert!(q.is_empty());
        assert_eq!(q.current_position(), None);
        assert_eq!(q.advance(false), Step::Finished(None));
    }

    #[test]
    fn advance_plays_through_then_finishes_on_first_track() {
        let mut q = PlayQueue::new("d", 1);
        q.replace(tracks(3), 0, None);
        assert_eq!(step_title(&q.advance(false)), "Lagu 1");
        assert_eq!(step_title(&q.advance(false)), "Lagu 2");
        let end = q.advance(false);
        assert!(matches!(end, Step::Finished(Some(_))));
        assert_eq!(step_title(&end), "Lagu 0");
        assert_eq!(q.current_position(), Some(0));
    }

    #[test]
    fn repeat_all_wraps_around() {
        let mut q = PlayQueue::new("d", 1);
        q.replace(tracks(2), 1, None);
        q.set_repeat(RepeatMode::All);
        assert_eq!(q.advance(false), Step::Track(q.item_at(0).unwrap().clone()));
    }

    #[test]
    fn repeat_one_restarts_on_auto_but_user_can_skip() {
        let mut q = PlayQueue::new("d", 1);
        q.replace(tracks(3), 0, None);
        q.set_repeat(RepeatMode::One);
        assert!(matches!(q.advance(false), Step::Restart(ref item) if item.track.title == "Lagu 0"));
        assert!(matches!(q.advance(true), Step::Track(ref item) if item.track.title == "Lagu 1"));
        q.jump_to(&q.item_at(2).unwrap().uid.clone());
        assert!(matches!(q.advance(true), Step::Track(ref item) if item.track.title == "Lagu 0"));
    }

    #[test]
    fn previous_restarts_after_threshold_otherwise_goes_back() {
        let mut q = PlayQueue::new("d", 1);
        q.replace(tracks(3), 1, None);
        assert!(
            matches!(q.previous(RESTART_THRESHOLD_MS + 1), Step::Restart(ref item) if item.track.title == "Lagu 1")
        );
        assert!(matches!(q.previous(500), Step::Track(ref item) if item.track.title == "Lagu 0"));
        assert!(matches!(q.previous(0), Step::Restart(ref item) if item.track.title == "Lagu 0"));
        q.set_repeat(RepeatMode::All);
        assert!(matches!(q.previous(0), Step::Track(ref item) if item.track.title == "Lagu 2"));
    }

    #[test]
    fn shuffle_keeps_current_first_and_unshuffle_restores_order() {
        let mut q = PlayQueue::new("d", 99);
        q.replace(tracks(20), 7, None);
        q.set_shuffle(true);
        assert_eq!(q.current_position(), Some(0));
        assert_eq!(current_title(&q), "Lagu 7");
        assert!(q.validate().is_ok());
        let mut sorted = titles(&q);
        sorted.sort();
        let mut expected: Vec<String> = (0..20).map(|i| format!("Lagu {i}")).collect();
        expected.sort();
        assert_eq!(sorted, expected);
        assert_ne!(titles(&q), (0..20).map(|i| format!("Lagu {i}")).collect::<Vec<_>>());

        q.advance(true);
        let playing = current_title(&q);
        q.set_shuffle(false);
        assert_eq!(titles(&q), (0..20).map(|i| format!("Lagu {i}")).collect::<Vec<_>>());
        assert_eq!(current_title(&q), playing);
    }

    #[test]
    fn shuffle_is_deterministic_for_a_seed() {
        let order_for = |seed| {
            let mut q = PlayQueue::new("d", seed);
            q.replace(tracks(30), 0, None);
            q.set_shuffle(true);
            titles(&q)
        };
        assert_eq!(order_for(5), order_for(5));
        assert_ne!(order_for(5), order_for(6));
    }

    #[test]
    fn replace_while_shuffled_shuffles_new_tracks() {
        let mut q = PlayQueue::new("d", 3);
        q.set_shuffle(true);
        q.replace(tracks(15), 4, None);
        assert_eq!(current_title(&q), "Lagu 4");
        assert_eq!(q.current_position(), Some(0));
        assert!(q.validate().is_ok());
    }

    #[test]
    fn shuffle_repeat_all_reshuffles_without_repeating_last_track() {
        let mut q = PlayQueue::new("d", 11);
        q.replace(tracks(2), 0, None);
        q.set_shuffle(true);
        q.set_repeat(RepeatMode::All);
        for _ in 0..50 {
            let before = current_title(&q);
            let at_end = q.current_position() == Some(q.len() - 1);
            let step = q.advance(false);
            if at_end {
                assert_ne!(step_title(&step), before, "lagu terakhir tidak boleh langsung diulang");
            }
            assert!(q.validate().is_ok());
        }
    }

    #[test]
    fn play_next_inserts_after_current_in_both_modes() {
        for shuffle in [false, true] {
            let mut q = PlayQueue::new("d", 2);
            q.replace(tracks(5), 1, None);
            q.set_shuffle(shuffle);
            let current = current_title(&q);
            let pos = q.current_position().unwrap();
            q.play_next(vec![TrackRef::remote("x", "Sisipan", "Artis")]);
            assert_eq!(current_title(&q), current);
            assert_eq!(q.item_at(pos + 1).unwrap().track.title, "Sisipan");
            assert_eq!(q.len(), 6);
            assert!(q.validate().is_ok(), "shuffle={shuffle}");
        }
    }

    #[test]
    fn append_on_empty_queue_sets_current() {
        let mut q = PlayQueue::new("d", 2);
        let uids = q.append(tracks(2));
        assert_eq!(uids, vec!["d-1".to_string(), "d-2".to_string()]);
        assert_eq!(current_title(&q), "Lagu 0");
        q.append(vec![TrackRef::remote("z", "Akhir", "Artis")]);
        assert_eq!(q.item_at(2).unwrap().track.title, "Akhir");
        assert_eq!(current_title(&q), "Lagu 0");
    }

    #[test]
    fn duplicate_tracks_get_distinct_uids() {
        let mut q = PlayQueue::new("hp", 2);
        let same = TrackRef::remote("t", "Sama", "Artis");
        q.replace(vec![same.clone(), same], 0, None);
        assert_ne!(q.item_at(0).unwrap().uid, q.item_at(1).unwrap().uid);
        assert!(q.validate().is_ok());
    }

    #[test]
    fn remove_adjusts_current() {
        let mut q = PlayQueue::new("d", 2);
        q.replace(tracks(4), 2, None);
        let first = q.item_at(0).unwrap().uid.clone();
        assert_eq!(q.remove(&first), Some(false));
        assert_eq!(current_title(&q), "Lagu 2");
        assert_eq!(q.current_position(), Some(1));

        let cur = q.current().unwrap().uid.clone();
        assert_eq!(q.remove(&cur), Some(true));
        assert_eq!(current_title(&q), "Lagu 3");

        let cur = q.current().unwrap().uid.clone();
        assert_eq!(q.remove(&cur), Some(true));
        assert_eq!(current_title(&q), "Lagu 1", "lagu terakhir dihapus, kursor mundur");

        let cur = q.current().unwrap().uid.clone();
        assert_eq!(q.remove(&cur), Some(true));
        assert!(q.is_empty());
        assert_eq!(q.current_position(), None);
        assert_eq!(q.remove("tidak-ada"), None);
        assert!(q.validate().is_ok());
    }

    #[test]
    fn remove_in_shuffle_mode_keeps_queue_valid() {
        let mut q = PlayQueue::new("d", 8);
        q.replace(tracks(10), 0, None);
        q.set_shuffle(true);
        for _ in 0..5 {
            let uid = q.item_at(3).unwrap().uid.clone();
            q.remove(&uid);
            assert!(q.validate().is_ok());
        }
        assert_eq!(q.len(), 5);
    }

    #[test]
    fn move_item_keeps_current_track() {
        for shuffle in [false, true] {
            let mut q = PlayQueue::new("d", 4);
            q.replace(tracks(5), 2, None);
            q.set_shuffle(shuffle);
            let current = current_title(&q);
            let moved = q.item_at(4).unwrap().track.title.clone();
            assert!(q.move_item(4, 0));
            assert_eq!(q.item_at(0).unwrap().track.title, moved);
            assert_eq!(current_title(&q), current);
            assert!(!q.move_item(0, 9));
            assert!(q.validate().is_ok(), "shuffle={shuffle}");
        }
    }

    #[test]
    fn clear_upcoming_keeps_history_and_current() {
        for shuffle in [false, true] {
            let mut q = PlayQueue::new("d", 4);
            q.replace(tracks(6), 2, None);
            q.set_shuffle(shuffle);
            q.advance(true);
            let current = current_title(&q);
            let pos = q.current_position().unwrap();
            q.clear_upcoming(Origin::Context);
            assert_eq!(q.len(), pos + 1);
            assert_eq!(current_title(&q), current);
            assert!(q.peek_next().is_none());
            assert!(q.validate().is_ok(), "shuffle={shuffle}");
        }
    }

    #[test]
    fn peek_next_follows_repeat_mode() {
        let mut q = PlayQueue::new("d", 4);
        q.replace(tracks(3), 2, None);
        assert!(q.peek_next().is_none());
        q.set_repeat(RepeatMode::All);
        assert_eq!(q.peek_next().unwrap().track.title, "Lagu 0");
        q.set_repeat(RepeatMode::One);
        assert_eq!(q.peek_next().unwrap().track.title, "Lagu 2");
        q.set_repeat(RepeatMode::Off);
        q.jump_to(&q.item_at(0).unwrap().uid.clone());
        assert_eq!(q.peek_next().unwrap().track.title, "Lagu 1");
    }

    #[test]
    fn revision_changes_on_mutation_only() {
        let mut q = PlayQueue::new("d", 4);
        let r0 = q.revision();
        q.replace(tracks(3), 0, None);
        let r1 = q.revision();
        assert!(r1 > r0);
        q.set_repeat(RepeatMode::Off);
        q.set_shuffle(false);
        let _ = q.view();
        assert_eq!(q.revision(), r1);
        q.advance(true);
        assert!(q.revision() > r1);
    }

    #[test]
    fn snapshot_round_trips_and_rejects_corruption() {
        let mut q = PlayQueue::new("d", u64::MAX - 3);
        q.replace(tracks(4), 1, None);
        q.set_shuffle(true);
        let json = q.to_json();
        assert!(json.contains("\"rngState\":\""), "rng_state disimpan sebagai string");
        let back = PlayQueue::from_json(&json).unwrap();
        assert_eq!(back, q);

        let mut bad: serde_json::Value = serde_json::from_str(&json).unwrap();
        bad["order"] = serde_json::json!([0, 0, 1, 2]);
        assert_eq!(
            PlayQueue::from_json(&bad.to_string()),
            Err(QueueError::Corrupt("urutan putar bukan permutasi item"))
        );

        let mut bad: serde_json::Value = serde_json::from_str(&json).unwrap();
        bad["cursor"] = serde_json::json!(10);
        assert!(PlayQueue::from_json(&bad.to_string()).is_err());

        assert!(matches!(PlayQueue::from_json("{"), Err(QueueError::Json(_))));
    }

    /// Judul item yang belum diputar, dikelompokkan per asal.
    fn upcoming(q: &PlayQueue, origin: Origin) -> Vec<String> {
        let after = q.current_position().unwrap() + 1;
        q.iter().skip(after).filter(|item| item.origin == origin).map(|item| item.track.title.clone()).collect()
    }

    fn single(title: &str) -> Vec<TrackRef> {
        vec![TrackRef::youtube(format!("yt-{title}"), title, "Artis")]
    }

    /// Bagian yang belum diputar selalu berurutan: pengguna, album, radio.
    fn assert_sections_in_order(q: &PlayQueue) {
        let after = q.current_position().unwrap() + 1;
        let origins: Vec<Origin> = q.iter().skip(after).map(|item| item.origin).collect();
        assert!(origins.is_sorted(), "{origins:?}");
        assert!(q.validate().is_ok());
    }

    #[test]
    fn user_queue_plays_before_the_album_and_the_radio() {
        for shuffle in [false, true] {
            let mut q = PlayQueue::new("d", 21);
            q.replace(tracks(6), 1, None);
            q.set_shuffle(shuffle);
            assert_eq!(q.extend_radio([single("R1"), single("R2")].concat()), 2);
            q.append(single("U1"));
            q.append(single("U2"));
            q.play_next(single("U0"));
            assert_eq!(upcoming(&q, Origin::User), ["U0", "U1", "U2"], "shuffle={shuffle}");
            assert_eq!(upcoming(&q, Origin::Radio), ["R1", "R2"]);
            assert_sections_in_order(&q);

            // Mengubah mode acak tidak menggeser antrean pengguna maupun radio.
            for on in [!shuffle, shuffle] {
                q.set_shuffle(on);
                assert_eq!(upcoming(&q, Origin::User), ["U0", "U1", "U2"]);
                assert_eq!(upcoming(&q, Origin::Radio), ["R1", "R2"]);
                assert_eq!(current_title(&q), "Lagu 1");
                assert_sections_in_order(&q);
            }
        }
    }

    #[test]
    fn playing_another_album_keeps_the_user_queue() {
        for shuffle in [false, true] {
            let mut q = PlayQueue::new("d", 5);
            q.replace(tracks(3), 0, None);
            q.set_shuffle(shuffle);
            q.append([single("Antre"), single("Antre lagi")].concat());
            q.extend_radio(single("Radio"));
            let context = QueueContext { key: "album:baru".into(), title: "Baru".into() };
            let album = [single("B1"), single("B2"), single("B3")].concat();
            q.replace(album, 1, Some(context.clone()));
            assert_eq!(current_title(&q), "B2");
            assert_eq!(upcoming(&q, Origin::User), ["Antre", "Antre lagi"]);
            assert!(upcoming(&q, Origin::Radio).is_empty(), "radio lama mengikuti daftar lama");
            assert_eq!(q.context(), Some(&context));
            assert_sections_in_order(&q);

            q.replace(Vec::new(), 0, Some(context));
            assert!(q.is_empty(), "daftar kosong mengosongkan semuanya");
            assert_eq!(q.context(), None);
        }
    }

    #[test]
    fn jumping_ahead_keeps_skipped_user_tracks_next() {
        for shuffle in [false, true] {
            let mut q = PlayQueue::new("d", 5);
            q.replace(tracks(5), 0, None);
            q.set_shuffle(shuffle);
            q.append([single("U1"), single("U2")].concat());
            let target = q.item_at(5).unwrap().clone();
            assert_eq!(target.origin, Origin::Context);
            q.jump_to(&target.uid);
            assert_eq!(current_title(&q), target.track.title);
            assert_eq!(upcoming(&q, Origin::User), ["U1", "U2"], "shuffle={shuffle}");
            assert_sections_in_order(&q);

            let last_queued = q.item_at(q.current_position().unwrap() + 2).unwrap().uid.clone();
            q.jump_to(&last_queued);
            assert_eq!(current_title(&q), "U2");
            assert!(upcoming(&q, Origin::User).is_empty(), "memilih lagu di antrean melewati yang di depannya");
            assert!(q.validate().is_ok());
        }
    }

    #[test]
    fn moved_tracks_join_the_section_they_land_in() {
        let mut q = PlayQueue::new("d", 5);
        q.replace(tracks(3), 0, None);
        q.append([single("U1"), single("U2")].concat());
        q.extend_radio([single("R1"), single("R2")].concat());
        // [Lagu 0] U1 U2 | Lagu 1, Lagu 2 | R1 R2
        q.move_item(5, 1);
        assert_eq!(upcoming(&q, Origin::User), ["R1", "U1", "U2"]);
        q.move_item(2, 5);
        assert_eq!(upcoming(&q, Origin::Context), ["Lagu 1", "Lagu 2", "U1"]);
        q.move_item(3, 6);
        assert_eq!(upcoming(&q, Origin::Radio), ["R2", "Lagu 1"]);
        assert_sections_in_order(&q);
    }

    #[test]
    fn radio_skips_known_tracks_and_forgets_old_history() {
        let mut q = PlayQueue::new("d", 5);
        assert_eq!(q.extend_radio(single("sendiri")), 0, "radio butuh lagu yang sedang diputar");
        q.replace(tracks(1), 0, None);
        assert_eq!(q.extend_radio([tracks(1), single("baru"), single("baru")].concat()), 1);
        for round in 0..10 {
            let batch = (0..50).map(|i| TrackRef::youtube(format!("{round}-{i}"), "x", "y")).collect();
            q.extend_radio(batch);
            for _ in 0..50 {
                q.advance(true);
            }
        }
        assert!(q.len() <= RADIO_HISTORY + 100, "{}", q.len());
        assert!(q.validate().is_ok());
    }

    #[test]
    fn long_playlists_can_grow_after_they_start() {
        for shuffle in [false, true] {
            let mut q = PlayQueue::new("d", 5);
            q.set_shuffle(shuffle);
            let context = QueueContext { key: "playlist:PL1".into(), title: "Panjang".into() };
            q.replace(tracks(4), 1, Some(context));
            q.append(single("U1"));
            q.extend_radio(single("R1"));
            let more = || (4..40).map(|i| TrackRef::remote(format!("t{i}"), format!("Lagu {i}"), "Artis")).collect();
            assert_eq!(q.extend_context("playlist:lain", more()), 0);
            assert_eq!(q.extend_context("playlist:PL1", more()), 36);
            assert_eq!(current_title(&q), "Lagu 1");
            assert_sections_in_order(&q);
            let rest = upcoming(&q, Origin::Context);
            let original: Vec<String> = (2..40).map(|i| format!("Lagu {i}")).collect();
            assert_eq!(rest == original, !shuffle, "acak: lagu baru ikut teracak");
            q.set_shuffle(false);
            assert_eq!(upcoming(&q, Origin::Context), original);
        }
    }

    #[test]
    fn old_snapshots_without_origin_still_load() {
        let mut q = PlayQueue::new("d", 5);
        q.replace(tracks(2), 1, None);
        let mut json: serde_json::Value = serde_json::from_str(&q.to_json()).unwrap();
        for item in json["items"].as_array_mut().unwrap() {
            item.as_object_mut().unwrap().remove("origin");
        }
        assert_eq!(PlayQueue::from_json(&json.to_string()).unwrap(), q);
    }

    #[test]
    fn queue_is_capped() {
        let mut q = PlayQueue::new("d", 1);
        q.replace(tracks(MAX_ITEMS + 5), 0, None);
        assert_eq!(q.len(), MAX_ITEMS);
        assert!(q.append(tracks(3)).is_empty());
        assert_eq!(q.len(), MAX_ITEMS);
    }
}
