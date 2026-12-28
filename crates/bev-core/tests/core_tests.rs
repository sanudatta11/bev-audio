use bev_core::drive::{apply_drive_plan, create_drive_plan, MockDriveBackend};
use bev_core::error::BevError;
use bev_core::inspect::classify_ffprobe_json;
use bev_core::job::import_job_file;
use bev_core::models::{
    AtmosConfidence, AudioCategory, CarSupportState, DriveInfo, DrivePlanStatus, DriveProfile,
    Playlist, PlaylistEntry, QualityPreference, SyncActionKind, TrackRecord, VolumeInfo,
};
use bev_core::pack::check_pack;
use bev_core::playlist::{export_portable_playlist, match_entry};
use bev_core::safety::{check_fat32_file_size, sha256_file, DeviceLock};
use bev_core::sync::{apply_sync_plan, create_sync_plan, verify_target};
use bev_core::tests_stage::stage_test_layout;
use bev_core::Database;
use chrono::Utc;
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

fn sample_usb_drive(id: &str, total_bytes: u64, session: &str) -> DriveInfo {
    DriveInfo {
        id: id.to_string(),
        device_node: format!("/dev/{id}"),
        model: "SanDisk Ultra Dual Drive".to_string(),
        serial: Some("SN-TEST-123".to_string()),
        total_bytes,
        logical_sector_size: 512,
        is_external: true,
        is_removable: true,
        is_internal: false,
        is_system: false,
        is_backup: false,
        is_virtual: false,
        is_ambiguous: false,
        bus_protocol: Some("USB".to_string()),
        connection_session: session.to_string(),
        partition_scheme: None,
        volumes: Vec::new(),
    }
}

#[test]
fn drive_plan_blocks_internal_system_and_source_on_target() {
    let db = Database::open_in_memory().unwrap();
    let mut internal = sample_usb_drive("disk0", 256_000_000_000, "s1");
    internal.is_internal = true;
    internal.is_system = true;
    let backend = MockDriveBackend::with_drives(vec![internal]);
    let err = create_drive_plan(&db, &backend, "disk0", DriveProfile::Be6Dual, None, &[]).unwrap_err();
    assert!(matches!(err, BevError::UnsafeDevice { .. }));

    // Source path residing inside target mount must be blocked.
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("Music");
    fs::create_dir_all(&src).unwrap();
    let mut usb = sample_usb_drive("disk4", 256_000_000_000, "s1");
    usb.volumes.push(VolumeInfo {
        id: "disk4s1".to_string(),
        label: Some("OLD".to_string()),
        filesystem: Some("exfat".to_string()),
        mount_point: Some(tmp.path().to_path_buf()),
        total_bytes: 256_000_000_000,
        free_bytes: Some(200_000_000_000),
        cluster_size_bytes: None,
        hidden: false,
        partition_index: 1,
    });
    let backend2 = MockDriveBackend::with_drives(vec![usb]);
    let err2 = create_drive_plan(&db, &backend2, "disk4", DriveProfile::Be6Dual, None, &[src]).unwrap_err();
    assert!(matches!(err2, BevError::UnsafeDevice { .. }));
}

