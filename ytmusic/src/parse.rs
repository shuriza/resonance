//! Pengurai jawaban InnerTube, API internal yang dipakai situs YouTube Music sendiri.
//!
//! Bentuknya tidak didokumentasikan dan bisa berubah, jadi pengurai ini longgar: ia mengenali
//! potongan (`renderer`) menurut namanya, melewati yang tidak dikenal, dan menentukan jenis teks dari
//! tautannya, bukan dari urutannya.

use serde_json::Value;

use crate::model::*;

/// Ambil node lewat jalur `a/b/0/c`.
pub(crate) fn at<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('/').try_fold(value, |node, key| match node {
        Value::Array(items) => items.get(key.parse::<usize>().ok()?),
        _ => node.get(key),
    })
}

/// Node pertama bernama `key`, dicari sampai ke dalam.
pub(crate) fn find<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|child| find(child, key))),
        Value::Array(items) => items.iter().find_map(|child| find(child, key)),
        _ => None,
    }
}

fn string<'a>(value: &'a Value, path: &str) -> Option<&'a str> {
    at(value, path)?.as_str()
}

fn list<'a>(value: &'a Value, path: &str) -> &'a [Value] {
    at(value, path).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn runs<'a>(value: &'a Value, path: &str) -> &'a [Value] {
    at(value, path).map_or(&[], |node| list(node, "runs"))
}

fn run_text(run: &Value) -> &str {
    string(run, "text").unwrap_or_default()
}

fn join(runs: &[Value]) -> String {
    runs.iter().map(run_text).collect::<String>().trim().to_string()
}

fn text(value: &Value, path: &str) -> Option<String> {
    Some(join(runs(value, path))).filter(|text| !text.is_empty())
}

/// Potongan teks yang dipisahkan " • ".
fn segments(runs: &[Value]) -> Vec<&[Value]> {
    runs.split(|run| run_text(run).trim() == "•").filter(|part| !join(part).is_empty()).collect()
}

const PAGE_TYPE: &str = "browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType";
const VIDEO_TYPE: &str = "watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType";

/// Arti satu potongan teks di bawah judul.
enum Part {
    People(Vec<Link>),
    Album(Link),
    Duration(u64),
    /// "227 jt pemutaran", "1,5 M x ditonton".
    Count(String),
    /// "Lagu", "Single", "Playlist": jenis item, bukan isinya.
    Kind(String),
    Year(String),
    Other(String),
}

const KINDS: [&str; 17] = [
    "lagu",
    "song",
    "video",
    "single",
    "album",
    "ep",
    "artis",
    "artist",
    "playlist",
    "episode",
    "podcast",
    "profil",
    "profile",
    "tangga lagu",
    "chart",
    "mix",
    "radio",
];

const COUNT_ENDINGS: [&str; 7] = ["pemutaran", "ditonton", "plays", "play", "views", "view", "penayangan"];

/// "3.32" (Indonesia), "3:32" (Inggris), atau "1:02:33".
fn duration_ms(text: &str) -> Option<u64> {
    let parts: Vec<&str> = text.trim().split([':', '.']).collect();
    let digits = |part: &&str| !part.is_empty() && part.len() <= 3 && part.bytes().all(|b| b.is_ascii_digit());
    if !(2..=3).contains(&parts.len()) || !parts.iter().all(digits) || parts[1..].iter().any(|p| p.len() != 2) {
        return None;
    }
    let seconds = parts.iter().try_fold(0u64, |total, part| Some(total * 60 + part.parse::<u64>().ok()?))?;
    Some(seconds * 1000)
}

/// Nama artis tanpa tautan masih bercampur pemisah, misalnya " & " atau ", ".
fn unlinked_name(text: &str) -> &str {
    let name = text.trim().trim_matches([',', '&', ' ']);
    if ["dan", "and", "x", "feat."].contains(&name.to_lowercase().as_str()) { "" } else { name }
}

fn artist_id(run: &Value) -> Option<&str> {
    string(run, "navigationEndpoint/browseEndpoint/browseId").filter(|id| id.starts_with("UC"))
}

