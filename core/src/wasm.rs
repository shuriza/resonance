//! Binding WebAssembly untuk klien web. Tipe dikirim lewat serde-wasm-bindgen dan definisi
//! TypeScript-nya dihasilkan tsify, sehingga bentuk datanya sama persis dengan build native.

use tsify::{Ts, Tsify};
use wasm_bindgen::prelude::*;

use crate::library;
use crate::lrc::{self, Lyrics};
use crate::model::TrackRef;
use crate::queue::{Origin, PlayQueue, QueueContext, QueueItem, QueueView, RepeatMode, Step};

fn tracks_from_js(tracks: Vec<Ts<TrackRef>>) -> Result<Vec<TrackRef>, JsError> {
    tracks.iter().map(|t| t.to_rust().map_err(JsError::from)).collect()
}

fn item_to_js(item: Option<&QueueItem>) -> Result<Option<Ts<QueueItem>>, JsError> {
    item.map(|i| i.into_ts()).transpose().map_err(JsError::from)
}

/// Antrean pemutaran untuk web. Lihat `PlayQueue` untuk semantik setiap operasi.
#[wasm_bindgen]
pub struct Queue {
    inner: PlayQueue,
}

#[wasm_bindgen]
impl Queue {
    #[wasm_bindgen(constructor)]
    pub fn new(uid_prefix: String, seed: f64) -> Queue {
        Queue { inner: PlayQueue::new(uid_prefix, seed as u64) }
    }

    #[wasm_bindgen(js_name = fromJson)]
    pub fn from_json(json: &str) -> Result<Queue, JsError> {
        Ok(Queue { inner: PlayQueue::from_json(json)? })
    }

    #[wasm_bindgen(js_name = toJson)]
    pub fn to_json(&self) -> String {
        self.inner.to_json()
    }

    pub fn view(&self) -> Result<Ts<QueueView>, JsError> {
        Ok(self.inner.view().into_ts()?)
    }

    pub fn current(&self) -> Result<Option<Ts<QueueItem>>, JsError> {
        item_to_js(self.inner.current())
    }

    #[wasm_bindgen(js_name = peekNext)]
    pub fn peek_next(&self) -> Result<Option<Ts<QueueItem>>, JsError> {
        item_to_js(self.inner.peek_next())
    }

    pub fn revision(&self) -> f64 {
        self.inner.revision() as f64
    }

    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.inner.len()
    }

    pub fn replace(
        &mut self,
        tracks: Vec<Ts<TrackRef>>,
        start: usize,
        context: Option<Ts<QueueContext>>,
    ) -> Result<Option<Ts<QueueItem>>, JsError> {
        let tracks = tracks_from_js(tracks)?;
        let context = context.map(|c| c.to_rust()).transpose()?;
        let current = self.inner.replace(tracks, start, context);
        item_to_js(current.as_ref())
    }

    pub fn advance(&mut self, by_user: bool) -> Result<Ts<Step>, JsError> {
        Ok(self.inner.advance(by_user).into_ts()?)
    }

    pub fn previous(&mut self, position_ms: f64) -> Result<Ts<Step>, JsError> {
        Ok(self.inner.previous(position_ms.max(0.0) as u64).into_ts()?)
    }

    #[wasm_bindgen(js_name = jumpTo)]
    pub fn jump_to(&mut self, uid: &str) -> Result<Option<Ts<QueueItem>>, JsError> {
        let item = self.inner.jump_to(uid);
        item_to_js(item.as_ref())
    }

    #[wasm_bindgen(js_name = playNext)]
    pub fn play_next(&mut self, tracks: Vec<Ts<TrackRef>>) -> Result<Vec<String>, JsError> {
        Ok(self.inner.play_next(tracks_from_js(tracks)?))
    }

    pub fn append(&mut self, tracks: Vec<Ts<TrackRef>>) -> Result<Vec<String>, JsError> {
        Ok(self.inner.append(tracks_from_js(tracks)?))
    }

    /// Jumlah lagu yang ditambahkan; lagu yang sudah ada di antrean dilewati.
    #[wasm_bindgen(js_name = extendRadio)]
    pub fn extend_radio(&mut self, tracks: Vec<Ts<TrackRef>>) -> Result<usize, JsError> {
        Ok(self.inner.extend_radio(tracks_from_js(tracks)?))
    }

    #[wasm_bindgen(js_name = extendContext)]
    pub fn extend_context(&mut self, key: &str, tracks: Vec<Ts<TrackRef>>) -> Result<usize, JsError> {
        Ok(self.inner.extend_context(key, tracks_from_js(tracks)?))
    }

    /// `undefined` bila uid tidak ada, `true` bila lagu aktif yang dihapus.
    pub fn remove(&mut self, uid: &str) -> Option<bool> {
        self.inner.remove(uid)
    }

    #[wasm_bindgen(js_name = moveItem)]
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        self.inner.move_item(from, to)
    }

    pub fn clear(&mut self) {
        self.inner.clear();
    }

    #[wasm_bindgen(js_name = clearUpcoming)]
    pub fn clear_upcoming(&mut self, origin: Ts<Origin>) -> Result<(), JsError> {
        self.inner.clear_upcoming(origin.to_rust()?);
        Ok(())
    }

    #[wasm_bindgen(js_name = setShuffle)]
    pub fn set_shuffle(&mut self, on: bool) {
        self.inner.set_shuffle(on);
    }

    #[wasm_bindgen(js_name = setRepeat)]
    pub fn set_repeat(&mut self, mode: Ts<RepeatMode>) -> Result<(), JsError> {
        self.inner.set_repeat(mode.to_rust()?);
        Ok(())
    }
}

#[wasm_bindgen(js_name = parseLrc)]
pub fn parse_lrc(input: &str) -> Result<Ts<Lyrics>, JsError> {
    Ok(lrc::parse(input).into_ts()?)
}

/// Normalisasi teks yang sama dengan pencarian library (huruf kecil, tanpa diakritik).
#[wasm_bindgen(js_name = normalizeText)]
pub fn normalize_text(input: &str) -> String {
    library::normalize(input)
}
