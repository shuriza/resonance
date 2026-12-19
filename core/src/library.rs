//! Model library file lokal: lagu hasil pindaian, pengelompokan album, pengurutan, dan pencarian
//! yang toleran salah ketik. Murni logika, sehingga juga bisa dipakai dari WebAssembly.

use std::cmp::Ordering;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::{AudioFormat, TrackRef};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct LocalTrack {
    pub path: String,
    /// Dari tag; bila kosong, nama file tanpa ekstensi.
    pub title: String,
    /// Boleh kosong. UI menampilkan teks "artis tidak dikenal" sesuai bahasa pengguna.
    pub artist: String,
    pub album: String,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub album_artist: Option<String>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub track_number: Option<u32>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub disc_number: Option<u32>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub year: Option<u16>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub genre: Option<String>,
    pub duration_ms: u64,
    pub format: AudioFormat,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub bitrate_kbps: Option<u32>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub sample_rate: Option<u32>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub bit_depth: Option<u8>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub channels: Option<u8>,
    pub file_size: u64,
    /// Waktu modifikasi file, milidetik Unix. Dipakai untuk melewati file yang tidak berubah.
    pub modified_ms: u64,
    /// Path gambar sampul hasil ekstraksi di folder cache aplikasi.
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub artwork: Option<String>,
}

impl LocalTrack {
    pub fn to_track_ref(&self) -> TrackRef {
        TrackRef {
            album: (!self.album.is_empty()).then(|| self.album.clone()),
            artwork_url: self.artwork.clone(),
            duration_ms: Some(self.duration_ms),
            ..TrackRef::local(self.path.clone(), self.title.clone(), self.artist.clone())
        }
    }

