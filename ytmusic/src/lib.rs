//! Katalog YouTube Music tanpa akun: rak beranda, pencarian, album, artis, playlist, tangga lagu, dan
//! radio. Hanya keterangan lagu; audionya diputar pemutar tersemat YouTube di sisi UI.
//!
//! Memakai API internal situs YouTube Music yang tidak didokumentasikan, jadi sewaktu-waktu bisa
//! berubah atau ditolak. Lihat docs/youtube.md untuk batasan dan risikonya.

mod cache;
mod client;
mod model;
mod op;
mod parse;

pub use cache::Catalog;
pub use client::Client;
pub use model::*;
pub use op::{Filter, Language, Locale, Op};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("permintaan tidak sah")]
    Invalid,
    #[error("tidak ada di YouTube Music")]
    NotFound,
    #[error("daftar ini bersifat pribadi")]
    Private,
    #[error("YouTube Music menolak permintaan untuk sementara")]
    Busy,
    #[error("YouTube Music tidak bisa dihubungi: {0}")]
    Network(#[source] reqwest::Error),
    #[error("jawaban YouTube Music tidak dikenali")]
    Changed,
}

impl Error {
    /// Kode stabil yang diterjemahkan UI.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid => "invalid_input",
            Self::NotFound => "not_found",
            Self::Private => "private_playlist",
            Self::Busy => "catalog_busy",
            Self::Network(_) | Self::Changed => "catalog_unavailable",
        }
    }

    /// Mungkin berhasil bila dicoba lagi nanti.
    pub fn is_temporary(&self) -> bool {
        matches!(self, Self::Busy | Self::Network(_) | Self::Changed)
    }
}
