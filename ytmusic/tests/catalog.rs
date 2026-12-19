//! Katalog diuji terhadap server tiruan yang menjawab dengan potongan respons asli YouTube Music
//! (Desember 2026). Untuk memeriksa data terbaru, jalankan contoh `katalog`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use nada_ytmusic::{Catalog, Client, Error, Filter, Item, Language, Locale, Op, Trend};
use serde_json::Value;

#[derive(Clone, Default)]
struct Fake {
    calls: Arc<AtomicUsize>,
    down: Arc<AtomicBool>,
}

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{path}"))).unwrap()
}

async fn answer(State(fake): State<Fake>, Path(endpoint): Path<String>, Json(body): Json<Value>) -> Response {
    fake.calls.fetch_add(1, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(20)).await;
    if fake.down.load(Ordering::SeqCst) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let text = |key: &str| body[key].as_str().unwrap_or_default().to_string();
    if let Some(token) = body["continuation"].as_str() {
        assert_eq!(body["context"]["client"]["visitorData"], "pengunjung%3D%3D", "sesi pengunjung ikut dibawa");
        return Json(fixture(&format!("{}-2", token.trim_start_matches("lanjutan-")))).into_response();
    }
    let name = match endpoint.as_str() {
        "browse" => match text("browseId").as_str() {
            "FEmusic_home" => "home",
            "FEmusic_moods_and_genres" => "genres",
            "FEmusic_charts" => "charts",
            "MPREb_N1mNDe0n1Q6" => "album",
            "VLOLAK5uy_n0pnLUPgMYmzXItrgeB4c7bo49jkCNKDY" => "album-audio",
            "VLPLbiasa" => "playlist",
            "VLPLsebagian" => "playlist-unavailable",
            "VLPLpanjang" => "playlist-long",
            "VLLM" => "playlist-private",
            "UCzhVLh7xVyH3MpqO_KY6SYg" => "artist",
            id if id.starts_with("MPTR") => "related",
            _ => "missing",
        },
        "search" if text("params") == "EgWKAQIIAWoKEAkQBRAKEAMQBA==" => "search-songs",
        "search" if text("query").contains("tulus") => "search-track",
        "search" => "search-artist",
        "music/get_search_suggestions" => "suggest",
        "next" => "radio",
        "navigation/resolve_url" => "resolve",
        "music/get_queue" => {
            let wanted: Vec<&str> = body["videoIds"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
            if wanted.iter().any(|id| id.starts_with("hilang")) {
                return StatusCode::NOT_FOUND.into_response();
            }
            let mut value = fixture("queue");
            let id = |node: &Value| node["content"]["playlistPanelVideoRenderer"]["videoId"].clone();
            value["queueDatas"].as_array_mut().unwrap().retain(|node| wanted.iter().any(|w| id(node) == *w));
            return Json(value).into_response();
        }
        other => panic!("alamat tak dikenal: {other}"),
    };
    Json(fixture(name)).into_response()
}

async fn fake() -> (Client, Fake) {
    let fake = Fake::default();
    let router = Router::new().route("/{*endpoint}", post(answer)).with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (Client::with_base(base), fake)
}

fn id() -> Locale {
    Locale::default()
}

#[tokio::test]
async fn home_has_moods_and_continues() {
    let (client, _) = fake().await;
    let first = client.home(&id(), None, None).await.unwrap();
    assert!(first.chips.iter().any(|chip| chip.title == "Fokus" || chip.title == "Bersantai"), "{:?}", first.chips);
    assert!(!first.shelves.is_empty());
    let Item::Track(track) = &first.shelves[0].items[0] else { panic!("rak pertama berisi lagu") };
    assert_eq!(track.id.len(), 11);
    assert!(track.artists[0].id.is_some() && track.album.as_ref().is_some_and(|a| a.id.is_some()));
    assert!(track.plays.as_deref().unwrap().ends_with("pemutaran"));

    let second = client.home(&id(), None, first.next.as_deref()).await.unwrap();
    assert!(!second.shelves.is_empty());
    assert_ne!(first.shelves[0].title, second.shelves[0].title);
}

#[tokio::test]
async fn search_groups_results_and_finds_the_top_one() {
    let (client, _) = fake().await;
    let page = client.search(&id(), "hindia", None, None).await.unwrap();
    let top = page.top.unwrap();
    let Item::Artist(artist) = &top.item else { panic!("hasil teratas artis") };
    assert_eq!((artist.name.as_str(), artist.detail.as_deref()), ("Hindia", Some("11,6\u{a0}jt audiens bulanan")));
    assert!(top.tracks.iter().all(|track| track.artists[0].name == "Hindia"));

    let page = client.search(&id(), "hati-hati di jalan tulus", None, None).await.unwrap();
    let Item::Track(track) = page.top.unwrap().item else { panic!("hasil teratas lagu") };
    assert_eq!(track.title, "Hati-Hati di Jalan");
    assert_eq!(track.duration_ms, Some(242_000));
    assert_eq!(track.artists[0].name, "Tulus");
}

#[tokio::test]
async fn filtered_search_pages_through_songs() {
    let (client, _) = fake().await;
    let first = client.search(&id(), "hindia", Some(Filter::Songs), None).await.unwrap();
    let second = client.search(&id(), "hindia", Some(Filter::Songs), first.next.as_deref()).await.unwrap();
    assert!(!first.tracks.is_empty() && !second.tracks.is_empty());
    assert!(first.tracks.iter().all(|track| !track.video && track.duration_ms.is_some() && track.album.is_some()));
    assert!(first.videos.is_empty() && first.albums.is_empty());
}

#[tokio::test]
async fn suggestions_mix_queries_and_items() {
    let (client, _) = fake().await;
    let found = client.suggest(&id(), "sal priadi").await.unwrap();
    assert!(found.queries.iter().any(|q| q.contains("sal priadi")));
    assert!(matches!(&found.items[0], Item::Artist(artist) if artist.name == "Sal Priadi"));
}

#[tokio::test]
async fn albums_play_the_audio_recordings() {
    let (client, _) = fake().await;
    let album = client.album(&id(), "MPREb_N1mNDe0n1Q6").await.unwrap();
    assert_eq!(album.title, "MARKERS AND SUCH PENS FLASHDISKS");
    assert_eq!(album.detail.as_deref(), Some("Album • 2024"));
    assert_eq!(album.artists[0].name, "Sal Priadi");
    assert!(album.description.is_some());
    assert_eq!(album.tracks[0].id, "fNo-n7JHCD0", "bukan video musiknya (7SqNVv98e8Q)");
    for track in &album.tracks {
        assert!(!track.video, "{}", track.title);
        assert_eq!(track.artists, album.artists);
        assert_eq!(track.image, album.image);
        assert!(track.duration_ms.is_some() && track.plays.is_some());
    }
}

#[tokio::test]
async fn shared_album_links_lead_to_the_album() {
    let (client, _) = fake().await;
    let page = client.playlist(&id(), "OLAK5uy_n0pnLUPgMYmzXItrgeB4c7bo49jkCNKDY").await.unwrap();
    assert_eq!(page.title, "MARKERS AND SUCH PENS FLASHDISKS");
    assert_eq!(page.album_id.as_deref(), Some("MPREb_N1mNDe0n1Q6"));
}

#[tokio::test]
async fn playlists_report_owner_missing_tracks_and_privacy() {
    let (client, _) = fake().await;
    let page = client.playlist(&id(), "PLbiasa").await.unwrap();
    assert_eq!(page.title, "Hindia, Feast, Lomba Sihir");
    assert!(page.author.unwrap().id.is_some());
    assert_eq!(page.detail.as_deref(), Some("504\u{a0}rb x ditonton • 19 lagu • 1 jam, 20 menit"));
    assert!(page.next.is_none() && page.unavailable == 0);

    let partial = client.playlist(&id(), "VLPLsebagian").await.unwrap();
    assert_eq!(partial.unavailable, 3, "lagu yang ditarik dihitung, bukan ditampilkan");
    assert_eq!(partial.tracks.len(), 2);

    assert!(matches!(client.playlist(&id(), "LM").await, Err(Error::Private)));
    assert!(matches!(client.playlist(&id(), "PLhilang").await, Err(Error::NotFound)));
}

#[tokio::test]
async fn long_playlists_continue() {
    let (client, _) = fake().await;
    let first = client.playlist(&id(), "PLpanjang").await.unwrap();
    let more = client.playlist_more(&id(), &first.next.expect("ada sambungan")).await.unwrap();
    assert!(!more.tracks.is_empty());
    assert_ne!(first.tracks[0].id, more.tracks[0].id);
    assert!(more.next.is_none());
}

#[tokio::test]
async fn artists_have_songs_releases_and_fans() {
    let (client, _) = fake().await;
    let artist = client.artist(&id(), "UCzhVLh7xVyH3MpqO_KY6SYg").await.unwrap();
    assert_eq!(artist.name, "Hindia");
    assert_eq!(artist.detail.as_deref(), Some("11,6\u{a0}jt audiens bulanan"));
    assert!(artist.top_tracks_id.unwrap().starts_with("OLAK5uy_"));
    assert!(!artist.top_tracks.is_empty());
    let shelf = |title: &str| artist.shelves.iter().find(|s| s.title == title).unwrap_or_else(|| panic!("{title}"));
    assert!(matches!(&shelf("Album").items[0], Item::Album(album) if album.explicit));
    assert!(shelf("Single & EP").more.as_ref().unwrap().id.starts_with("MPAD"));
    assert!(matches!(shelf("Penggemar mungkin juga suka").items[0], Item::Artist(_)));
}

#[tokio::test]
async fn genres_and_charts() {
    let (client, _) = fake().await;
    let groups = client.genres(&id()).await.unwrap();
    assert_eq!(groups.len(), 2);
    assert!(groups[0].items[0].color.as_deref().unwrap().starts_with('#'));

    let charts = client.charts(&id()).await.unwrap();
    assert!(charts.countries.starts_with(&["ID".into(), "ZZ".into()]));
    assert!(matches!(&charts.shelves[0].items[0], Item::Playlist(p) if p.title.contains("Indonesia")));
    let Item::Artist(first) = &charts.shelves[1].items[0] else { panic!("artis teratas") };
    assert_eq!((first.rank, first.trend), (Some(1), Some(Trend::Same)));
}

#[tokio::test]
async fn radio_starts_with_the_requested_track() {
    let (client, _) = fake().await;
    let radio = client.radio(&id(), "zGZ0gKWQc7s", None).await.unwrap();
    assert_eq!(radio.tracks[0].id, "zGZ0gKWQc7s");
    assert_eq!(radio.tracks[0].duration_ms, Some(374_000));
    assert!(radio.next.is_some());
    let related = client.related(&id(), "zGZ0gKWQc7s").await.unwrap();
    assert!(related.shelves.iter().any(|s| matches!(s.items[0], Item::Artist(_))));
}

#[tokio::test]
async fn one_missing_id_does_not_spoil_the_batch() {
    let (client, _) = fake().await;
    let ids = ["zGZ0gKWQc7s", "hilang_0001", "5F28ye50-Kc", "hilang_0002"].map(String::from);
    let found: Vec<String> = client.tracks(&id(), &ids).await.unwrap().into_iter().map(|t| t.id).collect();
    assert_eq!(found, ["zGZ0gKWQc7s", "5F28ye50-Kc"], "urutannya tetap");
}

#[tokio::test]
async fn bad_input_never_reaches_youtube() {
    let (client, fake) = fake().await;
    let blank = "   ".to_string();
    let control = "a\u{0}b".to_string();
    let bad = [
        Op::Search { query: blank.clone(), filter: None, next: None },
        Op::Suggest { query: control },
        Op::Album { id: "PLbukan-album".into() },
        Op::Browse { id: "FEmusic_liked_playlists".into(), params: None },
        Op::Playlist { id: "../rahasia".into() },
        Op::Resolve { url: "https://contoh.id/@nama".into() },
        Op::Tracks { ids: vec![] },
    ];
    for op in bad {
        assert!(matches!(client.json(&op, &id()).await, Err(Error::Invalid)), "{op:?}");
    }
    let country = Locale { language: Language::En, country: "id".into() };
    assert!(matches!(client.json(&Op::Genres, &country).await, Err(Error::Invalid)));
    assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn cache_shares_calls_and_survives_an_outage() {
    let (client, fake) = fake().await;
    let catalog = Arc::new(Catalog::new(client));
    let ask = |catalog: Arc<Catalog>| async move { catalog.json(Op::Genres, id()).await };
    let (a, b, c) = tokio::join!(ask(catalog.clone()), ask(catalog.clone()), ask(catalog.clone()));
    assert!(a.unwrap() == b.unwrap() && c.is_ok());
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1, "tiga permintaan bersamaan, satu panggilan");

    fake.down.store(true, Ordering::SeqCst);
    assert!(catalog.json(Op::Genres, id()).await.is_ok(), "masih dari cache");
    catalog.expire_all();
    assert!(catalog.json(Op::Genres, id()).await.is_ok(), "jawaban lama dipakai selama YouTube menolak");
    assert!(matches!(catalog.json(Op::Charts, id()).await, Err(Error::Busy)), "tanpa cadangan, galatnya tampil");

    fake.down.store(false, Ordering::SeqCst);
    let before = fake.calls.load(Ordering::SeqCst);
    assert!(catalog.json(Op::Genres, id()).await.is_ok());
    assert_eq!(fake.calls.load(Ordering::SeqCst), before + 1, "langsung diperbarui begitu pulih");
}
