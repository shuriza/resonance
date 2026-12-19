//! Protokol WebSocket `/v1/ws/sync` untuk melihat dan melanjutkan pemutaran dari perangkat lain.
//!
//! Server hanya meneruskan pesan antarperangkat milik pengguna yang sama dan menyimpan state
//! terakhir. Antrean lengkap hanya ikut dikirim saat revisinya berubah agar pesan tetap kecil.

use serde::{Deserialize, Serialize};

use crate::queue::{PlayQueue, QueueError, QueueItem};

pub const PROTOCOL_VERSION: u32 = 1;

/// Batas ukuran satu pesan. Antrean 20.000 lagu muat di bawah batas ini.
pub const MAX_MESSAGE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum Platform {
    Web,
    Windows,
    Macos,
    Linux,
    Android,
    Ios,
}

impl Platform {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Windows => "windows",
            Self::Macos => "macos",
            Self::Linux => "linux",
            Self::Android => "android",
            Self::Ios => "ios",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "web" => Self::Web,
            "windows" => Self::Windows,
            "macos" => Self::Macos,
            "linux" => Self::Linux,
            "android" => Self::Android,
            "ios" => Self::Ios,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct DeviceInfo {
    pub device_id: String,
    pub name: String,
    pub platform: Platform,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct PlaybackState {
    pub device_id: String,
    pub is_playing: bool,
    pub position_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub current: Option<QueueItem>,
    pub queue_revision: u64,
    /// Hanya disertakan bila antrean berubah sejak pesan sebelumnya dari perangkat ini.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub queue: Option<PlayQueue>,
    /// Waktu server (milidetik Unix) saat state diterima. Nilai dari klien diabaikan.
    #[serde(default)]
    pub updated_at_ms: u64,
}

impl PlaybackState {
    /// Perkiraan posisi putar pada `now_ms`, karena lagu terus berjalan setelah pesan terakhir.
    pub fn position_at(&self, now_ms: u64) -> u64 {
        let position = if self.is_playing {
            self.position_ms + now_ms.saturating_sub(self.updated_at_ms)
        } else {
            self.position_ms
        };
        match self.current.as_ref().and_then(|item| item.track.duration_ms) {
            Some(duration) => position.min(duration),
            None => position,
        }
    }

    /// Validasi state dari klien sebelum disimpan atau diteruskan.
    pub fn validate(&self) -> Result<(), QueueError> {
        match &self.queue {
            Some(queue) => queue.validate(),
            None => Ok(()),
        }
    }
}

/// Gabungkan state baru dengan state tersimpan: bila pesan baru tidak membawa antrean tetapi
/// revisinya sama dengan antrean tersimpan dari perangkat yang sama, antrean lama dipertahankan.
pub fn merge_state(previous: Option<&PlaybackState>, mut incoming: PlaybackState) -> PlaybackState {
    if incoming.queue.is_none()
        && let Some(prev) = previous
        && prev.device_id == incoming.device_id
        && prev.queue_revision == incoming.queue_revision
    {
        incoming.queue = prev.queue.clone();
    }
    incoming
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum RemoteCommand {
    Play,
    Pause,
    Next,
    Previous,
    Seek { position_ms: u64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum ClientMessage {
    Hello { device: DeviceInfo, protocol: u32 },
    State { state: Box<PlaybackState> },
    Command { target_device_id: String, command: RemoteCommand },
    Ping,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum ServerMessage {
    Welcome {
        devices: Vec<DeviceInfo>,
        #[cfg_attr(feature = "wasm", tsify(optional))]
        last_state: Option<Box<PlaybackState>>,
    },
    Devices {
        devices: Vec<DeviceInfo>,
    },
    State {
        state: Box<PlaybackState>,
    },
    Command {
        from_device_id: String,
        command: RemoteCommand,
    },
    Pong,
    Error {
        code: String,
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackRef;

    fn state(device: &str, revision: u64, queue: Option<PlayQueue>) -> PlaybackState {
        PlaybackState {
            device_id: device.into(),
            is_playing: true,
            position_ms: 10_000,
            current: None,
            queue_revision: revision,
            queue,
            updated_at_ms: 1_000,
        }
    }

    #[test]
    fn messages_use_tagged_camel_case_json() {
        let msg =
            ClientMessage::Command { target_device_id: "hp".into(), command: RemoteCommand::Seek { position_ms: 42 } };
        let json = serde_json::to_string(&msg).unwrap();
        assert_eq!(json, r#"{"type":"command","targetDeviceId":"hp","command":{"type":"seek","positionMs":42}}"#);
        let back: ClientMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(back, msg);

        let hello: ClientMessage = serde_json::from_str(
            r#"{"type":"hello","protocol":1,"device":{"deviceId":"d1","name":"Laptop","platform":"windows"}}"#,
        )
        .unwrap();
        assert!(matches!(hello, ClientMessage::Hello { protocol: 1, .. }));
    }

    #[test]
    fn position_extrapolates_only_while_playing() {
        let mut s = state("a", 1, None);
        assert_eq!(s.position_at(3_000), 12_000);
        s.is_playing = false;
        assert_eq!(s.position_at(3_000), 10_000);
    }

    #[test]
    fn position_is_clamped_to_duration() {
        let mut s = state("a", 1, None);
        let mut track = TrackRef::remote("t", "Lagu", "Artis");
        track.duration_ms = Some(11_000);
        s.current = Some(QueueItem { uid: "a-1".into(), track, origin: Default::default() });
        assert_eq!(s.position_at(60_000), 11_000);
    }

    #[test]
    fn merge_keeps_queue_when_revision_matches() {
        let mut queue = PlayQueue::new("a", 1);
        queue.replace(vec![TrackRef::remote("t", "Lagu", "Artis")], 0, None);
        let prev = state("a", queue.revision(), Some(queue.clone()));

        let merged = merge_state(Some(&prev), state("a", queue.revision(), None));
        assert_eq!(merged.queue, Some(queue.clone()));

        let changed = merge_state(Some(&prev), state("a", queue.revision() + 1, None));
        assert!(changed.queue.is_none(), "revisi berbeda: antrean lama sudah basi");

        let other_device = merge_state(Some(&prev), state("b", queue.revision(), None));
        assert!(other_device.queue.is_none());
    }

    #[test]
    fn platform_round_trips() {
        for p in [Platform::Web, Platform::Windows, Platform::Macos, Platform::Linux, Platform::Android, Platform::Ios]
        {
            assert_eq!(Platform::parse(p.as_str()), Some(p));
        }
    }
}
