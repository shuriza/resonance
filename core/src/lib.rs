//! Inti bersama aplikasi Nada.
//!
//! Crate ini dipakai di tiga tempat: aplikasi Tauri (desktop dan mobile) memakai build native,
//! klien web memakai build WebAssembly (`--features wasm`), dan server memakai tipe protokol
//! sinkronisasinya. Modul yang butuh sistem berkas (pemindai, SQLite) hanya ada di build native.

pub mod library;
pub mod lrc;
pub mod model;
pub mod queue;
mod rng;
pub mod sync;

#[cfg(feature = "native")]
pub mod scan;
#[cfg(feature = "native")]
pub mod store;

#[cfg(feature = "wasm")]
pub mod wasm;

pub use model::{ArtistLink, AudioFormat, TrackRef, TrackSource};
pub use queue::{Origin, PlayQueue, QueueContext, QueueItem, QueueView, RepeatMode, Step};
