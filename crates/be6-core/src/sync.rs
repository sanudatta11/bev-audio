use crate::db::Database;
use crate::error::{Be6Error, Result};
use crate::models::{
    AudioCategory, QualityPreference, SyncAction, SyncActionKind, SyncApplyReport, SyncPlan,
    SyncPlanStatus, TrackRecord, VerifyReport,
};
use crate::playlist::match_entry;
use crate::safety::{
    allocated_bytes, case_insensitive_collision_key, check_fat32_file_size, resolve_safe_relative,
    sanitize_filename, sha256_file, DeviceLock,
};
use crate::{DIR_AM_ATMOS, DIR_AM_LOSSLESS, DIR_PLAYLISTS, MUSIC_CLUSTER_BYTES};
use chrono::Utc;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use uuid::Uuid;

fn build_dest_for_library_track(track: &TrackRecord) -> String {
    let folder = match track.category {
        AudioCategory::Atmos => DIR_AM_ATMOS,
        AudioCategory::Lossless => DIR_AM_LOSSLESS,
        _ => "Other",
    };
    let filename = track
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .map(sanitize_filename)
        .unwrap_or_else(|| "track.audio".to_string());
    format!("{folder}/{filename}")
}

fn deduplicate_relative_path(rel: String, used_keys: &mut HashSet<String>) -> String {
    let key = case_insensitive_collision_key(&rel);
    if used_keys.insert(key) {
        return rel;
    }
    let (base, ext) = match rel.rfind('.') {
        Some(idx) if idx > rel.rfind('/').unwrap_or(0) => (&rel[..idx], &rel[idx..]),
        _ => (rel.as_str(), ""),
    };
    for n in 2..9999 {
        let candidate = format!("{base} ({n}){ext}");
        let k = case_insensitive_collision_key(&candidate);
        if used_keys.insert(k) {
            return candidate;
        }
    }
    rel
}