#[test]
fn drive_apply_validates_confirmation_fingerprint_and_geometry() {
    let db = Database::open_in_memory().unwrap();
    let lock_dir = tempdir().unwrap();
    let usb = sample_usb_drive("disk4", 256_000_000_000, "session-1");
    let backend = MockDriveBackend::with_drives(vec![usb]);

    let plan = create_drive_plan(&db, &backend, "disk4", DriveProfile::Be6Dual, Some(2_000_000_000), &[]).unwrap();
    assert_eq!(plan.partitions.len(), 2);
    assert_eq!(plan.partitions[0].label, "DASHCAM");
    assert_eq!(plan.partitions[0].filesystem, "exfat");
    assert_eq!(plan.partitions[0].cluster_size_bytes, 128 * 1024);
    assert_eq!(plan.partitions[0].sectors_per_cluster, 256);
    assert_eq!(plan.partitions[1].label, "MUSIC");
    assert_eq!(plan.partitions[1].filesystem, "fat32");
    assert_eq!(plan.partitions[1].cluster_size_bytes, 32 * 1024);
    assert_eq!(plan.partitions[1].sectors_per_cluster, 64);

    // Wrong confirmation fails.
    let err = apply_drive_plan(&db, &backend, lock_dir.path(), &plan.plan_id, "WRONG").unwrap_err();
    assert!(matches!(err, BevError::ConfirmationFailed(_)));

    // Silent exFAT substitution for MUSIC is caught and fails.
    let mut sub_backend = MockDriveBackend::with_drives(vec![sample_usb_drive("disk4-apply-test", 256_000_000_000, "session-1")]);
    let apply_plan = create_drive_plan(&db, &sub_backend, "disk4-apply-test", DriveProfile::Be6Dual, None, &[]).unwrap();
    sub_backend.simulate_exfat_substitution = true;
    let err2 = apply_drive_plan(&db, &sub_backend, lock_dir.path(), &apply_plan.plan_id, &apply_plan.challenge_text).unwrap_err();
    assert!(matches!(err2, BevError::GeometryMismatch(_)));
    assert_eq!(db.get_drive_plan(&apply_plan.plan_id).unwrap().status, DrivePlanStatus::Failed);

    // Changed connection session invalidates stale plan.
    let stale_backend = MockDriveBackend::with_drives(vec![sample_usb_drive("disk4-apply-test", 256_000_000_000, "session-2")]);
    let ok_backend = MockDriveBackend::with_drives(vec![sample_usb_drive("disk4-apply-test", 256_000_000_000, "session-1")]);
    let p2 = create_drive_plan(&db, &ok_backend, "disk4-apply-test", DriveProfile::Be6Dual, None, &[]).unwrap();
    let err3 = apply_drive_plan(&db, &stale_backend, lock_dir.path(), &p2.plan_id, &p2.challenge_text).unwrap_err();
    assert!(matches!(err3, BevError::StalePlan { .. }));

    // Happy path succeeds and verifies both volumes.
    let p3 = create_drive_plan(&db, &ok_backend, "disk4-apply-test", DriveProfile::Be6Dual, None, &[]).unwrap();
    let older = create_drive_plan(&db, &ok_backend, "disk4-apply-test", DriveProfile::MusicOnly, None, &[]).unwrap();
    let (applied, geom) = apply_drive_plan(&db, &ok_backend, lock_dir.path(), &p3.plan_id, &p3.challenge_text).unwrap();
    assert!(geom.ok);
    assert_eq!(applied.status, DrivePlanStatus::Applied);
    assert_eq!(db.get_drive_plan(&older.plan_id).unwrap().status, DrivePlanStatus::Invalidated);
    assert!(matches!(
        apply_drive_plan(&db, &ok_backend, lock_dir.path(), &older.plan_id, &older.challenge_text),
        Err(BevError::StalePlan { .. })
    ));
}

#[test]
fn classify_atmos_requires_explicit_joc_metadata() {
    let atmos_json = json!({
        "format": { "format_name": "mov,mp4,m4a", "duration": "210.5", "tags": { "title": "Track A", "artist": "Artist A" } },
        "streams": [{
            "codec_type": "audio",
            "codec_name": "eac3",
            "codec_long_name": "ATSC A/52B (AC-3, E-AC-3)",
            "profile": "Dolby Digital Plus + Dolby Atmos (JOC)",
            "channels": 6,
            "sample_rate": "48000",
            "bit_rate": "768000"
        }]
    });
    let r1 = classify_ffprobe_json(&atmos_json, PathBuf::from("a.m4a").as_path());
    assert_eq!(r1.category, AudioCategory::Atmos);
    assert_eq!(r1.atmos_confidence, AtmosConfidence::ConfirmedJoc);

    // Ordinary E-AC-3 5.1 WITHOUT JOC must NOT qualify as Atmos.
    let plain_eac3 = json!({
        "format": { "format_name": "mov,mp4,m4a", "duration": "210.5" },
        "streams": [{
            "codec_type": "audio",
            "codec_name": "eac3",
            "codec_long_name": "ATSC A/52B (AC-3, E-AC-3)",
            "channels": 6,
            "sample_rate": "48000"
        }]
    });
    let r2 = classify_ffprobe_json(&plain_eac3, PathBuf::from("fake-atmos.m4a").as_path());
    assert_eq!(r2.category, AudioCategory::SurroundNonAtmos);
    assert_eq!(r2.atmos_confidence, AtmosConfidence::NotAtmos);

    let flac_json = json!({
        "format": { "format_name": "flac", "duration": "180.0" },
        "streams": [{
            "codec_type": "audio",
            "codec_name": "flac",
            "channels": 2,
            "sample_rate": "96000",
            "bits_per_raw_sample": "24"
        }]
    });
    let r3 = classify_ffprobe_json(&flac_json, PathBuf::from("hi-res.flac").as_path());
    assert_eq!(r3.category, AudioCategory::Lossless);
    assert_eq!(r3.bit_depth, Some(24));
    assert_eq!(r3.sample_rate_hz, Some(96000));
}

