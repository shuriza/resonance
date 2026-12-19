//! Katalog YouTube Music lewat HTTP, pada server tanpa database. YouTube-nya tiruan; pengurai
//! jawabannya diuji di crate `nada-ytmusic`.

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use http_body_util::BodyExt;
use nada_server::config::HttpConfig;
use nada_ytmusic::Client;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn youtube(Json(body): Json<Value>) -> (StatusCode, Json<Value>) {
    let name = match body["browseId"].as_str().unwrap_or_default() {
        "FEmusic_moods_and_genres" => "genres",
        "VLLM" => "playlist-private",
        "FEmusic_charts" => return (StatusCode::TOO_MANY_REQUESTS, Json(json!({}))),
        _ => "missing",
    };
    let path = format!("{}/../ytmusic/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    (StatusCode::OK, Json(value))
}

async fn server(adjust: impl FnOnce(&mut HttpConfig)) -> Router {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, Router::new().route("/browse", post(youtube))).await.unwrap() });
    let mut http = HttpConfig {
        bind: "127.0.0.1:0".parse().unwrap(),
        cors_origins: Vec::new(),
        trusted_proxies: 1,
        auth_rate_limit: 10,
        catalog_rate_limit: 100,
        web_dir: None,
    };
    adjust(&mut http);
    nada_server::routes::catalog_only(&http, Client::with_base(base))
}

async fn get(app: &Router, uri: &str, ip: &str) -> (StatusCode, HeaderMap, String) {
    let request = Request::builder().uri(uri).header("x-forwarded-for", ip).body(Body::empty()).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8_lossy(&body).into_owned())
}

fn code(body: &str) -> Value {
    serde_json::from_str::<Value>(body).unwrap()["error"]["code"].clone()
}

#[tokio::test]
async fn catalog_works_without_a_database() {
    let app = server(|_| {}).await;
    let (status, headers, body) = get(&app, "/v1/yt/genres?hl=id&gl=ID", "1.1.1.1").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(headers["content-type"], "application/json");
    assert!(headers["cache-control"].to_str().unwrap().starts_with("public, max-age="));
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap()[1]["title"], "Genre");

    let (_, _, features) = get(&app, "/v1/features", "1.1.1.1").await;
    assert_eq!(features, r#"{"accounts":false}"#);
    assert_eq!(get(&app, "/healthz", "1.1.1.1").await.0, StatusCode::OK);
    assert_eq!(get(&app, "/v1/me", "1.1.1.1").await.0, StatusCode::NOT_FOUND, "akun memang tidak ada");
}

#[tokio::test]
async fn catalog_errors_have_stable_codes() {
    let app = server(|_| {}).await;
    let cases = [
        ("/v1/yt/playlists/LM", StatusCode::FORBIDDEN, "private_playlist"),
        ("/v1/yt/playlists/PLtidakada", StatusCode::NOT_FOUND, "not_found"),
        ("/v1/yt/charts", StatusCode::SERVICE_UNAVAILABLE, "catalog_busy"),
        ("/v1/yt/search?q=%20", StatusCode::BAD_REQUEST, "invalid_input"),
        ("/v1/yt/search", StatusCode::BAD_REQUEST, "invalid_query"),
        ("/v1/yt/genres?gl=indonesia", StatusCode::BAD_REQUEST, "invalid_input"),
        ("/v1/yt/browse/FEmusic_library", StatusCode::BAD_REQUEST, "invalid_input"),
    ];
    for (uri, expected, expected_code) in cases {
        let (status, _, body) = get(&app, uri, "1.1.1.1").await;
        assert_eq!((status, code(&body)), (expected, expected_code.into()), "{uri}");
    }
}

#[tokio::test]
async fn one_address_cannot_use_up_the_quota() {
    let app = server(|http| http.catalog_rate_limit = 2).await;
    for _ in 0..2 {
        assert_eq!(get(&app, "/v1/yt/genres", "1.1.1.1").await.0, StatusCode::OK);
    }
    let (status, headers, body) = get(&app, "/v1/yt/genres", "1.1.1.1").await;
    assert_eq!((status, code(&body)), (StatusCode::TOO_MANY_REQUESTS, "rate_limited".into()));
    assert_eq!(headers["retry-after"], "60");
    assert_eq!(get(&app, "/v1/yt/genres", "2.2.2.2").await.0, StatusCode::OK);
    assert_eq!(get(&app, "/healthz", "1.1.1.1").await.0, StatusCode::OK);
}

#[tokio::test]
async fn one_process_also_serves_the_web_app() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("_app/immutable")).unwrap();
    std::fs::write(dir.path().join("index.html"), "<title>Nada</title>").unwrap();
    std::fs::write(dir.path().join("_app/immutable/a.js"), "1").unwrap();
    let app = server(|http| http.web_dir = Some(dir.path().into())).await;

    for page in ["/", "/playlist/PLx", "/pustaka"] {
        let (status, headers, body) = get(&app, page, "1.1.1.1").await;
        assert_eq!((status, body.as_str()), (StatusCode::OK, "<title>Nada</title>"), "{page}");
        assert_eq!(headers["cache-control"], "no-cache");
        assert_eq!(headers["referrer-policy"], "strict-origin-when-cross-origin");
    }
    let (_, headers, _) = get(&app, "/_app/immutable/a.js", "1.1.1.1").await;
    assert!(headers["cache-control"].to_str().unwrap().contains("immutable"));
    assert_eq!(get(&app, "/v1/yt/genres", "1.1.1.1").await.0, StatusCode::OK, "API tidak tertutup halaman web");
    assert_eq!(get(&app, "/v1/me", "1.1.1.1").await.0, StatusCode::NOT_FOUND, "dan sebaliknya");
}
