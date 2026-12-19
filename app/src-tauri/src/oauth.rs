//! Masuk lewat browser sistem. Google melarang halaman masuknya dibuka di WebView, jadi aplikasi
//! membuka browser pengguna dan menunggu server mengarahkan kembali: ke alamat loopback di desktop, ke
//! tautan aplikasi di ponsel. Kode yang diterima tidak berguna tanpa PKCE yang dipegang UI.

use std::sync::Mutex;
use std::time::Duration;

use reqwest::Url;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;

const TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Percobaan masuk yang sedang menunggu. Percobaan baru membatalkan yang lama.
#[derive(Default)]
pub struct PendingSignIn(Mutex<Option<oneshot::Sender<()>>>);

/// Buka `start` di browser sistem dan kembalikan query string (`code`, `state`, atau `error`) yang
/// diterima. Galat berupa kode yang diterjemahkan UI.
#[tauri::command]
pub async fn oauth_sign_in(
    app: AppHandle,
    pending: State<'_, PendingSignIn>,
    start: String,
    query: String,
    locale: String,
) -> Result<String, String> {
    let failed = |err: &dyn std::fmt::Display| {
        log::warn!("masuk lewat browser gagal: {err}");
        "oauth_failed".to_string()
    };
    let redirect = platform::Redirect::prepare(&app).await.map_err(|e| failed(&e))?;
    let url = sign_in_url(&start, &query, redirect.uri()).ok_or_else(|| failed(&"alamat masuk tidak dikenal"))?;

    let (cancel, cancelled) = oneshot::channel();
    if let Ok(mut slot) = pending.0.lock() {
        slot.replace(cancel);
    }
    app.opener().open_url(url.as_str(), None::<&str>).map_err(|e| failed(&e))?;

    let result = tokio::select! {
        result = redirect.wait(&locale) => result.map_err(|e| failed(&e)),
        _ = cancelled => Err("oauth_cancelled".into()),
        () = tokio::time::sleep(TIMEOUT) => Err("oauth_cancelled".into()),
    };
    if result.is_ok() {
        platform::show_window(&app);
    }
    result
}

/// Hanya halaman masuk milik server Nada yang boleh dibuka lewat perintah ini.
fn sign_in_url(start: &str, query: &str, redirect_uri: &str) -> Option<Url> {
    let mut url = Url::parse(start).ok()?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1"));
    let secure = url.scheme() == "https" || (url.scheme() == "http" && local);
    let known = ["google", "apple"].iter().any(|p| url.path().ends_with(&format!("/v1/auth/oauth/{p}/start")));
    if !secure || !known {
        return None;
    }
    url.set_query(Some(query));
    url.query_pairs_mut().append_pair("redirect_uri", redirect_uri);
    Some(url)
}

#[cfg(mobile)]
mod platform {
    use tauri::{AppHandle, EventId, Listener};
    use tauri_plugin_deep_link::DeepLinkExt;
    use tokio::sync::mpsc;

    /// Sama dengan `MOBILE_REDIRECT` di server dan skema di tauri.conf.json.
    const REDIRECT: &str = "id.nada.player://masuk";

    pub struct Redirect {
        app: AppHandle,
        listener: EventId,
        queries: mpsc::UnboundedReceiver<String>,
    }

    impl Redirect {
        pub async fn prepare(app: &AppHandle) -> std::io::Result<Self> {
            let (tx, queries) = mpsc::unbounded_channel();
            let listener = app.deep_link().on_open_url(move |event| {
                for url in event.urls() {
                    if url.as_str().starts_with(REDIRECT)
                        && let Some(query) = url.query()
                    {
                        let _ = tx.send(query.to_string());
                    }
                }
            });
            Ok(Self { app: app.clone(), listener, queries })
        }

        pub fn uri(&self) -> &str {
            REDIRECT
        }

        pub async fn wait(mut self, _locale: &str) -> std::io::Result<String> {
            self.queries.recv().await.ok_or_else(|| std::io::ErrorKind::BrokenPipe.into())
        }
    }

    impl Drop for Redirect {
        fn drop(&mut self) {
            self.app.unlisten(self.listener);
        }
    }

    /// Tautan aplikasi sudah membawa aplikasi ke depan.
    pub fn show_window(_app: &AppHandle) {}
}