fn people(runs: &[Value]) -> Vec<Link> {
    runs.iter()
        .filter_map(|run| match artist_id(run) {
            Some(id) => Some(Link { name: run_text(run).trim().into(), id: Some(id.into()) }),
            None => Some(unlinked_name(run_text(run)))
                .filter(|name| !name.is_empty())
                .map(|name| Link { name: name.into(), id: None }),
        })
        .collect()
}

fn classify(segment: &[Value]) -> Part {
    for run in segment {
        let Some(id) = string(run, "navigationEndpoint/browseEndpoint/browseId") else { continue };
        if id.starts_with("MPREb_") {
            return Part::Album(Link { name: run_text(run).trim().into(), id: Some(id.into()) });
        }
        if id.starts_with("UC") {
            return Part::People(people(segment));
        }
    }
    let text = join(segment);
    if let Some(ms) = duration_ms(&text) {
        return Part::Duration(ms);
    }
    let lower = text.to_lowercase();
    if KINDS.contains(&lower.as_str()) {
        return Part::Kind(text);
    }
    if text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit()) {
        return Part::Year(text);
    }
    if text.starts_with(|c: char| c.is_ascii_digit()) && COUNT_ENDINGS.iter().any(|end| lower.ends_with(end)) {
        return Part::Count(text);
    }
    Part::Other(text)
}

/// Keterangan sebuah item setelah semua potongan teksnya dikenali.
#[derive(Default)]
struct Details {
    artists: Vec<Link>,
    album: Option<Link>,
    duration_ms: Option<u64>,
    plays: Option<String>,
    /// "Single • 2026".
    kind: Vec<String>,
}

impl Details {
    fn read<'a>(columns: impl IntoIterator<Item = &'a [Value]>) -> Self {
        let mut details = Self::default();
        let mut unlinked = Vec::new();
        for segment in columns.into_iter().flat_map(segments) {
            match classify(segment) {
                Part::People(people) if details.artists.is_empty() => details.artists = people,
                Part::People(_) => {}
                Part::Album(album) => details.album = Some(album),
                Part::Duration(ms) => details.duration_ms = Some(ms),
                Part::Count(text) => details.plays = Some(text),
                Part::Kind(text) | Part::Year(text) => details.kind.push(text),
                Part::Other(text) => unlinked.push(text),
            }
        }
        if details.artists.is_empty()
            && let Some(name) = unlinked.into_iter().next()
        {
            details.artists = vec![Link { name, id: None }];
        }
        details
    }

    fn kind(&self) -> Option<String> {
        Some(self.kind.join(" • ")).filter(|text| !text.is_empty())
    }
}

/// Gambar terbesar di bawah sebuah node. Alamatnya dibuat seragam supaya UI bisa meminta ukuran lain.
fn image(node: Option<&Value>) -> Option<String> {
    let url = find(node?, "thumbnails")?.as_array()?.last()?.get("url")?.as_str()?;
    let url = if url.starts_with("//") { format!("https:{url}") } else { url.to_string() };
    if url.contains("googleusercontent.com/") || url.contains("ggpht.com/") {
        let base = url.rsplit_once('=').map_or(url.as_str(), |(base, _)| base);
        return Some(format!("{base}=w544-h544-p-l90-rj"));
    }
    if let Some(rest) = url.split_once("i.ytimg.com/vi/").map(|(_, rest)| rest) {
        let id = rest.split('/').next()?;
        return Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
    }
    Some(url)
}

fn explicit(badges: &[Value]) -> bool {
    badges.iter().any(|b| string(b, "musicInlineBadgeRenderer/icon/iconType") == Some("MUSIC_EXPLICIT_BADGE"))
}

/// Jenis video pada sebuah lagu. `None` untuk episode podcast, yang tidak ditampilkan.
fn is_video(watch: &Value, image: Option<&str>) -> Option<bool> {
    match string(watch, VIDEO_TYPE) {
        Some("MUSIC_VIDEO_TYPE_ATV") => Some(false),
        Some(kind) if kind.contains("PODCAST") => None,
        Some(_) => Some(true),
        None => Some(image.is_some_and(|url| url.contains("ytimg.com/vi/"))),
    }
}

const OVERLAY: &str = "musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint";

fn columns(row: &Value) -> impl Iterator<Item = &[Value]> {
    let flex = list(row, "flexColumns").iter().map(|c| runs(c, "musicResponsiveListItemFlexColumnRenderer/text"));
    let fixed = list(row, "fixedColumns").iter().map(|c| runs(c, "musicResponsiveListItemFixedColumnRenderer/text"));
    flex.chain(fixed)
}

