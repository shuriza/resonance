//! Pemanggilan FFmpeg dan ffprobe sebagai proses terpisah dengan batas waktu.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nada_infra::media::Rendition;
use serde::Deserialize;
use tokio::process::Command;

#[derive(Clone, Debug)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub timeout: Duration,
}

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("{tool} tidak bisa dijalankan: {source}")]
    Spawn { tool: String, source: std::io::Error },
    #[error("{tool} melewati batas waktu {0:?}", .timeout)]
    Timeout { tool: String, timeout: Duration },
    #[error("{tool} gagal (kode {code:?}): {stderr}")]
    Failed { tool: String, code: Option<i32>, stderr: String },
    #[error("keluaran {tool} tidak bisa dibaca: {message}")]
    Output { tool: String, message: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub duration_ms: u64,
    pub codec: String,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
}

#[derive(Deserialize)]
struct ProbeJson {
    #[serde(default)]
    streams: Vec<StreamJson>,
    format: Option<FormatJson>,
}

#[derive(Deserialize)]
struct StreamJson {
    codec_type: Option<String>,
    codec_name: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    duration: Option<String>,
    disposition: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct FormatJson {
    duration: Option<String>,
}

/// Ambil info stream audio pertama dari keluaran `ffprobe -print_format json`. `None` bila berkas
/// tidak berisi audio (misalnya gambar atau video tanpa suara).
pub fn parse_probe(json: &str) -> Result<Option<Probe>, String> {
    let parsed: ProbeJson = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let Some(audio) = parsed.streams.iter().find(|s| {
        s.codec_type.as_deref() == Some("audio") && !s.disposition.as_ref().is_some_and(|d| d["attached_pic"] == 1)
    }) else {
        return Ok(None);
    };
    let seconds = audio
        .duration
        .as_deref()
        .or(parsed.format.as_ref().and_then(|f| f.duration.as_deref()))
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);
    Ok(Some(Probe {
        duration_ms: (seconds * 1000.0).round().max(0.0) as u64,
        codec: audio.codec_name.clone().unwrap_or_default(),
        sample_rate: audio.sample_rate.as_deref().and_then(|s| s.parse().ok()),
        channels: audio.channels,
    }))
}

