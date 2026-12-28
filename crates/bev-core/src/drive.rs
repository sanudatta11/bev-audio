use crate::db::Database;
use crate::error::{BevError, Result};
use crate::models::{
    DriveInfo, DrivePlan, DrivePlanStatus, DriveProfile, GeometryCheck, PartitionScheme,
    PlannedPartition, VolumeInfo,
};
use crate::safety::{path_is_inside, sectors_per_cluster_for_fs, DeviceLock};
use crate::{
    DASHCAM_CLUSTER_BYTES, DASHCAM_DEFAULT_BYTES, DASHCAM_MAX_BYTES, DASHCAM_MIN_BYTES,
    MUSIC_CLUSTER_BYTES,
};
use chrono::Utc;
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;
use uuid::Uuid;

pub trait DriveBackend: Send + Sync {
    fn list_drives(&self) -> Result<Vec<DriveInfo>>;
    fn apply_plan(&self, plan: &DrivePlan, live_drive: &DriveInfo) -> Result<DriveInfo>;
    fn eject_drive(&self, drive: &DriveInfo) -> Result<()>;
}

/// Validates that the observed post-format geometry exactly matches the requested plan.
/// Never allows silent substitution of exFAT for MUSIC.
pub fn verify_geometry(plan: &DrivePlan, actual: &DriveInfo) -> GeometryCheck {
    let mut issues = Vec::new();
    let visible: Vec<&VolumeInfo> = actual.volumes.iter().filter(|v| !v.hidden).collect();

    if visible.len() != plan.partitions.len() {
        issues.push(format!(
            "expected {} partitions, found {}",
            plan.partitions.len(),
            visible.len()
        ));
    }

    for expected in &plan.partitions {
        let matched = visible.iter().find(|v| {
            v.partition_index == expected.order
                || v.label
                    .as_deref()
                    .map(|l| l.eq_ignore_ascii_case(&expected.label))
                    .unwrap_or(false)
        });
        match matched {
            None => issues.push(format!(
                "missing partition {} ({})",
                expected.order, expected.label
            )),
            Some(vol) => {
                if let Some(label) = &vol.label {
                    if !label.eq_ignore_ascii_case(&expected.label) {
                        issues.push(format!(
                            "partition {} label mismatch: expected {}, got {}",
                            expected.order, expected.label, label
                        ));
                    }
                }
                match &vol.filesystem {
                    None => issues.push(format!(
                        "partition {} ({}) filesystem could not be read back",
                        expected.order, expected.label
                    )),
                    Some(fs) => {
                        let norm = fs.to_ascii_lowercase();
                        let exp = expected.filesystem.to_ascii_lowercase();
                        if !norm.contains(&exp) {
                            issues.push(format!(
                                "partition {} ({}) filesystem mismatch: expected {}, got {} (no silent substitution allowed)",
                                expected.order, expected.label, expected.filesystem, fs
                            ));
                        }
                    }
                }
                if let Some(cluster) = vol.cluster_size_bytes {
                    if cluster != expected.cluster_size_bytes {
                        issues.push(format!(
                            "partition {} ({}) cluster size mismatch: expected {} bytes, got {} bytes",
                            expected.order, expected.label, expected.cluster_size_bytes, cluster
                        ));
                    }
                }
            }
        }
    }

    GeometryCheck {
        ok: issues.is_empty(),
        expected_partitions: plan.partitions.len(),
        actual_partitions: visible.len(),
        issues,
    }
}