/// Lagu dari baris daftar. Lagu yang sudah ditarik dari YouTube Music menghasilkan `None`.
fn row_track(row: &Value) -> Option<Track> {
    let title = columns(row).next()?;
    let watch = title
        .first()
        .and_then(|run| at(run, "navigationEndpoint/watchEndpoint"))
        .or_else(|| at(row, "overlay").and_then(|o| at(o, OVERLAY)).and_then(|e| e.get("watchEndpoint")))
        .or_else(|| at(row, "navigationEndpoint/watchEndpoint"))?;
    let id = string(watch, "videoId")?;
    let image = image(at(row, "thumbnail"));
    let video = is_video(watch, image.as_deref())?;
    let details = Details::read(columns(row).skip(1));
    Some(Track {
        id: id.into(),
        title: join(title),
        artists: details.artists,
        album: details.album,
        duration_ms: details.duration_ms,
        image,
        video,
        explicit: explicit(list(row, "badges")),
        plays: details.plays,
    })
}

/// Baris lagu tanpa tautan putar: masih tercatat di playlist, tetapi sudah tidak bisa diputar.
fn is_unavailable(node: &Value) -> bool {
    node.get("musicResponsiveListItemRenderer").is_some_and(|row| row_track(row).is_none())
}

/// Item yang membuka halaman: artis, album, atau playlist. Profil dan podcast dilewati.
fn page_item(browse: &Value, title: String, subtitle: &[Value], node: &Value, thumb: &str) -> Option<Item> {
    let id = string(browse, "browseId")?.to_string();
    let image = image(at(node, thumb));
    let rest = |subtitle: &[Value]| {
        let parts = segments(subtitle).into_iter().filter(|s| !matches!(classify(s), Part::Kind(_))).map(join);
        Some(parts.collect::<Vec<_>>().join(" • ")).filter(|text| !text.is_empty())
    };
    match string(browse, PAGE_TYPE)? {
        "MUSIC_PAGE_TYPE_ARTIST" => Some(Item::Artist(ArtistCard {
            id,
            name: title,
            detail: rest(subtitle),
            image,
            rank: text(node, "customIndexColumn/musicCustomIndexColumnRenderer/text").and_then(|n| n.parse().ok()),
            trend: string(node, "customIndexColumn/musicCustomIndexColumnRenderer/icon/iconType").and_then(|icon| {
                match icon {
                    "ARROW_DROP_UP" => Some(Trend::Up),
                    "ARROW_DROP_DOWN" => Some(Trend::Down),
                    "ARROW_CHART_NEUTRAL" => Some(Trend::Same),
                    _ => None,
                }
            }),
        })),
        "MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK" => {
            let details = Details::read([subtitle]);
            let badges = [list(node, "badges"), list(node, "subtitleBadges")].concat();
            Some(Item::Album(AlbumCard {
                id,
                title,
                detail: details.kind(),
                artists: details.artists,
                image,
                explicit: explicit(&badges),
            }))
        }
        "MUSIC_PAGE_TYPE_PLAYLIST" => Some(Item::Playlist(PlaylistCard {
            id: id.strip_prefix("VL").unwrap_or(&id).into(),
            title,
            detail: rest(subtitle),
            image,
        })),
        _ => None,
    }
}

fn row_item(row: &Value) -> Option<Item> {
    match at(row, "navigationEndpoint/browseEndpoint") {
        Some(browse) => {
            let mut columns = columns(row);
            let title = join(columns.next()?);
            page_item(browse, title, columns.next().unwrap_or_default(), row, "thumbnail")
        }
        None => row_track(row).map(Item::Track),
    }
}

