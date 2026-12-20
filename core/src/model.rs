use serde::{Deserialize, Serialize};

/// Asal audio sebuah lagu.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum TrackSource {
    /// Lagu katalog yang di-stream dari server.
    Remote { track_id: String },
    /// File di perangkat pengguna. Tidak pernah diunggah ke server.
    Local { path: String },
    /// Lagu YouTube Music, dibunyikan pemutar tersemat YouTube di sisi UI.
    Youtube { video_id: String },
    /// Audio publik Audius, diputar lewat elemen audio browser.
    Audius { track_id: String },
}

/// Satu artis pada sebuah lagu. `id` membuka halaman artisnya bila diketahui.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct ArtistLink {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub id: Option<String>,
}

/// Lagu yang bisa dimasukkan ke antrean, lengkap dengan metadata untuk tampilan dan kontrol media OS.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct TrackRef {
    pub source: TrackSource,
    pub title: String,
    pub artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub artwork_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub explicit: bool,
    /// Artis di `artist` satu per satu, supaya setiap nama bisa dibuka. Kosong untuk file lokal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub artists: Vec<ArtistLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub album_id: Option<String>,
    /// Video musik atau unggahan biasa, bukan rekaman audio. Gambarnya 16:9, bukan persegi.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub video: bool,
}

impl TrackRef {
    pub fn new(source: TrackSource, title: impl Into<String>, artist: impl Into<String>) -> Self {
        Self {
            source,
            title: title.into(),
            artist: artist.into(),
            album: None,
            artwork_url: None,
            duration_ms: None,
            explicit: false,
            artists: Vec::new(),
            album_id: None,
            video: false,
        }
    }

    pub fn remote(track_id: impl Into<String>, title: impl Into<String>, artist: impl Into<String>) -> Self {
        Self::new(TrackSource::Remote { track_id: track_id.into() }, title, artist)
    }

    pub fn local(path: impl Into<String>, title: impl Into<String>, artist: impl Into<String>) -> Self {
        Self::new(TrackSource::Local { path: path.into() }, title, artist)
    }

    pub fn youtube(video_id: impl Into<String>, title: impl Into<String>, artist: impl Into<String>) -> Self {
        Self::new(TrackSource::Youtube { video_id: video_id.into() }, title, artist)
    }
}

/// Format file audio lokal yang dikenali pemindai dan pemutar desktop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum AudioFormat {
    Mp3,
    Flac,
    Aac,
    Vorbis,
    Opus,
    Wav,
    #[default]
    Unknown,
}

impl AudioFormat {
    /// Menebak format dari ekstensi file (tanpa titik, huruf besar/kecil bebas).
    pub fn from_extension(ext: &str) -> Self {
        match ext.to_ascii_lowercase().as_str() {
            "mp3" => Self::Mp3,
            "flac" => Self::Flac,
            "m4a" | "aac" | "mp4" => Self::Aac,
            "ogg" | "oga" => Self::Vorbis,
            "opus" => Self::Opus,
            "wav" => Self::Wav,
            _ => Self::Unknown,
        }
    }

    pub fn is_lossless(self) -> bool {
        matches!(self, Self::Flac | Self::Wav)
    }
}

/// Kualitas streaming. `Auto` menyerahkan pemilihan bitrate ke pemutar HLS sesuai kondisi jaringan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum Quality {
    #[default]
    Auto,
    /// Mode hemat data: Opus 64 kbps.
    Low,
    /// AAC 128 kbps.
    Normal,
    /// AAC 256 kbps.
    High,
}

impl Quality {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "low" => Some(Self::Low),
            "normal" => Some(Self::Normal),
            "high" => Some(Self::High),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_source_uses_camel_case_tags() {
        let remote = TrackSource::Remote { track_id: "abc".into() };
        assert_eq!(serde_json::to_string(&remote).unwrap(), r#"{"kind":"remote","trackId":"abc"}"#);
        let local: TrackSource = serde_json::from_str(r#"{"kind":"local","path":"C:\\Musik\\a.flac"}"#).unwrap();
        assert_eq!(local, TrackSource::Local { path: "C:\\Musik\\a.flac".into() });
        let youtube = TrackSource::Youtube { video_id: "5F28ye50-Kc".into() };
        assert_eq!(serde_json::to_string(&youtube).unwrap(), r#"{"kind":"youtube","videoId":"5F28ye50-Kc"}"#);
        let audius = TrackSource::Audius { track_id: "aBRzExr".into() };
        let json = serde_json::to_string(&audius).unwrap();
        assert_eq!(json, r#"{"kind":"audius","trackId":"aBRzExr"}"#);
        assert_eq!(serde_json::from_str::<TrackSource>(&json).unwrap(), audius);
    }

    #[test]
    fn track_ref_omits_empty_optionals() {
        let json = serde_json::to_value(TrackRef::remote("1", "Lagu", "Artis")).unwrap();
        for optional in ["album", "albumId", "artists", "video"] {
            assert!(json.get(optional).is_none(), "{optional}");
        }
        assert_eq!(json["explicit"], false);
        let back: TrackRef = serde_json::from_value(json).unwrap();
        assert_eq!(back.title, "Lagu");
    }

    #[test]
    fn audio_format_from_extension() {
        assert_eq!(AudioFormat::from_extension("FLAC"), AudioFormat::Flac);
        assert_eq!(AudioFormat::from_extension("m4a"), AudioFormat::Aac);
        assert_eq!(AudioFormat::from_extension("opus"), AudioFormat::Opus);
        assert_eq!(AudioFormat::from_extension("txt"), AudioFormat::Unknown);
        assert!(AudioFormat::Flac.is_lossless());
        assert!(!AudioFormat::Mp3.is_lossless());
    }

    #[test]
    fn quality_round_trips() {
        for q in [Quality::Auto, Quality::Low, Quality::Normal, Quality::High] {
            assert_eq!(Quality::parse(q.as_str()), Some(q));
        }
        assert_eq!(Quality::parse("lossless"), None);
    }
}
