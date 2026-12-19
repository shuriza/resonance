//! Klien API Nada di sisi Rust: alamat stream, catatan pemutaran, dan token masuk. Di aplikasi Tauri
//! hanya modul ini yang memperbarui token, karena WebView berhenti bekerja saat aplikasi ponsel ada
//! di latar belakang sementara musik masih berjalan.

use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{Method, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::State;

/// Token diperbarui sebelum benar-benar kedaluwarsa.
const REFRESH_EARLY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub base_url: String,
    pub access_token: String,
    pub refresh_token: String,
    /// Milidetik Unix saat access token kedaluwarsa.
    pub expires_at: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    SignedOut,
    Network,
    /// Ditolak server dengan status HTTP ini.
    Rejected(u16),
}

impl Failure {
    /// Kode galat yang diterjemahkan UI.
    pub fn code(&self) -> &'static str {
        match self {
            Self::SignedOut => "signin_required",
            Self::Network => "network",
            Self::Rejected(_) => "stream_unavailable",
        }
    }
}

type Listener = Box<dyn Fn(Option<&Session>) + Send + Sync>;

pub struct Api {
    http: reqwest::Client,
    /// Dikunci selama pembaruan berlangsung, sehingga permintaan lain menunggu token barunya.
    session: tokio::sync::Mutex<Option<Session>>,
    quality: RwLock<String>,
    /// Dipanggil saat token diperbarui atau ditolak dari sini, bukan saat UI yang mengubahnya.
    on_change: Listener,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl Api {
    pub fn new(session: Option<Session>, on_change: impl Fn(Option<&Session>) + Send + Sync + 'static) -> Self {
        Self {
            http: reqwest::Client::builder().timeout(Duration::from_secs(20)).build().unwrap_or_default(),
            session: tokio::sync::Mutex::new(session),
            quality: RwLock::new("auto".into()),
            on_change: Box::new(on_change),
        }
    }

    pub async fn session(&self) -> Option<Session> {
        self.session.lock().await.clone()
    }

    pub async fn set_session(&self, session: Option<Session>) {
        *self.session.lock().await = session;
    }

    pub fn set_quality(&self, quality: String) {
        if let Ok(mut slot) = self.quality.write() {
            *slot = quality;
        }
    }

    /// Perbarui token. `stale` adalah access token yang dianggap basi oleh pemanggil; bila sementara
    /// itu sudah diganti, sesi yang baru langsung dikembalikan.
    pub async fn refresh(&self, stale: &str) -> Result<Session, Failure> {
        let mut slot = self.session.lock().await;
        let current = slot.clone().ok_or(Failure::SignedOut)?;
        if current.access_token != stale {
            return Ok(current);
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Tokens {
            access_token: String,
            refresh_token: String,
            expires_in: u64,
        }
        let response = self
            .http
            .post(format!("{}/v1/auth/refresh", current.base_url))
            .json(&json!({ "refreshToken": current.refresh_token }))
            .send()
            .await
            .map_err(|_| Failure::Network)?;
        match response.status() {
            StatusCode::UNAUTHORIZED => {
                *slot = None;
                (self.on_change)(None);
                Err(Failure::SignedOut)
            }
            status if !status.is_success() => Err(Failure::Network),
            _ => {
                let tokens: Tokens = response.json().await.map_err(|_| Failure::Network)?;
                let session = Session {
                    base_url: current.base_url,
                    access_token: tokens.access_token,
                    refresh_token: tokens.refresh_token,
                    expires_at: now_ms() + tokens.expires_in * 1000,
                };
                *slot = Some(session.clone());
                (self.on_change)(Some(&session));
                Ok(session)
            }
        }
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Response, Failure> {
        let mut session = self.session().await.ok_or(Failure::SignedOut)?;
        let mut refreshed = false;
        if session.expires_at < now_ms() + REFRESH_EARLY.as_millis() as u64 {
            session = self.refresh(&session.access_token).await?;
            refreshed = true;
        }
        loop {
            let mut request = self
                .http
                .request(method.clone(), format!("{}{path}", session.base_url))
                .query(query)
                .bearer_auth(&session.access_token);
            if let Some(body) = body {
                request = request.json(body);
            }
            let response = request.send().await.map_err(|_| Failure::Network)?;
            match response.status() {
                StatusCode::UNAUTHORIZED if !refreshed => {
                    session = self.refresh(&session.access_token).await?;
                    refreshed = true;
                }
                StatusCode::UNAUTHORIZED => return Err(Failure::SignedOut),
                status if status.is_success() => return Ok(response),
                status => return Err(Failure::Rejected(status.as_u16())),
            }
        }
    }

    /// URL audio bertanda tangan. `format` adalah `file` (dekoder desktop) atau `hls` (ponsel).
    pub async fn stream_url(&self, track_id: &str, format: &str) -> Result<String, Failure> {
        #[derive(Deserialize)]
        struct Stream {
            url: String,
        }
        let quality = self.quality.read().map(|q| q.clone()).unwrap_or_default();
        let query = [("format", format), ("quality", quality.as_str())];
        let response = self.send(Method::GET, &format!("/v1/tracks/{track_id}/stream"), &query, None).await?;
        response.json::<Stream>().await.map(|s| s.url).map_err(|_| Failure::Network)
    }

    /// Catat pemutaran untuk statistik musisi. Dicoba beberapa kali karena jaringan seluler sering
    /// terputus sebentar.
    pub async fn record_play(&self, track_id: &str, played_ms: u64) {
        let body = json!({ "playedMs": played_ms, "platform": std::env::consts::OS });
        for delay in [0, 5, 30] {
            tokio::time::sleep(Duration::from_secs(delay)).await;
            match self.send(Method::POST, &format!("/v1/tracks/{track_id}/plays"), &[], Some(&body)).await {
                Err(Failure::Network) => {}
                Err(err) => {
                    log::warn!("pemutaran {track_id} tidak tercatat: {err:?}");
                    return;
                }
                Ok(_) => return,
            }
        }
    }
}

/// Simpan sesi yang dibuat UI (masuk, daftar, keluar).
#[tauri::command]
pub async fn session_set(
    api: State<'_, Arc<Api>>,
    store: State<'_, crate::SharedStore>,
    session: Option<Session>,
) -> Result<(), String> {
    persist(&store, session.as_ref());
    api.set_session(session).await;
    Ok(())
}

/// Sesi terakhir yang diketahui Rust. Bisa lebih baru dari milik UI bila token diperbarui saat
/// aplikasi ada di latar belakang.
#[tauri::command]
pub async fn session_restore(api: State<'_, Arc<Api>>) -> Result<Option<Session>, String> {
    Ok(api.session().await)
}

#[tauri::command]
pub async fn session_refresh(api: State<'_, Arc<Api>>, stale: String) -> Result<Session, String> {
    api.refresh(&stale).await.map_err(|err| err.code().to_string())
}

const SETTING: &str = "session";

pub fn persist(store: &crate::SharedStore, session: Option<&Session>) {
    let value = session.and_then(|s| serde_json::to_string(s).ok()).unwrap_or_default();
    if let Ok(store) = store.lock()
        && let Err(err) = store.set_setting(SETTING, &value)
    {
        log::warn!("sesi tidak tersimpan: {err}");
    }
}

pub fn restore(store: &crate::SharedStore) -> Option<Session> {
    let raw = store.lock().ok()?.setting(SETTING).ok().flatten()?;
    serde_json::from_str(&raw).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::State as AxumState;
    use axum::http::{HeaderMap, StatusCode as Code};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use std::sync::Mutex;

    #[derive(Clone, Default)]
    struct Server {
        refreshes: Arc<Mutex<Vec<String>>>,
        plays: Arc<Mutex<Vec<Value>>>,
        reject_refresh: Arc<Mutex<bool>>,
    }

    /// Server tiruan: hanya menerima access token `baru-N` dari pembaruan ke-N terakhir.
    async fn serve(server: Server) -> String {
        fn authorized(server: &Server, headers: &HeaderMap) -> bool {
            let expected = format!("Bearer baru-{}", server.refreshes.lock().unwrap().len());
            headers.get("authorization").and_then(|v| v.to_str().ok()) == Some(expected.as_str())
        }
        let router = Router::new()
            .route(
                "/v1/auth/refresh",
                post(|AxumState(s): AxumState<Server>, Json(body): Json<Value>| async move {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    if *s.reject_refresh.lock().unwrap() {
                        return (Code::UNAUTHORIZED, Json(json!({})));
                    }
                    let mut refreshes = s.refreshes.lock().unwrap();
                    refreshes.push(body["refreshToken"].as_str().unwrap().to_string());
                    let n = refreshes.len();
                    (
                        Code::OK,
                        Json(json!({ "accessToken": format!("baru-{n}"), "refreshToken": format!("segar-{n}"), "expiresIn": 900 })),
                    )
                }),
            )
            .route(
                "/v1/tracks/{id}/stream",
                get(|AxumState(s): AxumState<Server>, headers: HeaderMap| async move {
                    if authorized(&s, &headers) {
                        (Code::OK, Json(json!({ "url": "https://cdn/lagu.mp4" })))
                    } else {
                        (Code::UNAUTHORIZED, Json(json!({})))
                    }
                }),
            )
            .route(
                "/v1/tracks/{id}/plays",
                post(|AxumState(s): AxumState<Server>, headers: HeaderMap, Json(body): Json<Value>| async move {
                    if !authorized(&s, &headers) {
                        return Code::UNAUTHORIZED;
                    }
                    s.plays.lock().unwrap().push(body);
                    Code::NO_CONTENT
                }),
            )
            .with_state(server);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        url
    }

    fn session(base_url: String, expires_at: u64) -> Session {
        Session { base_url, access_token: "lama".into(), refresh_token: "segar-0".into(), expires_at }
    }

    #[tokio::test]
    async fn concurrent_requests_share_one_refresh() {
        let server = Server::default();
        let changes = Arc::new(Mutex::new(Vec::new()));
        let seen = changes.clone();
        let url = serve(server.clone()).await;
        let api = Api::new(Some(session(url, now_ms() + 600_000)), move |s| {
            seen.lock().unwrap().push(s.map(|s| s.access_token.clone()));
        });
        // Token ditolak server (401) untuk kedua permintaan sekaligus.
        let (a, b) = tokio::join!(api.stream_url("x", "hls"), api.stream_url("y", "hls"));
        assert_eq!((a.unwrap().as_str(), b.unwrap().as_str()), ("https://cdn/lagu.mp4", "https://cdn/lagu.mp4"));
        assert_eq!(*server.refreshes.lock().unwrap(), ["segar-0"], "refresh token hanya dipakai sekali");
        assert_eq!(*changes.lock().unwrap(), [Some("baru-1".to_string())]);
        assert_eq!(api.refresh("lama").await.unwrap().access_token, "baru-1", "token basi tidak memicu pembaruan lagi");
    }

    #[tokio::test]
    async fn expired_tokens_are_refreshed_before_recording_a_play() {
        let server = Server::default();
        let api = Api::new(Some(session(serve(server.clone()).await, 0)), |_| {});
        api.record_play("x", 31_000).await;
        assert_eq!(server.plays.lock().unwrap()[0]["playedMs"], 31_000);
        assert_eq!(server.plays.lock().unwrap()[0]["platform"], std::env::consts::OS);
    }

    #[tokio::test]
    async fn rejected_refresh_signs_out_and_network_errors_do_not() {
        let server = Server::default();
        *server.reject_refresh.lock().unwrap() = true;
        let api = Api::new(Some(session(serve(server).await, 0)), |_| {});
        assert_eq!(api.stream_url("x", "hls").await, Err(Failure::SignedOut));
        assert_eq!(api.session().await, None);

        let offline = Api::new(Some(session("http://127.0.0.1:1".into(), 0)), |_| {});
        assert_eq!(offline.stream_url("x", "hls").await, Err(Failure::Network));
        assert!(offline.session().await.is_some(), "jaringan putus tidak mengeluarkan pengguna");
    }
}
