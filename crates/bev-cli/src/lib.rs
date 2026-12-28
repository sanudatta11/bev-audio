use bev_core::catalog::{parse_catalog_playlist_json, parse_playlist_url};
use bev_core::db::{default_db_path, default_lock_dir};
use bev_core::drive::{apply_drive_plan, create_drive_plan, platform_backend};
use bev_core::error::{BevError, Result};
use bev_core::inspect::detect_tools;
use bev_core::job::import_job_file;
use bev_core::library::{scan_library, search_tracks};
use bev_core::models::{CarSupportState, DriveProfile, QualityPreference};
use bev_core::pack::{check_pack, import_pack, reconcile_extracted_collection};
use bev_core::playlist::{export_portable_playlist, import_m3u8, import_portable_playlist};
use bev_core::sources::{
    validate_approved_assets_file, validate_torrent_rights, TorrentPublisherRecord,
};
use bev_core::sync::{apply_sync_plan_with_progress, create_sync_plan, verify_target};
use bev_core::tests_stage::{record_test_result, stage_test_layout};
use bev_core::Database;
use clap::{Parser, Subcommand, ValueEnum};

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "bevaudio", version, about = "BEV Audio — USB music manager")]
struct Cli {
    /// Emit machine-readable JSON output
    #[arg(long, global = true)]
    json: bool,

    /// Optional SQLite database path override
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Inspect availability of external tools (ffprobe, mediainfo, 7z, diskutil)
    Tools,

    /// List external USB drives
    Drives {
        #[command(subcommand)]
        action: DrivesAction,
    },

    /// Plan or apply USB drive partitioning (requires confirmation)
    Drive {
        #[command(subcommand)]
        action: DriveAction,
    },

    /// Stage or record vehicle compatibility tests
    Tests {
        #[command(subcommand)]
        action: TestsAction,
    },

    /// Check, import, or reconcile the 11-part BE6_Audio archive
    Pack {
        #[command(subcommand)]
        action: PackAction,
    },

    /// Scan local audio library folders
    Library {
        #[command(subcommand)]
        action: LibraryAction,
    },

    /// Search indexed tracks
    Search { query: String },

    /// Import, export, or list playlists
    Playlist {
        #[command(subcommand)]
        action: PlaylistAction,
    },

    /// Import a portable bev-job.json exported from the website/PWA (preview only)
    Job {
        #[command(subcommand)]
        action: JobAction,
    },

    /// Validate approved asset manifests (per §4 / §5.5)
    Sources {
        #[command(subcommand)]
        action: SourcesAction,
    },

    /// Validate an optional BitTorrent publisher rights record (offline; never connects)
    TorrentCheck { file: PathBuf },

    /// Plan or apply sync operations to a MUSIC volume
    Sync {
        #[command(subcommand)]
        action: SyncAction,
    },

    /// Verify journaled files on a MUSIC volume by SHA-256 readback
    Verify {
        #[arg(long)]
        device: String,
        #[arg(long)]
        target: PathBuf,
    },

    /// Safely eject a connected USB drive
    Eject {
        #[arg(long)]
        device: String,
    },
}

#[derive(Subcommand)]
enum DrivesAction {
    List,
}

#[derive(Clone, ValueEnum)]
enum ProfileArg {
    Be6Dual,
    MusicOnly,
}

impl From<ProfileArg> for DriveProfile {
    fn from(value: ProfileArg) -> Self {
        match value {
            ProfileArg::Be6Dual => DriveProfile::Be6Dual,
            ProfileArg::MusicOnly => DriveProfile::MusicOnly,
        }
    }
}

#[derive(Subcommand)]
enum DriveAction {
    Plan {
        #[arg(long)]
        device: String,
        #[arg(long, value_enum, default_value = "be6-dual")]
        profile: ProfileArg,
        #[arg(long)]
        dashcam_bytes: Option<u64>,
        #[arg(long)]
        protect_path: Vec<PathBuf>,
    },
    Apply {
        #[arg(long)]
        plan: String,
        #[arg(long)]
        confirm: Option<String>,
    },
}

