//! Parser lirik tersinkron format LRC (`[mm:ss.xx]baris lirik`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct Lyrics {
    /// Urut berdasarkan waktu.
    pub lines: Vec<LyricLine>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub title: Option<String>,
    #[cfg_attr(feature = "wasm", tsify(optional))]
    pub artist: Option<String>,
}

impl Lyrics {
    /// Indeks baris yang sedang dinyanyikan pada `position_ms`.
    pub fn line_at(&self, position_ms: u64) -> Option<usize> {
        match self.lines.binary_search_by(|line| line.time_ms.cmp(&position_ms)) {
            Ok(mut i) => {
                // Beberapa baris bisa berbagi waktu yang sama: ambil yang terakhir.
                while i + 1 < self.lines.len() && self.lines[i + 1].time_ms == position_ms {
                    i += 1;
                }
                Some(i)
            }
            Err(0) => None,
            Err(i) => Some(i - 1),
        }
    }
}

/// Parse teks LRC. Baris tanpa tanda waktu diabaikan, tanda waktu per kata (`<mm:ss.xx>`)
/// dibuang, dan tag `[offset:+/-ms]` diterapkan (nilai positif membuat lirik muncul lebih awal).
pub fn parse(input: &str) -> Lyrics {
    let mut lyrics = Lyrics::default();
    let mut offset_ms: i64 = 0;
    let mut raw: Vec<(i64, String)> = Vec::new();

    for line in input.lines() {
        let mut rest = line.trim();
        let mut times = Vec::new();
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            let tag = &stripped[..end];
            rest = &stripped[end + 1..];
            if let Some(ms) = parse_timestamp(tag) {
                times.push(ms);
            } else if let Some((key, value)) = tag.split_once(':') {
                let value = value.trim();
                match key.trim().to_ascii_lowercase().as_str() {
                    "ti" if !value.is_empty() => lyrics.title = Some(value.to_string()),
                    "ar" if !value.is_empty() => lyrics.artist = Some(value.to_string()),
                    "offset" => offset_ms = value.parse().unwrap_or(0),
                    _ => {}
                }
            }
        }
        if times.is_empty() {
            continue;
        }
        let text = strip_word_timestamps(rest).trim().to_string();
        for t in times {
            raw.push((t, text.clone()));
        }
    }

    lyrics.lines =
        raw.into_iter().map(|(t, text)| LyricLine { time_ms: (t - offset_ms).max(0) as u64, text }).collect();
    lyrics.lines.sort_by_key(|line| line.time_ms);
    lyrics
}

/// `mm:ss`, `mm:ss.x`, `mm:ss.xx`, atau `mm:ss.xxx` (titik atau titik dua sebagai pemisah pecahan).
fn parse_timestamp(tag: &str) -> Option<i64> {
    let (minutes, rest) = tag.split_once(':')?;
    let minutes: i64 = minutes.trim().parse().ok()?;
    let (seconds, fraction) = match rest.find(['.', ':']) {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    if seconds.is_empty() || !seconds.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let seconds: i64 = seconds.parse().ok()?;
    if seconds >= 60 || minutes < 0 {
        return None;
    }
    let fraction_ms = if fraction.is_empty() {
        0
    } else {
        if !fraction.chars().all(|c| c.is_ascii_digit()) || fraction.len() > 3 {
            return None;
        }
        let value: i64 = fraction.parse().ok()?;
        value * 10i64.pow(3 - fraction.len() as u32)
    };
    Some(minutes * 60_000 + seconds * 1_000 + fraction_ms)
}

fn strip_word_timestamps(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let Some(len) = rest[start..].find('>') else { break };
        let inner = &rest[start + 1..start + len];
        out.push_str(&rest[..start]);
        if parse_timestamp(inner).is_none() {
            out.push_str(&rest[start..start + len + 1]);
        }
        rest = &rest[start + len + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines_metadata_and_repeated_timestamps() {
        let lrc = "[ti:Bengawan Solo]\n[ar:Gesang]\n[00:12.50]Bengawan Solo\n[00:20.00][01:05.00]Riwayatmu ini\n\nbaris tanpa waktu\n[00:30.2]Sedari dulu";
        let lyrics = parse(lrc);
        assert_eq!(lyrics.title.as_deref(), Some("Bengawan Solo"));
        assert_eq!(lyrics.artist.as_deref(), Some("Gesang"));
        let times: Vec<u64> = lyrics.lines.iter().map(|l| l.time_ms).collect();
        assert_eq!(times, vec![12_500, 20_000, 30_200, 65_000]);
        assert_eq!(lyrics.lines[3].text, "Riwayatmu ini");
    }

    #[test]
    fn applies_offset_and_strips_word_timing() {
        let lyrics = parse("[offset:+500]\n[00:01.000]<00:01.00>Kata <00:01.50>demi <tag>kata");
        assert_eq!(lyrics.lines[0].time_ms, 500);
        assert_eq!(lyrics.lines[0].text, "Kata demi <tag>kata");
    }

    #[test]
    fn line_at_finds_active_line() {
        let lyrics = parse("[00:01.00]a\n[00:05.00]b\n[00:05.00]c\n[00:09.00]d");
        assert_eq!(lyrics.line_at(0), None);
        assert_eq!(lyrics.line_at(1_000), Some(0));
        assert_eq!(lyrics.line_at(4_999), Some(0));
        assert_eq!(lyrics.line_at(5_000), Some(2));
        assert_eq!(lyrics.line_at(60_000), Some(3));
    }

    #[test]
    fn rejects_bad_timestamps() {
        assert_eq!(parse_timestamp("00:61.00"), None);
        assert_eq!(parse_timestamp("ab:10"), None);
        assert_eq!(parse_timestamp("01:02"), Some(62_000));
        assert_eq!(parse_timestamp("01:02:5"), Some(62_500));
        assert!(parse("[length:03:20]\n").lines.is_empty());
    }
}