fn card_item(card: &Value) -> Option<Item> {
    let title = text(card, "title")?;
    let subtitle = runs(card, "subtitle");
    if let Some(browse) = at(card, "navigationEndpoint/browseEndpoint") {
        return page_item(browse, title, subtitle, card, "thumbnailRenderer");
    }
    if let Some(watch) = at(card, "navigationEndpoint/watchEndpoint") {
        let image = image(at(card, "thumbnailRenderer"));
        let details = Details::read([subtitle]);
        return Some(Item::Track(Track {
            id: string(watch, "videoId")?.into(),
            title,
            artists: details.artists,
            album: details.album,
            duration_ms: details.duration_ms,
            video: is_video(watch, image.as_deref())?,
            image,
            explicit: explicit(list(card, "subtitleBadges")),
            plays: details.plays,
        }));
    }
    let id = string(card, "navigationEndpoint/watchPlaylistEndpoint/playlistId")?;
    // Radio satu lagu (RDAMVM) dan radio artis (RDEM) tidak punya halaman sendiri.
    if id.starts_with("RDAMVM") || id.starts_with("RDEM") {
        return None;
    }
    Some(Item::Playlist(PlaylistCard {
        id: id.into(),
        title,
        detail: Some(join(subtitle)).filter(|s| !s.is_empty()),
        image: image(at(card, "thumbnailRenderer")),
    }))
}

fn item(node: &Value) -> Option<Item> {
    if let Some(row) = node.get("musicResponsiveListItemRenderer") {
        return row_item(row);
    }
    node.get("musicTwoRowItemRenderer").and_then(card_item)
}

fn tracks(nodes: &[Value]) -> Vec<Track> {
    nodes.iter().filter_map(|node| node.get("musicResponsiveListItemRenderer").and_then(row_track)).collect()
}

fn more(endpoint: Option<&Value>) -> Option<More> {
    let browse = endpoint?.get("browseEndpoint")?;
    Some(More { id: string(browse, "browseId")?.into(), params: string(browse, "params").map(Into::into) })
}

/// Rak berisi item yang bisa dibuka atau diputar. Rak lain (deskripsi, podcast, ajakan masuk) `None`.
fn shelf(node: &Value) -> Option<Shelf> {
    let (kind, body) = node.as_object()?.iter().find(|(kind, _)| kind.ends_with("Renderer"))?;
    let (title, subtitle, link, items) = match kind.as_str() {
        "musicCarouselShelfRenderer" | "musicImmersiveCarouselShelfRenderer" => {
            let header = body.get("header")?.as_object()?.values().next()?;
            let link = runs(header, "title").first().and_then(|run| run.get("navigationEndpoint"));
            (text(header, "title"), text(header, "strapline"), link, list(body, "contents"))
        }
        "musicShelfRenderer" => (text(body, "title"), None, body.get("bottomEndpoint"), list(body, "contents")),
        "gridRenderer" => (text(body, "header/gridHeaderRenderer/title"), None, None, list(body, "items")),
        _ => return None,
    };
    let items: Vec<Item> = items.iter().filter_map(item).collect();
    (!items.is_empty()).then(|| Shelf { title: title.unwrap_or_default(), subtitle, items, more: more(link) })
}

/// Daftar bagian halaman, apa pun tata letak luarnya.
fn sections(value: &Value) -> &[Value] {
    const LAYOUTS: [&str; 4] = [
        "contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents",
        "contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents",
        "contents/sectionListRenderer/contents",
        "continuationContents/sectionListContinuation/contents",
    ];
    LAYOUTS.iter().map(|path| list(value, path)).find(|found| !found.is_empty()).unwrap_or_default()
}

fn shelves(value: &Value) -> Vec<Shelf> {
    sections(value).iter().filter_map(shelf).collect()
}

fn continuation(node: &Value) -> Option<String> {
    let token = list(node, "continuations").first()?.as_object()?.values().next()?;
    string(token, "continuation").map(Into::into)
}

/// Jawaban sukses tanpa isi berarti halamannya tidak ada.
pub(crate) fn is_empty(value: &Value) -> bool {
    !["contents", "continuationContents", "onResponseReceivedActions", "queueDatas", "endpoint"]
        .iter()
        .any(|key| value.get(key).is_some())
}

pub(crate) fn home(value: &Value) -> HomePage {
    const LIST: &str = "contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer";
    let body = at(value, "continuationContents/sectionListContinuation").or_else(|| at(value, LIST));
    let chips = body.map_or(&[][..], |body| list(body, "header/chipCloudRenderer/chips"));
    HomePage {
        chips: chips
            .iter()
            .filter_map(|chip| {
                let chip = chip.get("chipCloudChipRenderer")?;
                let params = string(chip, "navigationEndpoint/browseEndpoint/params")?;
                Some(Chip { title: text(chip, "text")?, params: params.into() })
            })
            .collect(),
        shelves: shelves(value),
        next: body.and_then(continuation),
    }
}

