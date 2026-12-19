//! Tes integrasi API terhadap PostgreSQL sungguhan. Setiap tes mendapat database baru dari
//! `#[sqlx::test]`, storage berkas sementara, dan antrean job di memori.
//!
//! Jalankan: `DATABASE_URL=postgres://nada:nada@127.0.0.1:54329/nada cargo test -p nada-server`

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::BodyExt;
use jsonwebtoken::jwk::JwkSet;
use nada_infra::jobs::Job;
use nada_infra::media::{Rendition, TrackLayout};
use nada_infra::storage::{FsStorage, Storage};
use nada_server::auth::oauth::{OAuthVerifier, Provider};
use nada_server::config::Config;
use nada_server::state::{AppState, JobSink, Services};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

const BASE: &str = "http://api.test";

struct TestApp {
    router: axum::Router,
    state: AppState,
    jobs: Arc<Mutex<Vec<Job>>>,
    _dir: tempfile::TempDir,
}

struct Session {
    token: String,
    refresh: String,
    id: String,
}

fn test_keys() -> HashMap<Provider, JwkSet> {
    let set: JwkSet = serde_json::from_str(include_str!("fixtures/oauth-test-jwks.json")).unwrap();
    HashMap::from([(Provider::Google, set.clone()), (Provider::Apple, set)])
}

impl TestApp {
    async fn new(pool: PgPool) -> Self {
        Self::with_config(pool, |_| {}).await
    }

    async fn with_config(pool: PgPool, adjust: impl FnOnce(&mut Config)) -> Self {
        Self::with_token_url(pool, adjust, None).await
    }

    async fn with_token_url(pool: PgPool, adjust: impl FnOnce(&mut Config), token_url: Option<String>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::for_tests("unused".into());
        adjust(&mut config);
        let storage = Storage::Fs(Arc::new(FsStorage::new(dir.path(), BASE, b"rahasia-storage")));
        let jobs = Arc::new(Mutex::new(Vec::new()));
        let (google, apple) = config.oauth_audiences();
        let oauth = OAuthVerifier::with_pinned_keys(google, apple, test_keys());
        let oauth = match token_url {
            Some(url) => oauth.with_token_url(url),
            None => oauth,
        };
        let state = AppState::new(
            config,
            pool,
            Services {
                storage,
                jobs: JobSink::Memory(jobs.clone()),
                search: None,
                redis: None,
                oauth,
                catalog: nada_ytmusic::Client::with_base("http://127.0.0.1:9/"),
            },
        )
        .unwrap();
        let router = nada_server::routes::build(state.clone());
        Self { router, state, jobs, _dir: dir }
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.into_body().collect().await.unwrap().to_bytes().to_vec();
        (status, headers, body)
    }