/// Builds and persists a non-destructive preview plan bound to live device identity.
pub fn create_drive_plan(
    db: &Database,
    backend: &dyn DriveBackend,
    device_id: &str,
    profile: DriveProfile,
    dashcam_bytes: Option<u64>,
    protected_paths: &[PathBuf],
) -> Result<DrivePlan> {
    let drives = backend.list_drives()?;
    let drive = drives
        .into_iter()
        .find(|d| d.id == device_id || d.device_node == device_id)
        .ok_or_else(|| BevError::DeviceNotFound(device_id.to_string()))?;

    if let Some(reason) = drive.unsafe_reason() {
        return Err(BevError::UnsafeDevice {
            device: drive.id.clone(),
            reason: reason.to_string(),
        });
    }

    // Block erasure when any source or backup path resides on the target device.
    for vol in &drive.volumes {
        if let Some(mount) = &vol.mount_point {
            for protected in protected_paths {
                if path_is_inside(protected, mount) {
                    return Err(BevError::UnsafeDevice {
                        device: drive.id.clone(),
                        reason: format!(
                            "source or backup path '{}' resides on target volume '{}'",
                            protected.display(),
                            mount.display()
                        ),
                    });
                }
            }
        }
    }

    let sector_size = if drive.logical_sector_size == 0 {
        512
    } else {
        drive.logical_sector_size
    };

    let mut partitions = Vec::new();
    let mut notes = Vec::new();

    match profile {
        DriveProfile::Be6Dual => {
            let cam_bytes = dashcam_bytes.unwrap_or(DASHCAM_DEFAULT_BYTES);
            if !(DASHCAM_MIN_BYTES..=DASHCAM_MAX_BYTES).contains(&cam_bytes) {
                return Err(BevError::InvalidArgument(format!(
                    "DASHCAM size must be between {} and {} bytes (1.5–2.0 GB)",
                    DASHCAM_MIN_BYTES, DASHCAM_MAX_BYTES
                )));
            }
            if drive.total_bytes <= cam_bytes + (512 * 1024 * 1024) {
                return Err(BevError::InsufficientSpace {
                    required: cam_bytes + (512 * 1024 * 1024),
                    available: drive.total_bytes,
                });
            }
            let cam_spc = sectors_per_cluster_for_fs("exfat", DASHCAM_CLUSTER_BYTES, sector_size)?;
            let music_spc = sectors_per_cluster_for_fs("fat32", MUSIC_CLUSTER_BYTES, sector_size)?;
            let overhead = 16 * 1024 * 1024u64;
            let music_bytes = drive.total_bytes.saturating_sub(cam_bytes + overhead);

            partitions.push(PlannedPartition {
                order: 1,
                label: "DASHCAM".to_string(),
                size_bytes: cam_bytes,
                filesystem: "exfat".to_string(),
                cluster_size_bytes: DASHCAM_CLUSTER_BYTES,
                sectors_per_cluster: cam_spc,
            });
            partitions.push(PlannedPartition {
                order: 2,
                label: "MUSIC".to_string(),
                size_bytes: music_bytes,
                filesystem: "fat32".to_string(),
                cluster_size_bytes: MUSIC_CLUSTER_BYTES,
                sectors_per_cluster: music_spc,
            });
            notes.push("MBR partition table selected first per BE 6 USB plan.".to_string());
            notes.push(
                "Test both partitions in the front center console media port before bulk import."
                    .to_string(),
            );
            if drive.total_bytes < 120_000_000_000 {
                notes.push(
                    "Drive is smaller than 128 GB; full 109.4 GB pack may not fit.".to_string(),
                );
            }
        }
        DriveProfile::MusicOnly => {
            let music_spc = sectors_per_cluster_for_fs("fat32", MUSIC_CLUSTER_BYTES, sector_size)?;
            let overhead = 16 * 1024 * 1024u64;
            partitions.push(PlannedPartition {
                order: 1,
                label: "MUSIC".to_string(),
                size_bytes: drive.total_bytes.saturating_sub(overhead),
                filesystem: "fat32".to_string(),
                cluster_size_bytes: MUSIC_CLUSTER_BYTES,
                sectors_per_cluster: music_spc,
            });
            notes.push(
                "Music-only diagnostic profile (single FAT32 partition, 32 KiB clusters)."
                    .to_string(),
            );
        }
    }

    let plan_id = format!("drv-{}", &Uuid::new_v4().to_string()[..8]);
    let challenge_text = format!("ERASE {}", drive.id);

    let plan = DrivePlan {
        plan_id,
        device_id: drive.id.clone(),
        device_node: drive.device_node.clone(),
        device_model: drive.model.clone(),
        device_fingerprint: drive.fingerprint(),
        total_bytes: drive.total_bytes,
        logical_sector_size: sector_size,
        profile,
        partition_scheme: PartitionScheme::Mbr,
        partitions,
        affected_volumes: drive.volumes.clone(),
        challenge_text,
        status: DrivePlanStatus::Planned,
        created_at: Utc::now(),
        notes,
    };

    db.save_drive_plan(&plan)?;
    Ok(plan)
}

