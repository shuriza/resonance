//! Kontrol media sistem operasi: tombol media keyboard, panel media Windows (SMTC), MPRIS di Linux,
//! dan Now Playing di macOS. `MediaControls` tidak boleh berpindah thread, jadi disimpan di thread
//! utama dan diperbarui lewat `run_on_main_thread`.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
use tauri::{AppHandle, Manager, WebviewWindow};

use super::PlayerService;

thread_local! {
    static CONTROLS: RefCell<Option<MediaControls>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug, Default)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub duration: Option<Duration>,
}

#[derive(Clone, Copy, Debug)]
pub enum Playback {
    Stopped,
    Paused(Duration),
    Playing(Duration),
}

/// Dipanggil sekali dari `setup` (thread utama).
pub fn init(app: &AppHandle, window: &WebviewWindow) {
    #[cfg(windows)]
    let hwnd = window.hwnd().ok().map(|h| h.0);
    #[cfg(not(windows))]
    let hwnd = {
        let _ = window;
        None
    };
    let config = PlatformConfig { display_name: "Nada", dbus_name: "id.nada.player", hwnd };
    let mut controls = match MediaControls::new(config) {
        Ok(c) => c,
        Err(err) => {
            log::warn!("kontrol media OS tidak tersedia: {err:?}");
            return;
        }
    };
    let handle = app.clone();
    let attached = controls.attach(move |event: MediaControlEvent| {
        let handle = handle.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(service) = handle.try_state::<Arc<PlayerService>>() {
                service.handle_media_event(event).await;
            }
        });
    });
    if let Err(err) = attached {
        log::warn!("kontrol media OS gagal dipasang: {err:?}");
        return;
    }
    CONTROLS.with(|slot| *slot.borrow_mut() = Some(controls));
}

pub fn update(app: &AppHandle, now: Option<NowPlaying>, playback: Playback) {
    let _ = app.run_on_main_thread(move || {
        CONTROLS.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some(controls) = slot.as_mut() else { return };
            if let Some(now) = &now {
                let _ = controls.set_metadata(MediaMetadata {
                    title: Some(&now.title),
                    artist: Some(&now.artist),
                    album: now.album.as_deref(),
                    cover_url: now.cover_url.as_deref(),
                    duration: now.duration,
                });
            }
            let state = match playback {
                Playback::Stopped => MediaPlayback::Stopped,
                Playback::Paused(p) => MediaPlayback::Paused { progress: Some(MediaPosition(p)) },
                Playback::Playing(p) => MediaPlayback::Playing { progress: Some(MediaPosition(p)) },
            };
            let _ = controls.set_playback(state);
        });
    });
}
