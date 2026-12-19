//! Klien REST Meilisearch untuk pencarian katalog yang toleran salah ketik.
//!
//! Hanya lagu dan album yang sudah dirilis yang muncul: setiap dokumen membawa `release_ts` dan
//! kueri selalu memfilter `release_ts <= sekarang`, sehingga rilis terjadwal otomatis muncul tepat
//! waktu tanpa job tambahan.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use url::Url;

#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    #[error("Meilisearch membalas {status}: {body}")]
    Remote { status: u16, body: String },
    #[error("gagal menghubungi Meilisearch: {0}")]
    Http(#[from] reqwest::Error),
    #[error("URL Meilisearch tidak valid: {0}")]
    Url(#[from] url::ParseError),
    #[error("task Meilisearch {0} gagal: {1}")]
    TaskFailed(u64, String),
    #[error("task Meilisearch {0} belum selesai")]
    TaskTimeout(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexName {
    Tracks,
    Artists,
    Albums,
    Playlists,
}

impl IndexName {
    fn suffix(self) -> &'static str {
        match self {
            Self::Tracks => "tracks",
            Self::Artists => "artists",
            Self::Albums => "albums",
            Self::Playlists => "playlists",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackDoc {
    pub id: String,
    pub title: String,
    pub artist_id: String,
    pub artist_name: String,
    pub album_id: String,
    pub album_title: String,
    pub cover_url: Option<String>,
    pub duration_ms: i64,
    pub explicit: bool,
    pub release_ts: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlbumDoc {
    pub id: String,
    pub title: String,
    pub artist_id: String,
    pub artist_name: String,
    pub cover_url: Option<String>,
    pub album_type: String,
    pub release_ts: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArtistDoc {
    pub id: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaylistDoc {
    pub id: String,
    pub title: String,
    pub owner_name: String,
    pub cover_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchResults {
    pub tracks: Vec<TrackDoc>,
    pub artists: Vec<ArtistDoc>,
    pub albums: Vec<AlbumDoc>,
    pub playlists: Vec<PlaylistDoc>,
}

#[derive(Debug, Deserialize)]
struct TaskInfo {
    #[serde(rename = "taskUid")]
    task_uid: u64,
}

pub struct SearchClient {
    http: reqwest::Client,
    base: Url,
    api_key: Option<String>,
    prefix: String,
}

impl SearchClient {
    /// `prefix` membedakan indeks antarlingkungan (misalnya `nada` dan `nada_test`).
    pub fn new(url: &str, api_key: Option<String>, prefix: &str) -> Result<Self, SearchError> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()?;
        let base = Url::parse(&format!("{}/", url.trim_end_matches('/')))?;
        Ok(Self { http, base, api_key, prefix: prefix.to_string() })
    }

    pub fn index_uid(&self, index: IndexName) -> String {
        format!("{}_{}", self.prefix, index.suffix())
    }

    fn request(&self, method: reqwest::Method, path: &str) -> Result<reqwest::RequestBuilder, SearchError> {
        let url = self.base.join(path)?;
        let builder = self.http.request(method, url);
        Ok(match &self.api_key {
            Some(key) => builder.bearer_auth(key),
            None => builder,
        })
    }

    async fn send<T: DeserializeOwned>(&self, builder: reqwest::RequestBuilder) -> Result<T, SearchError> {
        let response = builder.send().await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(SearchError::Remote { status: status.as_u16(), body: body.chars().take(500).collect() });
        }
        Ok(response.json().await?)
    }

    pub async fn healthy(&self) -> bool {
        match self.request(reqwest::Method::GET, "health") {
            Ok(req) => req.send().await.is_ok_and(|r| r.status().is_success()),
            Err(_) => false,
        }
    }

    /// Buat indeks (bila belum ada) dan atur atribut yang dicari dan difilter.
    pub async fn configure(&self) -> Result<Vec<u64>, SearchError> {
        let settings = [
            (
                IndexName::Tracks,
                json!({
                    "searchableAttributes": ["title", "artist_name", "album_title"],
                    "filterableAttributes": ["release_ts", "artist_id", "album_id"],
                    "displayedAttributes": ["*"],
                }),
            ),
            (
                IndexName::Albums,
                json!({
                    "searchableAttributes": ["title", "artist_name"],
                    "filterableAttributes": ["release_ts", "artist_id"],
                }),
            ),
            (IndexName::Artists, json!({ "searchableAttributes": ["name"] })),
            (IndexName::Playlists, json!({ "searchableAttributes": ["title", "owner_name"] })),
        ];
        let mut tasks = Vec::new();
        for (index, body) in settings {
            let uid = self.index_uid(index);
            let create =
                self.request(reqwest::Method::POST, "indexes")?.json(&json!({ "uid": uid, "primaryKey": "id" }));
            let created: TaskInfo = self.send(create).await?;
            tasks.push(created.task_uid);
            let update = self.request(reqwest::Method::PATCH, &format!("indexes/{uid}/settings"))?.json(&body);
            let updated: TaskInfo = self.send(update).await?;
            tasks.push(updated.task_uid);
        }
        Ok(tasks)
    }

    pub async fn upsert<T: Serialize>(&self, index: IndexName, docs: &[T]) -> Result<Option<u64>, SearchError> {
        if docs.is_empty() {
            return Ok(None);
        }
        let path = format!("indexes/{}/documents?primaryKey=id", self.index_uid(index));
        let info: TaskInfo = self.send(self.request(reqwest::Method::POST, &path)?.json(docs)).await?;
        Ok(Some(info.task_uid))
    }

    pub async fn delete(&self, index: IndexName, ids: &[String]) -> Result<Option<u64>, SearchError> {
        if ids.is_empty() {
            return Ok(None);
        }
        let path = format!("indexes/{}/documents/delete-batch", self.index_uid(index));
        let info: TaskInfo = self.send(self.request(reqwest::Method::POST, &path)?.json(ids)).await?;
        Ok(Some(info.task_uid))
    }

    /// Cari di keempat indeks sekaligus dengan satu permintaan multi-search.
    pub async fn search(&self, query: &str, limit: usize, now_ts: i64) -> Result<SearchResults, SearchError> {
        let released = format!("release_ts <= {now_ts}");
        let body = json!({
            "queries": [
                { "indexUid": self.index_uid(IndexName::Tracks), "q": query, "limit": limit, "filter": released },
                { "indexUid": self.index_uid(IndexName::Artists), "q": query, "limit": limit },
                { "indexUid": self.index_uid(IndexName::Albums), "q": query, "limit": limit, "filter": released },
                { "indexUid": self.index_uid(IndexName::Playlists), "q": query, "limit": limit },
            ]
        });
        #[derive(Deserialize)]
        struct Multi {
            results: Vec<Hits>,
        }
        #[derive(Deserialize)]
        struct Hits {
            hits: Vec<serde_json::Value>,
        }
        let multi: Multi = self.send(self.request(reqwest::Method::POST, "multi-search")?.json(&body)).await?;
        let mut results = multi.results.into_iter().map(|r| r.hits);
        let mut take = || results.next().unwrap_or_default();
        Ok(SearchResults {
            tracks: parse_hits(take()),
            artists: parse_hits(take()),
            albums: parse_hits(take()),
            playlists: parse_hits(take()),
        })
    }

    /// Tunggu task asinkron selesai. Dipakai tes dan perintah reindex.
    pub async fn wait_for_task(&self, task_uid: u64, timeout: Duration) -> Result<(), SearchError> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let task: serde_json::Value =
                self.send(self.request(reqwest::Method::GET, &format!("tasks/{task_uid}"))?).await?;
            match task["status"].as_str() {
                Some("succeeded") => return Ok(()),
                Some("failed") => {
                    let code = task["error"]["code"].as_str().unwrap_or("unknown");
                    // Membuat indeks yang sudah ada bukan kegagalan yang perlu dilaporkan.
                    if code == "index_already_exists" {
                        return Ok(());
                    }
                    return Err(SearchError::TaskFailed(task_uid, task["error"]["message"].to_string()));
                }
                Some("canceled") => return Err(SearchError::TaskFailed(task_uid, "dibatalkan".into())),
                _ => {}
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(SearchError::TaskTimeout(task_uid));
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

fn parse_hits<T: DeserializeOwned>(hits: Vec<serde_json::Value>) -> Vec<T> {
    hits.into_iter()
        .filter_map(|hit| match serde_json::from_value(hit) {
            Ok(doc) => Some(doc),
            Err(err) => {
                tracing::warn!(%err, "dokumen pencarian diabaikan karena bentuknya tidak cocok");
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_uids_use_prefix() {
        let client = SearchClient::new("http://localhost:7700/", None, "nada").unwrap();
        assert_eq!(client.index_uid(IndexName::Tracks), "nada_tracks");
        assert_eq!(client.base.as_str(), "http://localhost:7700/");
    }

    /// Butuh Meilisearch: `MEILI_URL=http://127.0.0.1:7700 cargo test -p nada-infra -- --ignored`.
    #[tokio::test]
    #[ignore = "butuh Meilisearch"]
    async fn indexes_and_finds_released_tracks_with_typos() {
        let url = std::env::var("MEILI_URL").unwrap_or_else(|_| "http://127.0.0.1:7700".into());
        let key = std::env::var("MEILI_KEY").ok();
        let prefix = format!("t{}", uuid::Uuid::new_v4().simple());
        let client = SearchClient::new(&url, key, &prefix).unwrap();
        assert!(client.healthy().await);
        for task in client.configure().await.unwrap() {
            client.wait_for_task(task, Duration::from_secs(10)).await.unwrap();
        }
        let track = |id: &str, title: &str, release_ts: i64| TrackDoc {
            id: id.into(),
            title: title.into(),
            artist_id: "a1".into(),
            artist_name: "Arus Selatan".into(),
            album_id: "al1".into(),
            album_title: "Pesisir".into(),
            cover_url: None,
            duration_ms: 200_000,
            explicit: false,
            release_ts,
        };
        let task = client
            .upsert(IndexName::Tracks, &[track("1", "Ombak Pagi", 100), track("2", "Ombak Masa Depan", 9_999_999_999)])
            .await
            .unwrap()
            .unwrap();
        client.wait_for_task(task, Duration::from_secs(10)).await.unwrap();
        let artist = ArtistDoc { id: "a1".into(), name: "Arus Selatan".into(), avatar_url: None, verified: true };
        let task = client.upsert(IndexName::Artists, &[artist]).await.unwrap().unwrap();
        client.wait_for_task(task, Duration::from_secs(10)).await.unwrap();

        // Meilisearch baru menoleransi salah ketik pada kata minimal 5 huruf.
        assert!(client.search("ombk", 10, 1_000).await.unwrap().tracks.is_empty());
        let results = client.search("ombek", 10, 1_000).await.unwrap();
        assert_eq!(results.tracks.len(), 1, "rilis masa depan tidak tampil: {:?}", results.tracks);
        assert_eq!(results.tracks[0].title, "Ombak Pagi");
        let results = client.search("arus selatn", 10, 1_000).await.unwrap();
        assert_eq!(results.artists.len(), 1);

        let task = client.delete(IndexName::Tracks, &["1".into()]).await.unwrap().unwrap();
        client.wait_for_task(task, Duration::from_secs(10)).await.unwrap();
        assert!(client.search("ombak", 10, 1_000).await.unwrap().tracks.is_empty());

        for index in [IndexName::Tracks, IndexName::Artists, IndexName::Albums, IndexName::Playlists] {
            let req = client.request(reqwest::Method::DELETE, &format!("indexes/{}", client.index_uid(index))).unwrap();
            let _ = req.send().await;
        }
    }
}