/// Applies a saved drive plan after strict live revalidation, typed confirmation,
/// per-device OS locking, and post-format geometry readback verification.
pub fn apply_drive_plan(
    db: &Database,
    backend: &dyn DriveBackend,
    lock_dir: &Path,
    plan_id: &str,
    confirmation: &str,
) -> Result<(DrivePlan, GeometryCheck)> {
    let device = db.get_drive_plan(plan_id)?.device_id;
    let _lock = DeviceLock::try_acquire(lock_dir, &device)?;
    let mut plan = db.get_drive_plan(plan_id)?;
    if plan.status != DrivePlanStatus::Planned {
        return Err(BevError::StalePlan {
            plan_id: plan_id.to_string(),
            reason: format!("plan status is {:?}, expected Planned", plan.status),
        });
    }

    if confirmation.trim() != plan.challenge_text {
        return Err(BevError::ConfirmationFailed(format!(
            "expected '{}'",
            plan.challenge_text
        )));
    }

    let live_drive = backend
        .list_drives()?
        .into_iter()
        .find(|d| d.id == plan.device_id)
        .ok_or_else(|| BevError::StalePlan {
            plan_id: plan_id.to_string(),
            reason: "target device is no longer connected".to_string(),
        })?;

    if live_drive.fingerprint() != plan.device_fingerprint {
        plan.status = DrivePlanStatus::Invalidated;
        let _ = db.save_drive_plan(&plan);
        return Err(BevError::StalePlan {
            plan_id: plan_id.to_string(),
            reason: "device identity, capacity, or connection session changed since preview"
                .to_string(),
        });
    }

    if let Some(reason) = live_drive.unsafe_reason() {
        return Err(BevError::UnsafeDevice {
            device: live_drive.id.clone(),
            reason: reason.to_string(),
        });
    }

    let result = backend.apply_plan(&plan, &live_drive);
    match result {
        Err(err) => {
            plan.status = DrivePlanStatus::Failed;
            let _ = db.save_drive_plan(&plan);
            Err(err)
        }
        Ok(after) => {
            let geom = verify_geometry(&plan, &after);
            if geom.ok {
                plan.status = DrivePlanStatus::Applied;
                db.invalidate_plans_for_device(&plan.device_id)?;
                db.save_drive_plan(&plan)?;
                Ok((plan, geom))
            } else {
                plan.status = DrivePlanStatus::Failed;
                db.save_drive_plan(&plan)?;
                Err(BevError::GeometryMismatch(geom.issues.join("; ")))
            }
        }
    }
}

/// Default platform backend factory.
pub fn platform_backend() -> Box<dyn DriveBackend> {
    #[cfg(target_os = "macos")]
    {
        Box::new(MacOsDriveBackend)
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(WindowsDriveBackend)
    }
    #[cfg(target_os = "linux")]
    {
        Box::new(LinuxDriveBackend)
    }
}

// ---------------------------------------------------------------------------
// macOS Adapter (read-only discovery + safe eject; erase guarded for helper)
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
pub struct MacOsDriveBackend;

