use crate::db::Database;
use crate::error::{Be6Error, Result};
use crate::inspect::{detect_tools, inspect_audio_file};
use crate::models::{AudioCategory, CarSupportState, LibraryScanReport, TrackRecord};
use crate::safety::sha256_file;
use chrono::Utc;
use std::collections::HashSet;
use std::path::Path;
use uuid::Uuid;
use walkdir::WalkDir;

fn is_audio_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "m4a" | "flac" | "mp3" | "aac" | "mp4" | "wav" | "opus"
    )
}

/// Scans a local folder, computes SHA-256 digests, inspects codec metadata,
/// classifies Atmos vs lossless vs stereo vs corrupt, and upserts into SQLite.
pub fn scan_library(db: &Database, root: &Path) -> Result<LibraryScanReport> {
    if !root.is_dir() {
        return Err(Be6Error::InvalidArgument(format!(
            "library root is not a directory: {}",
            root.display()
        )));
    }

    let existing: std::collections::HashMap<_, _> = db
        .list_tracks()?
        .into_iter()
        .map(|t| (t.path, t.id))
        .collect();
    let tools = detect_tools();
    let mut seen_hashes = HashSet::new();
    let mut files_seen = 0usize;
    let mut tracks_indexed = 0usize;
    let mut atmos_count = 0usize;
    let mut lossless_count = 0usize;
    let mut stereo_lossy_count = 0usize;
    let mut surround_non_atmos_count = 0usize;
    let mut unknown_count = 0usize;
    let mut corrupt_count = 0usize;
    let mut duplicates_by_hash = 0usize;
    let mut total_bytes = 0u64;

    for entry in WalkDir::new(root).follow_links(false) {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !is_audio_file(path) {
            continue;
        }
        // Skip hidden macOS resource forks (._*)
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.starts_with("._"))
            .unwrap_or(false)
        {
            continue;
        }

        files_seen += 1;
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        total_bytes = total_bytes.saturating_add(size_bytes);

        let sha256 = sha256_file(path)?;
        if !seen_hashes.insert(sha256.clone()) {
            duplicates_by_hash += 1;
        }

        let info = inspect_audio_file(path);
        match info.category {
            AudioCategory::Atmos => atmos_count += 1,
            AudioCategory::Lossless => lossless_count += 1,
            AudioCategory::StereoLossy => stereo_lossy_count += 1,
            AudioCategory::SurroundNonAtmos => surround_non_atmos_count += 1,
            AudioCategory::Unknown => unknown_count += 1,
            AudioCategory::Corrupt => corrupt_count += 1,
        }

        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");

        let fallback_title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Unknown")
            .to_string();

        let track = TrackRecord {
            id: existing
                .get(path)
                .cloned()
                .unwrap_or_else(|| format!("trk-{}", Uuid::new_v4())),
            path: path.to_path_buf(),
            relative_path: rel,
            sha256,
            size_bytes,
            title: info.title.unwrap_or(fallback_title),
            artist: info.artist.unwrap_or_else(|| "Unknown Artist".to_string()),
            album: info.album,
            genre: info.genre,
            isrc: info.isrc,
            edition: info.edition,
            duration_secs: info.duration_secs,
            container: info.container,
            codec: info.codec,
            channels: info.channels,
            sample_rate_hz: info.sample_rate_hz,
            bit_depth: info.bit_depth,
            bitrate_bps: info.bitrate_bps,
            category: info.category,
            atmos_confidence: info.atmos_confidence,
            car_support: CarSupportState::Untested,
            source_kind: "local".to_string(),
            scanned_at: Utc::now(),
        };

        db.upsert_track(&track)?;
        tracks_indexed += 1;
    }

    Ok(LibraryScanReport {
        root: root.to_path_buf(),
        files_seen,
        tracks_indexed,
        atmos_count,
        lossless_count,
        stereo_lossy_count,
        surround_non_atmos_count,
        unknown_count,
        corrupt_count,
        total_bytes,
        duplicates_by_hash,
        ffprobe_available: tools.ffprobe,
        mediainfo_available: tools.mediainfo,
    })
}

/// Simple search across indexed tracks by title, artist, album, or genre.
pub fn search_tracks(db: &Database, query: &str) -> Result<Vec<TrackRecord>> {
    let q = query.trim().to_lowercase();
    let tracks = db.list_tracks()?;
    if q.is_empty() {
        return Ok(tracks);
    }
    Ok(tracks
        .into_iter()
        .filter(|t| {
            t.title.to_lowercase().contains(&q)
                || t.artist.to_lowercase().contains(&q)
                || t.album
                    .as_deref()
                    .map(|a| a.to_lowercase().contains(&q))
                    .unwrap_or(false)
                || t.genre
                    .as_deref()
                    .map(|g| g.to_lowercase().contains(&q))
                    .unwrap_or(false)
        })
        .collect())
}
