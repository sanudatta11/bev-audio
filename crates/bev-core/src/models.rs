use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Drives & Partition Planning
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum DriveProfile {
    /// Partition 1: DASHCAM (1.5-2 GB, exFAT, 128 KiB), Partition 2: MUSIC (remaining, FAT32, 32 KiB)
    Be6Dual,
    /// Single MUSIC partition (FAT32, 32 KiB) for diagnostics / compatibility testing
    MusicOnly,
}

impl DriveProfile {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Be6Dual => "be6-dual",
            Self::MusicOnly => "music-only",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PartitionScheme {
    Mbr,
    Gpt,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VolumeInfo {
    pub id: String,
    pub label: Option<String>,
    pub filesystem: Option<String>,
    pub mount_point: Option<PathBuf>,
    pub total_bytes: u64,
    pub free_bytes: Option<u64>,
    pub cluster_size_bytes: Option<u64>,
    pub hidden: bool,
    pub partition_index: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DriveInfo {
    pub id: String,
    pub device_node: String,
    pub model: String,
    pub serial: Option<String>,
    pub total_bytes: u64,
    pub logical_sector_size: u64,
    pub is_external: bool,
    pub is_removable: bool,
    pub is_internal: bool,
    pub is_system: bool,
    pub is_backup: bool,
    pub is_virtual: bool,
    pub is_ambiguous: bool,
    pub bus_protocol: Option<String>,
    pub connection_session: String,
    pub partition_scheme: Option<String>,
    pub volumes: Vec<VolumeInfo>,
}

impl DriveInfo {
    /// Returns a human-readable safety exclusion reason if this drive cannot be erased.
    pub fn unsafe_reason(&self) -> Option<&'static str> {
        if self.is_system {
            Some("system/startup disk")
        } else if self.is_internal {
            Some("internal disk")
        } else if self.is_backup {
            Some("backup destination disk")
        } else if self.is_virtual {
            Some("virtual/disk-image device")
        } else if self.is_ambiguous {
            Some("ambiguous device identity")
        } else if !self.is_external && !self.is_removable {
            Some("not confirmed external/removable")
        } else {
            None
        }
    }

    pub fn is_safe_target(&self) -> bool {
        self.unsafe_reason().is_none()
    }

    /// Computes a stable identity fingerprint bound into drive plans.
    pub fn fingerprint(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(self.id.as_bytes());
        h.update(b"|");
        h.update(self.device_node.as_bytes());
        h.update(b"|");
        h.update(self.serial.as_deref().unwrap_or("").as_bytes());
        h.update(b"|");
        h.update(self.total_bytes.to_le_bytes());
        h.update(b"|");
        h.update(self.logical_sector_size.to_le_bytes());
        h.update(b"|");
        h.update(self.connection_session.as_bytes());
        hex::encode(h.finalize())[..16].to_string()
    }

    /// Returns the MUSIC volume if present.
    pub fn music_volume(&self) -> Option<&VolumeInfo> {
        self.volumes.iter().find(|v| {
            v.label
                .as_deref()
                .map(|l| l.eq_ignore_ascii_case("MUSIC"))
                .unwrap_or(false)
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlannedPartition {
    pub order: u32,
    pub label: String,
    pub size_bytes: u64,
    pub filesystem: String,
    pub cluster_size_bytes: u64,
    pub sectors_per_cluster: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum DrivePlanStatus {
    Planned,
    Applied,
    Invalidated,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrivePlan {
    pub plan_id: String,
    pub device_id: String,
    pub device_node: String,
    pub device_model: String,
    pub device_fingerprint: String,
    pub total_bytes: u64,
    pub logical_sector_size: u64,
    pub profile: DriveProfile,
    pub partition_scheme: PartitionScheme,
    pub partitions: Vec<PlannedPartition>,
    pub affected_volumes: Vec<VolumeInfo>,
    pub challenge_text: String,
    pub status: DrivePlanStatus,
    pub created_at: DateTime<Utc>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeometryCheck {
    pub ok: bool,
    pub expected_partitions: usize,
    pub actual_partitions: usize,
    pub issues: Vec<String>,
}

// ---------------------------------------------------------------------------
// 11-Part Pack Import
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PackPartState {
    Present,
    Missing,
    SizeWarning,
    HashMismatch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackPartStatus {
    pub part_number: u8,
    pub filename: String,
    pub expected_bytes_approx: u64,
    pub actual_bytes: Option<u64>,
    pub sha256: Option<String>,
    pub state: PackPartState,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackCheckReport {
    pub source_dir: PathBuf,
    pub total_parts: usize,
    pub present_parts: usize,
    pub missing_parts: usize,
    pub total_archive_bytes: u64,
    pub recommended_free_bytes: u64,
    pub available_free_bytes: Option<u64>,
    pub ready_to_extract: bool,
    pub tool_7z_available: bool,
    pub parts: Vec<PackPartStatus>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackReconciliation {
    pub atmos_found: usize,
    pub atmos_expected: usize,
    pub atmos_bytes: u64,
    pub lossless_found: usize,
    pub lossless_expected: usize,
    pub lossless_bytes: u64,
    pub total_found: usize,
    pub total_expected: usize,
    pub unreadable: Vec<String>,
    pub discrepancies: Vec<String>,
}

// ---------------------------------------------------------------------------
// Library & Media Inspection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum AudioCategory {
    Atmos,
    Lossless,
    StereoLossy,
    SurroundNonAtmos,
    Unknown,
    Corrupt,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum AtmosConfidence {
    ConfirmedJoc,
    Unconfirmed,
    NotAtmos,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CarSupportState {
    Untested,
    Missing,
    Visible,
    Playable,
    AtmosIndicated,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectionResult {
    pub container: Option<String>,
    pub codec: Option<String>,
    pub codec_long_name: Option<String>,
    pub profile: Option<String>,
    pub channels: Option<u32>,
    pub channel_layout: Option<String>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u32>,
    pub bitrate_bps: Option<u64>,
    pub duration_secs: Option<f64>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub isrc: Option<String>,
    pub edition: Option<String>,
    pub category: AudioCategory,
    pub atmos_confidence: AtmosConfidence,
    pub inspector: String,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackRecord {
    pub id: String,
    pub path: PathBuf,
    pub relative_path: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub isrc: Option<String>,
    pub edition: Option<String>,
    pub duration_secs: Option<f64>,
    pub container: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u32>,
    pub bitrate_bps: Option<u64>,
    pub category: AudioCategory,
    pub atmos_confidence: AtmosConfidence,
    pub car_support: CarSupportState,
    pub source_kind: String,
    pub scanned_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryScanReport {
    pub root: PathBuf,
    pub files_seen: usize,
    pub tracks_indexed: usize,
    pub atmos_count: usize,
    pub lossless_count: usize,
    pub stereo_lossy_count: usize,
    pub surround_non_atmos_count: usize,
    pub unknown_count: usize,
    pub corrupt_count: usize,
    pub total_bytes: u64,
    pub duplicates_by_hash: usize,
    pub ffprobe_available: bool,
    pub mediainfo_available: bool,
}

// ---------------------------------------------------------------------------
// Playlists & Sharing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum QualityPreference {
    AtmosPreferred,
    AtmosOnly,
    Stereo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistEntry {
    pub position: usize,
    pub isrc: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub edition: Option<String>,
    pub duration_secs: Option<f64>,
    pub preferred_format: Option<String>,
    pub public_url: Option<String>,
    pub matched_track_id: Option<String>,
    pub match_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub source_kind: String,
    pub entries: Vec<PlaylistEntry>,
    pub updated_at: DateTime<Utc>,
}

/// Portable JSON share format — strictly excludes audio bytes, private paths,
/// signed URLs, and credentials.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortablePlaylist {
    pub schema_version: u32,
    pub name: String,
    pub exported_at: DateTime<Utc>,
    pub items: Vec<PortablePlaylistItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortablePlaylistItem {
    pub position: usize,
    pub isrc: Option<String>,
    pub title: String,
    pub artist: String,
    pub edition: Option<String>,
    pub duration_secs: Option<f64>,
    pub preferred_format: Option<String>,
    pub public_catalog_url: Option<String>,
}

// ---------------------------------------------------------------------------
// Vehicle Compatibility Test Matrix
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleTestRecord {
    pub id: String,
    pub vehicle: String,
    pub firmware_version: String,
    pub usb_port: String,
    pub filesystem: String,
    pub test_code: String,
    pub test_name: String,
    pub status: CarSupportState,
    pub notes: Option<String>,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestStageReport {
    pub target_dir: PathBuf,
    pub created_files: Vec<String>,
    pub notes: Vec<String>,
}

// ---------------------------------------------------------------------------
// Sync Planning & Execution
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SyncActionKind {
    Copy,
    SkipUnchanged,
    SkipMissingSource,
    SkipPolicyExcluded,
    NeedsReview,
    BlockedFat32Limit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncAction {
    pub index: usize,
    pub kind: SyncActionKind,
    pub track_id: Option<String>,
    pub source_path: Option<PathBuf>,
    pub dest_relative_path: Option<String>,
    pub sha256: Option<String>,
    pub size_bytes: u64,
    pub allocated_bytes: u64,
    pub reason: String,
    pub substituted_stereo: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SyncPlanStatus {
    Planned,
    InProgress,
    Completed,
    Failed,
    Invalidated,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPlan {
    pub plan_id: String,
    pub playlist_name: Option<String>,
    pub device_id: String,
    pub target_root: PathBuf,
    pub cluster_size_bytes: u64,
    pub preference: QualityPreference,
    pub actions: Vec<SyncAction>,
    pub copy_count: usize,
    pub skip_unchanged_count: usize,
    pub stereo_substitutions: usize,
    pub missing_count: usize,
    pub bytes_to_copy: u64,
    pub allocated_bytes_to_copy: u64,
    pub available_free_bytes: Option<u64>,
    pub status: SyncPlanStatus,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncApplyReport {
    pub plan_id: String,
    pub copied: usize,
    pub skipped_unchanged: usize,
    pub skipped_other: usize,
    pub failed: usize,
    pub bytes_written: u64,
    pub failures: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyReport {
    pub target_root: PathBuf,
    pub files_checked: usize,
    pub files_ok: usize,
    pub files_mismatched: usize,
    pub files_missing: usize,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStatus {
    pub ffprobe: bool,
    pub mediainfo: bool,
    pub seven_zip: bool,
    pub diskutil: bool,
}
