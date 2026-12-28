use crate::db::Database;
use crate::error::{BevError, Result};
use crate::models::{Playlist, PlaylistEntry, QualityPreference};
use crate::playlist::match_entry;
use bev_rules::{BevJob, BevJobImportReport, BevJobItemStatus, JobQualityPreference};
use chrono::Utc;
use std::fs;
use std::path::Path;
use uuid::Uuid;

fn map_pref(pref: &JobQualityPreference) -> QualityPreference {
    match pref {
        JobQualityPreference::AtmosPreferred => QualityPreference::AtmosPreferred,
        JobQualityPreference::AtmosOnly => QualityPreference::AtmosOnly,
        JobQualityPreference::Stereo => QualityPreference::Stereo,
    }
}

/// Imports and validates a portable `bev-job.json` exported from the website/PWA.
///
/// Safety guarantees (Update 0.1):
/// - Validates schema version and rejects traversal, absolute, or `DASHCAM` paths.
/// - Rejects jobs containing unexpected erase/credential keys via strict JSON check.
/// - Rematches items against the local library and saves a preview playlist.
/// - **Never** executes writes, formats disks, or copies files.
pub fn import_job_file(db: &Database, path: &Path) -> Result<BevJobImportReport> {
    let raw = fs::read_to_string(path)?;
    let val: serde_json::Value = serde_json::from_str(&raw)?;
    if let Some(obj) = val.as_object() {
        for forbidden in ["erase_confirmed", "authorization", "credentials", "command", "exec"] {
            if obj.contains_key(forbidden) {
                return Err(BevError::PathSafety(format!(
                    "portable job contains forbidden field '{forbidden}'"
                )));
            }
        }
    }

    let job: BevJob = serde_json::from_value(val)?;
    job.validate().map_err(BevError::PathSafety)?;

    let library = db.list_tracks()?;
    let pref = map_pref(&job.preference);

    let mut matched_local = 0usize;
    let mut missing_local = 0usize;
    let mut statuses = Vec::with_capacity(job.items.len());
    let mut entries = Vec::with_capacity(job.items.len());

    for item in &job.items {
        let entry = PlaylistEntry {
            position: item.position,
            isrc: item.isrc.clone(),
            title: item.title.clone(),
            artist: item.artist.clone(),
            album: None,
            edition: item.edition.clone(),
            duration_secs: item.duration_secs.map(|d| d as f64),
            preferred_format: None,
            public_url: None,
            matched_track_id: None,
            match_reason: None,
        };
        let (matched, reason) = match_entry(&entry, &library, &pref);
        let mut entry = entry;
        if let Some(track) = matched {
            matched_local += 1;
            entry.matched_track_id = Some(track.id.clone());
            entry.match_reason = Some(reason.to_string());
        } else {
            missing_local += 1;
            entry.match_reason = Some(reason.to_string());
        }
        statuses.push(BevJobItemStatus {
            position: item.position,
            title: item.title.clone(),
            artist: item.artist.clone(),
            dest_relative_path: item.dest_relative_path.clone(),
            matched: matched.is_some(),
            reason: reason.to_string(),
        });
        entries.push(entry);
    }

    let playlist = Playlist {
        id: format!("pl-{}", &Uuid::new_v4().to_string()[..8]),
        name: job.playlist_name.clone(),
        source_kind: "pwa-job".to_string(),
        entries,
        updated_at: Utc::now(),
    };
    db.save_playlist(&playlist)?;

    Ok(BevJobImportReport {
        job_id: job.job_id,
        playlist_name: job.playlist_name,
        requested_profile: job.requested_profile,
        total_items: job.items.len(),
        matched_local,
        missing_local,
        executed: false,
        items: statuses,
    })
}
