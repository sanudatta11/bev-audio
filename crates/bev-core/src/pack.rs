use crate::error::{BevError, Result};
use crate::inspect::find_7z_binary;
use crate::inspect::media_command;
use crate::models::{PackCheckReport, PackPartState, PackPartStatus, PackReconciliation};
use crate::{
    DIR_AM_ATMOS, DIR_AM_LOSSLESS, EXPECTED_ATMOS_BYTES_APPROX, EXPECTED_ATMOS_TRACKS,
    EXPECTED_LOSSLESS_BYTES_APPROX, EXPECTED_LOSSLESS_TRACKS, EXPECTED_PACK_PARTS,
    EXPECTED_TOTAL_TRACKS,
};
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

/// Recommended free space budget for full 11-part archive + extracted collection (~219 GB + overhead).
pub const RECOMMENDED_FREE_BYTES: u64 = 240_000_000_000;

fn expected_part_bytes(part: u8) -> u64 {
    if part == 11 {
        9_400_000_000
    } else {
        10_000_000_000
    }
}

/// Checks presence and approximate sizes of BE6_Audio.7z.001 through BE6_Audio.7z.011.
/// Never infers download URLs from filenames.
pub fn check_pack(source_dir: &Path) -> Result<PackCheckReport> {
    if !source_dir.exists() {
        return Err(BevError::PackInvalid(format!(
            "source directory does not exist: {}",
            source_dir.display()
        )));
    }

    let mut parts = Vec::with_capacity(EXPECTED_PACK_PARTS);
    let mut present_parts = 0usize;
    let mut missing_parts = 0usize;
    let mut total_archive_bytes = 0u64;
    let mut warnings = Vec::new();

    for i in 1..=(EXPECTED_PACK_PARTS as u8) {
        let filename = format!("BE6_Audio.7z.{i:03}");
        let expected = expected_part_bytes(i);
        let path = source_dir.join(&filename);
        if path.is_file() {
            let meta = fs::metadata(&path)?;
            let actual = meta.len();
            total_archive_bytes = total_archive_bytes.saturating_add(actual);
            present_parts += 1;

            // Flag if file size deviates more than 25% from the guide's approximate size.
            let min_ok = expected.saturating_mul(75) / 100;
            let max_ok = expected.saturating_mul(125) / 100;
            let (state, message) = if actual < min_ok || actual > max_ok {
                warnings.push(format!(
                    "{filename} size ({actual} bytes) differs notably from expected ~{expected} bytes"
                ));
                (
                    PackPartState::SizeWarning,
                    Some(
                        "size differs from guide estimate; verify integrity before extract"
                            .to_string(),
                    ),
                )
            } else {
                (PackPartState::Present, None)
            };

            parts.push(PackPartStatus {
                part_number: i,
                filename,
                expected_bytes_approx: expected,
                actual_bytes: Some(actual),
                sha256: None,
                state,
                message,
            });
        } else {
            missing_parts += 1;
            parts.push(PackPartStatus {
                part_number: i,
                filename,
                expected_bytes_approx: expected,
                actual_bytes: None,
                sha256: None,
                state: PackPartState::Missing,
                message: Some(
                    "part missing — keep all 11 parts together in one folder".to_string(),
                ),
            });
        }
    }

    let tool_7z_available = find_7z_binary().is_some();
    if !tool_7z_available {
        warnings.push(
            "7-Zip (7z/7zz) is not installed; install it to test and extract the split archive."
                .to_string(),
        );
    }
    if missing_parts > 0 {
        warnings.push(format!(
            "{missing_parts} of {EXPECTED_PACK_PARTS} archive parts are missing. Connect source before extraction."
        ));
    }

    let ready_to_extract = missing_parts == 0 && tool_7z_available;

    Ok(PackCheckReport {
        source_dir: source_dir.to_path_buf(),
        total_parts: EXPECTED_PACK_PARTS,
        present_parts,
        missing_parts,
        total_archive_bytes,
        recommended_free_bytes: RECOMMENDED_FREE_BYTES,
        available_free_bytes: None,
        ready_to_extract,
        tool_7z_available,
        parts,
        warnings,
    })
}

