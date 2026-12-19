//! Permintaan ke katalog. Server memetakan setiap alamat `/v1/yt/...` ke satu `Op`; aplikasi Tauri
//! mengirimkannya langsung dari UI.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::Error;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Language {
    #[default]
    Id,
    En,
}

impl Language {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::En => "en",
        }
    }
}

/// Bahasa teks dan negara yang menentukan isi rak serta lagu yang tersedia.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Locale {
    #[serde(default)]
    pub language: Language,
    /// Kode negara dua huruf, misalnya `ID`.
    pub country: String,
}

impl Default for Locale {
    fn default() -> Self {
        Self { language: Language::Id, country: "ID".into() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = YtFilter))]
pub enum Filter {
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

impl Filter {
    /// Kode saringan yang dikirim situs YouTube Music untuk tombol yang sama.
    pub(crate) fn params(self) -> &'static str {
        match self {
            Self::Songs => "EgWKAQIIAWoKEAkQBRAKEAMQBA==",
            Self::Videos => "EgWKAQIQAWoKEAkQBRAKEAMQBA==",
            Self::Albums => "EgWKAQIYAWoKEAkQBRAKEAMQBA==",
            Self::Artists => "EgWKAQIgAWoKEAkQBRAKEAMQBA==",
            Self::Playlists => "Eg-KAQwIABAAGAAgACgBMABqChAEEAMQCRAFEAo%3D",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Op {
    /// `params` berasal dari `HomePage::chips`.
    Home {
        params: Option<String>,
        next: Option<String>,
    },
    Search {
        query: String,
        filter: Option<Filter>,
        next: Option<String>,
    },
    Suggest {
        query: String,
    },
    Album {
        id: String,
    },
    Playlist {
        id: String,
    },
    PlaylistMore {
        next: String,
    },
    Artist {
        id: String,
    },
    /// Halaman "lihat semua" dari `Shelf::more`.
    Browse {
        id: String,
        params: Option<String>,
    },
    Genres,
    Charts,
    /// `id` adalah ID video, atau ID playlist untuk lagu yang mirip dengan isinya.
    Radio {
        id: String,
        next: Option<String>,
    },
    Related {
        id: String,
    },
    /// Keterangan beberapa lagu sekaligus, maksimal 50.
    Tracks {
        ids: Vec<String>,
    },
    /// Cari tujuan tautan YouTube yang tidak memuat ID, misalnya `/@nama`.
    Resolve {
        url: String,
    },
}

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;

impl Op {
    /// Berapa lama jawabannya boleh dipakai ulang.
    pub fn ttl(&self) -> Duration {
        Duration::from_secs(match self {
            // Pemilik playlist bisa baru saja mengubah isinya sebelum mengimpor.
            Self::Playlist { .. } | Self::PlaylistMore { .. } => 5 * MINUTE,
            Self::Search { .. } | Self::Radio { .. } => 10 * MINUTE,
            Self::Home { .. } => 30 * MINUTE,
            Self::Suggest { .. } | Self::Artist { .. } | Self::Browse { .. } | Self::Charts | Self::Related { .. } => {
                HOUR
            }
            Self::Album { .. } => 6 * HOUR,
            Self::Genres | Self::Tracks { .. } | Self::Resolve { .. } => 24 * HOUR,
        })
    }

    /// Tolak masukan yang tidak mungkin sah sebelum diteruskan ke YouTube.
    pub(crate) fn validate(&self) -> Result<(), Error> {
        let ok = match self {
            Self::Home { params, next } => params.as_deref().is_none_or(token) && next.as_deref().is_none_or(token),
            Self::Search { query, next, .. } => phrase(query) && next.as_deref().is_none_or(token),
            Self::Suggest { query } => phrase(query),
            Self::Album { id } => id.starts_with("MPREb_") && identifier(id),
            Self::Playlist { id } => identifier(id),
            Self::PlaylistMore { next } => token(next),
            Self::Artist { id } => id.starts_with("UC") && identifier(id),
            Self::Browse { id, params } => {
                const PAGES: [&str; 5] =
                    ["UC", "MPAD", "FEmusic_new_releases", "FEmusic_moods_and_genres_category", "FEmusic_explore"];
                PAGES.iter().any(|page| id.starts_with(page)) && identifier(id) && params.as_deref().is_none_or(token)
            }
            Self::Genres | Self::Charts => true,
            Self::Radio { id, next } => identifier(id) && next.as_deref().is_none_or(token),
            Self::Related { id } => identifier(id),
            Self::Tracks { ids } => (1..=50).contains(&ids.len()) && ids.iter().all(|id| video_id(id)),
            Self::Resolve { url } => {
                const SITES: [&str; 3] =
                    ["https://music.youtube.com/", "https://www.youtube.com/", "https://youtube.com/"];
                url.len() <= 300 && SITES.iter().any(|site| url.starts_with(site))
            }
        };
        if ok { Ok(()) } else { Err(Error::Invalid) }
    }
}

impl Locale {
    pub(crate) fn validate(&self) -> Result<(), Error> {
        let ok = self.country.len() == 2 && self.country.bytes().all(|b| b.is_ascii_uppercase());
        if ok { Ok(()) } else { Err(Error::Invalid) }
    }
}

pub(crate) fn video_id(id: &str) -> bool {
    id.len() == 11 && identifier(id)
}

fn identifier(id: &str) -> bool {
    (2..=100).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Kode buram dari YouTube: base64 yang sebagian sudah di-escape untuk URL, dan `~` sebagai pemisah.
fn token(text: &str) -> bool {
    (1..=8_000).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-=%~+/.".contains(&b))
}

fn phrase(query: &str) -> bool {
    !query.trim().is_empty() && query.chars().count() <= 200 && !query.chars().any(char::is_control)
}