pub(crate) fn search(value: &Value) -> SearchPage {
    let mut page = SearchPage::default();
    let mut found = Vec::new();
    if let Some(more) = at(value, "continuationContents/musicShelfContinuation") {
        found.extend(list(more, "contents").iter().filter_map(item));
        page.next = continuation(more);
    }
    for section in sections(value) {
        if let Some(card) = section.get("musicCardShelfRenderer") {
            page.top = top_result(card);
        } else if let Some(body) = section.get("musicShelfRenderer").or_else(|| section.get("itemSectionRenderer")) {
            found.extend(list(body, "contents").iter().filter_map(item));
            page.next = page.next.or_else(|| continuation(body));
        }
    }
    for item in found {
        match item {
            Item::Track(track) if track.video => page.videos.push(track),
            Item::Track(track) => page.tracks.push(track),
            Item::Album(album) => page.albums.push(album),
            Item::Artist(artist) => page.artists.push(artist),
            Item::Playlist(playlist) => page.playlists.push(playlist),
        }
    }
    page
}

fn top_result(card: &Value) -> Option<TopResult> {
    let title = runs(card, "title");
    let endpoint = title.first()?.get("navigationEndpoint").or_else(|| card.get("onTap"))?;
    let subtitle = runs(card, "subtitle");
    let item = if let Some(browse) = endpoint.get("browseEndpoint") {
        page_item(browse, join(title), subtitle, card, "thumbnail")?
    } else {
        let watch = endpoint.get("watchEndpoint")?;
        let image = image(card.get("thumbnail"));
        let details = Details::read([subtitle]);
        Item::Track(Track {
            id: string(watch, "videoId")?.into(),
            title: join(title),
            artists: details.artists,
            album: details.album,
            duration_ms: details.duration_ms,
            video: is_video(watch, image.as_deref())?,
            image,
            explicit: explicit(list(card, "subtitleBadges")),
            plays: details.plays,
        })
    };
    let mut tracks = tracks(list(card, "contents"));
    if let Item::Artist(artist) = &item {
        // Lagu di bawah kartu artis tidak menyebut lagi nama artisnya.
        let link = Link { name: artist.name.clone(), id: Some(artist.id.clone()) };
        for track in tracks.iter_mut().filter(|track| track.artists.is_empty()) {
            track.artists.push(link.clone());
        }
    }
    Some(TopResult { item, tracks })
}

pub(crate) fn suggestions(value: &Value) -> Suggestions {
    let mut result = Suggestions::default();
    for section in list(value, "contents") {
        for node in list(section, "searchSuggestionsSectionRenderer/contents") {
            if let Some(query) = string(node, "searchSuggestionRenderer/navigationEndpoint/searchEndpoint/query") {
                result.queries.push(query.into());
            } else if let Some(item) = item(node) {
                result.items.push(item);
            }
        }
    }
    result
}

const SIDE: &str = "contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer/contents";

fn description(header: &Value) -> Option<String> {
    text(header, "description/musicDescriptionShelfRenderer/description").or_else(|| text(header, "description"))
}

pub(crate) fn album(value: &Value, id: &str) -> Option<AlbumPage> {
    let header = find(value, "musicResponsiveHeaderRenderer")?;
    let title = text(header, "title")?;
    let artists = people(runs(header, "straplineTextOne"));
    let image = image(header.get("thumbnail"));
    let play = find(header, "musicPlayButtonRenderer").and_then(|b| b.get("playNavigationEndpoint"));
    let playlist = play.and_then(|endpoint| {
        string(endpoint, "watchPlaylistEndpoint/playlistId").or_else(|| string(endpoint, "watchEndpoint/playlistId"))
    });
    let side = list(value, SIDE);
    let rows = side.iter().find_map(|node| node.get("musicShelfRenderer")).map_or(&[][..], |s| list(s, "contents"));
    let mut tracks = tracks(rows);
    for track in &mut tracks {
        complete(track, &title, id, &artists, image.as_deref());
    }
    Some(AlbumPage {
        id: id.into(),
        detail: text(header, "subtitle"),
        description: description(header),
        playlist_id: playlist.map(Into::into),
        shelves: side.iter().filter(|node| node.get("musicShelfRenderer").is_none()).filter_map(shelf).collect(),
        title,
        artists,
        image,
        tracks,
    })
}