#[cfg(desktop)]
mod platform {
    use std::time::Duration;

    use tauri::{AppHandle, Manager};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::{TcpListener, TcpStream};

    const CALLBACK_PATH: &str = "/masuk/selesai";

    /// Server HTTP sekali pakai di alamat loopback.
    pub struct Redirect {
        listener: TcpListener,
        uri: String,
    }

    impl Redirect {
        pub async fn prepare(_app: &AppHandle) -> std::io::Result<Self> {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
            let uri = format!("http://127.0.0.1:{}{CALLBACK_PATH}", listener.local_addr()?.port());
            Ok(Self { listener, uri })
        }

        pub fn uri(&self) -> &str {
            &self.uri
        }

        pub async fn wait(self, locale: &str) -> std::io::Result<String> {
            wait_for_callback(&self.listener, locale).await
        }
    }

    pub fn show_window(app: &AppHandle) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }

    /// Layani permintaan sampai yang menuju `CALLBACK_PATH` datang; browser juga meminta favicon.
    pub async fn wait_for_callback(listener: &TcpListener, locale: &str) -> std::io::Result<String> {
        loop {
            let (stream, _) = listener.accept().await?;
            match tokio::time::timeout(Duration::from_secs(5), answer(stream, locale)).await {
                Ok(Ok(Some(query))) => return Ok(query),
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(err)) => log::debug!("permintaan loopback gagal: {err}"),
            }
        }
    }

    async fn answer(mut stream: TcpStream, locale: &str) -> std::io::Result<Option<String>> {
        let mut line = String::new();
        BufReader::new(&mut stream).read_line(&mut line).await?;
        let target = line.split(' ').nth(1).unwrap_or_default();
        let query = target.strip_prefix(CALLBACK_PATH).and_then(|rest| rest.strip_prefix('?')).map(str::to_string);
        let (status, body) =
            if query.is_some() { ("200 OK", done_page(locale)) } else { ("404 Not Found", String::new()) };
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(body.as_bytes()).await?;
        stream.shutdown().await?;
        Ok(query)
    }

    fn done_page(locale: &str) -> String {
        let (lang, text) = match locale {
            "en" => ("en", "You can close this tab and go back to the Nada app."),
            _ => ("id", "Tab ini boleh ditutup. Kembali ke aplikasi Nada."),
        };
        format!(
            "<!doctype html><html lang=\"{lang}\"><meta charset=\"utf-8\"><title>Nada</title>\
         <body style=\"margin:0;min-height:100vh;display:grid;place-items:center;background:#0b0e14;color:#e9edf4;font:1.1rem system-ui\">\
         <p>{text}</p></body></html>"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::platform::wait_for_callback;
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    #[test]
    fn only_nada_sign_in_pages_are_opened() {
        let url = sign_in_url(
            "https://api.nada.id/v1/auth/oauth/google/start",
            "state=a&locale=id",
            "id.nada.player://masuk",
        )
        .unwrap();
        let pairs: Vec<_> = url.query_pairs().into_owned().collect();
        assert!(pairs.contains(&("state".into(), "a".into())));
        assert!(pairs.contains(&("redirect_uri".into(), "id.nada.player://masuk".into())));
        assert!(sign_in_url("http://localhost:8080/v1/auth/oauth/apple/start", "", "x").is_some());
        for bad in [
            "http://api.nada.id/v1/auth/oauth/google/start",
            "https://jahat.id/unduh.exe",
            "file:///C:/Windows/System32/calc.exe",
            "bukan url",
        ] {
            assert!(sign_in_url(bad, "", "x").is_none(), "{bad}");
        }
    }

    #[tokio::test]
    async fn waits_for_the_callback_and_ignores_other_requests() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let waiting = tokio::spawn(async move { wait_for_callback(&listener, "id").await.unwrap() });
        let get = |path: &'static str| async move {
            let mut stream = TcpStream::connect(address).await.unwrap();
            stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).await.unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).await.unwrap();
            response
        };
        assert!(get("/favicon.ico").await.starts_with("HTTP/1.1 404"));
        assert!(get("/masuk/selesai?code=abc&state=xyz").await.contains("Kembali ke aplikasi Nada"));
        assert_eq!(waiting.await.unwrap(), "code=abc&state=xyz");
    }
}