#[test]
fn pack_check_reports_missing_parts() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("BE6_Audio.7z.001"), b"dummy").unwrap();
    fs::write(dir.path().join("BE6_Audio.7z.002"), b"dummy").unwrap();
    let report = check_pack(dir.path()).unwrap();
    assert_eq!(report.total_parts, 11);
    assert_eq!(report.present_parts, 2);
    assert_eq!(report.missing_parts, 9);
    assert!(!report.ready_to_extract);
}

#[test]
fn matching_and_portable_playlist_strip_secrets() {
    let make_track = |id: &str, cat: AudioCategory, conf: AtmosConfidence, isrc: &str, edition: Option<&str>| TrackRecord {
        id: id.to_string(),
        path: PathBuf::from(format!("/music/{id}.m4a")),
        relative_path: format!("{id}.m4a"),
        sha256: format!("sha-{id}"),
        size_bytes: 1024,
        title: "Midnight".to_string(),
        artist: "Lane 8".to_string(),
        album: None,
        genre: None,
        isrc: Some(isrc.to_string()),
        edition: edition.map(str::to_string),
        duration_secs: Some(240.0),
        container: None,
        codec: None,
        channels: Some(2),
        sample_rate_hz: Some(48000),
        bit_depth: None,
        bitrate_bps: None,
        category: cat,
        atmos_confidence: conf,
        car_support: CarSupportState::Untested,
        source_kind: "local".to_string(),
        scanned_at: Utc::now(),
    };

    let lib = vec![
        make_track("flac", AudioCategory::Lossless, AtmosConfidence::NotAtmos, "US123", None),
        make_track("live", AudioCategory::Atmos, AtmosConfidence::ConfirmedJoc, "US123", Some("Live")),
    ];
    let entry = PlaylistEntry {
        position: 1,
        isrc: Some("US123".to_string()),
        title: "Midnight".to_string(),
        artist: "Lane 8".to_string(),
        album: None,
        edition: None,
        duration_secs: Some(240.0),
        preferred_format: Some("atmos".to_string()),
        public_url: Some("https://music.apple.com/in/song/123?token=secret".to_string()),
        matched_track_id: None,
        match_reason: None,
    };

    // AtmosPreferred must NOT substitute the Live edition Atmos file; falls back to studio FLAC.
    let (m, _) = match_entry(&entry, &lib, &QualityPreference::AtmosPreferred);
    assert_eq!(m.unwrap().id, "flac");

    // Two eligible files can have identical catalog metadata.
    let alternate = make_track("alternate", AudioCategory::Lossless, AtmosConfidence::NotAtmos, "US123", None);
    let mut selected = entry.clone();
    selected.matched_track_id = Some(alternate.id.clone());
    let duplicates = [lib[0].clone(), alternate];
    let (chosen, _) = match_entry(&selected, &duplicates, &QualityPreference::AtmosPreferred);
    assert_eq!(chosen.unwrap().id, "alternate");

    // AtmosOnly must skip rather than silently downgrade.
    let (m2, reason) = match_entry(&entry, &lib, &QualityPreference::AtmosOnly);
    assert!(m2.is_none());
    assert_eq!(reason, "excluded by quality preference");

    // Export strips signed query parameters.
    let pl = Playlist {
        id: "pl-1".to_string(),
        name: "RoadTrip".to_string(),
        source_kind: "m3u8".to_string(),
        entries: vec![entry],
        updated_at: Utc::now(),
    };
    let exported = export_portable_playlist(&pl);
    assert_eq!(
        exported.items[0].public_catalog_url.as_deref(),
        Some("https://music.apple.com/in/song/123")
    );
}

