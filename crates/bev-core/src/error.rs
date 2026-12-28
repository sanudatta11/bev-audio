use serde::Serialize;
use thiserror::Error;

pub type Result<T> = std::result::Result<T, BevError>;

#[derive(Debug, Error)]
pub enum BevError {
    #[error("device not found: {0}")]
    DeviceNotFound(String),

    #[error("unsafe target device '{device}': {reason}")]
    UnsafeDevice { device: String, reason: String },

    #[error("stale or invalidated plan '{plan_id}': {reason}")]
    StalePlan { plan_id: String, reason: String },

    #[error("confirmation failed: {0}")]
    ConfirmationFailed(String),

    #[error("device is busy (locked by another process): {0}")]
    DeviceBusy(String),

    #[error("filesystem geometry mismatch: {0}")]
    GeometryMismatch(String),

    #[error("FAT32 single-file limit exceeded ({size} bytes >= 4 GiB): {path}")]
    Fat32FileTooLarge { path: String, size: u64 },

    #[error("insufficient free space: need {required} bytes, have {available} bytes")]
    InsufficientSpace { required: u64, available: u64 },

    #[error("path safety violation: {0}")]
    PathSafety(String),

    #[error("pack validation failed: {0}")]
    PackInvalid(String),

    #[error("media inspection failed: {0}")]
    InspectionFailed(String),

    #[error("external tool missing: {0}")]
    ToolMissing(String),

    #[error("checksum mismatch for {path}: expected {expected}, actual {actual}")]
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },

    #[error("plan not found: {0}")]
    PlanNotFound(String),

    #[error("playlist not found: {0}")]
    PlaylistNotFound(String),

    #[error("unsupported platform operation: {0}")]
    Unsupported(String),

    #[error("invalid argument: {0}")]
    InvalidArgument(String),

    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorPayload {
    pub code: &'static str,
    pub message: String,
    pub remedy: &'static str,
    pub exit_code: i32,
}

impl BevError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::DeviceNotFound(_) => "DEVICE_NOT_FOUND",
            Self::UnsafeDevice { .. } => "UNSAFE_DEVICE",
            Self::StalePlan { .. } => "STALE_PLAN",
            Self::ConfirmationFailed(_) => "CONFIRMATION_FAILED",
            Self::DeviceBusy(_) => "DEVICE_BUSY",
            Self::GeometryMismatch(_) => "GEOMETRY_MISMATCH",
            Self::Fat32FileTooLarge { .. } => "FAT32_FILE_TOO_LARGE",
            Self::InsufficientSpace { .. } => "INSUFFICIENT_SPACE",
            Self::PathSafety(_) => "PATH_SAFETY",
            Self::PackInvalid(_) => "PACK_INVALID",
            Self::InspectionFailed(_) => "INSPECTION_FAILED",
            Self::ToolMissing(_) => "TOOL_MISSING",
            Self::ChecksumMismatch { .. } => "CHECKSUM_MISMATCH",
            Self::PlanNotFound(_) => "PLAN_NOT_FOUND",
            Self::PlaylistNotFound(_) => "PLAYLIST_NOT_FOUND",
            Self::Unsupported(_) => "UNSUPPORTED",
            Self::InvalidArgument(_) => "INVALID_ARGUMENT",
            Self::Database(_) => "DATABASE_ERROR",
            Self::Json(_) => "JSON_ERROR",
            Self::Io(_) => "IO_ERROR",
        }
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            Self::InvalidArgument(_) => 2,
            Self::DeviceNotFound(_) | Self::PlanNotFound(_) | Self::PlaylistNotFound(_) => 3,
            Self::UnsafeDevice { .. }
            | Self::StalePlan { .. }
            | Self::ConfirmationFailed(_)
            | Self::PathSafety(_) => 4,
            Self::DeviceBusy(_) => 5,
            Self::InsufficientSpace { .. } | Self::Fat32FileTooLarge { .. } => 6,
            Self::PackInvalid(_) | Self::ChecksumMismatch { .. } | Self::GeometryMismatch(_) => 7,
            Self::ToolMissing(_) | Self::Unsupported(_) => 8,
            _ => 1,
        }
    }

    pub fn remedy(&self) -> &'static str {
        match self {
            Self::DeviceNotFound(_) => "Reconnect the USB drive and run `bevaudio drives list`.",
            Self::UnsafeDevice { .. } => "Select an external, non-system, non-backup USB drive.",
            Self::StalePlan { .. } => "Re-run `bevaudio drive plan` to preview against the live device.",
            Self::ConfirmationFailed(_) => {
                "Type the exact device confirmation challenge shown in the preview."
            }
            Self::DeviceBusy(_) => "Wait for the other CLI or desktop job to finish and retry.",
            Self::GeometryMismatch(_) => {
                "Do not sync. Inspect the drive partitions or prepare with a qualified formatter."
            }
            Self::Fat32FileTooLarge { .. } => {
                "Remove or transcode files >= 4 GiB before syncing to FAT32."
            }
            Self::InsufficientSpace { .. } => {
                "Use a larger USB drive, free space, or select fewer tracks."
            }
            Self::PathSafety(_) => {
                "Remove symlinks, escaping paths, or unsafe filenames from the source folder."
            }
            Self::PackInvalid(_) => {
                "Verify all 11 parts (BE6_Audio.7z.001-.011) are present, intact, and complete."
            }
            Self::InspectionFailed(_) => "Inspect the file with `ffprobe` or replace corrupt media.",
            Self::ToolMissing(_) => "Install the required external tool (7z, ffprobe, or mediainfo).",
            Self::ChecksumMismatch { .. } => "Re-copy or retry the failed file transfer.",
            Self::PlanNotFound(_) => "List or regenerate plans before applying.",
            Self::PlaylistNotFound(_) => "Import or create the playlist first.",
            Self::Unsupported(_) => "Run this operation on a supported platform/adapter.",
            Self::InvalidArgument(_) => "Check command arguments with `--help`.",
            Self::Database(_) => "Check local app data directory permissions and disk space.",
            Self::Json(_) => "Ensure JSON input matches the expected schema.",
            Self::Io(_) => "Check file permissions, mount state, and USB connection.",
        }
    }

    pub fn to_payload(&self) -> ErrorPayload {
        ErrorPayload {
            code: self.code(),
            message: self.to_string(),
            remedy: self.remedy(),
            exit_code: self.exit_code(),
        }
    }
}