    /// Artis untuk pengelompokan album: artis album bila ada, selain itu artis lagu.
    pub fn grouping_artist(&self) -> &str {
        self.album_artist.as_deref().filter(|s| !s.is_empty()).unwrap_or(&self.artist)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct LocalAlbum {
    pub key: String,
    pub title: String,
    pub artist: String,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub year: Option<u16>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub artwork: Option<String>,
    pub track_count: usize,
    pub duration_ms: u64,
    /// Path lagu, sudah urut disk lalu nomor lagu.
    pub tracks: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum SortKey {
    #[default]
    Title,
    Artist,
    Album,
    Duration,
    RecentlyAdded,
}

/// Urutkan lagu. Pengurutan artis dan album menjaga urutan disk dan nomor lagu di dalam album.
pub fn sort_tracks(tracks: &mut [LocalTrack], key: SortKey, descending: bool) {
    let album_order = |a: &LocalTrack, b: &LocalTrack| {
        a.disc_number
            .unwrap_or(1)
            .cmp(&b.disc_number.unwrap_or(1))
            .then(a.track_number.unwrap_or(u32::MAX).cmp(&b.track_number.unwrap_or(u32::MAX)))
            .then_with(|| compare_text(&a.title, &b.title))
    };
    tracks.sort_by(|a, b| {
        let primary = match key {
            SortKey::Title => compare_text(&a.title, &b.title),
            SortKey::Artist => compare_text(a.grouping_artist(), b.grouping_artist())
                .then_with(|| compare_text(&a.album, &b.album))
                .then_with(|| album_order(a, b)),
            SortKey::Album => compare_text(&a.album, &b.album)
                .then_with(|| compare_text(a.grouping_artist(), b.grouping_artist()))
                .then_with(|| album_order(a, b)),
            SortKey::Duration => a.duration_ms.cmp(&b.duration_ms),
            SortKey::RecentlyAdded => b.modified_ms.cmp(&a.modified_ms),
        };
        let ordered = primary.then_with(|| a.path.cmp(&b.path));
        if descending { ordered.reverse() } else { ordered }
    });
}

/// Kelompokkan lagu menjadi album berdasarkan artis album dan judul album.
pub fn group_albums(tracks: &[LocalTrack]) -> Vec<LocalAlbum> {
    let mut groups: HashMap<String, Vec<&LocalTrack>> = HashMap::new();
    for track in tracks.iter().filter(|t| !t.album.is_empty()) {
        let key = format!("{}\u{1f}{}", normalize(track.grouping_artist()), normalize(&track.album));
        groups.entry(key).or_default().push(track);
    }
    let mut albums: Vec<LocalAlbum> = groups
        .into_iter()
        .map(|(key, mut members)| {
            members.sort_by(|a, b| {
                a.disc_number
                    .unwrap_or(1)
                    .cmp(&b.disc_number.unwrap_or(1))
                    .then(a.track_number.unwrap_or(u32::MAX).cmp(&b.track_number.unwrap_or(u32::MAX)))
                    .then_with(|| a.path.cmp(&b.path))
            });
            let first = members[0];
            LocalAlbum {
                key,
                title: first.album.clone(),
                artist: first.grouping_artist().to_string(),
                year: members.iter().filter_map(|t| t.year).min(),
                artwork: members.iter().find_map(|t| t.artwork.clone()),
                track_count: members.len(),
                duration_ms: members.iter().map(|t| t.duration_ms).sum(),
                tracks: members.iter().map(|t| t.path.clone()).collect(),
            }
        })
        .collect();
    albums.sort_by(|a, b| compare_text(&a.artist, &b.artist).then_with(|| compare_text(&a.title, &b.title)));
    albums
}

/// Cari lagu. Setiap kata kueri harus cocok di judul, artis, atau album: sebagai awalan kata,
/// sebagai potongan teks, atau dengan salah ketik kecil (1 huruf untuk kata 4 sampai 7 huruf,
/// 2 huruf untuk kata 8 huruf ke atas). Hasil berupa indeks, urut dari skor tertinggi.
pub fn search_tracks(tracks: &[LocalTrack], query: &str) -> Vec<usize> {
    let tokens: Vec<String> = normalize(query).split_whitespace().map(str::to_owned).collect();
    if tokens.is_empty() {
        return (0..tracks.len()).collect();
    }
    let mut scored: Vec<(usize, u32)> = tracks
        .iter()
        .enumerate()
        .filter_map(|(i, track)| {
            let fields = [
                (normalize(&track.title), 3),
                (normalize(&track.artist), 2),
                (normalize(track.album_artist.as_deref().unwrap_or("")), 2),
                (normalize(&track.album), 1),
            ];
            let mut total = 0;
            for token in &tokens {
                let best = fields.iter().map(|(text, weight)| match_token(text, token) * weight).max().unwrap_or(0);
                if best == 0 {
                    return None;
                }
                total += best;
            }
            Some((i, total))
        })
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| compare_text(&tracks[a.0].title, &tracks[b.0].title)));
    scored.into_iter().map(|(i, _)| i).collect()
}

/// Skor kecocokan satu kata kueri terhadap teks yang sudah dinormalisasi: 3 awalan kata,
/// 2 potongan teks, 1 salah ketik kecil, 0 tidak cocok.
fn match_token(text: &str, token: &str) -> u32 {
    if text.is_empty() {
        return 0;
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.iter().any(|w| w.starts_with(token)) {
        return 3;
    }
    if text.contains(token) {
        return 2;
    }
    let token_len = token.chars().count();
    let max_edits = match token_len {
        0..=3 => return 0,
        4..=7 => 1,
        _ => 2,
    };
    let typo_match = words.iter().any(|word| {
        let word_len = word.chars().count();
        if word_len + max_edits < token_len {
            return false;
        }
        // Bandingkan dengan awalan kata sepanjang kueri, supaya kata yang sedang diketik juga cocok.
        let prefix: String = word.chars().take(token_len).collect();
        let whole = edit_distance(word, token, max_edits) <= max_edits;
        whole || edit_distance(&prefix, token, max_edits) <= max_edits
    });
    u32::from(typo_match)
}

/// Jarak Damerau-Levenshtein (versi transposisi berdekatan), berhenti lebih awal di atas `limit`.
fn edit_distance(a: &str, b: &str, limit: usize) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > limit {
        return limit + 1;
    }
    let width = b.len() + 1;
    let mut prev2 = vec![0usize; width];
    let mut prev: Vec<usize> = (0..width).collect();
    let mut cur = vec![0usize; width];
    for i in 1..=a.len() {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut value = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                value = value.min(prev2[j - 2] + 1);
            }
            cur[j] = value;
            row_min = row_min.min(value);
        }
        if row_min > limit {
            return limit + 1;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Huruf kecil, tanpa diakritik untuk huruf Latin umum, tanda baca menjadi spasi.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = true;
    for c in text.chars().flat_map(char::to_lowercase) {
        let folded = fold_diacritic(c);
        for f in folded.chars() {
            if f.is_alphanumeric() {
                out.push(f);
                last_space = false;
            } else if !last_space {
                out.push(' ');
                last_space = true;
            }
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn fold_diacritic(c: char) -> std::borrow::Cow<'static, str> {
    let ascii = match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'č' => "c",
        'ď' | 'đ' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
        'ğ' => "g",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "i",
        'ł' | 'ľ' => "l",
        'ñ' | 'ń' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'œ' => "oe",
        'ř' => "r",
        'ś' | 'š' | 'ş' => "s",
        'ß' => "ss",
        'ť' | 'ţ' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => "u",
        'ý' | 'ÿ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return std::borrow::Cow::Owned(c.to_string()),
    };
    std::borrow::Cow::Borrowed(ascii)
}

fn compare_text(a: &str, b: &str) -> Ordering {
    // Teks kosong (misalnya artis tidak dikenal) ditaruh di akhir.
    match (a.is_empty(), b.is_empty()) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ => normalize(a).cmp(&normalize(b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackSource;

    fn track(path: &str, title: &str, artist: &str, album: &str) -> LocalTrack {
        LocalTrack {
            path: path.into(),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            album_artist: None,
            track_number: None,
            disc_number: None,
            year: None,
            genre: None,
            duration_ms: 180_000,
            format: AudioFormat::Flac,
            bitrate_kbps: None,
            sample_rate: None,
            bit_depth: None,
            channels: None,
            file_size: 0,
            modified_ms: 0,
            artwork: None,
        }
    }

    fn library() -> Vec<LocalTrack> {
        vec![
            track("/m/1.flac", "Bengawan Solo", "Gesang", "Keroncong Abadi"),
            track("/m/2.flac", "Sepasang Mata Bola", "Ismail Marzuki", "Keroncong Abadi"),
            track("/m/3.mp3", "Rayuan Pulau Kelapa", "Ismail Marzuki", "Lagu Nasional"),
            track("/m/4.mp3", "Café Malam", "Bébé Rexha", ""),
        ]
    }

    #[test]
    fn normalize_folds_case_diacritics_and_punctuation() {
        assert_eq!(normalize("  Café—Malam!! Déjà vu "), "cafe malam deja vu");
        assert_eq!(normalize("AC/DC"), "ac dc");
        assert_eq!(normalize(""), "");
    }

    #[test]
    fn search_matches_prefix_substring_and_typos() {
        let lib = library();
        assert_eq!(search_tracks(&lib, "beng"), vec![0]);
        assert_eq!(search_tracks(&lib, "marzuki"), vec![2, 1], "skor sama, urut judul");
        assert_eq!(search_tracks(&lib, "cafe"), vec![3], "diakritik diabaikan");
        assert_eq!(search_tracks(&lib, "bengwan"), vec![0], "satu huruf hilang");
        assert_eq!(search_tracks(&lib, "ismial marzkui"), vec![2, 1], "transposisi");
        assert!(search_tracks(&lib, "dangdut").is_empty());
        assert_eq!(search_tracks(&lib, "keroncong solo"), vec![0], "setiap kata wajib cocok");
        assert_eq!(search_tracks(&lib, "   ").len(), 4);
    }

    #[test]
    fn short_tokens_need_exact_match() {
        let lib = library();
        assert!(search_tracks(&lib, "xyz").is_empty());
    }

    #[test]
    fn title_matches_rank_above_album_matches() {
        let mut lib = library();
        lib.push(track("/m/5.mp3", "Kelana", "Band", "Solo Karier"));
        let results = search_tracks(&lib, "solo");
        assert_eq!(results[0], 0, "judul 'Bengawan Solo' lebih relevan dari album 'Solo Karier'");
    }

    #[test]
    fn edit_distance_respects_limit() {
        assert_eq!(edit_distance("kelapa", "kelapa", 2), 0);
        assert_eq!(edit_distance("kelapa", "klapa", 2), 1);
        assert_eq!(edit_distance("ab", "ba", 1), 1);
        assert!(edit_distance("bengawan", "xyz", 2) > 2);
    }

    #[test]
    fn group_albums_orders_tracks_by_disc_and_number() {
        let mut a = track("/m/a2.flac", "Dua", "Artis", "Album");
        a.track_number = Some(2);
        let mut b = track("/m/a1.flac", "Satu", "Artis", "Album");
        b.track_number = Some(1);
        let mut c = track("/m/b1.flac", "Disk Dua", "Artis", "Album");
        c.disc_number = Some(2);
        c.track_number = Some(1);
        c.year = Some(2001);
        let single = track("/m/s.flac", "Lepas", "Lain", "");
        let albums = group_albums(&[a, b, c, single]);
        assert_eq!(albums.len(), 1, "lagu tanpa album tidak dikelompokkan");
        assert_eq!(albums[0].tracks, vec!["/m/a1.flac", "/m/a2.flac", "/m/b1.flac"]);
        assert_eq!(albums[0].year, Some(2001));
        assert_eq!(albums[0].duration_ms, 540_000);
    }

    #[test]
    fn album_artist_groups_compilations() {
        let mut a = track("/m/1.flac", "A", "Penyanyi 1", "Kompilasi");
        a.album_artist = Some("Various Artists".into());
        let mut b = track("/m/2.flac", "B", "Penyanyi 2", "Kompilasi");
        b.album_artist = Some("Various Artists".into());
        let albums = group_albums(&[a, b]);
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].artist, "Various Artists");
    }

    #[test]
    fn sort_by_title_puts_unknown_last_and_supports_descending() {
        let mut lib = library();
        lib.push(track("/m/0.mp3", "", "Anon", ""));
        sort_tracks(&mut lib, SortKey::Title, false);
        let titles: Vec<&str> = lib.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, vec!["Bengawan Solo", "Café Malam", "Rayuan Pulau Kelapa", "Sepasang Mata Bola", ""]);
        sort_tracks(&mut lib, SortKey::Title, true);
        assert_eq!(lib[1].title, "Sepasang Mata Bola");
    }

    #[test]
    fn sort_by_artist_keeps_album_order() {
        let mut lib = library();
        sort_tracks(&mut lib, SortKey::Artist, false);
        let paths: Vec<&str> = lib.iter().map(|t| t.path.as_str()).collect();
        assert_eq!(paths, vec!["/m/4.mp3", "/m/1.flac", "/m/2.flac", "/m/3.mp3"]);
    }

    #[test]
    fn to_track_ref_maps_local_source() {
        let t = &library()[3];
        let r = t.to_track_ref();
        assert_eq!(r.source, TrackSource::Local { path: "/m/4.mp3".into() });
        assert_eq!(r.album, None, "album kosong menjadi None");
        assert_eq!(r.duration_ms, Some(180_000));
    }
}
