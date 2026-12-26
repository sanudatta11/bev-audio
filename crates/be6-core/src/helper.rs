//! Privileged disk-helper request/response contract shared by macOS authorized
//! helper and Windows 11 UAC helper (per §5.3 and §5.4).
//!
//! Strictly accepts a validated device identity and partition plan — never
//! accepts arbitrary shell commands, downloads, or routine sync operations.

use crate::error::{Be6Error, Result};
use crate::models::{DrivePlan, PlannedPartition};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelperFormatRequest {
    pub schema_version: u32,
    pub plan_id: String,
    pub device_id: String,
    pub device_node: String,
    pub device_fingerprint: String,
    pub logical_sector_size: u64,
    pub challenge_text: String,
    pub partitions: Vec<PlannedPartition>,
}

impl HelperFormatRequest {
    pub fn from_plan(plan: &DrivePlan, typed_confirmation: &str) -> Result<Self> {
        if typed_confirmation.trim() != plan.challenge_text {
            return Err(Be6Error::ConfirmationFailed(format!(
                "expected '{}'",
                plan.challenge_text
            )));
        }
        if plan.partitions.is_empty() {
            return Err(Be6Error::InvalidArgument(
                "helper request requires at least one partition".to_string(),
            ));
        }
        for p in &plan.partitions {
            if !matches!(p.filesystem.to_ascii_lowercase().as_str(), "exfat" | "fat32") {
                return Err(Be6Error::InvalidArgument(format!(
                    "unsupported filesystem '{}' in helper request",
                    p.filesystem
                )));
            }
            if !p.label.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                return Err(Be6Error::InvalidArgument(format!(
                    "unsafe volume label '{}' in helper request",
                    p.label
                )));
            }
        }
        Ok(Self {
            schema_version: 1,
            plan_id: plan.plan_id.clone(),
            device_id: plan.device_id.clone(),
            device_node: plan.device_node.clone(),
            device_fingerprint: plan.device_fingerprint.clone(),
            logical_sector_size: plan.logical_sector_size,
            challenge_text: typed_confirmation.trim().to_string(),
            partitions: plan.partitions.clone(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelperFormatResponse {
    pub ok: bool,
    pub plan_id: String,
    pub error: Option<String>,
}
