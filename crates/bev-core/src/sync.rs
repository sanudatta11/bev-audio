use crate::db::Database;
use crate::error::{BevError, Result};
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
use std::collections::HashSet;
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

// Legacy logical IDs are used by the CLI for local staging folders.
// Physical IDs must always resolve to the selected mounted USB volume.
struct MountedVolume {
    identity: String,
    cluster_size: Option<u64>,
}

fn mounted_volume(device: &str, target: &Path) -> Result<Option<MountedVolume>> {
    if target.components().any(|c| {
        c.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case("DASHCAM")
    }) {
        return Err(BevError::PathSafety("DASHCAM is protected".into()));
    }
    if !(device.starts_with("disk")
        || device.starts_with("/dev/")
        || device.starts_with("sd")
        || device.starts_with(r"\\.\PhysicalDrive"))
    {
        return Ok(None);
    }
    let drive = crate::drive::platform_backend()
        .list_drives()?
        .into_iter()
        .find(|d| d.id == device || d.device_node == device)
        .ok_or_else(|| BevError::DeviceNotFound(device.into()))?;
    if let Some(reason) = drive.unsafe_reason() {
        return Err(BevError::UnsafeDevice {
            device: device.into(),
            reason: reason.into(),
        });
    }
    let path = target.canonicalize()?;
    let volume = drive
        .volumes
        .iter()
        .find(|v| {
            !v.hidden
                && !v
                    .label
                    .as_deref()
                    .unwrap_or("")
                    .eq_ignore_ascii_case("DASHCAM")
                && v.mount_point
                    .as_ref()
                    .and_then(|p| p.canonicalize().ok())
                    .as_ref()
                    == Some(&path)
        })
        .ok_or_else(|| {
            BevError::PathSafety(
                "Select an existing mounted volume on this USB drive, excluding DASHCAM".into(),
            )
        })?;
    Ok(Some(MountedVolume {
        identity: format!("{}:{}", drive.fingerprint(), volume.id),
        cluster_size: volume
            .cluster_size_bytes
            .filter(|size| size.is_power_of_two()),
    }))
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
    let mounted = mounted_volume(device_id, target_root)?;
    let cluster = mounted
        .as_ref()
        .and_then(|v| v.cluster_size)
        .or(cluster_size_bytes)
        .unwrap_or(MUSIC_CLUSTER_BYTES);
    if !cluster.is_power_of_two() {
        return Err(BevError::InvalidArgument(
            "Cluster size must be a positive power of two".into(),
        ));
    }
    let library = db.list_tracks()?;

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

        // A journal entry cannot prove the volume or file is unchanged.
        let already_ok = match resolve_safe_relative(target_root, &dest_rel) {
            Ok(full_dest) if full_dest.is_file() => sha256_file(&full_dest)
                .map(|h| h == track.sha256)
                .unwrap_or(false),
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
                    let dest_rel =
                        format!("{DIR_PLAYLISTS}/{safe_pl}/{}", sanitize_filename(&raw_name));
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
            let excluded = match preference {
                QualityPreference::AtmosOnly => track.category != AudioCategory::Atmos
                    || track.atmos_confidence != crate::models::AtmosConfidence::ConfirmedJoc,
                QualityPreference::Stereo => !crate::playlist::is_stereo_candidate(track),
                QualityPreference::AtmosPreferred => false,
            };
            if excluded {
                actions.push(SyncAction {
                    index: i + 1,
                    kind: SyncActionKind::SkipPolicyExcluded,
                    track_id: Some(track.id.clone()),
                    source_path: Some(track.path.clone()),
                    dest_relative_path: None,
                    sha256: Some(track.sha256.clone()),
                    size_bytes: 0,
                    allocated_bytes: 0,
                    reason: "excluded by quality preference".to_string(),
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
        available_free_bytes: fs2::available_space(target_root).ok(),
        status: SyncPlanStatus::Planned,
        created_at: Utc::now(),
    };

    db.save_sync_plan(&plan)?;
    if let Some(volume) = mounted {
        db.bind_volume(&plan.plan_id, &volume.identity)?;
    }
    Ok(plan)
}

/// Applies a saved sync plan using temp-file copy, flush, SHA-256 readback verify,
/// atomic rename, and per-file SQLite journaling. Never deletes unrelated files.
pub fn apply_sync_plan(db: &Database, lock_dir: &Path, plan_id: &str) -> Result<SyncApplyReport> {
    apply_sync_plan_with_progress(db, lock_dir, plan_id, |_, _| {})
}
pub fn apply_sync_plan_with_progress(
    db: &Database,
    lock_dir: &Path,
    plan_id: &str,
    mut progress: impl FnMut(usize, usize),
) -> Result<SyncApplyReport> {
    let device = db.get_sync_plan(plan_id)?.device_id;
    let _lock = DeviceLock::try_acquire(lock_dir, &device)?;
    let mut plan = db.get_sync_plan(plan_id)?;
    if plan.status == SyncPlanStatus::Invalidated {
        return Err(BevError::StalePlan {
            plan_id: plan_id.to_string(),
            reason: "sync plan was invalidated (device may have been repartitioned)".to_string(),
        });
    }

    let binding = db.volume_binding(plan_id)?;
    if mounted_volume(&plan.device_id, &plan.target_root)?.map(|v| v.identity) != binding {
        return Err(BevError::StalePlan {
            plan_id: plan_id.into(),
            reason: "USB volume changed. Preview again.".into(),
        });
    }
    if plan.status == SyncPlanStatus::Planned {
        if let Ok(available) = fs2::available_space(&plan.target_root) {
            if available < plan.allocated_bytes_to_copy {
                return Err(BevError::InsufficientSpace {
                    required: plan.allocated_bytes_to_copy,
                    available,
                });
            }
        }
    }
    if binding.is_none() {
        fs::create_dir_all(&plan.target_root)?;
    }

    plan.status = SyncPlanStatus::InProgress;
    db.save_sync_plan(&plan)?;

    let mut copied = 0usize;
    let mut skipped_unchanged = 0usize;
    let mut skipped_other = 0usize;
    let mut failed = 0usize;
    let mut bytes_written = 0u64;
    let mut failures = Vec::new();

    for (index, action) in plan.actions.iter().enumerate() {
        progress(index, plan.actions.len());
        match action.kind {
            SyncActionKind::SkipUnchanged | SyncActionKind::Copy => {
                let (Some(src), Some(dest_rel), Some(expected_sha)) = (
                    &action.source_path,
                    &action.dest_relative_path,
                    &action.sha256,
                ) else {
                    failed += 1;
                    failures.push(format!("action {} missing path/hash", action.index));
                    continue;
                };

                let dest = resolve_safe_relative(&plan.target_root, dest_rel)?;
                if !plan.target_root.is_dir() {
                    return Err(BevError::DeviceNotFound(plan.device_id.clone()));
                }
                if dest.is_file() && sha256_file(&dest)? == *expected_sha {
                    db.record_journal_entry(
                        &plan.device_id,
                        dest_rel,
                        expected_sha,
                        action.size_bytes,
                        &plan.plan_id,
                    )?;
                    skipped_unchanged += 1;
                    continue;
                }
                if action.kind == SyncActionKind::SkipUnchanged {
                    failed += 1;
                    failures.push(format!("{dest_rel}: destination changed since preview. Preview again."));
                    continue;
                }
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

    progress(plan.actions.len(), plan.actions.len());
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

fn copy_and_verify(
    src: &Path,
    target_root: &Path,
    dest_rel: &str,
    expected_sha: &str,
) -> Result<u64> {
    let dest = resolve_safe_relative(target_root, dest_rel)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }

    if dest.exists() {
        return Err(BevError::PathSafety(format!(
            "Refusing to replace existing file {}",
            dest.display()
        )));
    }
    let mut reader = File::open(src)?;
    let mut writer = tempfile::NamedTempFile::new_in(dest.parent().unwrap())?;
    let tmp_path = writer.path().to_owned();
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
    writer.as_file().sync_all()?;

    let actual_sha = sha256_file(&tmp_path)?;
    if actual_sha != expected_sha {
        return Err(BevError::ChecksumMismatch {
            path: dest_rel.to_string(),
            expected: expected_sha.to_string(),
            actual: actual_sha,
        });
    }

    writer.persist_noclobber(&dest).map_err(|e| e.error)?;
    Ok(total)
}

/// Verifies every journaled file on `target_root` by SHA-256 readback.
pub fn verify_target(db: &Database, device_id: &str, target_root: &Path) -> Result<VerifyReport> {
    mounted_volume(device_id, target_root)?;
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
