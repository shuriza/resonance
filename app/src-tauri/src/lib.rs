mod api;
mod commands;
mod library;
mod oauth;
mod player;

use std::sync::{Arc, Mutex};

use nada_core::store::LocalStore;
use tauri::{Emitter, Manager, RunEvent};

use crate::api::Api;
use crate::library::Library;
use crate::player::PlayerService;

/// Basis data lokal yang dipakai bersama library, pemutar, dan sesi masuk.
pub type SharedStore = Arc<Mutex<LocalStore>>;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_nada_media::init()).plugin(tauri_plugin_deep_link::init());
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(if cfg!(debug_assertions) { log::LevelFilter::Debug } else { log::LevelFilter::Info })
                .build(),
        )
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let cache_dir = app.path().app_cache_dir()?;
            let store: SharedStore = Arc::new(Mutex::new(LocalStore::open(&data_dir.join("nada.db"))?));
            app.manage(Arc::new(Library::new(store.clone(), cache_dir.join("artwork"))));

            app.manage(oauth::PendingSignIn::default());

            let (handle, session_store) = (app.handle().clone(), store.clone());
            let api = Arc::new(Api::new(api::restore(&store), move |session| {
                api::persist(&session_store, session);
                let _ = handle.emit("session://changed", session);
            }));
            app.manage(api.clone());
            app.manage(store.clone());

            let player = PlayerService::new(app.handle().clone(), store, api);
            player.spawn_ticker();
            app.manage(player);

            #[cfg(desktop)]
            if let Some(window) = app.get_webview_window("main") {
                player::media_controls::init(app.handle(), &window);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::player_snapshot,
            commands::player_queue,
            commands::player_queue_snapshot,
            commands::player_set_quality,
            commands::player_set_visible,
            commands::set_dark_mode,
            commands::player_set_queue,
            commands::player_play_next,
            commands::player_append,
            commands::player_remove,
            commands::player_move,
            commands::player_clear_upcoming,
            commands::player_jump,
            commands::player_play,
            commands::player_pause,
            commands::player_toggle,
            commands::player_next,
            commands::player_previous,
            commands::player_seek,
            commands::player_set_volume,
            commands::player_set_shuffle,
            commands::player_set_repeat,
            api::session_set,
            api::session_restore,
            api::session_refresh,
            oauth::oauth_sign_in,
            library::library_folders,
            library::library_add_folder,
            library::library_remove_folder,
            library::library_scan,
            library::library_tracks,
            library::library_albums,
            library::library_search,
            library::library_lyrics,
        ])
        .build(tauri::generate_context!())
        .expect("aplikasi Tauri gagal dibangun");

    app.run(|handle, event| {
        if let RunEvent::Exit = event
            && let Some(player) = handle.try_state::<Arc<PlayerService>>()
        {
            tauri::async_runtime::block_on(player.flush());
        }
    });
}
