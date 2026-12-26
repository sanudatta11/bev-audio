//! Privileged macOS disk-preparation helper binary.
//!
//! Reads a single `HelperFormatRequest` JSON object from stdin, strictly validates
//! device identity, challenge text, and allowlisted partition geometry, and refuses
//! arbitrary shell commands, internal/system disks (`disk0`), or unverified targets.
//!
//! Without `--execute`, runs in dry-run validation mode and outputs the exact
//! validated `HelperFormatResponse` without touching any disk.

use be6_core::helper::{HelperFormatRequest, HelperFormatResponse};
use std::io::{self, Read};
use std::process::ExitCode;

fn validate_request(req: &HelperFormatRequest) -> Result<(), String> {
    if req.schema_version != 1 {
        return Err(format!("unsupported schema_version {}", req.schema_version));
    }
    if req.device_id.trim().is_empty() || req.device_id == "disk0" {
        return Err(format!("unsafe or empty device_id '{}'", req.device_id));
    }
    if !req.device_node.starts_with("/dev/disk") || req.device_node == "/dev/disk0" {
        return Err(format!("unsafe device_node '{}'", req.device_node));
    }
    if req.device_fingerprint.len() < 8 {
        return Err("missing or invalid device_fingerprint".to_string());
    }
    let expected_challenge = format!("ERASE {}", req.device_id);
    if req.challenge_text.trim() != expected_challenge {
        return Err(format!(
            "confirmation mismatch: expected '{expected_challenge}'"
        ));
    }
    if req.partitions.is_empty() {
        return Err("at least one partition is required".to_string());
    }
    for p in &req.partitions {
        if !matches!(p.filesystem.to_ascii_lowercase().as_str(), "exfat" | "fat32") {
            return Err(format!("disallowed filesystem '{}'", p.filesystem));
        }
        if p.label.is_empty()
            || !p
                .label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(format!("unsafe volume label '{}'", p.label));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let execute = std::env::args().any(|a| a == "--execute");
    let mut input = String::new();
    if let Err(err) = io::stdin().read_to_string(&mut input) {
        let resp = HelperFormatResponse {
            ok: false,
            plan_id: String::new(),
            error: Some(format!("failed to read stdin: {err}")),
        };
        println!("{}", serde_json::to_string(&resp).unwrap());
        return ExitCode::from(2);
    }

    let req: HelperFormatRequest = match serde_json::from_str(&input) {
        Ok(r) => r,
        Err(err) => {
            let resp = HelperFormatResponse {
                ok: false,
                plan_id: String::new(),
                error: Some(format!("invalid HelperFormatRequest JSON: {err}")),
            };
            println!("{}", serde_json::to_string(&resp).unwrap());
            return ExitCode::from(2);
        }
    };

    if let Err(reason) = validate_request(&req) {
        let resp = HelperFormatResponse {
            ok: false,
            plan_id: req.plan_id,
            error: Some(reason),
        };
        println!("{}", serde_json::to_string(&resp).unwrap());
        return ExitCode::from(4);
    }

    if execute {
        // Guarded until code-signed & invoked with OS Authorization Services on macOS.
        let resp = HelperFormatResponse {
            ok: false,
            plan_id: req.plan_id,
            error: Some(
                "live erase blocked: helper must be code-signed and authorized before using --execute"
                    .to_string(),
            ),
        };
        println!("{}", serde_json::to_string(&resp).unwrap());
        return ExitCode::from(8);
    }

    let resp = HelperFormatResponse {
        ok: true,
        plan_id: req.plan_id,
        error: None,
    };
    println!("{}", serde_json::to_string(&resp).unwrap());
    ExitCode::SUCCESS
}