#[derive(Clone, ValueEnum)]
enum SupportArg {
    Untested,
    Missing,
    Visible,
    Playable,
    AtmosIndicated,
}

impl From<SupportArg> for CarSupportState {
    fn from(v: SupportArg) -> Self {
        match v {
            SupportArg::Untested => CarSupportState::Untested,
            SupportArg::Missing => CarSupportState::Missing,
            SupportArg::Visible => CarSupportState::Visible,
            SupportArg::Playable => CarSupportState::Playable,
            SupportArg::AtmosIndicated => CarSupportState::AtmosIndicated,
        }
    }
}

#[derive(Subcommand)]
enum TestsAction {
    Stage {
        #[arg(long)]
        target: PathBuf,
    },
    Record {
        #[arg(long)]
        vehicle: String,
        #[arg(long)]
        firmware: String,
        #[arg(long)]
        port: String,
        #[arg(long)]
        fs: String,
        #[arg(long)]
        code: String,
        #[arg(long, value_enum)]
        status: SupportArg,
        #[arg(long)]
        notes: Option<String>,
    },
    List {
        #[arg(long)]
        vehicle: Option<String>,
    },
}

#[derive(Subcommand)]
enum PackAction {
    Check {
        dir: PathBuf,
    },
    Import {
        source_dir: PathBuf,
        #[arg(long)]
        stage: PathBuf,
    },
    Reconcile {
        dir: PathBuf,
    },
}

#[derive(Subcommand)]
enum LibraryAction {
    Scan { dir: PathBuf },
    List,
}