    async fn json(&self, method: Method, uri: &str, token: Option<&str>, body: Option<Value>) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(uri.strip_prefix(BASE).unwrap_or(uri));
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        let request = match body {
            Some(b) => builder.header("content-type", "application/json").body(Body::from(b.to_string())).unwrap(),
            None => builder.body(Body::empty()).unwrap(),
        };
        let (status, _, bytes) = self.send(request).await;
        let value = if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap_or(Value::Null) };
        (status, value)
    }

    async fn get(&self, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
        self.json(Method::GET, uri, token, None).await
    }

    async fn post(&self, uri: &str, token: Option<&str>, body: Value) -> (StatusCode, Value) {
        self.json(Method::POST, uri, token, Some(body)).await
    }

    async fn raw_get(&self, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        let request = Request::builder().uri(uri.strip_prefix(BASE).unwrap_or(uri)).body(Body::empty()).unwrap();
        self.send(request).await
    }

    async fn signup(&self, email: &str) -> Session {
        let (status, body) = self
            .post(
                "/v1/auth/register",
                None,
                json!({ "email": email, "password": "kata-sandi-aman", "name": "Pendengar" }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        Session {
            token: body["tokens"]["accessToken"].as_str().unwrap().to_string(),
            refresh: body["tokens"]["refreshToken"].as_str().unwrap().to_string(),
            id: body["user"]["id"].as_str().unwrap().to_string(),
        }
    }

    async fn artist(&self, email: &str, name: &str) -> Session {
        let session = self.signup(email).await;
        let (status, body) = self
            .post("/v1/artist/profile", Some(&session.token), json!({ "name": name, "bio": "Band dari Makassar" }))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        session
    }

    /// Minta tiket unggah lalu PUT berkas ke URL presigned (dilayani backend storage berkas).
    async fn upload(&self, token: &str, kind: &str, content_type: &str, bytes: &[u8]) -> String {
        let (status, ticket) = self
            .post(
                "/v1/artist/uploads",
                Some(token),
                json!({ "kind": kind, "contentType": content_type, "fileName": "berkas", "sizeBytes": bytes.len() }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{ticket}");
        let url = ticket["url"].as_str().unwrap();
        assert!(url.starts_with(&format!("{BASE}/v1/storage/uploads/")));
        let request = Request::builder()
            .method(Method::PUT)
            .uri(url.strip_prefix(BASE).unwrap())
            .header("content-type", content_type)
            .body(Body::from(bytes.to_vec()))
            .unwrap();
        let (status, _, _) = self.send(request).await;
        assert_eq!(status, StatusCode::OK);
        ticket["uploadId"].as_str().unwrap().to_string()
    }

    async fn release(&self, token: &str, title: &str, tracks: &[&str], release_at: Option<&str>) -> Value {
        let mut inputs = Vec::new();
        for (i, track) in tracks.iter().enumerate() {
            let upload = self.upload(token, "audio", "audio/flac", format!("fLaC-{i}").as_bytes()).await;
            inputs.push(json!({ "title": track, "audioUploadId": upload, "explicit": false }));
        }
        let cover = self.upload(token, "artwork", "image/png", b"\x89PNG-sampul").await;
        let mut body = json!({
            "title": title, "albumType": if tracks.len() == 1 { "single" } else { "album" },
            "coverUploadId": cover, "tracks": inputs, "rightsConfirmed": true,
        });
        if let Some(at) = release_at {
            body["releaseAt"] = json!(at);
        }
        let (status, release) = self.post("/v1/artist/releases", Some(token), body).await;
        assert_eq!(status, StatusCode::CREATED, "{release}");
        release
    }

    /// Meniru hasil worker: berkas HLS di storage, baris track_assets, status live.
    async fn finish_transcode(&self, track_id: &str) {
        let id: Uuid = track_id.parse().unwrap();
        let layout = TrackLayout::new(id);
        let master = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-STREAM-INF:BANDWIDTH=86885,CODECS=\"opus\"\nlow.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=131290,CODECS=\"mp4a.40.2\"\nnormal.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=221597,CODECS=\"mp4a.40.2\"\nhigh.m3u8\n";
        self.state
            .storage
            .put_bytes(&layout.master_playlist(), master.into(), "application/vnd.apple.mpegurl")
            .await
            .unwrap();
        for r in Rendition::ALL {
            let media = format!(
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:6\n#EXT-X-MAP:URI=\"{n}.mp4\",BYTERANGE=\"10@0\"\n#EXTINF:6.0,\n#EXT-X-BYTERANGE:20@10\n{n}.mp4\n#EXT-X-ENDLIST\n",
                n = r.name()
            );
            self.state
                .storage
                .put_bytes(&layout.media_playlist(r), media.into(), "application/vnd.apple.mpegurl")
                .await
                .unwrap();
            self.state
                .storage
                .put_bytes(&layout.media_file(r), format!("isi-media-{}-0123456789", r.name()).into(), "audio/mp4")
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO track_assets (track_id, quality, codec, bitrate_kbps, storage_key, hls_manifest_key, size_bytes)
                 VALUES ($1, $2, $3, $4, $5, $6, 30)",
            )
            .bind(id)
            .bind(r.name())
            .bind(r.codec())
            .bind(r.bitrate_kbps() as i32)
            .bind(layout.media_file(r))
            .bind(layout.media_playlist(r))
            .execute(&self.state.db)
            .await
            .unwrap();
        }
        sqlx::query("UPDATE tracks SET status = 'live', duration_ms = 6000, hls_master_key = $2 WHERE id = $1")
            .bind(id)
            .bind(layout.master_playlist())
            .execute(&self.state.db)
            .await
            .unwrap();
    }

    fn jobs(&self) -> Vec<Job> {
        self.jobs.lock().unwrap().clone()
    }
}

fn track_ids(release: &Value) -> Vec<String> {
    release["tracks"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_string()).collect()
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn register_login_refresh_logout(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let session = app.signup("Sari@Contoh.id").await;

    let (status, me) = app.get("/v1/me", Some(&session.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["email"], "sari@contoh.id", "email disimpan huruf kecil");
    assert_eq!(me["role"], "listener");
    assert_eq!(me["locale"], "id");
    assert_eq!(me["hasPassword"], true);

    let (status, login) =
        app.post("/v1/auth/login", None, json!({ "email": "SARI@contoh.id", "password": "kata-sandi-aman" })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(login["user"]["id"], session.id.as_str());

    let (status, tokens) = app.post("/v1/auth/refresh", None, json!({ "refreshToken": session.refresh })).await;
    assert_eq!(status, StatusCode::OK);
    let rotated = tokens["refreshToken"].as_str().unwrap();
    assert_ne!(rotated, session.refresh);
    assert_eq!(app.get("/v1/me", Some(tokens["accessToken"].as_str().unwrap())).await.0, StatusCode::OK);

    let (status, _) = app.post("/v1/auth/logout", None, json!({ "refreshToken": rotated })).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = app.post("/v1/auth/refresh", None, json!({ "refreshToken": rotated })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "invalid_refresh_token");

    let (status, body) = app
        .json(Method::PATCH, "/v1/me", Some(&session.token), Some(json!({ "name": "Sari W.", "locale": "en" })))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["name"], "Sari W.");
    assert_eq!(body["locale"], "en");
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn auth_rejects_bad_input(pool: PgPool) {
    let app = TestApp::new(pool).await;
    app.signup("dipakai@contoh.id").await;

    let cases = [
        (
            json!({ "email": "dipakai@contoh.id", "password": "kata-sandi-aman", "name": "X" }),
            StatusCode::CONFLICT,
            "email_taken",
        ),
        (
            json!({ "email": "bukan-email", "password": "kata-sandi-aman", "name": "X" }),
            StatusCode::BAD_REQUEST,
            "invalid_email",
        ),
        (
            json!({ "email": "baru@contoh.id", "password": "pendek", "name": "X" }),
            StatusCode::BAD_REQUEST,
            "weak_password",
        ),
        (
            json!({ "email": "baru@contoh.id", "password": "kata-sandi-aman", "name": "  " }),
            StatusCode::BAD_REQUEST,
            "invalid_input",
        ),
        (json!({ "email": "baru@contoh.id" }), StatusCode::BAD_REQUEST, "invalid_json"),
    ];
    for (body, status, code) in cases {
        let (got, response) = app.post("/v1/auth/register", None, body.clone()).await;
        assert_eq!(got, status, "{body} -> {response}");
        assert_eq!(response["error"]["code"], code, "{body}");
    }

    let (status, body) =
        app.post("/v1/auth/login", None, json!({ "email": "dipakai@contoh.id", "password": "salah-sekali" })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "invalid_credentials");
    let (status, body) =
        app.post("/v1/auth/login", None, json!({ "email": "tidak-ada@contoh.id", "password": "salah-sekali" })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "invalid_credentials", "akun yang tidak ada tidak dibedakan");

    let (status, body) = app.get("/v1/me", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "missing_token");
    let (status, body) = app.get("/v1/me", Some("bukan.token.jwt")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "invalid_token");
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn reused_refresh_token_revokes_the_session(pool: PgPool) {
    let app = TestApp::new(pool.clone()).await;
    let session = app.signup("curian@contoh.id").await;
    let (_, first) = app.post("/v1/auth/refresh", None, json!({ "refreshToken": session.refresh })).await;
    let newest = first["refreshToken"].as_str().unwrap().to_string();
    sqlx::query("UPDATE refresh_tokens SET revoked_at = revoked_at - interval '1 minute' WHERE revoked_at IS NOT NULL")
        .execute(&pool)
        .await
        .unwrap();

    let (status, _) = app.post("/v1/auth/refresh", None, json!({ "refreshToken": session.refresh })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "token lama dipakai ulang");
    let (status, _) = app.post("/v1/auth/refresh", None, json!({ "refreshToken": newest })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "seluruh family ikut dicabut");
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn two_tabs_can_refresh_at_the_same_time(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let session = app.signup("duatab@contoh.id").await;
    let refresh = |token: String| {
        let app = &app;
        async move { app.post("/v1/auth/refresh", None, json!({ "refreshToken": token })).await }
    };

    let ((first, a), (second, b)) = tokio::join!(refresh(session.refresh.clone()), refresh(session.refresh.clone()));
    assert_eq!((first, second), (StatusCode::OK, StatusCode::OK));
    let (a, b) = (a["refreshToken"].as_str().unwrap().to_string(), b["refreshToken"].as_str().unwrap().to_string());
    assert_ne!(a, b);
    assert_eq!(refresh(b.clone()).await.0, StatusCode::OK);

    // Keluar mengakhiri sesi untuk semua token, termasuk yang baru saja dirotasi.
    let (status, _) = app.post("/v1/auth/logout", None, json!({ "refreshToken": a })).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for token in [session.refresh, a, b] {
        assert_eq!(refresh(token).await.0, StatusCode::UNAUTHORIZED);
    }
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn artist_upload_release_and_stream(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let artist = app.artist("band@contoh.id", "Arus Selatan").await;
    let listener = app.signup("pendengar@contoh.id").await;

    let (status, me) = app.get("/v1/me", Some(&artist.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(me["artistId"].is_string());

    let release = app.release(&artist.token, "Pesisir", &["Ombak Pagi", "Karang"], None).await;
    assert_eq!(release["tracks"][0]["status"], "processing");
    assert_eq!(release["coverPending"], true);
    let ids = track_ids(&release);
    let album_id = release["id"].as_str().unwrap();

    let jobs = app.jobs();
    for id in &ids {
        assert!(jobs.contains(&Job::TranscodeTrack { track_id: id.parse().unwrap() }));
    }
    assert!(jobs.contains(&Job::ProcessCover { album_id: album_id.parse().unwrap() }));

    let (status, _) = app.get(&format!("/v1/tracks/{}", ids[0]), Some(&listener.token)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "lagu yang masih diproses belum tampil");
    let (status, body) = app.get(&format!("/v1/tracks/{}/stream", ids[0]), Some(&artist.token)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "not_ready");

    for id in &ids {
        app.finish_transcode(id).await;
    }

    let (status, track) = app.get(&format!("/v1/tracks/{}", ids[0]), Some(&listener.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(track["title"], "Ombak Pagi");
    assert_eq!(track["artist"]["name"], "Arus Selatan");
    assert_eq!(track["album"]["title"], "Pesisir");
    assert_eq!(track["liked"], false);

    let (status, album) = app.get(&format!("/v1/albums/{album_id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(album["tracks"].as_array().unwrap().len(), 2);
    assert_eq!(album["durationMs"], 12_000);
    assert_eq!(album["albumType"], "album");

    let artist_id = me["artistId"].as_str().unwrap();
    let (status, artist_page) = app.get(&format!("/v1/artists/{artist_id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(artist_page["albums"].as_array().unwrap().len(), 1);
    assert_eq!(artist_page["topTracks"].as_array().unwrap().len(), 2);

    let (status, releases) = app.get("/v1/browse/new-releases", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(releases[0]["id"], album_id);

    // HLS adaptif: master playlist ditulis ulang dengan URL varian bertanda tangan.
    let (status, stream) = app.get(&format!("/v1/tracks/{}/stream", ids[0]), Some(&listener.token)).await;
    assert_eq!(status, StatusCode::OK, "{stream}");
    assert_eq!(stream["format"], "hls");
    let master_url = stream["url"].as_str().unwrap();
    assert!(master_url.starts_with(&format!("{BASE}/v1/hls/{}/master.m3u8?exp=", ids[0])));
    let (status, headers, master) = app.raw_get(master_url).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/vnd.apple.mpegurl");
    let master = String::from_utf8(master).unwrap();
    let variant_url = master.lines().find(|l| l.contains("/normal.m3u8?")).expect("varian normal").to_string();
    assert_eq!(master.lines().filter(|l| l.starts_with(BASE)).count(), 3);

    let (status, _, media) = app.raw_get(&variant_url).await;
    assert_eq!(status, StatusCode::OK);
    let media = String::from_utf8(media).unwrap();
    let file_url = media.lines().find(|l| l.starts_with(BASE)).expect("URL media presigned").to_string();
    assert!(file_url.contains("/v1/storage/tracks/"));
    assert!(media.contains(&format!("#EXT-X-MAP:URI=\"{file_url}\"")));
    let (status, _, bytes) = app.raw_get(&file_url).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, b"isi-media-normal-0123456789");
    let range = Request::builder()
        .uri(file_url.strip_prefix(BASE).unwrap())
        .header("range", "bytes=10-19")
        .body(Body::empty())
        .unwrap();
    let (status, _, part) = app.send(range).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT, "byte range HLS didukung");
    assert_eq!(part, b"normal-012");

    // Playlist sekaligus dalam satu jawaban, dengan segmen yang langsung bisa diambil.
    let (status, inline) = app.get(&format!("/v1/tracks/{}/stream?inline=true", ids[0]), Some(&listener.token)).await;
    assert_eq!(status, StatusCode::OK);
    let playlists = inline["playlists"].as_object().unwrap();
    let names: Vec<_> = playlists.keys().map(String::as_str).collect();
    assert_eq!(names, ["high.m3u8", "low.m3u8", "master.m3u8", "normal.m3u8"]);
    assert!(playlists["master.m3u8"].as_str().unwrap().lines().any(|l| l == "low.m3u8"));
    let segment = playlists["low.m3u8"].as_str().unwrap().lines().find(|l| l.starts_with(BASE)).unwrap();
    assert_eq!(app.raw_get(segment.strip_prefix(BASE).unwrap()).await.0, StatusCode::OK);
    let (_, single) =
        app.get(&format!("/v1/tracks/{}/stream?inline=true&quality=high", ids[0]), Some(&listener.token)).await;
    assert_eq!(single["playlists"].as_object().unwrap().keys().collect::<Vec<_>>(), ["high.m3u8"]);

    let tampered = master_url.replace("master.m3u8", "high.m3u8");
    let (status, _, _) = app.raw_get(&tampered).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "tanda tangan terikat ke path");
    let bad_file = file_url.replace("sig=", "sig=x");
    assert_eq!(app.raw_get(&bad_file).await.0, StatusCode::FORBIDDEN);

    // Desktop: satu berkas fMP4 AAC; mode hemat data jatuh ke varian AAC normal.
    let (status, file) =
        app.get(&format!("/v1/tracks/{}/stream?format=file&quality=low", ids[0]), Some(&listener.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(file["quality"], "normal");
    assert_eq!(file["codec"], "aac");
    let (status, high) = app.get(&format!("/v1/tracks/{}/stream?quality=high", ids[0]), Some(&listener.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(high["url"].as_str().unwrap().contains("/high.m3u8?"));
    let (status, _) = app.get(&format!("/v1/tracks/{}/stream?quality=lossless", ids[0]), Some(&listener.token)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = app.get(&format!("/v1/tracks/{}/stream", ids[0]), None).await;
    assert_eq!(status, StatusCode::OK, "rilis yang sudah tayang bisa diputar tanpa akun");
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn scheduled_release_stays_hidden_until_release_date(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let artist = app.artist("terjadwal@contoh.id", "Senja Kala").await;
    let listener = app.signup("penunggu@contoh.id").await;
    let release = app.release(&artist.token, "Esok Hari", &["Belum Waktunya"], Some("2099-01-01T00:00:00Z")).await;
    let id = &track_ids(&release)[0];
    app.finish_transcode(id).await;

    assert_eq!(app.get(&format!("/v1/tracks/{id}"), Some(&listener.token)).await.0, StatusCode::NOT_FOUND);
    assert_eq!(app.get(&format!("/v1/tracks/{id}/stream"), Some(&listener.token)).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        app.get(&format!("/v1/tracks/{id}/stream"), Some(&artist.token)).await.0,
        StatusCode::OK,
        "pemilik bisa pratinjau"
    );
    let (_, results) = app.get("/v1/search?q=belum", None).await;
    assert!(results["tracks"].as_array().unwrap().is_empty());

    let (status, updated) = app
        .json(
            Method::PATCH,
            &format!("/v1/artist/releases/{}", release["id"].as_str().unwrap()),
            Some(&artist.token),
            Some(json!({ "releaseAt": "2020-01-01T00:00:00Z" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(app.get(&format!("/v1/tracks/{id}"), Some(&listener.token)).await.0, StatusCode::OK);
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn release_validation(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let listener = app.signup("bukan-musisi@contoh.id").await;
    let (status, body) = app
        .post(
            "/v1/artist/uploads",
            Some(&listener.token),
            json!({ "kind": "audio", "contentType": "audio/flac", "fileName": "a.flac", "sizeBytes": 10 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "not_an_artist");

    let artist = app.artist("valid@contoh.id", "Valid").await;
    let (status, body) = app
        .post(
            "/v1/artist/uploads",
            Some(&artist.token),
            json!({ "kind": "audio", "contentType": "video/mp4", "fileName": "a.mp4", "sizeBytes": 10 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "unsupported_type");
    let (status, body) = app
        .post(
            "/v1/artist/uploads",
            Some(&artist.token),
            json!({ "kind": "artwork", "contentType": "image/png", "fileName": "a.png", "sizeBytes": 50_000_000 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "file_too_large");

    let upload = app.upload(&artist.token, "audio", "audio/mpeg", b"ID3-isi").await;
    let base = json!({ "title": "Tes", "albumType": "single", "tracks": [{ "title": "Satu", "audioUploadId": upload }], "rightsConfirmed": false });
    let (status, body) = app.post("/v1/artist/releases", Some(&artist.token), base.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "rights_not_confirmed");

    let (_, ticket) = app
        .post(
            "/v1/artist/uploads",
            Some(&artist.token),
            json!({ "kind": "audio", "contentType": "audio/mpeg", "fileName": "b.mp3", "sizeBytes": 10 }),
        )
        .await;
    let mut missing = base.clone();
    missing["rightsConfirmed"] = json!(true);
    missing["tracks"][0]["audioUploadId"] = ticket["uploadId"].clone();
    let (status, body) = app.post("/v1/artist/releases", Some(&artist.token), missing).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "upload_missing", "berkas belum diunggah");

    let mut bad_isrc = base.clone();
    bad_isrc["rightsConfirmed"] = json!(true);
    bad_isrc["tracks"][0]["isrc"] = json!("SALAH");
    assert_eq!(app.post("/v1/artist/releases", Some(&artist.token), bad_isrc).await.1["error"]["code"], "invalid_isrc");

    let mut ok = base;
    ok["rightsConfirmed"] = json!(true);
    ok["tracks"][0]["isrc"] = json!("ID-A01-24-00001");
    let (status, release) = app.post("/v1/artist/releases", Some(&artist.token), ok.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{release}");
    assert_eq!(release["tracks"][0]["isrc"], "IDA012400001");
    let (status, body) = app.post("/v1/artist/releases", Some(&artist.token), ok).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_upload", "unggahan tidak bisa dipakai dua kali");

    let other = app.artist("lain@contoh.id", "Lain").await;
    let release_id = release["id"].as_str().unwrap();
    assert_eq!(
        app.get(&format!("/v1/artist/releases/{release_id}"), Some(&other.token)).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, _) =
        app.json(Method::DELETE, &format!("/v1/artist/releases/{release_id}"), Some(&artist.token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(app.jobs().iter().any(|j| matches!(j, Job::PurgePrefix { prefix } if prefix.starts_with("tracks/"))));
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn playlists_crud_order_and_privacy(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let artist = app.artist("playlist-band@contoh.id", "Band").await;
    let release = app.release(&artist.token, "Kumpulan", &["A", "B", "C"], None).await;
    let ids = track_ids(&release);
    for id in &ids {
        app.finish_transcode(id).await;
    }
    let owner = app.signup("pemilik@contoh.id").await;
    let stranger = app.signup("orang-lain@contoh.id").await;

    let (status, playlist) = app
        .post("/v1/playlists", Some(&owner.token), json!({ "title": "Perjalanan", "description": "Di kereta" }))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let pid = playlist["id"].as_str().unwrap().to_string();
    assert_eq!(playlist["isPublic"], false);

    let (status, playlist) = app
        .post(
            &format!("/v1/playlists/{pid}/tracks"),
            Some(&owner.token),
            json!({ "trackIds": [ids[0], ids[1], ids[0]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{playlist}");
    let titles = |p: &Value| {
        p["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["track"]["title"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(titles(&playlist), vec!["A", "B", "A"], "lagu yang sama boleh dua kali");

    let (_, playlist) = app
        .post(
            &format!("/v1/playlists/{pid}/tracks"),
            Some(&owner.token),
            json!({ "trackIds": [ids[2]], "position": 0 }),
        )
        .await;
    assert_eq!(titles(&playlist), vec!["C", "A", "B", "A"]);
    let (_, playlist) =
        app.post(&format!("/v1/playlists/{pid}/tracks/move"), Some(&owner.token), json!({ "from": 0, "to": 3 })).await;
    assert_eq!(titles(&playlist), vec!["A", "B", "A", "C"]);
    let entry = playlist["entries"][1]["entryId"].as_str().unwrap();
    let (status, playlist) =
        app.json(Method::DELETE, &format!("/v1/playlists/{pid}/tracks/{entry}"), Some(&owner.token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(titles(&playlist), vec!["A", "A", "C"]);
    let positions: Vec<i64> =
        playlist["entries"].as_array().unwrap().iter().map(|e| e["position"].as_i64().unwrap()).collect();
    assert_eq!(positions, vec![0, 1, 2], "posisi dirapatkan");
    let (status, _) =
        app.post(&format!("/v1/playlists/{pid}/tracks/move"), Some(&owner.token), json!({ "from": 0, "to": 9 })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    assert_eq!(app.get(&format!("/v1/playlists/{pid}"), Some(&stranger.token)).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        app.post(&format!("/v1/playlists/{pid}/tracks"), Some(&stranger.token), json!({ "trackIds": [ids[0]] }))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (status, updated) = app
        .json(
            Method::PATCH,
            &format!("/v1/playlists/{pid}"),
            Some(&owner.token),
            Some(json!({ "isPublic": true, "title": "Perjalanan Pulang" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["title"], "Perjalanan Pulang");
    let (status, seen) = app.get(&format!("/v1/playlists/{pid}"), None).await;
    assert_eq!(status, StatusCode::OK, "playlist publik terlihat tanpa login");
    assert_eq!(seen["trackCount"], 3);
    assert_eq!(seen["owner"]["id"], owner.id.as_str());

    let (status, mine) = app.get("/v1/playlists", Some(&owner.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mine.as_array().unwrap().len(), 1);
    assert_eq!(mine[0]["trackCount"], 3);

    let (status, _) = app
        .post(&format!("/v1/playlists/{pid}/tracks"), Some(&owner.token), json!({ "trackIds": [Uuid::new_v4()] }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "lagu yang tidak ada ditolak");
    assert_eq!(
        app.json(Method::DELETE, &format!("/v1/playlists/{pid}"), Some(&stranger.token), None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.json(Method::DELETE, &format!("/v1/playlists/{pid}"), Some(&owner.token), None).await.0,
        StatusCode::NO_CONTENT
    );
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn likes_saved_albums_plays_and_stats(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let artist = app.artist("statistik@contoh.id", "Angka").await;
    let release = app.release(&artist.token, "Hitungan", &["Satu", "Dua"], None).await;
    let ids = track_ids(&release);
    for id in &ids {
        app.finish_transcode(id).await;
    }
    let album_id = release["id"].as_str().unwrap();
    let fan = app.signup("penggemar@contoh.id").await;

    assert_eq!(
        app.json(Method::PUT, &format!("/v1/me/likes/{}", ids[1]), Some(&fan.token), None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        app.json(Method::PUT, &format!("/v1/me/likes/{}", ids[1]), Some(&fan.token), None).await.0,
        StatusCode::NO_CONTENT,
        "idempoten"
    );
    assert_eq!(
        app.json(Method::PUT, &format!("/v1/me/likes/{}", Uuid::new_v4()), Some(&fan.token), None).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, likes) = app.get("/v1/me/likes", Some(&fan.token)).await;
    assert_eq!(likes["total"], 1);
    assert_eq!(likes["items"][0]["title"], "Dua");
    assert_eq!(likes["items"][0]["liked"], true);
    let (_, track) = app.get(&format!("/v1/tracks/{}", ids[1]), Some(&fan.token)).await;
    assert_eq!(track["liked"], true);
    app.json(Method::DELETE, &format!("/v1/me/likes/{}", ids[1]), Some(&fan.token), None).await;
    assert_eq!(app.get("/v1/me/likes", Some(&fan.token)).await.1["total"], 0);

    assert_eq!(
        app.json(Method::PUT, &format!("/v1/me/albums/{album_id}"), Some(&fan.token), None).await.0,
        StatusCode::NO_CONTENT
    );
    let (_, albums) = app.get("/v1/me/albums", Some(&fan.token)).await;
    assert_eq!(albums["items"][0]["title"], "Hitungan");
    assert_eq!(app.get(&format!("/v1/albums/{album_id}"), Some(&fan.token)).await.1["saved"], true);

    for (id, ms) in [(&ids[0], 30_000), (&ids[0], 45_000), (&ids[1], 10_000)] {
        let request = Request::builder()
            .method(Method::POST)
            .uri(format!("/v1/tracks/{id}/plays"))
            .header("authorization", format!("Bearer {}", fan.token))
            .header("content-type", "application/json")
            .header("cf-ipcountry", "id")
            .body(Body::from(json!({ "playedMs": ms, "platform": "android" }).to_string()))
            .unwrap();
        assert_eq!(app.send(request).await.0, StatusCode::NO_CONTENT);
    }
    let (status, _) = app
        .post(&format!("/v1/tracks/{}/plays", ids[0]), Some(&fan.token), json!({ "playedMs": 1, "platform": "kulkas" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_, recent) = app.get("/v1/me/recent", Some(&fan.token)).await;
    assert_eq!(recent.as_array().unwrap().len(), 2, "lagu unik terbaru");
    assert_eq!(recent[0]["title"], "Dua");

    let (status, stats) = app.get("/v1/artist/stats?days=7", Some(&artist.token)).await;
    assert_eq!(status, StatusCode::OK, "{stats}");
    assert_eq!(stats["totalPlays"], 3);
    assert_eq!(stats["uniqueListeners"], 1);
    assert_eq!(stats["totalPlayedMs"], 85_000);
    assert_eq!(stats["playsByDay"].as_array().unwrap().len(), 7);
    assert_eq!(stats["playsByDay"].as_array().unwrap().iter().map(|d| d["plays"].as_i64().unwrap()).sum::<i64>(), 3);
    assert_eq!(stats["topTracks"][0]["title"], "Satu");
    assert_eq!(stats["topTracks"][0]["plays"], 2);
    assert_eq!(stats["countries"][0]["country"], "ID");
    assert_eq!(app.get("/v1/artist/stats", Some(&fan.token)).await.0, StatusCode::FORBIDDEN);

    let device = Uuid::new_v4();
    let (status, _) = app
        .json(
            Method::PUT,
            &format!("/v1/me/devices/{device}"),
            Some(&fan.token),
            Some(json!({ "platform": "android", "name": "HP Sari" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, devices) = app.get("/v1/me/devices", Some(&fan.token)).await;
    assert_eq!(devices[0]["name"], "HP Sari");
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn search_uses_postgres_when_meilisearch_is_absent(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let artist = app.artist("cari@contoh.id", "Bengawan Kolektif").await;
    let release = app.release(&artist.token, "Keroncong Modern", &["Gemericik Hujan", "Senandung Pagi"], None).await;
    for id in track_ids(&release) {
        app.finish_transcode(&id).await;
    }
    let owner = app.signup("kurator@contoh.id").await;
    app.post("/v1/playlists", Some(&owner.token), json!({ "title": "Hujan Sore", "isPublic": true })).await;
    app.post("/v1/playlists", Some(&owner.token), json!({ "title": "Hujan Rahasia", "isPublic": false })).await;

    let (status, results) = app.get("/v1/search?q=hujan", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(results["engine"], "postgres");
    assert_eq!(results["tracks"][0]["title"], "Gemericik Hujan");
    let playlists: Vec<&str> =
        results["playlists"].as_array().unwrap().iter().map(|p| p["title"].as_str().unwrap()).collect();
    assert_eq!(playlists, vec!["Hujan Sore"], "playlist privat tidak ikut");

    let (_, results) = app.get("/v1/search?q=gemerick", None).await;
    assert_eq!(results["tracks"][0]["title"], "Gemericik Hujan", "salah ketik masih ketemu (trigram)");
    let (_, results) = app.get("/v1/search?q=bengawan", None).await;
    assert_eq!(results["artists"][0]["name"], "Bengawan Kolektif");
    assert_eq!(results["tracks"].as_array().unwrap().len(), 2, "lagu dicari lewat nama artis");
    let (_, results) = app.get("/v1/search?q=keroncong", None).await;
    assert_eq!(results["albums"][0]["title"], "Keroncong Modern");
    let (_, results) = app.get("/v1/search?q=100%25_", None).await;
    assert!(results["tracks"].as_array().unwrap().is_empty(), "wildcard LIKE di-escape");
    assert_eq!(app.get("/v1/search?q=", None).await.0, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn data_export_and_account_deletion(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let artist = app.artist("hapus-saya@contoh.id", "Akan Pergi").await;
    let release = app.release(&artist.token, "Terakhir", &["Pamit"], None).await;
    let id = track_ids(&release)[0].clone();
    app.finish_transcode(&id).await;
    let fan = app.signup("tetap@contoh.id").await;
    app.json(Method::PUT, &format!("/v1/me/likes/{id}"), Some(&artist.token), None).await;
    app.post(&format!("/v1/tracks/{id}/plays"), Some(&fan.token), json!({ "playedMs": 5000, "platform": "web" })).await;
    app.post("/v1/playlists", Some(&artist.token), json!({ "title": "Koleksi" })).await;

    let request = Request::builder()
        .uri("/v1/me/export")
        .header("authorization", format!("Bearer {}", artist.token))
        .body(Body::empty())
        .unwrap();
    let (status, headers, body) = app.send(request).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers["content-disposition"].to_str().unwrap().contains("attachment"));
    let export: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(export["profile"]["email"], "hapus-saya@contoh.id");
    assert_eq!(export["likes"][0]["title"], "Pamit");
    assert_eq!(export["playlists"][0]["title"], "Koleksi");
    assert_eq!(export["artist"]["name"], "Akan Pergi");

    let (status, _) =
        app.json(Method::DELETE, "/v1/me", Some(&artist.token), Some(json!({ "password": "salah" }))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) =
        app.json(Method::DELETE, "/v1/me", Some(&artist.token), Some(json!({ "password": "kata-sandi-aman" }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, body) = app.get("/v1/me", Some(&artist.token)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "account_deleted");
    assert_eq!(
        app.post("/v1/auth/login", None, json!({ "email": "hapus-saya@contoh.id", "password": "kata-sandi-aman" }))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(app.get(&format!("/v1/tracks/{id}"), None).await.0, StatusCode::NOT_FOUND, "karya artis ikut terhapus");
    let jobs = app.jobs();
    assert!(jobs.contains(&Job::PurgePrefix { prefix: TrackLayout::new(id.parse().unwrap()).prefix() }));
    assert!(jobs.contains(&Job::PurgePrefix { prefix: format!("uploads/{}/", artist.id) }));
    assert_eq!(app.get("/v1/me", Some(&fan.token)).await.0, StatusCode::OK, "akun lain tidak terpengaruh");
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn copyright_report_and_takedown(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let artist = app.artist("pembajak@contoh.id", "Peniru").await;
    let release = app.release(&artist.token, "Curian", &["Lagu Orang"], None).await;
    let id = track_ids(&release)[0].clone();
    app.finish_transcode(&id).await;
    let admin = app.signup("admin@nada.test").await;
    let listener = app.signup("pelapor@contoh.id").await;

    let report = json!({ "targetType": "track", "targetId": id, "reason": "copyright", "details": "Ini rekaman milik label kami." });
    let (status, body) = app.post("/v1/reports", None, report.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "contact_required");
    let mut anonymous = report.clone();
    anonymous["contactEmail"] = json!("legal@label.co.id");
    assert_eq!(app.post("/v1/reports", None, anonymous).await.0, StatusCode::CREATED);
    let (status, created) = app.post("/v1/reports", Some(&listener.token), report).await;
    assert_eq!(status, StatusCode::CREATED);

    assert_eq!(app.get("/v1/admin/reports", Some(&listener.token)).await.0, StatusCode::FORBIDDEN);
    let (status, reports) = app.get("/v1/admin/reports", Some(&admin.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reports.as_array().unwrap().len(), 2);
    assert_eq!(reports[0]["targetLabel"], "Lagu Orang");

    let album_id = release["id"].as_str().unwrap();
    let album_path = format!("/v1/albums/{album_id}");
    let save_path = format!("/v1/me/albums/{album_id}");
    assert_eq!(app.json(Method::PUT, &save_path, Some(&listener.token), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(app.get(&album_path, None).await.0, StatusCode::OK);

    let rid = created["id"].as_str().unwrap();
    let (status, _) = app
        .post(
            &format!("/v1/admin/reports/{rid}/resolve"),
            Some(&admin.token),
            json!({ "action": "takedown", "note": "Terbukti" }),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(app.get(&format!("/v1/tracks/{id}"), None).await.0, StatusCode::NOT_FOUND, "lagu diturunkan seketika");
    assert_eq!(app.get(&format!("/v1/tracks/{id}/stream"), Some(&listener.token)).await.0, StatusCode::NOT_FOUND);
    assert_eq!(app.get(&album_path, None).await.0, StatusCode::NOT_FOUND, "album tanpa lagu tayang ikut hilang");
    assert_eq!(app.get("/v1/me/albums", Some(&listener.token)).await.1["total"], 0);
    let (_, release) =
        app.get(&format!("/v1/artist/releases/{}", release["id"].as_str().unwrap()), Some(&artist.token)).await;
    assert_eq!(release["tracks"][0]["status"], "blocked");
    assert_eq!(
        app.post(&format!("/v1/admin/reports/{rid}/resolve"), Some(&admin.token), json!({ "action": "dismiss" }))
            .await
            .0,
        StatusCode::NOT_FOUND,
        "sudah ditutup"
    );
    let (_, open) = app.get("/v1/admin/reports", Some(&admin.token)).await;
    assert_eq!(open.as_array().unwrap().len(), 1);
}

fn id_token(aud: &str, iss: &str, sub: &str, email: Option<&str>, nonce: Option<&str>) -> String {
    let key = jsonwebtoken::EncodingKey::from_rsa_pem(include_bytes!("fixtures/oauth-test-key.pem")).unwrap();
    let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some("tes-1".into());
    let now = nada_infra::now_unix();
    let mut claims = json!({ "iss": iss, "aud": aud, "sub": sub, "iat": now, "exp": now + 600, "name": "Rani Google" });
    if let Some(email) = email {
        claims["email"] = json!(email);
        claims["email_verified"] = json!(true);
    }
    if let Some(nonce) = nonce {
        claims["nonce"] = json!(nonce);
    }
    jsonwebtoken::encode(&header, &claims, &key).unwrap()
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn google_and_apple_sign_in(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let google = "https://accounts.google.com";

    let token = id_token("google-client-tes", google, "g-123", Some("Rani@Gmail.com"), Some("n1"));
    let (status, first) = app.post("/v1/auth/oauth/google", None, json!({ "idToken": token, "nonce": "n1" })).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["user"]["email"], "rani@gmail.com");
    assert_eq!(first["user"]["name"], "Rani Google");
    assert_eq!(first["user"]["hasPassword"], false);

    let again = id_token("google-client-tes", google, "g-123", None, None);
    let (status, second) = app.post("/v1/auth/oauth/google", None, json!({ "idToken": again })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["user"]["id"], first["user"]["id"], "identitas yang sama, akun yang sama");

    let wrong_aud = id_token("aplikasi-lain", google, "g-9", Some("x@gmail.com"), None);
    let (status, body) = app.post("/v1/auth/oauth/google", None, json!({ "idToken": wrong_aud })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "invalid_id_token");
    let wrong_nonce = id_token("google-client-tes", google, "g-10", Some("y@gmail.com"), Some("asli"));
    assert_eq!(
        app.post("/v1/auth/oauth/google", None, json!({ "idToken": wrong_nonce, "nonce": "palsu" })).await.1["error"]["code"],
        "invalid_nonce"
    );
    let apple_token_on_google =
        id_token("google-client-tes", "https://appleid.apple.com", "a-1", Some("z@icloud.com"), None);
    assert_eq!(
        app.post("/v1/auth/oauth/google", None, json!({ "idToken": apple_token_on_google })).await.0,
        StatusCode::UNAUTHORIZED,
        "issuer harus cocok"
    );

    app.signup("punya-password@contoh.id").await;
    let takeover = id_token("google-client-tes", google, "g-77", Some("punya-password@contoh.id"), None);
    let (status, body) = app.post("/v1/auth/oauth/google", None, json!({ "idToken": takeover })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "account_exists", "akun ber-password tidak ditautkan otomatis");

    let apple = id_token(
        "id.nada.player",
        "https://appleid.apple.com",
        "001234.apple",
        Some("relay@privaterelay.appleid.com"),
        None,
    );
    let (status, body) = app.post("/v1/auth/oauth/apple", None, json!({ "idToken": apple, "name": "Bayu" })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["user"]["name"], "Bayu", "nama dari aplikasi dipakai untuk login Apple pertama");
    assert_eq!(app.post("/v1/auth/oauth/facebook", None, json!({ "idToken": "x" })).await.0, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn openapi_docs_and_health(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let (status, spec) = app.get("/v1/openapi.json", None).await;
    assert_eq!(status, StatusCode::OK);
    let paths = spec["paths"].as_object().unwrap();
    for path in [
        "/v1/auth/login",
        "/v1/search",
        "/v1/tracks/{id}/stream",
        "/v1/playlists/{id}",
        "/v1/me/likes/{track_id}",
        "/v1/artist/uploads",
        "/v1/artist/stats",
    ] {
        assert!(paths.contains_key(path), "{path} ada di OpenAPI");
    }
    assert!(spec["components"]["securitySchemes"]["bearer"].is_object());
    assert_eq!(app.raw_get("/docs").await.0, StatusCode::OK);
    assert_eq!(app.raw_get("/healthz").await.0, StatusCode::OK);
    let (status, ready) = app.get("/readyz", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ready["database"], true);
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn auth_endpoints_are_rate_limited(pool: PgPool) {
    let app = TestApp::with_config(pool, |c| c.http.auth_rate_limit = 3).await;
    for _ in 0..3 {
        let request = Request::builder()
            .method(Method::POST)
            .uri("/v1/auth/login")
            .header("content-type", "application/json")
            .header("x-forwarded-for", "203.0.113.9")
            .body(Body::from(json!({ "email": "a@b.id", "password": "salah-salah" }).to_string()))
            .unwrap();
        assert_eq!(app.send(request).await.0, StatusCode::UNAUTHORIZED);
    }
    let blocked = Request::builder()
        .method(Method::POST)
        .uri("/v1/auth/login")
        .header("content-type", "application/json")
        .header("x-forwarded-for", "10.9.8.7, 203.0.113.9")
        .body(Body::from(json!({ "email": "a@b.id", "password": "salah-salah" }).to_string()))
        .unwrap();
    let (status, headers, _) = app.send(blocked).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "alamat palsu di depan tidak mengelabui batas");
    assert_eq!(headers["retry-after"], "60");
    let other_ip = Request::builder()
        .method(Method::POST)
        .uri("/v1/auth/login")
        .header("content-type", "application/json")
        .header("x-forwarded-for", "198.51.100.1")
        .body(Body::from(json!({ "email": "a@b.id", "password": "salah-salah" }).to_string()))
        .unwrap();
    assert_eq!(app.send(other_ip).await.0, StatusCode::UNAUTHORIZED, "IP lain tidak terkena");
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn websocket_sync_relays_state_and_commands(pool: PgPool) {
    use futures::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;

    let app = TestApp::new(pool).await;
    let session = app.signup("dua-perangkat@contoh.id").await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = app.router.clone();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    async fn connect(
        addr: std::net::SocketAddr,
        token: &str,
        device: &str,
        platform: &str,
    ) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
        let (mut ws, _) =
            tokio_tungstenite::connect_async(format!("ws://{addr}/v1/ws/sync?token={token}")).await.unwrap();
        let hello = json!({ "type": "hello", "protocol": 1, "device": { "deviceId": device, "name": device, "platform": platform } });
        ws.send(Message::Text(hello.to_string().into())).await.unwrap();
        ws
    }
    async fn next_of(
        ws: &mut tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
        kind: &str,
    ) -> Value {
        loop {
            let msg = tokio::time::timeout(std::time::Duration::from_secs(5), ws.next())
                .await
                .expect("pesan datang")
                .unwrap()
                .unwrap();
            if let Message::Text(text) = msg {
                let value: Value = serde_json::from_str(text.as_str()).unwrap();
                if value["type"] == kind {
                    return value;
                }
            }
        }
    }

    let mut laptop = connect(addr, &session.token, "laptop", "windows").await;
    let welcome = next_of(&mut laptop, "welcome").await;
    assert_eq!(welcome["devices"].as_array().unwrap().len(), 1);

    let mut phone = connect(addr, &session.token, "hp", "android").await;
    let welcome = next_of(&mut phone, "welcome").await;
    assert_eq!(welcome["devices"].as_array().unwrap().len(), 2);
    let devices = next_of(&mut laptop, "devices").await;
    assert_eq!(devices["devices"].as_array().unwrap().len(), 2, "laptop diberi tahu HP tersambung");

    // Tab kedua di browser yang sama berbagi ID perangkat: dihitung satu, dan menutupnya tidak
    // membuat perangkat itu dianggap terputus.
    let mut second_tab = connect(addr, &session.token, "laptop", "windows").await;
    let welcome = next_of(&mut second_tab, "welcome").await;
    assert_eq!(welcome["devices"].as_array().unwrap().len(), 2);
    assert_eq!(next_of(&mut laptop, "devices").await["devices"].as_array().unwrap().len(), 2);
    second_tab.close(None).await.unwrap();
    let devices = next_of(&mut laptop, "devices").await;
    assert_eq!(devices["devices"].as_array().unwrap().len(), 2);

    let mut queue = nada_core::PlayQueue::new("laptop", 1);
    queue.replace(vec![nada_core::TrackRef::remote("t1", "Ombak", "Arus")], 0, None);
    let state = json!({ "type": "state", "state": {
        "deviceId": "laptop", "isPlaying": true, "positionMs": 42_000,
        "queueRevision": queue.revision(), "queue": serde_json::to_value(&queue).unwrap(),
    }});
    laptop.send(Message::Text(state.to_string().into())).await.unwrap();
    let relayed = next_of(&mut phone, "state").await;
    assert_eq!(relayed["state"]["positionMs"], 42_000);
    assert!(relayed["state"]["updatedAtMs"].as_u64().unwrap() > 0, "waktu server dipasang");
    assert_eq!(relayed["state"]["queue"]["items"][0]["track"]["title"], "Ombak");

    let spoof = json!({ "type": "state", "state": { "deviceId": "laptop", "isPlaying": false, "positionMs": 0, "queueRevision": 0 } });
    phone.send(Message::Text(spoof.to_string().into())).await.unwrap();
    assert_eq!(next_of(&mut phone, "error").await["code"], "device_mismatch");

    let command =
        json!({ "type": "command", "targetDeviceId": "laptop", "command": { "type": "seek", "positionMs": 1000 } });
    phone.send(Message::Text(command.to_string().into())).await.unwrap();
    let received = next_of(&mut laptop, "command").await;
    assert_eq!(received["fromDeviceId"], "hp");
    assert_eq!(received["command"]["positionMs"], 1000);

    // Perangkat yang baru tersambung bisa melanjutkan dari state terakhir.
    let mut tablet = connect(addr, &session.token, "tablet", "ios").await;
    let welcome = next_of(&mut tablet, "welcome").await;
    assert_eq!(welcome["lastState"]["deviceId"], "laptop");
    assert_eq!(welcome["lastState"]["queue"]["items"][0]["track"]["title"], "Ombak");

    let other = app.signup("orang-lain-ws@contoh.id").await;
    let mut stranger = connect(addr, &other.token, "asing", "web").await;
    let welcome = next_of(&mut stranger, "welcome").await;
    assert!(welcome["lastState"].is_null(), "state pengguna lain tidak bocor");

    let bad = tokio_tungstenite::connect_async(format!("ws://{addr}/v1/ws/sync?token=palsu")).await;
    assert!(bad.is_err(), "token tidak valid ditolak sebelum upgrade");
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn websocket_closes_when_the_token_expires(pool: PgPool) {
    use futures::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;

    let app = TestApp::with_config(pool, |config| config.access_ttl = std::time::Duration::from_secs(1)).await;
    let session = app.signup("token-singkat@contoh.id").await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = app.router.clone();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let url = format!("ws://{addr}/v1/ws/sync?token={}", session.token);
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let hello =
        json!({ "type": "hello", "protocol": 1, "device": { "deviceId": "hp", "name": "hp", "platform": "android" } });
    ws.send(Message::Text(hello.to_string().into())).await.unwrap();
    let closed = async {
        while let Some(Ok(message)) = ws.next().await {
            if message.is_close() {
                break;
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), closed)
        .await
        .expect("soket ditutup setelah token kedaluwarsa");
}

/// Endpoint token penyedia tiruan: mencatat permintaan dan membalas ID token yang disiapkan tes.
struct FakeProvider {
    url: String,
    reply: Arc<Mutex<String>>,
    requests: Arc<Mutex<Vec<HashMap<String, String>>>>,
}

impl FakeProvider {
    async fn start() -> Self {
        let reply = Arc::new(Mutex::new(String::new()));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let state = (reply.clone(), requests.clone());
        let router = axum::Router::new().route(
            "/token",
            axum::routing::post(move |axum::Form(form): axum::Form<HashMap<String, String>>| {
                let (reply, requests) = state.clone();
                async move {
                    requests.lock().unwrap().push(form);
                    axum::Json(json!({ "id_token": *reply.lock().unwrap(), "access_token": "abaikan" }))
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/token", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self { url, reply, requests }
    }
}

fn query_of(location: &str) -> HashMap<String, String> {
    url::Url::parse(location).unwrap().query_pairs().into_owned().collect()
}

#[sqlx::test(migrator = "nada_server::MIGRATOR")]
async fn oauth_code_flow_signs_in_without_exposing_secrets(pool: PgPool) {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use sha2::{Digest, Sha256};

    let provider = FakeProvider::start().await;
    let app = TestApp::with_token_url(
        pool,
        |config| {
            config.http.cors_origins = vec!["https://nada.id".into()];
            config.google_web = Some(nada_server::config::GoogleWebClient {
                client_id: "web-google".into(),
                client_secret: "rahasia-google".into(),
            });
            config.apple_web = Some(nada_server::config::AppleWebClient {
                client_id: "web-apple".into(),
                team_id: "TIM1234567".into(),
                key_id: "KUNCI12345".into(),
                private_key: include_str!("fixtures/apple-test-key.p8").into(),
            });
        },
        Some(provider.url.clone()),
    )
    .await;
    assert_eq!(app.get("/v1/auth/oauth/providers", None).await.1, json!({ "google": true, "apple": true }));

    let verifier = "verifier-acak-dari-aplikasi-yang-cukup-panjang";
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier));
    let start = |provider: &str, redirect: &str| {
        format!(
            "/v1/auth/oauth/{provider}/start?redirect_uri={}&code_challenge={challenge}&state=milik-aplikasi",
            url::form_urlencoded::byte_serialize(redirect.as_bytes()).collect::<String>()
        )
    };
    let (status, body) = app.get(&start("google", "https://jahat.id/masuk/selesai"), None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_redirect")));

    // Google: GET callback.
    let begin = async |name: &str| {
        let (status, headers, _) = app.raw_get(&start(name, "https://nada.id/masuk/selesai")).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        query_of(headers["location"].to_str().unwrap())
    };
    let asked = begin("google").await;
    assert_eq!(asked["client_id"], "web-google");
    assert_eq!(asked["redirect_uri"], "http://api.test/v1/auth/oauth/google/callback");
    let back = async |params: &[(&str, &str)]| {
        let query = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(params).finish();
        let (status, headers, _) = app.raw_get(&format!("/v1/auth/oauth/google/callback?{query}")).await;
        (status, headers.get("location").map(|l| query_of(l.to_str().unwrap())).unwrap_or_default())
    };

    let cancelled = back(&[("state", &asked["state"]), ("error", "access_denied")]).await.1;
    assert_eq!((cancelled["error"].as_str(), cancelled["state"].as_str()), ("oauth_cancelled", "milik-aplikasi"));
    let forged = format!("{}x", asked["state"]);
    assert_eq!(back(&[("state", &forged), ("code", "abc")]).await.0, StatusCode::BAD_REQUEST, "state diubah");

    let token = |nonce: &str| {
        id_token("web-google", "https://accounts.google.com", "g-500", Some("alur@gmail.com"), Some(nonce))
    };
    *provider.reply.lock().unwrap() = token("nonce-lain");
    assert_eq!(back(&[("state", &asked["state"]), ("code", "abc")]).await.1["error"], "oauth_failed", "nonce beda");
    *provider.reply.lock().unwrap() = token(&asked["nonce"]);
    let first = back(&[("state", &asked["state"]), ("code", "kode-google")]).await.1;
    assert_eq!(first["state"], "milik-aplikasi");
    let sent = provider.requests.lock().unwrap().last().unwrap().clone();
    assert_eq!((sent["code"].as_str(), sent["client_secret"].as_str()), ("kode-google", "rahasia-google"));

    let redeem = async |code: &str, verifier: &str| {
        app.post("/v1/auth/oauth/token", None, json!({ "code": code, "codeVerifier": verifier })).await
    };
    assert_eq!(redeem(&first["code"], "verifier-penyadap").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(redeem(&first["code"], verifier).await.0, StatusCode::UNAUTHORIZED, "kode hangus setelah salah tukar");
    let second = back(&[("state", &asked["state"]), ("code", "kode-google")]).await.1;
    let (status, session) = redeem(&second["code"], verifier).await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(session["user"]["email"], "alur@gmail.com");
    assert_eq!(redeem(&second["code"], verifier).await.0, StatusCode::UNAUTHORIZED, "sekali pakai");

    // Apple: form_post, rahasia klien berupa JWT, nama hanya ada di formulir.
    let asked = begin("apple").await;
    assert_eq!(asked["response_mode"], "form_post");
    *provider.reply.lock().unwrap() = id_token(
        "web-apple",
        "https://appleid.apple.com",
        "001.apple",
        Some("x9@privaterelay.appleid.com"),
        Some(&asked["nonce"]),
    );
    let form = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("state", &asked["state"])
        .append_pair("code", "kode-apple")
        .append_pair("user", r#"{"name":{"firstName":"Bayu","lastName":"Aji"}}"#)
        .finish();
    let request = Request::builder()
        .method(Method::POST)
        .uri("/v1/auth/oauth/apple/callback")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(form))
        .unwrap();
    let (status, headers, _) = app.send(request).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let code = query_of(headers["location"].to_str().unwrap())["code"].clone();
    let (status, session) = redeem(&code, verifier).await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(session["user"]["name"], "Bayu Aji");
    let secret = provider.requests.lock().unwrap().last().unwrap()["client_secret"].clone();
    let header = jsonwebtoken::decode_header(&secret).unwrap();
    assert_eq!((header.alg, header.kid.as_deref()), (jsonwebtoken::Algorithm::ES256, Some("KUNCI12345")));
}
