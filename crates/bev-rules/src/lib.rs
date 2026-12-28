//! Portable planning, naming, path-safety, matching, and `bev-job.json` rules
//! shared between native `bev-core` and WebAssembly browser builds (Update 0.1).
//!
//! Intentionally free of OS commands, SQLite, and filesystem I/O.

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

pub const FAT32_MAX_FILE_BYTES: u64 = 4_294_967_295; // 4 GiB - 1
pub const DASHCAM_DEFAULT_BYTES: u64 = 2_000_000_000;
pub const DASHCAM_MIN_BYTES: u64 = 1_500_000_000;
pub const DASHCAM_MAX_BYTES: u64 = 2_000_000_000;
pub const DASHCAM_CLUSTER_BYTES: u64 = 128 * 1024;
pub const MUSIC_CLUSTER_BYTES: u64 = 32 * 1024;
pub const JOB_SCHEMA_VERSION: u32 = 1;

/// Calculates actual allocated bytes on disk rounded up to the filesystem cluster size.
pub fn allocated_bytes(file_size: u64, cluster_size: u64) -> u64 {
    if file_size == 0 || cluster_size == 0 {
        return 0;
    }
    let rem = file_size % cluster_size;
    if rem == 0 {
        file_size
    } else {
        file_size.saturating_add(cluster_size - rem)
    }
}

/// Validates sectors per cluster for a given filesystem (`fat32` or `exfat`).
pub fn sectors_per_cluster_for_fs(
    filesystem: &str,
    cluster_bytes: u64,
    logical_sector_size: u64,
) -> Result<u64, String> {
    if logical_sector_size == 0 || !logical_sector_size.is_power_of_two() {
        return Err(format!("invalid logical sector size: {logical_sector_size}"));
    }
    if cluster_bytes == 0 || cluster_bytes % logical_sector_size != 0 {
        return Err(format!(
            "cluster size {cluster_bytes} is not a multiple of sector size {logical_sector_size}"
        ));
    }
    let spc = cluster_bytes / logical_sector_size;
    if !spc.is_power_of_two() || spc > 32768 {
        return Err(format!("unsupported sectors-per-cluster value: {spc}"));
    }
    if filesystem.eq_ignore_ascii_case("fat32") && spc > 128 {
        return Err(format!(
            "FAT32 sectors-per-cluster {spc} exceeds maximum 128"
        ));
    }
    Ok(spc)
}

/// Checks if a filename stem is a Windows reserved device name.
fn is_windows_reserved(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Portable NFC + FAT32 + Windows-safe filename sanitizer.
pub fn sanitize_filename(name: &str) -> String {
    let nfc: String = name.nfc().collect();
    let mut cleaned: String = nfc
        .chars()
        .map(|c| {
            if c.is_control()
                || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            {
                '_'
            } else {
                c
            }
        })
        .collect();

    cleaned = cleaned.trim_end_matches(|c| c == '.' || c == ' ').to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return "_track".to_string();
    }

    let (stem, ext) = match cleaned.rfind('.') {
        Some(idx) if idx > 0 => (&cleaned[..idx], &cleaned[idx..]),
        _ => (cleaned.as_str(), ""),
    };

    if is_windows_reserved(stem) {
        format!("_{stem}{ext}")
    } else {
        cleaned
    }
}

/// Case-insensitive NFC collision key for FAT32 deduplication checks.
pub fn case_insensitive_collision_key(path: &str) -> String {
    path.nfc().collect::<String>().to_lowercase()
}

/// Pure relative-path validator (no filesystem access; safe for WASM).
/// Rejects empty paths, null bytes, leading slashes, Windows drive prefixes,
/// `..` traversal components, and targeting the `DASHCAM` volume/folder.
pub fn validate_safe_relative(rel: &str) -> Result<(), String> {
    if rel.is_empty() || rel.contains('\0') {
        return Err(format!("invalid relative path: {rel:?}"));
    }
    if rel.starts_with('/') || rel.starts_with('\\') {
        return Err(format!("absolute path rejected: {rel}"));
    }
    let bytes = rel.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!("drive-prefixed path rejected: {rel}"));
    }
    for segment in rel.split(['/', '\\']) {
        if segment == ".." {
            return Err(format!("path traversal rejected: {rel}"));
        }
    }
    let first = rel
        .split(['/', '\\'])
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    if first == "DASHCAM" {
        return Err(format!("targeting DASHCAM destination is forbidden: {rel}"));
    }
    Ok(())
}

/// Normalizes metadata tokens for edition-safe matching.
pub fn normalize_token(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Rejects silent substitution of live, remix, explicit, or clean editions.
pub fn edition_compatible(wanted: Option<&str>, candidate: Option<&str>) -> bool {
    match (wanted.map(normalize_token), candidate.map(normalize_token)) {
        (Some(w), Some(c)) if !w.is_empty() && !c.is_empty() => w == c,
        (Some(w), None) if !w.is_empty() => false,
        (None, Some(c)) if !c.is_empty() => {
            !matches!(c.as_str(), "live" | "remix" | "explicit" | "clean")
        }
        _ => true,
    }
}

/// Pure drive layout preview shared by native app, CLI, and PWA.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LayoutPartitionPreview {
    pub order: u32,
    pub label: String,
    pub size_bytes: u64,
    pub filesystem: String,
    pub cluster_size_bytes: u64,
    pub sectors_per_cluster: u64,
}