#[derive(Subcommand)]
enum PlaylistAction {
    /// Match saved entries against the current library without changing the playlist.
    Resolve {
        name: String,
        #[arg(long, value_enum, default_value = "atmos")]
        prefer: PreferArg,
    },
    Save {
        name: String,
        #[arg(long, required = true)]
        track: Vec<String>,
    },
    Delete {
        name: String,
    },
    Import {
        file: PathBuf,
        #[arg(long)]
        name: String,
    },
    Export {
        name: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Parse and normalize a Spotify, Apple Music, or optional Amazon Music playlist URL
    ParseUrl {
        url: String,
    },
    List,
}

#[derive(Subcommand)]
enum JobAction {
    Import {
        file: PathBuf,
        #[arg(long)]
        out_report: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum SourcesAction {
    Import { file: PathBuf },
}

#[derive(Clone, ValueEnum)]
enum PreferArg {
    Atmos,
    AtmosOnly,
    Stereo,
}

impl From<PreferArg> for QualityPreference {
    fn from(v: PreferArg) -> Self {
        match v {
            PreferArg::Atmos => QualityPreference::AtmosPreferred,
            PreferArg::AtmosOnly => QualityPreference::AtmosOnly,
            PreferArg::Stereo => QualityPreference::Stereo,
        }
    }
}

#[derive(Subcommand)]
enum SyncAction {
    Plan {
        #[arg(long)]
        playlist: Option<String>,
        #[arg(long)]
        device: String,
        #[arg(long)]
        target: PathBuf,
        #[arg(long, value_enum, default_value = "atmos")]
        prefer: PreferArg,
        #[arg(long)]
        cluster_size: Option<u64>,
    },
    Apply {
        #[arg(long)]
        plan: String,
    },
}

fn open_db(db_override: Option<PathBuf>) -> Result<Database> {
    let path = db_override.unwrap_or_else(default_db_path);
    Database::open(&path)
}

struct Response {
    value: serde_json::Value,
    human: String,
}

pub fn desktop(
    args: Vec<String>,
    progress: impl Fn(usize, usize),
) -> std::result::Result<serde_json::Value, String> {
    let cli = Cli::try_parse_from(std::iter::once("bevaudio".to_owned()).chain(args))
        .map_err(|e| e.to_string())?;
    if cli.db.is_some()
        || matches!(
            cli.command,
            Commands::Drive {
                action: DriveAction::Apply { .. }
            }
        )
    {
        return Err("Database overrides and formatting are disabled in desktop mode".into());
    }
    run(cli, progress)
        .map(|r| r.value)
        .map_err(|e| format!("{} — {}", e, e.remedy()))
}

#[cfg(test)]
mod desktop_tests {
    use super::desktop;

    #[test]
    fn bridge_rejects_erase_and_database_overrides_before_io() {
        for args in [
            vec!["drive", "apply", "--plan", "test"],
            vec!["--db", "other.sqlite", "library", "list"],
        ] {
            let error =
                desktop(args.into_iter().map(String::from).collect(), |_, _| {}).unwrap_err();
            assert!(error.contains("disabled in desktop mode"));
        }
    }
}

fn run(cli: Cli, progress: impl Fn(usize, usize)) -> Result<Response> {
    let response;
    macro_rules! respond {
        ($value:expr,$human:expr $(,)?) => {
            response = Response {
                value: serde_json::to_value($value)?,
                human: ($human).to_string(),
            }
        };
    }
    let db_path = cli.db.clone();
    let lock_dir = default_lock_dir();

    match cli.command {
        Commands::Tools => {
            let tools = detect_tools();
            let human = format!(
                "ffprobe:   {}\nmediainfo: {}\n7-Zip:     {}\ndiskutil:  {}",
                if tools.ffprobe { "ok" } else { "missing" },
                if tools.mediainfo { "ok" } else { "missing" },
                if tools.seven_zip { "ok" } else { "missing" },
                if tools.diskutil { "ok" } else { "missing" },
            );
            respond!(&tools, &human);
        }
        Commands::Drives {
            action: DrivesAction::List,
        } => {
            let backend = platform_backend();
            let drives = backend.list_drives()?;
            let human = if drives.is_empty() {
                "No external USB drives detected.".to_string()
            } else {
                drives
                    .iter()
                    .map(|d| {
                        format!(
                            "{} | {} | {:.1} GB | {}",
                            d.id,
                            d.model,
                            d.total_bytes as f64 / 1e9,
                            if d.is_safe_target() {
                                "external"
                            } else {
                                d.unsafe_reason().unwrap_or("excluded")
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            respond!(&drives, &human);
        }
        Commands::Drive { action } => match action {
            DriveAction::Plan {
                device,
                profile,
                dashcam_bytes,
                protect_path,
            } => {
                let db = open_db(db_path)?;
                let backend = platform_backend();
                let plan = create_drive_plan(
                    &db,
                    backend.as_ref(),
                    &device,
                    profile.into(),
                    dashcam_bytes,
                    &protect_path,
                )?;
                let human = format!(
                    "Created drive plan {} for {} ({})\nChallenge to apply: {}\nPartitions: {}",
                    plan.plan_id,
                    plan.device_id,
                    plan.device_model,
                    plan.challenge_text,
                    plan.partitions
                        .iter()
                        .map(|p| format!(
                            "#{} {} ({}, {} KiB clusters)",
                            p.order,
                            p.label,
                            p.filesystem,
                            p.cluster_size_bytes / 1024
                        ))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                respond!(&plan, &human);
            }
            DriveAction::Apply { plan, confirm } => {
                let db = open_db(db_path)?;
                let saved = db.get_drive_plan(&plan)?;
                let challenge = match confirm {
                    Some(c) => c,
                    None => {
                        eprint!(
                            "This will ERASE ALL DATA on {}. Type '{}' to continue: ",
                            saved.device_id, saved.challenge_text
                        );
                        io::stderr().flush().ok();
                        let mut line = String::new();
                        io::stdin().lock().read_line(&mut line)?;
                        line.trim().to_string()
                    }
                };
                let backend = platform_backend();
                let (applied, geom) =
                    apply_drive_plan(&db, backend.as_ref(), &lock_dir, &plan, &challenge)?;
                let payload = serde_json::json!({ "plan": applied, "geometry": geom });
                respond!(
                    &payload,
                    &format!("Drive plan {} applied and verified.", applied.plan_id),
                );
            }
        },
        Commands::Tests { action } => match action {
            TestsAction::Stage { target } => {
                let report = stage_test_layout(&target)?;
                respond!(
                    &report,
                    &format!(
                        "Staged {} test layout files under {}",
                        report.created_files.len(),
                        report.target_dir.display()
                    ),
                );
            }
            TestsAction::Record {
                vehicle,
                firmware,
                port,
                fs,
                code,
                status,
                notes,
            } => {
                let db = open_db(db_path)?;
                let rec = record_test_result(
                    &db,
                    &vehicle,
                    &firmware,
                    &port,
                    &fs,
                    &code,
                    status.into(),
                    notes,
                )?;
                respond!(
                    &rec,
                    &format!(
                        "Recorded test {} for {} ({}): {:?}",
                        rec.test_code, rec.vehicle, rec.firmware_version, rec.status
                    ),
                );
            }
            TestsAction::List { vehicle } => {
                let db = open_db(db_path)?;
                let rows = db.list_vehicle_tests(vehicle.as_deref())?;
                let human = format!("{} recorded test result(s).", rows.len());
                respond!(&rows, &human);
            }
        },
        Commands::Pack { action } => match action {
            PackAction::Check { dir } => {
                let report = check_pack(&dir)?;
                let human = format!(
                    "Pack check: {}/{} parts present ({} missing), 7-Zip: {}, ready: {}",
                    report.present_parts,
                    report.total_parts,
                    report.missing_parts,
                    if report.tool_7z_available {
                        "ok"
                    } else {
                        "missing"
                    },
                    report.ready_to_extract
                );
                respond!(&report, &human);
            }
            PackAction::Import { source_dir, stage } => {
                let rec = import_pack(&source_dir, &stage)?;
                respond!(&rec,
                    &format!(
                        "Extracted and reconciled: {}/{} total tracks (Atmos: {}/{}, Lossless: {}/{})",
                        rec.total_found,
                        rec.total_expected,
                        rec.atmos_found,
                        rec.atmos_expected,
                        rec.lossless_found,
                        rec.lossless_expected
                    ),
                );
            }
            PackAction::Reconcile { dir } => {
                let rec = reconcile_extracted_collection(&dir)?;
                respond!(
                    &rec,
                    &format!(
                        "Reconciled: {}/{} total tracks (Atmos: {}/{}, Lossless: {}/{})",
                        rec.total_found,
                        rec.total_expected,
                        rec.atmos_found,
                        rec.atmos_expected,
                        rec.lossless_found,
                        rec.lossless_expected
                    ),
                );
            }
        },
        Commands::Library { action } => match action {
            LibraryAction::Scan { dir } => {
                let db = open_db(db_path)?;
                let report = scan_library(&db, &dir)?;
                let human = format!(
                    "Scanned {} files: {} indexed (Atmos: {}, Lossless: {}, Stereo: {}, Non-Atmos Surround: {}, Unknown: {}, Corrupt: {}, Duplicates: {})",
                    report.files_seen,
                    report.tracks_indexed,
                    report.atmos_count,
                    report.lossless_count,
                    report.stereo_lossy_count,
                    report.surround_non_atmos_count,
                    report.unknown_count,
                    report.corrupt_count,
                    report.duplicates_by_hash
                );
                respond!(&report, &human);
            }
            LibraryAction::List => {
                let db = open_db(db_path)?;
                let tracks = db.list_tracks()?;
                let human = format!("{} indexed track(s).", tracks.len());
                respond!(&tracks, &human);
            }
        },
        Commands::Search { query } => {
            let db = open_db(db_path)?;
            let tracks = search_tracks(&db, &query)?;
            let human = if tracks.is_empty() {
                "No matching tracks found.".to_string()
            } else {
                tracks
                    .iter()
                    .map(|t| format!("{} - {} [{:?}]", t.artist, t.title, t.category))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            respond!(&tracks, &human);
        }
        Commands::Playlist { action } => match action {
            PlaylistAction::Delete { name } => {
                let db = open_db(db_path)?;
                db.delete_playlist(&name)?;
                respond!(
                    serde_json::json!({"deleted":name}),
                    format!("Deleted {name}")
                );
            }
            PlaylistAction::Save { name, track } => {
                let db = open_db(db_path)?;
                let pl = db.save_queue(&name, &track)?;
                respond!(&pl, format!("Saved {name}"));
            }
            PlaylistAction::Import { file, name } => {
                let db = open_db(db_path)?;
                let ext = file
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let pl = if ext == "json" {
                    let raw = fs::read_to_string(&file)?;
                    let parsed: serde_json::Value = serde_json::from_str(&raw)?;
                    if let Ok((_provider, catalog_pl, _variants)) =
                        parse_catalog_playlist_json(&name, &parsed)
                    {
                        db.save_playlist(&catalog_pl)?;
                        catalog_pl
                    } else {
                        import_portable_playlist(&db, &file, Some(&name))?
                    }
                } else {
                    import_m3u8(&db, &file, &name)?
                };
                respond!(
                    &pl,
                    &format!(
                        "Imported playlist '{}' ({} entries).",
                        pl.name,
                        pl.entries.len()
                    ),
                );
            }
            PlaylistAction::Export { name, out } => {
                let db = open_db(db_path)?;
                let pl = db.get_playlist_by_name(&name)?;
                let portable = export_portable_playlist(&pl);
                fs::write(&out, serde_json::to_string_pretty(&portable)?)?;
                respond!(
                    &portable,
                    &format!("Exported portable playlist '{}' to {}", name, out.display()),
                );
            }
            PlaylistAction::ParseUrl { url } => {
                let parsed = parse_playlist_url(&url)?;
                let opt = if parsed.optional { " (optional)" } else { "" };
                respond!(
                    &parsed,
                    &format!(
                        "{}{} playlist '{}' -> {}",
                        parsed.provider.display_name(),
                        opt,
                        parsed.playlist_id,
                        parsed.canonical_url
                    ),
                );
            }
            PlaylistAction::Resolve { name, prefer } => {
                let db = open_db(db_path)?;
                let mut playlist = db.get_playlist_by_name(&name)?;
                let library = db.list_tracks()?;
                let preference = prefer.into();
                let mut matched = 0;
                for entry in &mut playlist.entries {
                    let (track, reason) = bev_core::playlist::match_entry(entry, &library, &preference);
                    entry.matched_track_id = track.map(|t| t.id.clone());
                    entry.match_reason = Some(reason.into());
                    matched += usize::from(track.is_some());
                }
                respond!(&playlist, format!("Matched {matched} of {} entries.", playlist.entries.len()));
            }
            PlaylistAction::List => {
                let db = open_db(db_path)?;
                let list = db.list_playlists()?;
                let human = list
                    .iter()
                    .map(|p| format!("{} ({} entries)", p.name, p.entries.len()))
                    .collect::<Vec<_>>()
                    .join("\n");
                respond!(&list, &human);
            }
        },
        Commands::Job {
            action: JobAction::Import { file, out_report },
        } => {
            let db = open_db(db_path)?;
            let report = import_job_file(&db, &file)?;
            if let Some(out) = out_report {
                fs::write(&out, serde_json::to_string_pretty(&report)?)?;
            }
            let human = format!(
                "Imported job {} ('{}', profile: {}): {} matched, {} missing of {} (preview only; executed=false)",
                report.job_id,
                report.playlist_name,
                report.requested_profile,
                report.matched_local,
                report.missing_local,
                report.total_items
            );
            respond!(&report, &human);
        }
        Commands::Sources {
            action: SourcesAction::Import { file },
        } => {
            let report = validate_approved_assets_file(&file)?;
            let human = format!(
                "Sources manifest checked: {}/{} accepted, {} rejected",
                report.accepted, report.total, report.rejected
            );
            respond!(&report, &human);
        }
        Commands::TorrentCheck { file } => {
            let raw = fs::read_to_string(&file)?;
            let rec: TorrentPublisherRecord = serde_json::from_str(&raw)?;
            let res = validate_torrent_rights(&rec, chrono::Utc::now());
            respond!(
                &res,
                &format!(
                    "Rights check: {} — {}",
                    if res.allowed { "ALLOWED" } else { "REJECTED" },
                    res.reason
                ),
            );
        }
        Commands::Sync { action } => match action {
            SyncAction::Plan {
                playlist,
                device,
                target,
                prefer,
                cluster_size,
            } => {
                let db = open_db(db_path)?;
                let plan = create_sync_plan(
                    &db,
                    &device,
                    &target,
                    playlist.as_deref(),
                    prefer.into(),
                    cluster_size,
                )?;
                let human = format!(
                    "Sync plan {}: copy {}, skip unchanged {}, stereo sub {}, missing {} ({} bytes / {} allocated bytes)",
                    plan.plan_id,
                    plan.copy_count,
                    plan.skip_unchanged_count,
                    plan.stereo_substitutions,
                    plan.missing_count,
                    plan.bytes_to_copy,
                    plan.allocated_bytes_to_copy
                );
                respond!(&plan, &human);
            }
            SyncAction::Apply { plan } => {
                let db = open_db(db_path)?;
                let report = apply_sync_plan_with_progress(&db, &lock_dir, &plan, progress)?;
                let human = format!(
                    "Sync {} complete: copied {}, skipped unchanged {}, failed {}, bytes written {}",
                    report.plan_id,
                    report.copied,
                    report.skipped_unchanged,
                    report.failed,
                    report.bytes_written
                );
                respond!(&report, &human);
            }
        },
        Commands::Verify { device, target } => {
            let db = open_db(db_path)?;
            let report = verify_target(&db, &device, &target)?;
            let human = format!(
                "Verified {}: {} ok, {} mismatched, {} missing (of {})",
                report.target_root.display(),
                report.files_ok,
                report.files_mismatched,
                report.files_missing,
                report.files_checked
            );
            respond!(&report, &human);
        }
        Commands::Eject { device } => {
            let backend = platform_backend();
            let drives = backend.list_drives()?;
            let drive = drives
                .into_iter()
                .find(|d| d.id == device || d.device_node == device)
                .ok_or_else(|| BevError::DeviceNotFound(device.clone()))?;
            if let Some(reason) = drive.unsafe_reason() {
                return Err(BevError::UnsafeDevice {
                    device: drive.id.clone(),
                    reason: reason.into(),
                });
            }
            let _lock = bev_core::safety::DeviceLock::try_acquire(&lock_dir, &drive.id)?;
            backend.eject_drive(&drive)?;
            let payload = serde_json::json!({ "ejected": drive.id });
            respond!(&payload, &format!("Ejected {}.", drive.id));
        }
    }

    Ok(response)
}

pub fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli, |_, _| {}) {
        Ok(r) => {
            println!(
                "{}",
                if json {
                    serde_json::to_string_pretty(&r.value).unwrap()
                } else {
                    r.human
                }
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            if json {
                let payload = err.to_payload();
                eprintln!("{}", serde_json::to_string_pretty(&payload).unwrap());
            } else {
                eprintln!("error [{}]: {}\nremedy: {}", err.code(), err, err.remedy());
            }
            ExitCode::from(err.exit_code() as u8)
        }
    }
}