/// Plans a sync for either a named playlist or the entire indexed library.
pub fn create_sync_plan(
    db: &Database,
    device_id: &str,
    target_root: &Path,
    playlist_name: Option<&str>,
    preference: QualityPreference,
    cluster_size_bytes: Option<u64>,
) -> Result<SyncPlan> {
    let cluster = cluster_size_bytes.unwrap_or(MUSIC_CLUSTER_BYTES);
    let library = db.list_tracks()?;
    let journal: HashMap<String, String> = db
        .get_journal_entries(device_id)?
        .into_iter()
        .map(|(rel, sha, _)| (rel, sha))
        .collect();

    let mut actions = Vec::new();
    let mut used_keys = HashSet::new();
    let mut copy_count = 0usize;
    let mut skip_unchanged_count = 0usize;
    let mut stereo_substitutions = 0usize;
    let mut missing_count = 0usize;
    let mut bytes_to_copy = 0u64;
    let mut allocated_bytes_to_copy = 0u64;

    let build_track_action = |idx: usize,
                              track: &TrackRecord,
                              dest_rel: String,
                              reason: String,
                              substituted_stereo: bool,
                              used_keys: &mut HashSet<String>|
     -> SyncAction {
        let dest_rel = deduplicate_relative_path(dest_rel, used_keys);
        if check_fat32_file_size(&dest_rel, track.size_bytes).is_err() {
            return SyncAction {
                index: idx,
                kind: SyncActionKind::BlockedFat32Limit,
                track_id: Some(track.id.clone()),
                source_path: Some(track.path.clone()),
                dest_relative_path: Some(dest_rel),
                sha256: Some(track.sha256.clone()),
                size_bytes: track.size_bytes,
                allocated_bytes: 0,
                reason: "exceeds FAT32 4 GiB single-file limit".to_string(),
                substituted_stereo,
            };
        }

        // Check if already verified on target (journal + file present, or matching hash on disk).
        let already_ok = match resolve_safe_relative(target_root, &dest_rel) {
            Ok(full_dest) if full_dest.is_file() => {
                if journal.get(&dest_rel).map(|s| s == &track.sha256).unwrap_or(false) {
                    true
                } else {
                    sha256_file(&full_dest)
                        .map(|h| h == track.sha256)
                        .unwrap_or(false)
                }
            }
            _ => false,
        };

        if already_ok {
            SyncAction {
                index: idx,
                kind: SyncActionKind::SkipUnchanged,
                track_id: Some(track.id.clone()),
                source_path: Some(track.path.clone()),
                dest_relative_path: Some(dest_rel),
                sha256: Some(track.sha256.clone()),
                size_bytes: track.size_bytes,
                allocated_bytes: 0,
                reason: "already verified on target (0 bytes written)".to_string(),
                substituted_stereo,
            }
        } else {
            let alloc = allocated_bytes(track.size_bytes, cluster);
            SyncAction {
                index: idx,
                kind: SyncActionKind::Copy,
                track_id: Some(track.id.clone()),
                source_path: Some(track.path.clone()),
                dest_relative_path: Some(dest_rel),
                sha256: Some(track.sha256.clone()),
                size_bytes: track.size_bytes,
                allocated_bytes: alloc,
                reason,
                substituted_stereo,
            }
        }
    };

    if let Some(pl_name) = playlist_name {
        let playlist = db.get_playlist_by_name(pl_name)?;
        let safe_pl = sanitize_filename(&playlist.name);
        for (i, entry) in playlist.entries.iter().enumerate() {
            let (matched, reason) = match_entry(entry, &library, &preference);
            match matched {
                Some(track) => {
                    let ext = track
                        .path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("audio");
                    let raw_name = format!(
                        "{:03} - {} - {}.{}",
                        entry.position, entry.artist, entry.title, ext
                    );
                    let dest_rel = format!(
                        "{DIR_PLAYLISTS}/{safe_pl}/{}",
                        sanitize_filename(&raw_name)
                    );
                    let substituted = preference == QualityPreference::AtmosPreferred
                        && track.category != AudioCategory::Atmos;
                    actions.push(build_track_action(
                        i + 1,
                        track,
                        dest_rel,
                        reason.to_string(),
                        substituted,
                        &mut used_keys,
                    ));
                }
                None => {
                    missing_count += 1;
                    let kind = if reason == "excluded by quality preference" {
                        SyncActionKind::SkipPolicyExcluded
                    } else {
                        SyncActionKind::SkipMissingSource
                    };
                    actions.push(SyncAction {
                        index: i + 1,
                        kind,
                        track_id: None,
                        source_path: None,
                        dest_relative_path: None,
                        sha256: None,
                        size_bytes: 0,
                        allocated_bytes: 0,
                        reason: format!("{} - {}: {reason}", entry.artist, entry.title),
                        substituted_stereo: false,
                    });
                }
            }
        }
    } else {
        for (i, track) in library.iter().enumerate() {
            if matches!(track.category, AudioCategory::Corrupt) {
                actions.push(SyncAction {
                    index: i + 1,
                    kind: SyncActionKind::NeedsReview,
                    track_id: Some(track.id.clone()),
                    source_path: Some(track.path.clone()),
                    dest_relative_path: None,
                    sha256: Some(track.sha256.clone()),
                    size_bytes: 0,
                    allocated_bytes: 0,
                    reason: "corrupt or unreadable media file".to_string(),
                    substituted_stereo: false,
                });
                continue;
            }
            if preference == QualityPreference::AtmosOnly && track.category != AudioCategory::Atmos {
                actions.push(SyncAction {
                    index: i + 1,
                    kind: SyncActionKind::SkipPolicyExcluded,
                    track_id: Some(track.id.clone()),
                    source_path: Some(track.path.clone()),
                    dest_relative_path: None,
                    sha256: Some(track.sha256.clone()),
                    size_bytes: 0,
                    allocated_bytes: 0,
                    reason: "excluded by atmos-only policy".to_string(),
                    substituted_stereo: false,
                });
                continue;
            }
            let dest_rel = build_dest_for_library_track(track);
            actions.push(build_track_action(
                i + 1,
                track,
                dest_rel,
                "library sync".to_string(),
                false,
                &mut used_keys,
            ));
        }
    }

    for a in &actions {
        match a.kind {
            SyncActionKind::Copy => {
                copy_count += 1;
                bytes_to_copy = bytes_to_copy.saturating_add(a.size_bytes);
                allocated_bytes_to_copy = allocated_bytes_to_copy.saturating_add(a.allocated_bytes);
                if a.substituted_stereo {
                    stereo_substitutions += 1;
                }
            }
            SyncActionKind::SkipUnchanged => {
                skip_unchanged_count += 1;
            }
            _ => {}
        }
    }

    let plan = SyncPlan {
        plan_id: format!("syn-{}", &Uuid::new_v4().to_string()[..8]),
        playlist_name: playlist_name.map(str::to_string),
        device_id: device_id.to_string(),
        target_root: target_root.to_path_buf(),
        cluster_size_bytes: cluster,
        preference,
        actions,
        copy_count,
        skip_unchanged_count,
        stereo_substitutions,
        missing_count,
        bytes_to_copy,
        allocated_bytes_to_copy,
        available_free_bytes: None,
        status: SyncPlanStatus::Planned,
        created_at: Utc::now(),
    };

    db.save_sync_plan(&plan)?;
    Ok(plan)
}

