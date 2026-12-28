use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn be6_bin() -> &'static str {
    env!("CARGO_BIN_EXE_bevaudio")
}

fn run_be6(db: &Path, args: &[&str]) -> (i32, Value, Value) {
    let mut cmd = Command::new(be6_bin());
    cmd.arg("--db").arg(db).arg("--json").args(args);
    let out = cmd.output().expect("failed to execute be6 binary");
    let code = out.status.code().unwrap_or(-1);
    let stdout: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    let stderr: Value = serde_json::from_slice(&out.stderr).unwrap_or(Value::Null);
    (code, stdout, stderr)
}

fn gen_audio(path: &Path, args: &[&str]) -> bool {
    Command::new("ffmpeg")
        .arg("-y")
        .arg("-v")
        .arg("error")
        .args(args)
        .arg(path)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[test]
fn e2e_full_cli_workflow_with_real_media() {
    let tmp = tempdir().unwrap();
    let db = tmp.path().join("bev.sqlite");
    let lib_dir = tmp.path().join("library");
    let usb_dir = tmp.path().join("usb-music");
    fs::create_dir_all(&lib_dir).unwrap();
    fs::create_dir_all(&usb_dir).unwrap();

    // 1. Tools check
    let (code, tools, _) = run_be6(&db, &["tools"]);
    assert_eq!(code, 0);
    assert!(tools.get("ffprobe").is_some());

    // Generate real short media fixtures using ffmpeg if available.
    let flac_16 = lib_dir.join("01 - Artist - Studio.flac");
    let flac_ok = gen_audio(
        &flac_16,
        &[
            "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
            "-ar", "44100", "-sample_fmt", "s16",
            "-metadata", "artist=Artist",
            "-metadata", "title=Studio",
        ],
    );
    let mp3_stereo = lib_dir.join("02 - Artist - Stereo.mp3");
    let _ = gen_audio(
        &mp3_stereo,
        &[
            "-f", "lavfi", "-i", "sine=frequency=523:duration=1",
            "-ar", "44100",
            "-metadata", "artist=Artist",
            "-metadata", "title=Stereo",
        ],
    );
    let eac3_plain = lib_dir.join("03 - NotAtmos.mp4");
    let eac3_ok = gen_audio(
        &eac3_plain,
        &[
            "-f", "lavfi", "-i", "anullsrc=channel_layout=5.1:sample_rate=48000",
            "-t", "1", "-c:a", "eac3",
        ],
    );
    let corrupt_file = lib_dir.join("04 - Corrupt.flac");
    fs::write(&corrupt_file, b"definitely-not-audio-bytes").unwrap();

    // 2. Scan library with real ffprobe
    let (code, scan, _) = run_be6(&db, &["library", "scan", lib_dir.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(scan["tracks_indexed"].as_u64().unwrap() >= 3);
    assert_eq!(scan["corrupt_count"].as_u64().unwrap(), 1);
    if flac_ok {
        assert!(scan["lossless_count"].as_u64().unwrap() >= 1);
    }
    if eac3_ok {
        // Ordinary E-AC-3 5.1 must NEVER be classified as Atmos!
        assert_eq!(scan["atmos_count"].as_u64().unwrap(), 0);
        assert!(scan["surround_non_atmos_count"].as_u64().unwrap() >= 1);
    }

    // 3. Search
    let (code, hits, _) = run_be6(&db, &["search", "Studio"]);
    assert_eq!(code, 0);
    assert!(!hits.as_array().unwrap().is_empty());

    // 4. Playlist import (M3U8) & export
    let m3u = tmp.path().join("RoadTrip.m3u8");
    fs::write(
        &m3u,
        "#EXTM3U\n#EXTINF:1,Artist - Studio\n01 - Artist - Studio.flac\n#EXTINF:1,Missing - Ghost\nmissing.m4a\n",
    )
    .unwrap();
    let (code, pl, _) = run_be6(&db, &["playlist", "import", m3u.to_str().unwrap(), "--name", "RoadTrip"]);
    assert_eq!(code, 0);
    assert_eq!(pl["entries"].as_array().unwrap().len(), 2);
    let (code, resolved, _) = run_be6(&db, &["playlist", "resolve", "RoadTrip"]);
    assert_eq!(code, 0);
    assert!(resolved["entries"][0]["matched_track_id"].is_string());
    assert!(resolved["entries"][1]["matched_track_id"].is_null());

    let exported = tmp.path().join("RoadTrip.portable.json");
    let (code, _, _) = run_be6(&db, &["playlist", "export", "RoadTrip", "--out", exported.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(exported.is_file());

    // 5. Sync plan -> apply -> verify
    let unrelated = usb_dir.join("keep.txt");
    fs::write(&unrelated, b"preserve me").unwrap();

    let (code, sp1, _) = run_be6(
        &db,
        &[
            "sync", "plan",
            "--playlist", "RoadTrip",
            "--device", "usb-e2e",
            "--target", usb_dir.to_str().unwrap(),
            "--prefer", "atmos",
        ],
    );
    assert_eq!(code, 0);
    assert_eq!(sp1["copy_count"].as_u64().unwrap(), 1);
    assert_eq!(sp1["missing_count"].as_u64().unwrap(), 1);
    let plan_id = sp1["plan_id"].as_str().unwrap().to_string();

    let (code, sr1, _) = run_be6(&db, &["sync", "apply", "--plan", &plan_id]);
    assert_eq!(code, 0);
    assert_eq!(sr1["copied"].as_u64().unwrap(), 1);
    assert_eq!(sr1["failed"].as_u64().unwrap(), 0);
    assert!(unrelated.is_file());

    let (code, vr1, _) = run_be6(
        &db,
        &["verify", "--device", "usb-e2e", "--target", usb_dir.to_str().unwrap()],
    );
    assert_eq!(code, 0);
    assert_eq!(vr1["files_ok"].as_u64().unwrap(), 1);
    assert_eq!(vr1["files_mismatched"].as_u64().unwrap(), 0);

    // 6. Second sync writes ZERO unchanged bytes!
    let (code, sp2, _) = run_be6(
        &db,
        &[
            "sync", "plan",
            "--playlist", "RoadTrip",
            "--device", "usb-e2e",
            "--target", usb_dir.to_str().unwrap(),
            "--prefer", "atmos",
        ],
    );
    assert_eq!(code, 0);
    assert_eq!(sp2["copy_count"].as_u64().unwrap(), 0);
    assert_eq!(sp2["skip_unchanged_count"].as_u64().unwrap(), 1);
    assert_eq!(sp2["bytes_to_copy"].as_u64().unwrap(), 0);

    // 7. Tests stage & record & list
    let (code, staged, _) = run_be6(&db, &["tests", "stage", "--target", usb_dir.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(staged["created_files"].as_array().unwrap().len(), 2);

    let (code, _, _) = run_be6(
        &db,
        &[
            "tests", "record",
            "--vehicle", "BE 6 Launch Edition",
            "--firmware", "AdrenoX-1.0",
            "--port", "front-center-console",
            "--fs", "fat32",
            "--code", "03b",
            "--status", "playable",
        ],
    );
    assert_eq!(code, 0);
    let (code, listed, _) = run_be6(&db, &["tests", "list", "--vehicle", "BE 6 Launch Edition"]);
    assert_eq!(code, 0);
    assert_eq!(listed.as_array().unwrap().len(), 1);

    // 8. Job import (valid preview-only + bad traversal rejected with exit code 4)
    let good_job = tmp.path().join("good-job.json");
    fs::write(
        &good_job,
        serde_json::to_string(&json!({
            "schema_version": 1,
            "job_id": "e2e-web-1",
            "playlist_name": "WebList",
            "requested_profile": "be6-dual",
            "preference": "atmos-preferred",
            "items": [{
                "position": 1,
                "title": "Studio",
                "artist": "Artist",
                "dest_relative_path": "Playlists/WebList/001 - Artist - Studio.flac"
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let (code, jrep, _) = run_be6(&db, &["job", "import", good_job.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(jrep["executed"].as_bool(), Some(false));
    assert_eq!(jrep["matched_local"].as_u64().unwrap(), 1);

    let bad_job = tmp.path().join("bad-job.json");
    fs::write(
        &bad_job,
        serde_json::to_string(&json!({
            "schema_version": 1,
            "job_id": "e2e-bad",
            "playlist_name": "Evil",
            "requested_profile": "be6-dual",
            "preference": "atmos-preferred",
            "items": [{
                "position": 1,
                "title": "X",
                "artist": "Y",
                "dest_relative_path": "DASHCAM/hack.mp4"
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let (code, _, err) = run_be6(&db, &["job", "import", bad_job.to_str().unwrap()]);
    assert_eq!(code, 4);
    assert_eq!(err["code"].as_str(), Some("PATH_SAFETY"));

    // 9. Sources import (accepts HTTPS + valid permission, rejects HTTP/traversal)
    let sources_file = tmp.path().join("approved-assets.json");
    fs::write(
        &sources_file,
        serde_json::to_string(&json!({
            "schema_version": 1,
            "assets": [
                {
                    "id": "a1",
                    "source": "dolby-test",
                    "permission": "permitted automotive test download",
                    "original_name": "test.m4a",
                    "expected_codec": "eac3",
                    "dest_relative_path": "BEV-Tests/test.m4a",
                    "download_url": "https://example.com/test.m4a",
                    "intended_use": "validation"
                },
                {
                    "id": "a2",
                    "source": "bad",
                    "permission": "ok",
                    "original_name": "evil.m4a",
                    "expected_codec": "eac3",
                    "dest_relative_path": "../evil.m4a",
                    "download_url": "http://insecure.example.com/evil.m4a",
                    "intended_use": "validation"
                }
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    let (code, srep, _) = run_be6(&db, &["sources", "import", sources_file.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(srep["accepted"].as_u64().unwrap(), 1);
    assert_eq!(srep["rejected"].as_u64().unwrap(), 1);

    // 10. Optional BitTorrent rights validator (offline)
    let good_tr = tmp.path().join("good-torrent.json");
    fs::write(
        &good_tr,
        serde_json::to_string(&json!({
            "publisher": "Open Audio Archive",
            "release_id": "rel-1",
            "license_kind": "public-domain",
            "license_url": "https://creativecommons.org/publicdomain/zero/1.0/",
            "rights_statement": "Public domain recording permitted for BitTorrent distribution",
            "info_hash": "0123456789abcdef0123456789abcdef01234567",
            "expires_at": null,
            "permitted_files": ["track1.flac"],
            "mixed_rights_bundle": false
        }))
        .unwrap(),
    )
    .unwrap();
    let (code, tr1, _) = run_be6(&db, &["torrent-check", good_tr.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(tr1["allowed"].as_bool(), Some(true));

    let bad_tr = tmp.path().join("bad-torrent.json");
    fs::write(
        &bad_tr,
        serde_json::to_string(&json!({
            "publisher": "Sketchy",
            "release_id": "rel-2",
            "license_kind": "explicit-bittorrent-license",
            "license_url": "https://example.com/license",
            "rights_statement": "claimed",
            "info_hash": "0123456789abcdef0123456789abcdef01234567",
            "expires_at": null,
            "permitted_files": ["setup.exe"],
            "mixed_rights_bundle": false
        }))
        .unwrap(),
    )
    .unwrap();
    let (code, tr2, _) = run_be6(&db, &["torrent-check", bad_tr.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(tr2["allowed"].as_bool(), Some(false));
}
