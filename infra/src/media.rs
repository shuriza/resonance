//! Tangga kualitas hasil transcoding. Dipakai worker untuk encoding dan server untuk memilih
//! varian yang dikirim ke klien.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rendition {
    /// Mode hemat data.
    Low,
    Normal,
    High,
}

impl Rendition {
    pub const ALL: [Rendition; 3] = [Rendition::Low, Rendition::Normal, Rendition::High];

    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.name() == value)
    }

    /// Codec untuk FFmpeg (`-c:a`).
    pub fn ffmpeg_codec(self) -> &'static str {
        match self {
            Self::Low => "libopus",
            Self::Normal | Self::High => "aac",
        }
    }

    /// Nama codec yang disimpan di `track_assets.codec`.
    pub fn codec(self) -> &'static str {
        match self {
            Self::Low => "opus",
            Self::Normal | Self::High => "aac",
        }
    }

    pub fn bitrate_kbps(self) -> u32 {
        match self {
            Self::Low => 64,
            Self::Normal => 128,
            Self::High => 256,
        }
    }

    /// Atribut `CODECS` di master playlist HLS.
    pub fn hls_codecs(self) -> &'static str {
        match self {
            Self::Low => "opus",
            Self::Normal | Self::High => "mp4a.40.2",
        }
    }

    /// Bisa didekode pemutar desktop (Symphonia). Opus butuh libopus, jadi desktop memakai AAC.
    pub fn decodable_on_desktop(self) -> bool {
        !matches!(self, Self::Low)
    }
}

/// Lokasi berkas hasil transcoding sebuah lagu di object storage.
pub struct TrackLayout {
    pub track_id: uuid::Uuid,
}

impl TrackLayout {
    pub fn new(track_id: uuid::Uuid) -> Self {
        Self { track_id }
    }

    pub fn prefix(&self) -> String {
        format!("tracks/{}/", self.track_id)
    }

    pub fn master_playlist(&self) -> String {
        format!("tracks/{}/hls/master.m3u8", self.track_id)
    }

    pub fn media_playlist(&self, rendition: Rendition) -> String {
        format!("tracks/{}/hls/{}.m3u8", self.track_id, rendition.name())
    }

    /// Satu berkas fMP4 per kualitas; playlist HLS merujuknya dengan byte range.
    pub fn media_file(&self, rendition: Rendition) -> String {
        format!("tracks/{}/hls/{}.mp4", self.track_id, rendition.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ladder_matches_prd() {
        assert_eq!(Rendition::Low.codec(), "opus");
        assert_eq!(Rendition::Low.bitrate_kbps(), 64);
        assert_eq!(Rendition::Normal.bitrate_kbps(), 128);
        assert_eq!(Rendition::High.bitrate_kbps(), 256);
        for r in Rendition::ALL {
            assert_eq!(Rendition::parse(r.name()), Some(r));
        }
        assert!(!Rendition::Low.decodable_on_desktop());
    }

    #[test]
    fn layout_keys() {
        let id = uuid::Uuid::nil();
        let layout = TrackLayout::new(id);
        assert_eq!(layout.media_file(Rendition::High), format!("tracks/{id}/hls/high.mp4"));
        assert!(layout.master_playlist().starts_with(&layout.prefix()));
    }
}