/// Argumen FFmpeg untuk mengubah satu berkas menjadi HLS tiga kualitas sekaligus (sekali dekode):
/// Opus 64 kbps, AAC 128 kbps, AAC 256 kbps. Setiap kualitas jadi satu berkas fMP4 yang dirujuk
/// playlist dengan byte range, ditambah master playlist untuk pemilihan adaptif.
pub fn hls_args(input: &Path, out_dir: &Path) -> Vec<String> {
    let mut args: Vec<String> =
        ["-hide_banner", "-nostdin", "-loglevel", "error", "-y", "-i"].iter().map(|s| s.to_string()).collect();
    args.push(input.to_string_lossy().into_owned());
    for _ in Rendition::ALL {
        args.extend(["-map".into(), "0:a:0".into()]);
    }
    for (i, r) in Rendition::ALL.iter().enumerate() {
        let sample_rate = if *r == Rendition::Low { "48000" } else { "44100" };
        args.extend([
            format!("-c:a:{i}"),
            r.ffmpeg_codec().into(),
            format!("-b:a:{i}"),
            format!("{}k", r.bitrate_kbps()),
            format!("-ar:a:{i}"),
            sample_rate.into(),
        ]);
    }
    let stream_map = Rendition::ALL
        .iter()
        .enumerate()
        .map(|(i, r)| format!("a:{i},name:{}", r.name()))
        .collect::<Vec<_>>()
        .join(" ");
    args.extend(
        [
            "-ac",
            "2",
            "-f",
            "hls",
            "-hls_time",
            "6",
            "-hls_playlist_type",
            "vod",
            "-hls_segment_type",
            "fmp4",
            "-hls_flags",
            "single_file+independent_segments",
            "-master_pl_name",
            "master.m3u8",
            "-var_stream_map",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    args.push(stream_map);
    args.push("-hls_segment_filename".into());
    args.push(out_dir.join("%v.mp4").to_string_lossy().into_owned());
    args.push(out_dir.join("%v.m3u8").to_string_lossy().into_owned());
    args
}

/// Sampul persegi 640 px (dipotong di tengah bila bukan persegi), JPEG kualitas baik.
pub fn cover_args(input: &Path, output: &Path) -> Vec<String> {
    vec![
        "-hide_banner".into(),
        "-nostdin".into(),
        "-loglevel".into(),
        "error".into(),
        "-y".into(),
        "-i".into(),
        input.to_string_lossy().into_owned(),
        "-vf".into(),
        "scale=640:640:force_original_aspect_ratio=increase,crop=640:640".into(),
        "-frames:v".into(),
        "1".into(),
        "-q:v".into(),
        "3".into(),
        output.to_string_lossy().into_owned(),
    ]
}

impl Tools {
    async fn run(&self, program: &Path, args: &[String]) -> Result<Vec<u8>, ToolError> {
        let tool = program.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|source| ToolError::Spawn { tool: tool.clone(), source })?;
        let output = tokio::time::timeout(self.timeout, child.wait_with_output())
            .await
            .map_err(|_| ToolError::Timeout { tool: tool.clone(), timeout: self.timeout })?
            .map_err(|source| ToolError::Spawn { tool: tool.clone(), source })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(ToolError::Failed {
                tool,
                code: output.status.code(),
                stderr: stderr.chars().rev().take(1500).collect::<String>().chars().rev().collect(),
            });
        }
        Ok(output.stdout)
    }

    pub async fn probe(&self, input: &Path) -> Result<Option<Probe>, ToolError> {
        let args: Vec<String> = ["-v", "error", "-print_format", "json", "-show_format", "-show_streams"]
            .iter()
            .map(|s| s.to_string())
            .chain([input.to_string_lossy().into_owned()])
            .collect();
        let stdout = self.run(&self.ffprobe, &args).await?;
        parse_probe(&String::from_utf8_lossy(&stdout))
            .map_err(|message| ToolError::Output { tool: "ffprobe".into(), message })
    }

    /// Sidik jari Chromaprint (dua menit pertama), dipakai untuk mendeteksi unggahan ulang.
    pub async fn fingerprint(&self, input: &Path) -> Result<String, ToolError> {
        let args: Vec<String> = ["-hide_banner", "-nostdin", "-loglevel", "error", "-i"]
            .iter()
            .map(|s| s.to_string())
            .chain([
                input.to_string_lossy().into_owned(),
                "-map".into(),
                "0:a:0".into(),
                "-t".into(),
                "120".into(),
                "-f".into(),
                "chromaprint".into(),
                "-fp_format".into(),
                "base64".into(),
                "-".into(),
            ])
            .collect();
        let stdout = self.run(&self.ffmpeg, &args).await?;
        let fingerprint = String::from_utf8_lossy(&stdout).trim().to_string();
        if fingerprint.is_empty() {
            return Err(ToolError::Output { tool: "ffmpeg".into(), message: "sidik jari kosong".into() });
        }
        Ok(fingerprint)
    }

    pub async fn transcode_hls(&self, input: &Path, out_dir: &Path) -> Result<(), ToolError> {
        self.run(&self.ffmpeg, &hls_args(input, out_dir)).await.map(|_| ())
    }

    pub async fn render_cover(&self, input: &Path, output: &Path) -> Result<(), ToolError> {
        self.run(&self.ffmpeg, &cover_args(input, output)).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_picks_audio_and_skips_cover_art() {
        let json = r#"{"streams":[
            {"codec_type":"video","codec_name":"png","disposition":{"attached_pic":1}},
            {"codec_type":"audio","codec_name":"flac","sample_rate":"44100","channels":2}
        ],"format":{"duration":"183.456"}}"#;
        let probe = parse_probe(json).unwrap().unwrap();
        assert_eq!(probe.codec, "flac");
        assert_eq!(probe.duration_ms, 183_456);
        assert_eq!(probe.sample_rate, Some(44_100));
        assert_eq!(probe.channels, Some(2));
        assert_eq!(parse_probe(r#"{"streams":[{"codec_type":"video"}]}"#).unwrap(), None);
        assert!(parse_probe("bukan json").is_err());
    }

    #[test]
    fn hls_args_encode_three_renditions() {
        let args = hls_args(Path::new("in.flac"), Path::new("out"));
        let joined = args.join(" ");
        assert_eq!(args.iter().filter(|a| *a == "0:a:0").count(), 3);
        assert!(joined.contains("-c:a:0 libopus -b:a:0 64k -ar:a:0 48000"));
        assert!(joined.contains("-c:a:1 aac -b:a:1 128k"));
        assert!(joined.contains("-c:a:2 aac -b:a:2 256k"));
        assert!(joined.contains("a:0,name:low a:1,name:normal a:2,name:high"));
        assert!(joined.contains("single_file"));
        assert!(args.last().unwrap().ends_with("%v.m3u8"));
    }
}