/// Baris di halaman album tidak mengulang artis, album, dan sampulnya.
fn complete(track: &mut Track, album: &str, album_id: &str, artists: &[Link], image: Option<&str>) {
    if track.artists.is_empty() {
        track.artists = artists.to_vec();
    }
    track.album = Some(Link { name: album.into(), id: Some(album_id.into()) });
    track.image = image.map(Into::into).or(track.image.take());
}

/// Ganti video musik di daftar album dengan rekaman audionya. Durasi dan liriknya cocok dengan album,
/// sedangkan video musik sering punya pembuka atau adegan tambahan.
pub(crate) fn use_audio_versions(page: &mut AlbumPage, audio: &[Track]) {
    if audio.len() != page.tracks.len() {
        return;
    }
    for (track, audio) in page.tracks.iter_mut().zip(audio) {
        if track.video && !audio.video {
            track.id.clone_from(&audio.id);
            track.duration_ms = audio.duration_ms.or(track.duration_ms);
            track.video = false;
        }
    }
}

pub(crate) fn playlist(value: &Value, id: &str) -> Option<PlaylistPage> {
    let body = list(value, SIDE).iter().find_map(|node| node.get("musicPlaylistShelfRenderer"));
    let (tracks, unavailable, next) = body.map(|body| playlist_rows(list(body, "contents"), body)).unwrap_or_default();
    let mut page = PlaylistPage {
        id: id.into(),
        title: String::new(),
        author: None,
        detail: None,
        description: None,
        image: None,
        album_id: None,
        tracks,
        unavailable,
        next,
    };
    if let Some(header) = find(value, "musicResponsiveHeaderRenderer") {
        page.title = text(header, "title")?;
        page.author = playlist_author(header);
        page.detail = text(header, "secondSubtitle");
        page.description = description(header);
        page.image = image(header.get("thumbnail"));
        return Some(page);
    }
    // Playlist bawaan sebuah album (OLAK5uy_), yaitu tujuan tautan "Bagikan" di halaman album, datang
    // tanpa kepala halaman. Keterangannya diambil dari lagunya.
    let first = page.tracks.first()?;
    let album = first.album.clone()?;
    let same = page.tracks.iter().all(|track| track.album.as_ref().is_some_and(|a| a.id == album.id));
    page.title = album.name;
    page.album_id = album.id.filter(|_| same);
    page.author = first.artists.first().cloned();
    page.image = first.image.clone();
    Some(page)
}

fn playlist_author(header: &Value) -> Option<Link> {
    if let Some(author) = people(runs(header, "straplineTextOne")).into_iter().next() {
        return Some(author);
    }
    let pile = at(header, "facepile/avatarStackViewModel")?;
    let tap = "rendererContext/commandContext/onTap/innertubeCommand/browseEndpoint/browseId";
    let id = string(pile, tap).filter(|id| id.starts_with("UC")).map(Into::into);
    Some(Link { name: string(pile, "text/content")?.into(), id })
}

/// Halaman berikutnya dari playlist panjang.
pub(crate) fn playlist_more(value: &Value) -> PlaylistMore {
    let append = find(value, "appendContinuationItemsAction");
    let body = at(value, "continuationContents/musicPlaylistShelfContinuation");
    let rows = append.map(|a| list(a, "continuationItems")).or_else(|| body.map(|b| list(b, "contents")));
    let (tracks, unavailable, next) = playlist_rows(rows.unwrap_or_default(), body.unwrap_or(&Value::Null));
    PlaylistMore { tracks, unavailable, next }
}

fn playlist_rows(rows: &[Value], body: &Value) -> (Vec<Track>, u32, Option<String>) {
    const TOKEN: &str = "continuationItemRenderer/continuationEndpoint/continuationCommand/token";
    let next = rows.last().and_then(|row| string(row, TOKEN)).map(Into::into).or_else(|| continuation(body));
    (tracks(rows), rows.iter().filter(|row| is_unavailable(row)).count() as u32, next)
}