/// Safely extracts BE6_Audio.7z.001 into a fresh staging directory after testing archive integrity.
pub fn import_pack(source_dir: &Path, staging_dir: &Path) -> Result<PackReconciliation> {
    let report = check_pack(source_dir)?;
    if report.missing_parts > 0 {
        return Err(BevError::PackInvalid(format!(
            "cannot extract: {} of {} parts missing",
            report.missing_parts, report.total_parts
        )));
    }
    let bin = find_7z_binary().ok_or_else(|| {
        BevError::ToolMissing(
            "7-Zip (7z or 7zz) is required to test and extract split archives".to_string(),
        )
    })?;

    let first_part = source_dir.join("BE6_Audio.7z.001");
    let test_out = media_command(bin).args(["t"]).arg(&first_part).output()?;
    if !test_out.status.success() {
        return Err(BevError::PackInvalid(format!(
            "archive integrity test failed: {}",
            String::from_utf8_lossy(&test_out.stderr).trim()
        )));
    }

    fs::create_dir_all(staging_dir)?;
    if staging_dir.symlink_metadata()?.is_symlink() || staging_dir.read_dir()?.next().is_some() {
        return Err(BevError::PackInvalid(
            "Choose an empty local extraction folder".into(),
        ));
    }
    let out_flag = format!("-o{}", staging_dir.display());
    let extract_out = media_command(bin)
        .args(["x", "-aos"])
        .arg(&out_flag)
        .arg(&first_part)
        .output()?;
    if !extract_out.status.success() {
        return Err(BevError::PackInvalid(format!(
            "archive extraction failed: {}",
            String::from_utf8_lossy(&extract_out.stderr).trim()
        )));
    }

    // Reject symlinks or escaping entries post-extraction.
    for entry in WalkDir::new(staging_dir).follow_links(false) {
        let entry = entry.map_err(|e| BevError::PackInvalid(e.to_string()))?;
        if entry.file_type().is_symlink() {
            return Err(BevError::PathSafety(format!(
                "extracted archive contains disallowed symlink: {}",
                entry.path().display()
            )));
        }
    }

    reconcile_extracted_collection(staging_dir)
}

/// Scans an extracted collection directory and reconciles counts/sizes against
/// the guide's expectations (1,009 AM-Atmos, 2,226 AM-Lossless).
pub fn reconcile_extracted_collection(root: &Path) -> Result<PackReconciliation> {
    let atmos_dir = root.join(DIR_AM_ATMOS);
    let lossless_dir = root.join(DIR_AM_LOSSLESS);

    let (atmos_found, atmos_bytes, mut unreadable) = scan_audio_count(&atmos_dir);
    let (lossless_found, lossless_bytes, unreadable_lossless) = scan_audio_count(&lossless_dir);
    unreadable.extend(unreadable_lossless);

    let mut discrepancies = Vec::new();
    if atmos_found != EXPECTED_ATMOS_TRACKS {
        discrepancies.push(format!(
            "{DIR_AM_ATMOS}: found {atmos_found} tracks, guide expects {EXPECTED_ATMOS_TRACKS} (~{:.1} GB)",
            EXPECTED_ATMOS_BYTES_APPROX as f64 / 1e9
        ));
    }
    if lossless_found != EXPECTED_LOSSLESS_TRACKS {
        discrepancies.push(format!(
            "{DIR_AM_LOSSLESS}: found {lossless_found} tracks, guide expects {EXPECTED_LOSSLESS_TRACKS} (~{:.1} GB)",
            EXPECTED_LOSSLESS_BYTES_APPROX as f64 / 1e9
        ));
    }

    Ok(PackReconciliation {
        atmos_found,
        atmos_expected: EXPECTED_ATMOS_TRACKS,
        atmos_bytes,
        lossless_found,
        lossless_expected: EXPECTED_LOSSLESS_TRACKS,
        lossless_bytes,
        total_found: atmos_found + lossless_found,
        total_expected: EXPECTED_TOTAL_TRACKS,
        unreadable,
        discrepancies,
    })
}

fn scan_audio_count(dir: &Path) -> (usize, u64, Vec<String>) {
    if !dir.is_dir() {
        return (0, 0, Vec::new());
    }
    let mut count = 0usize;
    let mut bytes = 0u64;
    let mut unreadable = Vec::new();

    for entry in WalkDir::new(dir).follow_links(false) {
        match entry {
            Ok(e) if e.file_type().is_file() => {
                let ext = e
                    .path()
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                if matches!(ext.as_str(), "m4a" | "flac" | "mp3" | "aac" | "mp4" | "wav") {
                    match e.metadata() {
                        Ok(m) => {
                            count += 1;
                            bytes = bytes.saturating_add(m.len());
                        }
                        Err(_) => unreadable.push(e.path().display().to_string()),
                    }
                }
            }
            Err(err) => unreadable.push(err.to_string()),
            _ => {}
        }
    }
    (count, bytes, unreadable)
}