#[test]
fn sync_writes_zero_unchanged_bytes_on_second_run_and_preserves_unrelated_files() {
    let db = Database::open_in_memory().unwrap();
    let src_dir = tempdir().unwrap();
    let usb_dir = tempdir().unwrap();
    let lock_dir = tempdir().unwrap();

    let song_path = src_dir.path().join("track1.flac");
    fs::write(&song_path, b"lossless-audio-payload-12345").unwrap();
    let sha = sha256_file(&song_path).unwrap();

    // Pre-existing unrelated file on USB must be preserved.
    let unrelated = usb_dir.path().join("notes.txt");
    fs::write(&unrelated, b"keep me").unwrap();

    db.upsert_track(&TrackRecord {
        id: "trk-1".to_string(),
        path: song_path.clone(),
        relative_path: "track1.flac".to_string(),
        sha256: sha.clone(),
        size_bytes: 28,
        title: "Track 1".to_string(),
        artist: "Artist 1".to_string(),
        album: None,
        genre: None,
        isrc: None,
        edition: None,
        duration_secs: Some(120.0),
        container: Some("flac".to_string()),
        codec: Some("flac".to_string()),
        channels: Some(2),
        sample_rate_hz: Some(44100),
        bit_depth: Some(16),
        bitrate_bps: None,
        category: AudioCategory::Lossless,
        atmos_confidence: AtmosConfidence::NotAtmos,
        car_support: CarSupportState::Untested,
        source_kind: "local".to_string(),
        scanned_at: Utc::now(),
    })
    .unwrap();

    // First sync copies 1 file.
    let p1 = create_sync_plan(&db, "usb-1", usb_dir.path(), None, QualityPreference::AtmosPreferred, Some(32768)).unwrap();
    assert_eq!(p1.copy_count, 1);
    assert_eq!(p1.allocated_bytes_to_copy, 32768);
    let r1 = apply_sync_plan(&db, lock_dir.path(), &p1.plan_id).unwrap();
    assert_eq!(r1.copied, 1);
    assert_eq!(r1.failed, 0);
    assert!(unrelated.exists());

    // Second sync writes ZERO unchanged bytes.
    let p2 = create_sync_plan(&db, "usb-1", usb_dir.path(), None, QualityPreference::AtmosPreferred, Some(32768)).unwrap();
    assert_eq!(p2.copy_count, 0);
    assert_eq!(p2.skip_unchanged_count, 1);
    assert_eq!(p2.bytes_to_copy, 0);
    let r2 = apply_sync_plan(&db, lock_dir.path(), &p2.plan_id).unwrap();
    assert_eq!(r2.copied, 0);
    assert_eq!(r2.bytes_written, 0);
    assert_eq!(r2.skipped_unchanged, 1);

    // A zero-byte preview must not authorize an unexpected copy.
    let destination = usb_dir.path().join("AM-Lossless/track1.flac");
    let preview = create_sync_plan(&db, "usb-1", usb_dir.path(), None, QualityPreference::Stereo, None).unwrap();
    fs::remove_file(&destination).unwrap();
    let changed = apply_sync_plan(&db, lock_dir.path(), &preview.plan_id).unwrap();
    assert_eq!((changed.failed, changed.bytes_written), (1, 0));
    assert!(!destination.exists());
    fs::copy(&song_path, &destination).unwrap();

    // Verify target passes, then detects tampering.
    let v1 = verify_target(&db, "usb-1", usb_dir.path()).unwrap();
    assert_eq!(v1.files_ok, 1);
    assert_eq!(v1.files_mismatched, 0);

    let copied_path = usb_dir.path().join("AM-Lossless/track1.flac");
    fs::write(&copied_path, b"corrupted").unwrap();
    let v2 = verify_target(&db, "usb-1", usb_dir.path()).unwrap();
    assert_eq!(v2.files_mismatched, 1);

    // The journal must not mask a changed destination or allow overwrites.
    let retry = create_sync_plan(&db, "usb-1", usb_dir.path(), None, QualityPreference::AtmosPreferred, None).unwrap();
    assert_eq!(retry.skip_unchanged_count, 0);
    assert_eq!(apply_sync_plan(&db, lock_dir.path(), &retry.plan_id).unwrap().failed, 1);
    assert_eq!(fs::read(&copied_path).unwrap(), b"corrupted");

    // Simulate interruption after atomic publication and before journal commit.
    fs::copy(&song_path, &copied_path).unwrap();
    let mut progress = Vec::new();
    use bev_core::sync::apply_sync_plan_with_progress;
    let resumed = apply_sync_plan_with_progress(&db, lock_dir.path(), &retry.plan_id,
        |done, total| progress.push((done, total))).unwrap();
    assert_eq!(resumed.skipped_unchanged, 1);
    assert_eq!(resumed.bytes_written, 0);
    assert_eq!(progress, [(0, 1), (1, 1)]);
    assert!(create_sync_plan(&db, "usb-1", &usb_dir.path().join("DashCam"), None, QualityPreference::Stereo, None).is_err());

    let queue = db.save_queue("Road", &["trk-1".into()]).unwrap();
    assert_eq!(queue.entries[0].matched_track_id.as_deref(), Some("trk-1"));
    assert!(db.save_queue("Road", &["unknown".into()]).is_err());
    assert_eq!(db.list_playlists().unwrap().len(), 1);
    db.delete_playlist("Road").unwrap();
    assert!(db.list_playlists().unwrap().is_empty());

    let mut surround = db.list_tracks().unwrap().remove(0);
    surround.channels = Some(6);
    db.upsert_track(&surround).unwrap();
    let stereo = create_sync_plan(&db, "usb-1", usb_dir.path(), None, QualityPreference::Stereo, None).unwrap();
    assert_eq!(stereo.actions[0].kind, SyncActionKind::SkipPolicyExcluded);
    let (matched, _) = match_entry(&queue.entries[0], std::slice::from_ref(&surround), &QualityPreference::Stereo);
    assert!(matched.is_none());
    db.invalidate_plans_for_device("usb-1").unwrap();
    assert!(matches!(apply_sync_plan(&db, lock_dir.path(), &retry.plan_id), Err(BevError::StalePlan { .. })));
}