pub(crate) fn artist(value: &Value, id: &str) -> Option<ArtistPage> {
    let header = at(value, "header")?.as_object()?.values().next()?;
    let name = text(header, "title")?;
    let me = Link { name: name.clone(), id: Some(id.into()) };
    let songs = sections(value).iter().find_map(|node| node.get("musicShelfRenderer"));
    let mut top_tracks = songs.map(|s| tracks(list(s, "contents"))).unwrap_or_default();
    for track in top_tracks.iter_mut().filter(|track| track.artists.is_empty()) {
        track.artists.push(me.clone());
    }
    let top = songs.and_then(|s| string(s, "bottomEndpoint/browseEndpoint/browseId"));
    let about = sections(value).iter().find_map(|node| node.get("musicDescriptionShelfRenderer"));
    const SUBSCRIBERS: &str = "subscriptionButton/subscribeButtonRenderer/longSubscriberCountText";
    Some(ArtistPage {
        id: id.into(),
        description: text(header, "description").or_else(|| about.and_then(|a| text(a, "description"))),
        detail: text(header, "monthlyListenerCount").or_else(|| text(header, SUBSCRIBERS)),
        image: image(header.get("thumbnail").or_else(|| header.get("foregroundThumbnail"))),
        top_tracks,
        top_tracks_id: top.and_then(|id| id.strip_prefix("VL")).map(Into::into),
        shelves: sections(value)
            .iter()
            .filter(|node| node.get("musicShelfRenderer").is_none())
            .filter_map(shelf)
            .collect(),
        name,
    })
}

pub(crate) fn browse(value: &Value) -> BrowsePage {
    let header = at(value, "header").and_then(Value::as_object).and_then(|h| h.values().next());
    BrowsePage { title: header.and_then(|h| text(h, "title")).unwrap_or_default(), shelves: shelves(value) }
}

pub(crate) fn genres(value: &Value) -> Vec<GenreGroup> {
    let group = |section: &Value| {
        let grid = section.get("gridRenderer")?;
        let items: Vec<Genre> = list(grid, "items")
            .iter()
            .filter_map(|node| {
                let button = node.get("musicNavigationButtonRenderer")?;
                let color = at(button, "solid/leftStripeColor").and_then(Value::as_u64);
                Some(Genre {
                    title: text(button, "buttonText")?,
                    params: string(button, "clickCommand/browseEndpoint/params")?.into(),
                    color: color.map(|argb| format!("#{:06x}", argb & 0xFF_FFFF)),
                })
            })
            .collect();
        (!items.is_empty())
            .then(|| GenreGroup { title: text(grid, "header/gridHeaderRenderer/title").unwrap_or_default(), items })
    };
    sections(value).iter().filter_map(group).collect()
}

pub(crate) fn charts(value: &Value) -> ChartsPage {
    let mutations = list(value, "frameworkUpdates/entityBatchUpdate/mutations");
    let code = |node: &Value| string(node, "payload/musicFormBooleanChoice/opaqueToken").map(Into::into);
    ChartsPage { countries: mutations.iter().filter_map(code).collect(), shelves: shelves(value) }
}

fn panel_track(node: &Value) -> Option<Track> {
    let row = node
        .get("playlistPanelVideoRenderer")
        .or_else(|| at(node, "playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer"))?;
    let watch = at(row, "navigationEndpoint/watchEndpoint")?;
    let image = image(row.get("thumbnail"));
    let details = Details::read([runs(row, "longBylineText")]);
    Some(Track {
        id: string(row, "videoId")?.into(),
        title: text(row, "title")?,
        artists: details.artists,
        album: details.album,
        duration_ms: text(row, "lengthText").and_then(|t| duration_ms(&t)),
        video: is_video(watch, image.as_deref())?,
        image,
        explicit: explicit(list(row, "badges")),
        plays: details.plays,
    })
}

pub(crate) fn radio(value: &Value) -> Radio {
    let panel = at(value, "continuationContents/playlistPanelContinuation")
        .or_else(|| find(value, "playlistPanelRenderer"))
        .unwrap_or(&Value::Null);
    Radio { tracks: list(panel, "contents").iter().filter_map(panel_track).collect(), next: continuation(panel) }
}