/// Applies a saved sync plan using temp-file copy, flush, SHA-256 readback verify,
/// atomic rename, and per-file SQLite journaling. Never deletes unrelated files.
pub fn apply_sync_plan(
    db: &Database,
    lock_dir: &Path,
    plan_id: &str,
) -> Result<SyncApplyReport> {
    let mut plan = db.get_sync_plan(plan_id)?;
    if plan.status == SyncPlanStatus::Invalidated {
        return Err(Be6Error::StalePlan {
            plan_id: plan_id.to_string(),
            reason: "sync plan was invalidated (device may have been repartitioned)".to_string(),
        });
    }

    let _lock = DeviceLock::try_acquire(lock_dir, &plan.device_id)?;
    fs::create_dir_all(&plan.target_root)?;

    plan.status = SyncPlanStatus::InProgress;
    db.save_sync_plan(&plan)?;

    let mut copied = 0usize;
    let mut skipped_unchanged = 0usize;
    let mut skipped_other = 0usize;
    let mut failed = 0usize;
    let mut bytes_written = 0u64;
    let mut failures = Vec::new();

    for action in &plan.actions {
        match action.kind {
            SyncActionKind::SkipUnchanged => {
                skipped_unchanged += 1;
            }
            SyncActionKind::Copy => {
                let (Some(src), Some(dest_rel), Some(expected_sha)) = (
                    &action.source_path,
                    &action.dest_relative_path,
                    &action.sha256,
                ) else {
                    failed += 1;
                    failures.push(format!("action {} missing path/hash", action.index));
                    continue;
                };

                match copy_and_verify(src, &plan.target_root, dest_rel, expected_sha) {
                    Ok(written) => {
                        bytes_written = bytes_written.saturating_add(written);
                        copied += 1;
                        db.record_journal_entry(
                            &plan.device_id,
                            dest_rel,
                            expected_sha,
                            written,
                            &plan.plan_id,
                        )?;
                    }
                    Err(err) => {
                        failed += 1;
                        failures.push(format!("{dest_rel}: {err}"));
                    }
                }
            }
            _ => {
                skipped_other += 1;
            }
        }
    }

    plan.status = if failed == 0 {
        SyncPlanStatus::Completed
    } else {
        SyncPlanStatus::Failed
    };
    db.save_sync_plan(&plan)?;

    Ok(SyncApplyReport {
        plan_id: plan.plan_id,
        copied,
        skipped_unchanged,
        skipped_other,
        failed,
        bytes_written,
        failures,
    })
}

fn copy_and_verify(src: &Path, target_root: &Path, dest_rel: &str, expected_sha: &str) -> Result<u64> {
    let dest = resolve_safe_relative(target_root, dest_rel)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp_name = format!(
        ".{}.be6tmp",
        dest.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("copy")
    );
    let tmp_path = dest.with_file_name(tmp_name);

    let mut reader = File::open(src)?;
    let mut writer = File::create(&tmp_path)?;
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n])?;
        total += n as u64;
    }
    writer.sync_all()?;
    drop(writer);

    let actual_sha = sha256_file(&tmp_path)?;
    if actual_sha != expected_sha {
        let _ = fs::remove_file(&tmp_path);
        return Err(Be6Error::ChecksumMismatch {
            path: dest_rel.to_string(),
            expected: expected_sha.to_string(),
            actual: actual_sha,
        });
    }

    fs::rename(&tmp_path, &dest)?;
    Ok(total)
}

/// Verifies every journaled file on `target_root` by SHA-256 readback.
pub fn verify_target(db: &Database, device_id: &str, target_root: &Path) -> Result<VerifyReport> {
    let entries = db.get_journal_entries(device_id)?;
    let mut files_ok = 0usize;
    let mut files_mismatched = 0usize;
    let mut files_missing = 0usize;
    let mut issues = Vec::new();

    for (rel, expected_sha, _size) in &entries {
        let path = match resolve_safe_relative(target_root, rel) {
            Ok(p) => p,
            Err(e) => {
                issues.push(format!("{rel}: {e}"));
                files_mismatched += 1;
                continue;
            }
        };
        if !path.is_file() {
            files_missing += 1;
            issues.push(format!("missing: {rel}"));
            continue;
        }
        match sha256_file(&path) {
            Ok(actual) if actual == *expected_sha => files_ok += 1,
            Ok(actual) => {
                files_mismatched += 1;
                issues.push(format!(
                    "checksum mismatch: {rel} (expected {expected_sha}, got {actual})"
                ));
            }
            Err(e) => {
                files_mismatched += 1;
                issues.push(format!("read error: {rel}: {e}"));
            }
        }
    }

    Ok(VerifyReport {
        target_root: target_root.to_path_buf(),
        files_checked: entries.len(),
        files_ok,
        files_mismatched,
        files_missing,
        issues,
    })
}
