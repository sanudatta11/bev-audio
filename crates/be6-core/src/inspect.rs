use crate::models::{AtmosConfidence, AudioCategory, InspectionResult, ToolStatus};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

pub(crate) fn media_command(bin: &str) -> Command {
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            Some(
                exe.parent()?
                    .join(format!("be6-{}{}", bin, std::env::consts::EXE_SUFFIX)),
            )
        })
        .filter(|path| path.is_file());
    let mut cmd = Command::new(bundled.unwrap_or_else(|| bin.into()));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

fn tool_exists(bin: &str) -> bool {
    media_command(bin)
        .arg(match bin {
            "7z" | "7zz" => "i",
            "diskutil" => "list",
            "mediainfo" => "--Version",
            _ => "-version",
        })
        .output()
        .map(|out| out.status.success())
        .or_else(|_| {
            Command::new("which")
                .arg(bin)
                .output()
                .map(|o| o.status.success())
        })
        .unwrap_or(false)
}

pub fn detect_tools() -> ToolStatus {
    ToolStatus {
        ffprobe: tool_exists("ffprobe"),
        mediainfo: tool_exists("mediainfo"),
        seven_zip: find_7z_binary().is_some(),
        diskutil: tool_exists("diskutil"),
    }
}

pub fn find_7z_binary() -> Option<&'static str> {
    if tool_exists("7zz") {
        Some("7zz")
    } else if tool_exists("7z") {
        Some("7z")
    } else {
        None
    }
}

/// Inspects an audio file using `ffprobe` when available.
/// Enforces strict Atmos qualification: requires explicit E-AC-3 JOC / Dolby Atmos
/// stream metadata — ordinary E-AC-3, 5.1, or filename alone never qualifies.
pub fn inspect_audio_file(path: &Path) -> InspectionResult {
    inspect_with_ffprobe(path).unwrap_or_else(|| inspect_fallback_by_extension(path))
}

fn inspect_with_ffprobe(path: &Path) -> Option<InspectionResult> {
    let output = media_command("ffprobe")
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .ok()?;

    if !output.status.success() {
        return Some(InspectionResult {
            container: None,
            codec: None,
            codec_long_name: None,
            profile: None,
            channels: None,
            channel_layout: None,
            sample_rate_hz: None,
            bit_depth: None,
            bitrate_bps: None,
            duration_secs: None,
            title: None,
            artist: None,
            album: None,
            genre: None,
            isrc: None,
            edition: None,
            category: AudioCategory::Corrupt,
            atmos_confidence: AtmosConfidence::NotAtmos,
            inspector: "ffprobe".to_string(),
            notes: vec!["ffprobe failed to parse file as valid media".to_string()],
        });
    }

    let json: Value = serde_json::from_slice(&output.stdout).ok()?;
    Some(classify_ffprobe_json(&json, path))
}