#[test]
fn fat32_limit_and_device_lock_and_test_staging() {
    assert!(check_fat32_file_size("huge.flac", 4_294_967_296).is_err());
    assert!(check_fat32_file_size("ok.flac", 4_294_967_295).is_ok());

    let lock_dir = tempdir().unwrap();
    let _l1 = DeviceLock::try_acquire(lock_dir.path(), "disk4-lock-test").unwrap();
    let err = DeviceLock::try_acquire(lock_dir.path(), "disk4-lock-test");
    assert!(matches!(err, Err(BevError::DeviceBusy(_))));

    let stage_dir = tempdir().unwrap();
    let staged = stage_test_layout(stage_dir.path()).unwrap();
    assert_eq!(staged.created_files.len(), 2);
    assert!(stage_dir.path().join("BEV-Tests/README-CHECKLIST.md").is_file());
    assert!(stage_dir.path().join("BEV-Tests/05-Ordered/05-playlist.m3u8").is_file());
    let playlist = stage_dir.path().join("BEV-Tests/05-Ordered/05-playlist.m3u8");
    fs::write(&playlist, "my test tracks").unwrap();
    assert!(stage_test_layout(stage_dir.path()).unwrap().created_files.is_empty());
    assert_eq!(fs::read_to_string(playlist).unwrap(), "my test tracks");
}

#[test]
fn job_import_validates_schema_blocks_bad_paths_and_never_executes() {
    let db = Database::open_in_memory().unwrap();
    let dir = tempdir().unwrap();

    // Valid portable job -> returns preview report with executed=false.
    let ok_path = dir.path().join("ok-job.json");
    fs::write(
        &ok_path,
        serde_json::to_string(&json!({
            "schema_version": 1,
            "job_id": "web-123",
            "playlist_name": "PwaRoadTrip",
            "requested_profile": "be6-dual",
            "preference": "atmos-preferred",
            "items": [{
                "position": 1,
                "isrc": "US999",
                "title": "Horizon",
                "artist": "Ben Bohmer",
                "edition": null,
                "duration_secs": 240,
                "expected_sha256": null,
                "dest_relative_path": "Playlists/PwaRoadTrip/001 - Horizon.m4a"
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let report = import_job_file(&db, &ok_path).unwrap();
    assert!(!report.executed);
    assert_eq!(report.total_items, 1);
    assert_eq!(report.missing_local, 1);

    // Path traversal rejected.
    let bad_path = dir.path().join("bad-traversal.json");
    fs::write(
        &bad_path,
        serde_json::to_string(&json!({
            "schema_version": 1,
            "job_id": "web-bad",
            "playlist_name": "Bad",
            "requested_profile": "be6-dual",
            "preference": "atmos-preferred",
            "items": [{
                "position": 1,
                "title": "Oops",
                "artist": "X",
                "dest_relative_path": "../escape.m4a"
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(matches!(import_job_file(&db, &bad_path), Err(BevError::PathSafety(_))));

    // DASHCAM target rejected.
    let dashcam_path = dir.path().join("bad-dashcam.json");
    fs::write(
        &dashcam_path,
        serde_json::to_string(&json!({
            "schema_version": 1,
            "job_id": "web-cam",
            "playlist_name": "Cam",
            "requested_profile": "be6-dual",
            "preference": "atmos-preferred",
            "items": [{
                "position": 1,
                "title": "Oops",
                "artist": "X",
                "dest_relative_path": "DASHCAM/clip.mp4"
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(matches!(import_job_file(&db, &dashcam_path), Err(BevError::PathSafety(_))));

    // Forbidden erase/credential field rejected.
    let erase_path = dir.path().join("bad-erase.json");
    fs::write(
        &erase_path,
        serde_json::to_string(&json!({
            "schema_version": 1,
            "job_id": "web-erase",
            "playlist_name": "Erase",
            "requested_profile": "be6-dual",
            "preference": "atmos-preferred",
            "erase_confirmed": true,
            "items": []
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(matches!(import_job_file(&db, &erase_path), Err(BevError::PathSafety(_))));
}