pub fn preview_dual_layout(
    total_bytes: u64,
    logical_sector_size: u64,
    dashcam_bytes: Option<u64>,
) -> Result<Vec<LayoutPartitionPreview>, String> {
    let sector = if logical_sector_size == 0 {
        512
    } else {
        logical_sector_size
    };
    let cam = dashcam_bytes.unwrap_or(DASHCAM_DEFAULT_BYTES);
    if !(DASHCAM_MIN_BYTES..=DASHCAM_MAX_BYTES).contains(&cam) {
        return Err(format!(
            "DASHCAM size must be between {} and {} bytes (1.5–2.0 GB)",
            DASHCAM_MIN_BYTES, DASHCAM_MAX_BYTES
        ));
    }
    if total_bytes <= cam + (512 * 1024 * 1024) {
        return Err("drive capacity too small for DASHCAM + MUSIC dual layout".to_string());
    }
    let cam_spc = sectors_per_cluster_for_fs("exfat", DASHCAM_CLUSTER_BYTES, sector)?;
    let music_spc = sectors_per_cluster_for_fs("fat32", MUSIC_CLUSTER_BYTES, sector)?;
    let overhead = 16 * 1024 * 1024u64;
    Ok(vec![
        LayoutPartitionPreview {
            order: 1,
            label: "DASHCAM".to_string(),
            size_bytes: cam,
            filesystem: "exfat".to_string(),
            cluster_size_bytes: DASHCAM_CLUSTER_BYTES,
            sectors_per_cluster: cam_spc,
        },
        LayoutPartitionPreview {
            order: 2,
            label: "MUSIC".to_string(),
            size_bytes: total_bytes.saturating_sub(cam + overhead),
            filesystem: "fat32".to_string(),
            cluster_size_bytes: MUSIC_CLUSTER_BYTES,
            sectors_per_cluster: music_spc,
        },
    ])
}

// ---------------------------------------------------------------------------
// Portable `bev-job.json` handoff contract (Update 0.1)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum JobQualityPreference {
    AtmosPreferred,
    AtmosOnly,
    Stereo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BevJobItem {
    pub position: usize,
    pub isrc: Option<String>,
    pub title: String,
    pub artist: String,
    pub edition: Option<String>,
    pub duration_secs: Option<u64>,
    pub expected_sha256: Option<String>,
    /// Safe relative destination path on the MUSIC volume (never absolute, never DASHCAM).
    pub dest_relative_path: String,
}

/// Versioned portable job exported by the website/PWA and imported by the desktop app or CLI.
/// Strictly excludes credentials, absolute paths, executable instructions, and erase authorization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BevJob {
    pub schema_version: u32,
    pub job_id: String,
    pub playlist_name: String,
    pub requested_profile: String,
    pub preference: JobQualityPreference,
    pub items: Vec<BevJobItem>,
}

impl BevJob {
    /// Strictly validates schema version, relative paths, and disallows suspicious fields.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != JOB_SCHEMA_VERSION {
            return Err(format!(
                "unsupported bev-job schema_version {} (expected {JOB_SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        if self.job_id.trim().is_empty() {
            return Err("job_id cannot be empty".to_string());
        }
        if self.playlist_name.trim().is_empty() {
            return Err("playlist_name cannot be empty".to_string());
        }
        if !matches!(self.requested_profile.as_str(), "be6-dual" | "music-only") {
            return Err(format!(
                "invalid requested_profile '{}' (expected be6-dual or music-only)",
                self.requested_profile
            ));
        }
        for item in &self.items {
            validate_safe_relative(&item.dest_relative_path)?;
        }
        Ok(())
    }
}

/// Portable preview report returned after `bevaudio job import` (never executes or formats).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BevJobImportReport {
    pub job_id: String,
    pub playlist_name: String,
    pub requested_profile: String,
    pub total_items: usize,
    pub matched_local: usize,
    pub missing_local: usize,
    pub executed: bool,
    pub items: Vec<BevJobItemStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BevJobItemStatus {
    pub position: usize,
    pub title: String,
    pub artist: String,
    pub dest_relative_path: String,
    pub matched: bool,
    pub reason: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_safe_job_paths_and_rejects_traversal_and_dashcam() {
        assert!(validate_safe_relative("Playlists/RoadTrip/001.m4a").is_ok());
        assert!(validate_safe_relative("../secret.txt").is_err());
        assert!(validate_safe_relative("/abs/path.m4a").is_err());
        assert!(validate_safe_relative("C:\\Users\\song.mp3").is_err());
        assert!(validate_safe_relative("DASHCAM/video.mp4").is_err());
        assert!(validate_safe_relative("dashcam/001.mp4").is_err());
    }

    #[test]
    fn dual_layout_preview_matches_guide_preset() {
        let parts = preview_dual_layout(256_000_000_000, 512, Some(2_000_000_000)).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].label, "DASHCAM");
        assert_eq!(parts[0].cluster_size_bytes, 128 * 1024);
        assert_eq!(parts[1].label, "MUSIC");
        assert_eq!(parts[1].filesystem, "fat32");
        assert_eq!(parts[1].cluster_size_bytes, 32 * 1024);
    }
}
