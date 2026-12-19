use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use time::OffsetDateTime;

use crate::model::*;
use crate::op::{Filter, Locale, Op, video_id};
use crate::{Error, parse};

const API: &str = "https://music.youtube.com/youtubei/v1/";

/// Nama umum, tanpa nama proyek atau alamat pemiliknya.
const USER_AGENT: &str = concat!("web-music-player/", env!("CARGO_PKG_VERSION"));

/// Klien katalog tanpa akun. Tidak menyimpan cookie dan tidak mengirim data pendengar.
pub struct Client {
    http: reqwest::Client,
    base: String,
}

impl Default for Client {
    fn default() -> Self {
        Self::with_base(API)
    }
}

impl Client {
    /// Arahkan ke server lain, untuk tes.
    pub fn with_base(base: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(12))
            .build()
            .expect("pengaturan klien HTTP tetap");
        Self { http, base: base.into() }
    }

    /// Jalankan satu permintaan dan kembalikan hasilnya sebagai JSON.
    pub async fn json(&self, op: &Op, locale: &Locale) -> Result<String, Error> {
        op.validate()?;
        locale.validate()?;
        match op {
            Op::Home { params, next } => encode(self.home(locale, params.as_deref(), next.as_deref()).await?),
            Op::Search { query, filter, next } => encode(self.search(locale, query, *filter, next.as_deref()).await?),
            Op::Suggest { query } => encode(self.suggest(locale, query).await?),
            Op::Album { id } => encode(self.album(locale, id).await?),
            Op::Playlist { id } => encode(self.playlist(locale, id).await?),
            Op::PlaylistMore { next } => encode(self.playlist_more(locale, next).await?),
            Op::Artist { id } => encode(self.artist(locale, id).await?),
            Op::Browse { id, params } => encode(self.browse(locale, id, params.as_deref()).await?),
            Op::Genres => encode(self.genres(locale).await?),
            Op::Charts => encode(self.charts(locale).await?),
            Op::Radio { id, next } => encode(self.radio(locale, id, next.as_deref()).await?),
            Op::Related { id } => encode(self.related(locale, id).await?),
            Op::Tracks { ids } => encode(self.tracks(locale, ids).await?),
            Op::Resolve { url } => encode(self.resolve(locale, url).await?),
        }
    }

    pub async fn home(&self, locale: &Locale, params: Option<&str>, next: Option<&str>) -> Result<HomePage, Error> {
        let (value, visitor) = match next {
            Some(next) => self.resume("browse", locale, next).await?,
            None => self.page("browse", locale, json!({ "browseId": "FEmusic_home", "params": params })).await?,
        };
        let mut page = parse::home(&value);
        page.next = page.next.map(|token| join_next(&visitor, &token));
        Ok(page)
    }

    pub async fn search(
        &self,
        locale: &Locale,
        query: &str,
        filter: Option<Filter>,
        next: Option<&str>,
    ) -> Result<SearchPage, Error> {
        let (value, visitor) = match next {
            Some(next) => self.resume("search", locale, next).await?,
            None => {
                let body = json!({ "query": query.trim(), "params": filter.map(Filter::params) });
                self.page("search", locale, body).await?
            }
        };
        let mut page = parse::search(&value);
        page.next = page.next.map(|token| join_next(&visitor, &token));
        Ok(page)
    }

    pub async fn suggest(&self, locale: &Locale, query: &str) -> Result<Suggestions, Error> {
        let value = self.call("music/get_search_suggestions", locale, None, json!({ "input": query })).await?;
        Ok(parse::suggestions(&value))
    }

    pub async fn album(&self, locale: &Locale, id: &str) -> Result<AlbumPage, Error> {
        let (value, _) = self.page("browse", locale, json!({ "browseId": id })).await?;
        let mut page = parse::album(&value, id).ok_or(Error::Changed)?;
        if page.tracks.iter().any(|track| track.video)
            && let Some(playlist) = &page.playlist_id
        {
            // Tanpa versi audio, album tetap bisa diputar dengan video musiknya.
            match self.playlist(locale, playlist).await {
                Ok(audio) => parse::use_audio_versions(&mut page, &audio.tracks),
                Err(err) => tracing::debug!(%err, id, "versi audio album tidak tersedia"),
            }
        }
        Ok(page)
    }

    pub async fn playlist(&self, locale: &Locale, id: &str) -> Result<PlaylistPage, Error> {
        let id = id.strip_prefix("VL").unwrap_or(id);
        let (value, visitor) = self.page("browse", locale, json!({ "browseId": format!("VL{id}") })).await?;
        let Some(mut page) = parse::playlist(&value, id) else {
            // Halaman yang hanya berisi ajakan masuk: daftar pribadi milik sebuah akun.
            return Err(if parse::find(&value, "messageRenderer").is_some() { Error::Private } else { Error::Changed });
        };
        page.next = page.next.map(|token| join_next(&visitor, &token));
        Ok(page)
    }

    pub async fn playlist_more(&self, locale: &Locale, next: &str) -> Result<PlaylistMore, Error> {
        let (value, visitor) = self.resume("browse", locale, next).await?;
        let mut page = parse::playlist_more(&value);
        page.next = page.next.map(|token| join_next(&visitor, &token));
        Ok(page)
    }

    pub async fn artist(&self, locale: &Locale, id: &str) -> Result<ArtistPage, Error> {
        let (value, _) = self.page("browse", locale, json!({ "browseId": id })).await?;
        parse::artist(&value, id).ok_or(Error::Changed)
    }

    pub async fn browse(&self, locale: &Locale, id: &str, params: Option<&str>) -> Result<BrowsePage, Error> {
        let (value, _) = self.page("browse", locale, json!({ "browseId": id, "params": params })).await?;
        Ok(parse::browse(&value))
    }

    pub async fn genres(&self, locale: &Locale) -> Result<Vec<GenreGroup>, Error> {
        let (value, _) = self.page("browse", locale, json!({ "browseId": "FEmusic_moods_and_genres" })).await?;
        Ok(parse::genres(&value))
    }

    /// Tangga lagu untuk negara di `locale`. `ZZ` berarti dunia.
    pub async fn charts(&self, locale: &Locale) -> Result<ChartsPage, Error> {
        let body = json!({ "browseId": "FEmusic_charts", "formData": { "selectedValues": [locale.country] } });
        // Bahasa dan isi halaman mengikuti negara pendengar, yang tidak bisa diisi "dunia".
        let viewer = Locale { country: if locale.country == "ZZ" { "US" } else { &locale.country }.into(), ..*locale };
        let (value, _) = self.page("browse", &viewer, body).await?;
        Ok(parse::charts(&value))
    }

    pub async fn radio(&self, locale: &Locale, id: &str, next: Option<&str>) -> Result<Radio, Error> {
        let (value, visitor) = match next {
            Some(next) => self.resume("next", locale, next).await?,
            None => self.page("next", locale, radio_request(id)).await?,
        };
        let mut page = parse::radio(&value);
        page.next = page.next.map(|token| join_next(&visitor, &token));
        if page.tracks.is_empty() && next.is_none() && video_id(id) {
            // Unggahan biasa di luar katalog musik tidak punya radio, tetapi tetap bisa diputar.
            page.tracks = self.tracks(locale, &[id.to_string()]).await?;
        }
        Ok(page)
    }

    pub async fn related(&self, locale: &Locale, id: &str) -> Result<BrowsePage, Error> {
        let value = self.call("next", locale, None, radio_request(id)).await?;
        let Some(page_id) = parse::related_id(&value) else { return Ok(BrowsePage::default()) };
        let (value, _) = self.page("browse", locale, json!({ "browseId": page_id })).await?;
        Ok(parse::browse(&value))
    }

    /// ID yang sudah tidak ada dilewati, jadi hasilnya bisa lebih pendek dari `ids`.
    pub async fn tracks(&self, locale: &Locale, ids: &[String]) -> Result<Vec<Track>, Error> {
        // YouTube menolak seluruh daftar bila satu ID saja tidak ada, jadi daftar yang ditolak dibelah
        // sampai ID yang hilang terpisah.
        let mut pending = vec![ids.to_vec()];
        let mut found = Vec::with_capacity(ids.len());
        while let Some(batch) = pending.pop() {
            match self.call("music/get_queue", locale, None, json!({ "videoIds": batch })).await {
                Ok(value) => found.extend(parse::queue_tracks(&value)),
                Err(Error::NotFound) if batch.len() > 1 => {
                    let (left, right) = batch.split_at(batch.len() / 2);
                    pending.push(right.to_vec());
                    pending.push(left.to_vec());
                }
                Err(Error::NotFound) => {}
                Err(err) => return Err(err),
            }
        }
        Ok(found)
    }

    pub async fn resolve(&self, locale: &Locale, url: &str) -> Result<Resolved, Error> {
        let value = self.call("navigation/resolve_url", locale, None, json!({ "url": url })).await?;
        parse::resolved(&value).ok_or(Error::NotFound)
    }

    /// Halaman pertama beserta sesi pengunjungnya, yang dibutuhkan untuk meminta sambungannya.
    async fn page(&self, endpoint: &str, locale: &Locale, body: Value) -> Result<(Value, String), Error> {
        let value = self.call(endpoint, locale, None, body).await?;
        let visitor = parse::visitor(&value).unwrap_or_default().to_string();
        Ok((value, visitor))
    }

    async fn resume(&self, endpoint: &str, locale: &Locale, next: &str) -> Result<(Value, String), Error> {
        let (visitor, token) = next.split_once('~').ok_or(Error::Invalid)?;
        let value = self.call(endpoint, locale, Some(visitor), json!({ "continuation": token })).await?;
        Ok((value, visitor.to_string()))
    }

    async fn call(
        &self,
        endpoint: &str,
        locale: &Locale,
        visitor: Option<&str>,
        mut body: Value,
    ) -> Result<Value, Error> {
        let today = OffsetDateTime::now_utc().date();
        // Versi situs web berganti hampir setiap hari; tanggal hari ini selalu diterima.
        let version = format!("1.{}{:02}{:02}.01.00", today.year(), u8::from(today.month()), today.day());
        body["context"] = json!({
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": version,
                "hl": locale.language.code(),
                "gl": locale.country,
                "visitorData": visitor.filter(|v| !v.is_empty()),
            },
        });
        let url = format!("{}{endpoint}?prettyPrint=false", self.base);
        let mut attempt = 0;
        let response = loop {
            attempt += 1;
            match self.http.post(&url).json(&body).send().await {
                Ok(response) if response.status().is_server_error() && attempt < 2 => {}
                Ok(response) => break response,
                Err(err) if attempt < 2 && !err.is_timeout() => tracing::debug!(%err, "katalog diulang"),
                Err(err) => return Err(Error::Network(err)),
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        match response.status().as_u16() {
            200..=299 => {}
            404 => return Err(Error::NotFound),
            403 | 429 => return Err(Error::Busy),
            400 => return Err(Error::Invalid),
            _ => return Err(Error::Changed),
        }
        let value: Value = response.json().await.map_err(Error::Network)?;
        if parse::is_empty(&value) { Err(Error::NotFound) } else { Ok(value) }
    }
}

fn encode(page: impl Serialize) -> Result<String, Error> {
    serde_json::to_string(&page).map_err(|_| Error::Changed)
}

fn join_next(visitor: &str, token: &str) -> String {
    format!("{visitor}~{token}")
}

fn radio_request(id: &str) -> Value {
    let common = json!({
        "enablePersistentPlaylistPanel": true,
        "isAudioOnly": true,
        "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
        "params": "wAEB",
    });
    let mut body = common;
    if video_id(id) {
        body["videoId"] = id.into();
        body["playlistId"] = format!("RDAMVM{id}").into();
    } else {
        body["playlistId"] = format!("RDAMPL{id}").into();
    }
    body
}
