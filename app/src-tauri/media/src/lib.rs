//! Jembatan ke pemutar native ponsel. WebView berhenti bekerja saat layar mati, jadi suara, kontrol
//! layar kunci, headset, dan Bluetooth dikerjakan Media3 (Android) dan AVPlayer (iOS) di proses yang
//! sama. Di desktop crate ini kosong.
#![cfg(mobile)]

use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{Manager, Runtime};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_nada_media);

/// Satu lagu. `token` dikembalikan di setiap laporan supaya pemanggil tahu lagu mana yang berbunyi.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub token: u64,
    /// URL master playlist HLS.
    pub url: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub artwork_url: Option<String>,
    pub duration_ms: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    /// Dikirim setiap keadaan berubah, dan sekali per detik selama memutar.
    #[serde(rename_all = "camelCase")]
    State {
        token: u64,
        playing: bool,
        buffering: bool,
        ended: bool,
        position_ms: u64,
        duration_ms: Option<u64>,
        /// `expired`, `network`, `unsupported_format`, atau `stream_unavailable`.
        error: Option<String>,
    },
    /// Tombol di layar kunci, notifikasi, headset, atau mobil. Putar, jeda, dan geser posisi sudah
    /// ditangani pemutar native; yang sampai ke sini hanya yang butuh antrean.
    Next,
    Previous,
}

pub struct Media<R: Runtime>(PluginHandle<R>);

impl<R: Runtime> Media<R> {
    fn run(&self, command: &str, payload: impl Serialize) {
        if let Err(err) = self.0.run_mobile_plugin::<serde_json::Value>(command, payload) {
            log::warn!("perintah pemutar `{command}` gagal: {err}");
        }
    }

    pub fn listen(&self, callback: impl Fn(Event) + Send + Sync + 'static) {
        let channel: Channel = Channel::new(move |body| {
            if let InvokeResponseBody::Json(json) = body {
                match serde_json::from_str(&json) {
                    Ok(event) => callback(event),
                    Err(err) => log::warn!("laporan pemutar tidak dikenali: {err}"),
                }
            }
            Ok(())
        });
        self.run("listen", serde_json::json!({ "channel": channel }));
    }

    pub fn load(&self, item: &Item, start_ms: u64, autoplay: bool) {
        self.run("load", serde_json::json!({ "item": item, "startMs": start_ms, "autoplay": autoplay }));
    }

    /// Lagu yang diputar otomatis setelah yang sekarang habis, juga saat aplikasi di latar belakang.
    pub fn set_next(&self, item: Option<&Item>) {
        self.run("setNext", serde_json::json!({ "item": item }));
    }

    pub fn skip_to_next(&self, autoplay: bool) {
        self.run("skipToNext", serde_json::json!({ "autoplay": autoplay }));
    }

    pub fn play(&self) {
        self.run("play", ());
    }

    pub fn pause(&self) {
        self.run("pause", ());
    }

    pub fn seek(&self, position_ms: u64) {
        self.run("seek", serde_json::json!({ "positionMs": position_ms }));
    }

    pub fn stop(&self) {
        self.run("stop", ());
    }

    /// Warna bilah status dan navigasi mengikuti tema aplikasi.
    pub fn set_dark_bars(&self, dark: bool) {
        self.run("setDarkBars", serde_json::json!({ "dark": dark }));
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("nada-media")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            let handle = api.register_android_plugin("id.nada.media", "MediaPlugin")?;
            #[cfg(target_os = "ios")]
            let handle = api.register_ios_plugin(init_plugin_nada_media)?;
            app.manage(Media(handle));
            Ok(())
        })
        .build()
}