/// Keterangan lagu menurut daftar ID, dari `music/get_queue`.
pub(crate) fn queue_tracks(value: &Value) -> Vec<Track> {
    list(value, "queueDatas").iter().filter_map(|node| panel_track(node.get("content")?)).collect()
}

/// Halaman "Terkait" milik lagu yang sedang diputar.
pub(crate) fn related_id(value: &Value) -> Option<&str> {
    let tabs = at(find(value, "watchNextTabbedResultsRenderer")?, "tabs")?.as_array()?;
    tabs.iter()
        .filter_map(|tab| string(tab, "tabRenderer/endpoint/browseEndpoint/browseId"))
        .find(|id| id.starts_with("MPTR"))
}

pub(crate) fn resolved(value: &Value) -> Option<Resolved> {
    let id = string(value, "endpoint/browseEndpoint/browseId")
        .or_else(|| string(value, "endpoint/watchEndpoint/videoId"))
        .or_else(|| string(value, "endpoint/watchPlaylistEndpoint/playlistId"))?;
    Some(Resolved { id: id.into() })
}

/// Sesi pengunjung anonim yang menyambungkan satu halaman ke halaman berikutnya.
pub(crate) fn visitor(value: &Value) -> Option<&str> {
    string(value, "responseContext/visitorData")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_in_both_languages() {
        assert_eq!(duration_ms("3.32"), Some(212_000));
        assert_eq!(duration_ms("3:32"), Some(212_000));
        assert_eq!(duration_ms("1:02:33"), Some(3_753_000));
        for other in ["2024", "1.234", "3.5", "12", "", "v1.02", "1.02.33.44"] {
            assert_eq!(duration_ms(other), None, "{other}");
        }
    }

    fn texts(parts: &[&str]) -> Vec<Value> {
        parts.iter().map(|text| serde_json::json!({ "text": text })).collect()
    }

    #[test]
    fn unlinked_artists_and_numbers_in_names() {
        let read = |parts: &[&str]| Details::read([texts(parts).as_slice()]);
        let details = read(&["Lagu", " • ", "Kunto Aji & Nadin Amizah", " • ", "3.30"]);
        assert_eq!(details.artists, [Link { name: "Kunto Aji & Nadin Amizah".into(), id: None }]);
        assert_eq!(details.duration_ms, Some(210_000));
        let details = read(&["Song", " • ", "2NE1", " • ", "954K plays"]);
        assert_eq!(details.artists[0].name, "2NE1", "nama berawalan angka bukan jumlah putar");
        assert_eq!(details.plays.as_deref(), Some("954K plays"));
        assert_eq!(read(&["Single", " • ", "2026"]).kind().as_deref(), Some("Single • 2026"));
    }

    #[test]
    fn separators_between_linked_artists_are_dropped() {
        let linked = |name: &str| {
            let browse = serde_json::json!({ "browseEndpoint": { "browseId": format!("UC{name}") } });
            serde_json::json!({ "text": name, "navigationEndpoint": browse })
        };
        let plain = |text: &str| serde_json::json!({ "text": text });
        let runs = [linked("A"), plain(", "), plain("B"), plain(" dan "), linked("C")];
        let names: Vec<_> = people(&runs).into_iter().map(|p| (p.name, p.id.is_some())).collect();
        assert_eq!(names, [("A".into(), true), ("B".to_string(), false), ("C".into(), true)]);
    }

    #[test]
    fn image_urls_are_normalised() {
        let node = |url: &str| serde_json::json!({ "thumbnails": [{ "url": "kecil" }, { "url": url }] });
        let image = |url: &str| image(Some(&node(url))).unwrap();
        assert_eq!(
            image("https://yt3.googleusercontent.com/abc=w60-h60-l90-rj"),
            "https://yt3.googleusercontent.com/abc=w544-h544-p-l90-rj"
        );
        assert_eq!(
            image("https://i.ytimg.com/vi/5F28ye50-Kc/hq720.jpg?sqp=x&rs=y"),
            "https://i.ytimg.com/vi/5F28ye50-Kc/hqdefault.jpg"
        );
        let signed = "https://i.ytimg.com/pl_c/PLx/studio_square_thumbnail.jpg?sqp=x&rs=y";
        assert_eq!(image(signed), signed, "alamat bertanda tangan tidak boleh diubah");
    }
}