#[cfg(target_os = "macos")]
impl DriveBackend for MacOsDriveBackend {
    fn list_drives(&self) -> Result<Vec<DriveInfo>> {
        let output = Command::new("diskutil")
            .args(["list", "external", "physical"])
            .output()?;
        if !output.status.success() {
            return Ok(Vec::new());
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut drives: Vec<DriveInfo> = Vec::new();
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("/dev/disk") {
                let node = trimmed.split_whitespace().next().unwrap_or("");
                if node.is_empty() {
                    continue;
                }
                let id = node.trim_start_matches("/dev/").to_string();
                let info = query_macos_disk_info(&id, node);
                drives.push(info);
            } else if let Some(drive) = drives.last_mut() {
                let Some(part) = trimmed.split_whitespace().last() else {
                    continue;
                };
                let prefix = format!("{}s", drive.id);
                let Some(partition_index) = part.strip_prefix(&prefix).and_then(|n| n.parse().ok())
                else {
                    continue;
                };
                let info = Command::new("diskutil").args(["info", part]).output()?;
                let data = String::from_utf8_lossy(&info.stdout);
                let get = |key: &str| {
                    data.lines()
                        .filter_map(|line| line.split_once(':'))
                        .find(|(k, _)| k.trim() == key)
                        .map(|(_, v)| v.trim().to_owned())
                };
                drive.volumes.push(VolumeInfo {
                    id: get("Volume UUID").unwrap_or_else(|| part.into()),
                    label: get("Volume Name"),
                    filesystem: get("File System Personality"),
                    mount_point: get("Mount Point")
                        .filter(|p| p.starts_with("/Volumes/"))
                        .map(PathBuf::from),
                    total_bytes: 0,
                    free_bytes: None,
                    cluster_size_bytes: None,
                    hidden: false,
                    partition_index,
                });
            }
        }
        Ok(drives)
    }

    fn apply_plan(&self, _plan: &DrivePlan, _live_drive: &DriveInfo) -> Result<DriveInfo> {
        Err(BevError::Unsupported(
            "macOS destructive formatting requires the signed privileged helper (not invoked automatically from unprivileged CLI).".to_string(),
        ))
    }

