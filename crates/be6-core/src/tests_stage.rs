use crate::db::Database;
use crate::error::Result;
use crate::models::{CarSupportState, TestStageReport, VehicleTestRecord};
use crate::DIR_TESTS;
use chrono::Utc;
use std::fs;
use std::path::Path;
use uuid::Uuid;

pub const TEST_CHECKLIST: &[(&str, &str, &str)] = &[
    (
        "01",
        "Known-good stereo MP3",
        "Drive recognition, indexing and ordinary playback",
    ),
    (
        "02",
        "Stereo AAC in MP4",
        "Whether the audio-only container is indexed",
    ),
    (
        "03",
        "E-AC-3 JOC in M4A at 768 kbps",
        "Whether the player lists, plays and explicitly identifies Atmos",
    ),
    (
        "03b",
        "FLAC at 16/44.1 and 24/96",
        "Which lossless formats work reliably",
    ),
    (
        "04",
        "Matching non-Atmos surround control",
        "Whether the player distinguishes ordinary surround from Atmos",
    ),
    (
        "05",
        "Numbered folder and relative M3U8",
        "Ordering, playlist support and behaviour after reconnect",
    ),
];

/// Stages the compatibility validation layout under `<target_mount>/BE6-Tests/`
/// without bundling any restricted Dolby test vectors.
pub fn stage_test_layout(target_mount: &Path) -> Result<TestStageReport> {
    let base = target_mount.join(DIR_TESTS);
    let numbered = base.join("05-Ordered");
    fs::create_dir_all(&numbered)?;

    let mut created_files = Vec::new();

    let mut readme = String::from(
        "# BE 6 USB Playback Validation Checklist\n\n\
        Test while parked at low volume in the front center console media port.\n\
        Record vehicle software version, USB port, disk layout, and filesystem.\n\n\
        For each item, record: missing / visible / playable / atmos-indicated.\n\n",
    );
    for (code, name, desc) in TEST_CHECKLIST {
        readme.push_str(&format!("- [ ] **{code} • {name}** — {desc}\n"));
    }
    readme.push_str(
        "\nNote: Supply your own authorized test signals. Never bundle restricted Dolby vectors.\n\
        Source reference: https://professionalsupport.dolby.com/s/article/App-Development-for-Automotive-Test-Content\n",
    );

    let readme_path = base.join("README-CHECKLIST.md");
    fs::write(&readme_path, readme)?;
    created_files.push(format!("{DIR_TESTS}/README-CHECKLIST.md"));

    let m3u8 = "#EXTM3U\n\
        # Place short test files alongside this playlist using relative paths:\n\
        # 01-stereo.mp3\n\
        # 02-stereo-aac.mp4\n\
        # 03-atmos-eac3-joc.m4a\n\
        # 03b-flac-16-441.flac\n\
        # 03b-flac-24-96.flac\n\
        # 04-surround-control.m4a\n";
    let m3u8_path = numbered.join("05-playlist.m3u8");
    fs::write(&m3u8_path, m3u8)?;
    created_files.push(format!("{DIR_TESTS}/05-Ordered/05-playlist.m3u8"));

    Ok(TestStageReport {
        target_dir: base,
        created_files,
        notes: vec![
            "No restricted test vectors are bundled; add authorized test files before vehicle playback.".to_string(),
            "Record results with `be6 tests record`.".to_string(),
        ],
    })
}

pub fn record_test_result(
    db: &Database,
    vehicle: &str,
    firmware_version: &str,
    usb_port: &str,
    filesystem: &str,
    test_code: &str,
    status: CarSupportState,
    notes: Option<String>,
) -> Result<VehicleTestRecord> {
    let test_name = TEST_CHECKLIST
        .iter()
        .find(|(c, _, _)| *c == test_code)
        .map(|(_, n, _)| *n)
        .unwrap_or("Custom test")
        .to_string();

    let rec = VehicleTestRecord {
        id: format!("tst-{}", &Uuid::new_v4().to_string()[..8]),
        vehicle: vehicle.to_string(),
        firmware_version: firmware_version.to_string(),
        usb_port: usb_port.to_string(),
        filesystem: filesystem.to_string(),
        test_code: test_code.to_string(),
        test_name,
        status,
        notes,
        recorded_at: Utc::now(),
    };
    db.record_vehicle_test(&rec)?;
    Ok(rec)
}