/// Pure classifier over ffprobe JSON output (unit-testable without invoking ffprobe).
pub fn classify_ffprobe_json(json: &Value, _path: &Path) -> InspectionResult {
    let format = json.get("format").unwrap_or(&Value::Null);
    let streams = json
        .get("streams")
        .and_then(|s| s.as_array())
        .cloned()
        .unwrap_or_default();

    let audio_stream = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(|t| t.as_str()) == Some("audio"));

    let Some(stream) = audio_stream else {
        return InspectionResult {
            container: format
                .get("format_name")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            codec: None,
            codec_long_name: None,
            profile: None,
            channels: None,
            channel_layout: None,
            sample_rate_hz: None,
            bit_depth: None,
            bitrate_bps: None,
            duration_secs: None,
            title: None,
            artist: None,
            album: None,
            genre: None,
            isrc: None,
            edition: None,
            category: AudioCategory::Corrupt,
            atmos_confidence: AtmosConfidence::NotAtmos,
            inspector: "ffprobe".to_string(),
            notes: vec!["no audio stream found".to_string()],
        };
    };

    let codec = stream
        .get("codec_name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_ascii_lowercase());
    let codec_long = stream
        .get("codec_long_name")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let profile = stream
        .get("profile")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let channels = stream
        .get("channels")
        .and_then(|v| v.as_u64())
        .map(|n| n as u32);
    let channel_layout = stream
        .get("channel_layout")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let sample_rate_hz = stream
        .get("sample_rate")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u32>().ok());
    let bit_depth = stream
        .get("bits_per_raw_sample")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u32>().ok())
        .or_else(|| {
            stream
                .get("bits_per_sample")
                .and_then(|v| v.as_u64())
                .map(|n| n as u32)
                .filter(|&n| n > 0)
        });
    let bitrate_bps = stream
        .get("bit_rate")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| {
            format
                .get("bit_rate")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok())
        });
    let duration_secs = format
        .get("duration")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok());

    let tags = format.get("tags").unwrap_or(&Value::Null);
    let get_tag = |keys: &[&str]| -> Option<String> {
        for k in keys {
            if let Some(v) = tags.get(*k).and_then(|x| x.as_str()) {
                let t = v.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
        None
    };

    let title = get_tag(&["title", "TITLE"]);
    let artist = get_tag(&["artist", "ARTIST", "album_artist"]);
    let album = get_tag(&["album", "ALBUM"]);
    let genre = get_tag(&["genre", "GENRE"]);
    let isrc = get_tag(&["ISRC", "isrc", "TSRC"]);
    let edition = get_tag(&["edition", "EDITION", "version", "VERSION"]);

    // Strict Atmos classification: check explicit JOC metadata in profile/long_name/side_data/stream tags.
    let combined_meta = format!(
        "{} {} {}",
        profile.as_deref().unwrap_or(""),
        codec_long.as_deref().unwrap_or(""),
        stream
            .get("side_data_list")
            .map(|v| v.to_string())
            .unwrap_or_default()
    )
    .to_ascii_lowercase();

    let is_eac3 = matches!(codec.as_deref(), Some("eac3") | Some("ec-3") | Some("ec3"));
    let has_joc = combined_meta.contains("joc")
        || combined_meta.contains("joint object coding")
        || combined_meta.contains("dolby atmos")
        || combined_meta.contains("atmos");

    let invalid_stream_params = matches!(channels, Some(0)) || matches!(sample_rate_hz, Some(0));

    let mut notes = Vec::new();
    let (category, atmos_confidence) = if invalid_stream_params {
        notes.push("audio stream has invalid parameters (0 channels or 0 Hz sample rate); classified as corrupt".to_string());
        (AudioCategory::Corrupt, AtmosConfidence::NotAtmos)
    } else if is_eac3 && has_joc {
        (AudioCategory::Atmos, AtmosConfidence::ConfirmedJoc)
    } else if is_eac3 {
        notes.push(
            "E-AC-3 stream without explicit JOC/Atmos metadata; classified as non-Atmos surround"
                .to_string(),
        );
        (AudioCategory::SurroundNonAtmos, AtmosConfidence::NotAtmos)
    } else if matches!(
        codec.as_deref(),
        Some("flac") | Some("alac") | Some("pcm_s16le") | Some("pcm_s24le")
    ) {
        if let Some(sr) = sample_rate_hz {
            if sr > 96_000 {
                notes.push(format!(
                    "sample rate {sr} Hz exceeds guide 96 kHz reference"
                ));
            }
        }
        (AudioCategory::Lossless, AtmosConfidence::NotAtmos)
    } else if matches!(channels, Some(c) if c > 2) {
        notes.push(format!(
            "multi-channel ({}) without Atmos JOC evidence",
            channels.unwrap_or(0)
        ));
        (AudioCategory::SurroundNonAtmos, AtmosConfidence::NotAtmos)
    } else if matches!(
        codec.as_deref(),
        Some("mp3") | Some("aac") | Some("opus") | Some("vorbis")
    ) {
        (AudioCategory::StereoLossy, AtmosConfidence::NotAtmos)
    } else {
        notes.push("unrecognized or untested codec".to_string());
        (AudioCategory::Unknown, AtmosConfidence::NotAtmos)
    };

    InspectionResult {
        container: format
            .get("format_name")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        codec,
        codec_long_name: codec_long,
        profile,
        channels,
        channel_layout,
        sample_rate_hz,
        bit_depth,
        bitrate_bps,
        duration_secs,
        title,
        artist,
        album,
        genre,
        isrc,
        edition,
        category,
        atmos_confidence,
        inspector: "ffprobe".to_string(),
        notes,
    }
}

fn inspect_fallback_by_extension(path: &Path) -> InspectionResult {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let (category, atmos_confidence, note) = match ext.as_str() {
        "flac" => (
            AudioCategory::Lossless,
            AtmosConfidence::NotAtmos,
            "ffprobe unavailable; extension-only lossless classification",
        ),
        "m4a" | "mp4" => (
            AudioCategory::Unknown,
            AtmosConfidence::Unconfirmed,
            "ffprobe unavailable; cannot confirm E-AC-3 JOC Atmos from filename/extension alone",
        ),
        "mp3" | "aac" => (
            AudioCategory::StereoLossy,
            AtmosConfidence::NotAtmos,
            "ffprobe unavailable; extension-only stereo lossy classification",
        ),
        _ => (
            AudioCategory::Unknown,
            AtmosConfidence::NotAtmos,
            "ffprobe unavailable and extension unrecognized",
        ),
    };

    InspectionResult {
        container: if ext.is_empty() { None } else { Some(ext) },
        codec: None,
        codec_long_name: None,
        profile: None,
        channels: None,
        channel_layout: None,
        sample_rate_hz: None,
        bit_depth: None,
        bitrate_bps: None,
        duration_secs: None,
        title: None,
        artist: None,
        album: None,
        genre: None,
        isrc: None,
        edition: None,
        category,
        atmos_confidence,
        inspector: "fallback".to_string(),
        notes: vec![note.to_string()],
    }
}
