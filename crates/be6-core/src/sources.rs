use crate::error::{Be6Error, Result};
use be6_rules::validate_safe_relative;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovedAsset {
    pub id: String,
    pub source: String,
    pub permission: String,
    pub original_name: String,
    pub expected_codec: String,
    pub dest_relative_path: String,
    pub expected_size_bytes: Option<u64>,
    pub sha256: Option<String>,
    pub download_url: Option<String>,
    pub intended_use: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovedAssetsManifest {
    pub schema_version: u32,
    pub assets: Vec<ApprovedAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourcesImportReport {
    pub total: usize,
    pub accepted: usize,
    pub rejected: usize,
    pub errors: Vec<String>,
    pub accepted_assets: Vec<ApprovedAsset>,
}

/// Validates an `approved-assets.json` manifest (per §4 and §5.5).
/// Enforces safe relative destinations, HTTPS-only URLs, and explicit permission fields.
pub fn validate_approved_assets_file(path: &Path) -> Result<SourcesImportReport> {
    let text = fs::read_to_string(path)?;
    let manifest: ApprovedAssetsManifest = serde_json::from_str(&text)?;
    if manifest.schema_version != 1 {
        return Err(Be6Error::InvalidArgument(format!(
            "unsupported approved-assets schema_version {} (expected 1)",
            manifest.schema_version
        )));
    }

    let mut accepted_assets = Vec::new();
    let mut errors = Vec::new();

    for asset in manifest.assets {
        if asset.permission.trim().is_empty() {
            errors.push(format!("{}: missing permission statement", asset.id));
            continue;
        }
        if let Err(reason) = validate_safe_relative(&asset.dest_relative_path) {
            errors.push(format!("{}: unsafe destination — {reason}", asset.id));
            continue;
        }
        if let Some(url) = &asset.download_url {
            if !url.starts_with("https://") {
                errors.push(format!("{}: non-HTTPS download URL rejected ({url})", asset.id));
                continue;
            }
        }
        if let Some(sha) = &asset.sha256 {
            if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
                errors.push(format!("{}: invalid SHA-256 hex digest", asset.id));
                continue;
            }
        }
        accepted_assets.push(asset);
    }

    let total = accepted_assets.len() + errors.len();
    Ok(SourcesImportReport {
        total,
        accepted: accepted_assets.len(),
        rejected: errors.len(),
        errors,
        accepted_assets,
    })
}

// ---------------------------------------------------------------------------
// Optional BitTorrent publisher rights-record validator (Milestone G)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TorrentLicenseKind {
    PublicDomain,
    ExplicitBittorrentLicense,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TorrentPublisherRecord {
    pub publisher: String,
    pub release_id: String,
    pub license_kind: TorrentLicenseKind,
    pub license_url: String,
    pub rights_statement: String,
    pub info_hash: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub permitted_files: Vec<String>,
    pub mixed_rights_bundle: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RightsCheckResult {
    pub allowed: bool,
    pub reason: String,
}

const ALLOWED_AUDIO_EXTS: &[&str] = &["m4a", "flac", "mp3", "aac", "mp4", "wav", "opus"];

/// Enforces Milestone G permission rules before any peer connection is ever allowed.
pub fn validate_torrent_rights(record: &TorrentPublisherRecord, now: DateTime<Utc>) -> RightsCheckResult {
    if record.publisher.trim().is_empty() || record.rights_statement.trim().is_empty() {
        return RightsCheckResult {
            allowed: false,
            reason: "missing publisher identity or explicit rights statement".to_string(),
        };
    }
    if !record.license_url.starts_with("https://") {
        return RightsCheckResult {
            allowed: false,
            reason: "license_url must use HTTPS".to_string(),
        };
    }
    let hash_ok = (record.info_hash.len() == 40 || record.info_hash.len() == 64)
        && record.info_hash.chars().all(|c| c.is_ascii_hexdigit());
    if !hash_ok {
        return RightsCheckResult {
            allowed: false,
            reason: "invalid torrent info_hash (expected 40-char v1 or 64-char v2 hex)".to_string(),
        };
    }
    if record.mixed_rights_bundle {
        return RightsCheckResult {
            allowed: false,
            reason: "mixed-rights bundles are rejected".to_string(),
        };
    }
    if let Some(exp) = record.expires_at {
        if exp <= now {
            return RightsCheckResult {
                allowed: false,
                reason: "publisher permission has expired".to_string(),
            };
        }
    }
    if record.permitted_files.is_empty() {
        return RightsCheckResult {
            allowed: false,
            reason: "no permitted audio files listed".to_string(),
        };
    }
    for f in &record.permitted_files {
        if let Err(e) = validate_safe_relative(f) {
            return RightsCheckResult {
                allowed: false,
                reason: format!("unsafe payload path '{f}': {e}"),
            };
        }
        let ext = Path::new(f)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !ALLOWED_AUDIO_EXTS.contains(&ext.as_str()) {
            return RightsCheckResult {
                allowed: false,
                reason: format!("disallowed non-audio payload file '{f}' (executables/bundles rejected)"),
            };
        }
    }

    RightsCheckResult {
        allowed: true,
        reason: "publisher record passed offline rights validation (peer transfer still requires explicit user consent)".to_string(),
    }
}
