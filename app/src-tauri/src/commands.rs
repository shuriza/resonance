//! Perintah pemutar yang dipanggil UI lewat `invoke`.

use std::sync::Arc;

use nada_core::{PlayQueue, QueueView, RepeatMode, TrackRef};
use tauri::{AppHandle, Manager, State};

use crate::api::Api;
use crate::player::{PlayerService, PlayerSnapshot};

type Player<'a> = State<'a, Arc<PlayerService>>;

#[tauri::command]
pub async fn player_snapshot(player: Player<'_>) -> Result<PlayerSnapshot, String> {
    Ok(player.snapshot().await)
}

#[tauri::command]
pub async fn player_queue(player: Player<'_>) -> Result<QueueView, String> {
    Ok(player.queue_view().await)
}

#[tauri::command]
pub async fn player_queue_snapshot(player: Player<'_>) -> Result<PlayQueue, String> {
    Ok(player.queue_snapshot().await)
}

/// Kualitas streaming pilihan pengguna: `auto`, `low`, `normal`, atau `high`.
#[tauri::command]
pub fn player_set_quality(api: State<'_, Arc<Api>>, quality: String) {
    api.set_quality(quality);
}

/// Bilah judul (desktop) dan bilah sistem (ponsel) mengikuti tema yang dipilih di aplikasi.
#[tauri::command]
pub async fn set_dark_mode(app: AppHandle, dark: bool) {
    #[cfg(desktop)]
    if let Some(window) = app.get_webview_window("main") {
        let theme = if dark { tauri::Theme::Dark } else { tauri::Theme::Light };
        let _ = window.set_theme(Some(theme));
    }
    #[cfg(mobile)]
    {
        // Plugin menjawab dari thread utama, jadi tidak boleh ditunggu di thread async.
        let _ = tauri::async_runtime::spawn_blocking(move || {
            app.state::<tauri_plugin_nada_media::Media<tauri::Wry>>().set_dark_bars(dark);
        })
        .await;
    }
}

/// UI memberi tahu saat ia tertidur atau terlihat lagi (aplikasi ponsel di latar belakang).
#[tauri::command]
pub async fn player_set_visible(player: Player<'_>, visible: bool) -> Result<(), String> {
    player.set_ui_visible(visible).await;
    Ok(())
}

#[tauri::command]
pub async fn player_set_queue(
    player: Player<'_>,
    tracks: Vec<TrackRef>,
    start: usize,
    autoplay: bool,
) -> Result<(), String> {
    player.inner().set_queue(tracks, start, autoplay).await;
    Ok(())
}

#[tauri::command]
pub async fn player_play_next(player: Player<'_>, tracks: Vec<TrackRef>) -> Result<(), String> {
    player.inner().play_next(tracks).await;
    Ok(())
}

#[tauri::command]
pub async fn player_append(player: Player<'_>, tracks: Vec<TrackRef>) -> Result<(), String> {
    player.inner().append(tracks).await;
    Ok(())
}

#[tauri::command]
pub async fn player_remove(player: Player<'_>, uid: String) -> Result<(), String> {
    player.inner().remove(uid).await;
    Ok(())
}

#[tauri::command]
pub async fn player_move(player: Player<'_>, from: usize, to: usize) -> Result<(), String> {
    player.inner().move_item(from, to).await;
    Ok(())
}

#[tauri::command]
pub async fn player_clear_upcoming(player: Player<'_>) -> Result<(), String> {
    player.inner().clear_upcoming().await;
    Ok(())
}

#[tauri::command]
pub async fn player_jump(player: Player<'_>, uid: String) -> Result<(), String> {
    player.inner().jump(uid).await;
    Ok(())
}

#[tauri::command]
pub async fn player_play(player: Player<'_>) -> Result<(), String> {
    player.inner().play().await;
    Ok(())
}

#[tauri::command]
pub async fn player_pause(player: Player<'_>) -> Result<(), String> {
    player.inner().pause().await;
    Ok(())
}

#[tauri::command]
pub async fn player_toggle(player: Player<'_>) -> Result<(), String> {
    player.inner().toggle().await;
    Ok(())
}

#[tauri::command]
pub async fn player_next(player: Player<'_>) -> Result<(), String> {
    player.inner().next().await;
    Ok(())
}

#[tauri::command]
pub async fn player_previous(player: Player<'_>) -> Result<(), String> {
    player.inner().previous().await;
    Ok(())
}

#[tauri::command]
pub async fn player_seek(player: Player<'_>, position_ms: u64) -> Result<(), String> {
    player.inner().seek(position_ms).await;
    Ok(())
}

#[tauri::command]
pub async fn player_set_volume(player: Player<'_>, volume: f32) -> Result<(), String> {
    player.inner().set_volume(volume).await;
    Ok(())
}

#[tauri::command]
pub async fn player_set_shuffle(player: Player<'_>, on: bool) -> Result<(), String> {
    player.inner().set_shuffle(on).await;
    Ok(())
}

#[tauri::command]
pub async fn player_set_repeat(player: Player<'_>, mode: RepeatMode) -> Result<(), String> {
    player.inner().set_repeat(mode).await;
    Ok(())
}