    fn eject_drive(&self, drive: &DriveInfo) -> Result<()> {
        let output = Command::new("diskutil")
            .args(["eject", &drive.device_node])
            .output()?;
        if !output.status.success() {
            return Err(BevError::Io(std::io::Error::other(format!(
                "diskutil eject failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))));
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn query_macos_disk_info(id: &str, node: &str) -> DriveInfo {
    let mut model = id.to_string();
    let mut total_bytes = 0u64;
    let mut sector_size = 512u64;
    let mut is_internal = false;
    let mut is_removable = true;
    let mut bus_protocol = None;
    let mut partition_scheme = None;

    if let Ok(out) = Command::new("diskutil").args(["info", node]).output() {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            match key {
                "Device / Media Name" | "Media Name" => {
                    if !val.is_empty() {
                        model = val.to_string();
                    }
                }
                "Disk Size" | "Total Size" => {
                    if let Some(bytes_str) = val
                        .split('(')
                        .nth(1)
                        .and_then(|s| s.split_whitespace().next())
                    {
                        if let Ok(b) = bytes_str.parse::<u64>() {
                            total_bytes = b;
                        }
                    }
                }
                "Device Block Size" => {
                    if let Some(b) = val.split_whitespace().next().and_then(|s| s.parse().ok()) {
                        sector_size = b;
                    }
                }
                "Device Location" => {
                    is_internal = val.eq_ignore_ascii_case("Internal");
                }
                "Removable Media" => {
                    is_removable = !val.eq_ignore_ascii_case("Fixed");
                }
                "Protocol" => {
                    bus_protocol = Some(val.to_string());
                }
                "Content (IOContent)" => {
                    partition_scheme = Some(val.to_string());
                }
                _ => {}
            }
        }
    }

    DriveInfo {
        id: id.to_string(),
        device_node: node.to_string(),
        model,
        serial: None,
        total_bytes,
        logical_sector_size: sector_size,
        is_external: !is_internal,
        is_removable,
        is_internal,
        is_system: false,
        is_backup: false,
        is_virtual: false,
        is_ambiguous: total_bytes == 0 || bus_protocol.as_deref() != Some("USB"),
        bus_protocol,
        connection_session: "macos-live".to_string(),
        partition_scheme,
        volumes: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Read-only Windows USB discovery
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
pub struct WindowsDriveBackend;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
impl DriveBackend for WindowsDriveBackend {
    fn list_drives(&self) -> Result<Vec<DriveInfo>> {
        let root = std::env::var_os("SystemRoot")
            .ok_or_else(|| BevError::ToolMissing("SystemRoot".into()))?;
        let output = std::process::Command::new(
            PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
        )
        .creation_flags(0x08000000)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("list-usb.ps1"),
        ])
        .output()?;
        if !output.status.success() {
            return Err(BevError::InspectionFailed(format!(
                "Get-Disk failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        Ok(serde_json::from_slice(&output.stdout)?)
    }

    fn apply_plan(&self, _plan: &DrivePlan, _live_drive: &DriveInfo) -> Result<DriveInfo> {
        Err(BevError::Unsupported(
            "Windows UAC-elevated Storage Management helper not yet linked.".to_string(),
        ))
    }

    fn eject_drive(&self, drive: &DriveInfo) -> Result<()> {
        let root = std::env::var_os("SystemRoot")
            .ok_or_else(|| BevError::ToolMissing("SystemRoot".into()))?;
        let output = std::process::Command::new(
            PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
        )
        .creation_flags(0x08000000)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("eject-usb.ps1"),
        ])
        .env("BEV_NUMBER", drive.id.trim_start_matches("disk"))
        .env("BEV_ID", &drive.connection_session)
        .output()?;
        if !output.status.success() {
            return Err(BevError::InspectionFailed(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ));
        }
        Ok(())
    }
}

#[cfg(any(target_os = "linux", test))]
#[path = "linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
use linux::LinuxDriveBackend;

// ---------------------------------------------------------------------------
// Deterministic Mock Backend (for tests & simulation)
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct MockDriveBackend {
    pub drives: std::sync::Mutex<Vec<DriveInfo>>,
    pub simulate_format_failure: bool,
    pub simulate_exfat_substitution: bool,
}

impl MockDriveBackend {
    pub fn with_drives(drives: Vec<DriveInfo>) -> Self {
        Self {
            drives: std::sync::Mutex::new(drives),
            simulate_format_failure: false,
            simulate_exfat_substitution: false,
        }
    }
}

impl DriveBackend for MockDriveBackend {
    fn list_drives(&self) -> Result<Vec<DriveInfo>> {
        Ok(self.drives.lock().unwrap().clone())
    }

    fn apply_plan(&self, plan: &DrivePlan, live_drive: &DriveInfo) -> Result<DriveInfo> {
        if self.simulate_format_failure {
            return Err(BevError::Io(std::io::Error::other(
                "simulated format interruption",
            )));
        }
        let mut updated = live_drive.clone();
        updated.partition_scheme = Some("mbr".to_string());
        updated.volumes = plan
            .partitions
            .iter()
            .map(|p| VolumeInfo {
                id: format!("vol-{}", p.order),
                label: Some(p.label.clone()),
                filesystem: Some(if self.simulate_exfat_substitution && p.label == "MUSIC" {
                    "exfat".to_string()
                } else {
                    p.filesystem.clone()
                }),
                mount_point: None,
                total_bytes: p.size_bytes,
                free_bytes: Some(p.size_bytes),
                cluster_size_bytes: Some(p.cluster_size_bytes),
                hidden: false,
                partition_index: p.order,
            })
            .collect();

        let mut guard = self.drives.lock().unwrap();
        if let Some(slot) = guard.iter_mut().find(|d| d.id == updated.id) {
            *slot = updated.clone();
        }
        Ok(updated)
    }

    fn eject_drive(&self, _drive: &DriveInfo) -> Result<()> {
        Ok(())
    }
}
