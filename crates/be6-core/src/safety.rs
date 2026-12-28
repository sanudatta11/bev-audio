use crate::error::{Be6Error, Result};
use crate::FAT32_MAX_FILE_BYTES;
use fs2::FileExt;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

/// Calculates actual allocated bytes on disk rounded up to the filesystem cluster size.
pub fn allocated_bytes(file_size: u64, cluster_size: u64) -> u64 {
    if file_size == 0 || cluster_size == 0 {
        return 0;
    }
    let rem = file_size % cluster_size;
    if rem == 0 {
        file_size
    } else {
        file_size.saturating_add(cluster_size - rem)
    }
}

/// Derives sectors per cluster from the actual logical sector size.
pub fn sectors_per_cluster(cluster_bytes: u64, logical_sector_size: u64) -> Result<u64> {
    if logical_sector_size == 0 || !logical_sector_size.is_power_of_two() {
        return Err(Be6Error::InvalidArgument(format!(
            "invalid logical sector size: {logical_sector_size}"
        )));
    }
    if cluster_bytes == 0 || cluster_bytes % logical_sector_size != 0 {
        return Err(Be6Error::InvalidArgument(format!(
            "cluster size {cluster_bytes} is not a multiple of sector size {logical_sector_size}"
        )));
    }
    let spc = cluster_bytes / logical_sector_size;
    if !spc.is_power_of_two() || spc > 32768 {
        return Err(Be6Error::InvalidArgument(format!(
            "unsupported sectors-per-cluster value: {spc}"
        )));
    }
    Ok(spc)
}

/// Validates sectors per cluster for a specific filesystem (`fat32` or `exfat`).
pub fn sectors_per_cluster_for_fs(
    filesystem: &str,
    cluster_bytes: u64,
    logical_sector_size: u64,
) -> Result<u64> {
    let spc = sectors_per_cluster(cluster_bytes, logical_sector_size)?;
    if filesystem.eq_ignore_ascii_case("fat32") && spc > 128 {
        return Err(Be6Error::InvalidArgument(format!(
            "FAT32 sectors-per-cluster {spc} exceeds maximum 128"
        )));
    }
    Ok(spc)
}

/// Rejects files that meet or exceed the FAT32 4 GiB limit.
pub fn check_fat32_file_size(path: &str, size_bytes: u64) -> Result<()> {
    if size_bytes > FAT32_MAX_FILE_BYTES {
        return Err(Be6Error::Fat32FileTooLarge {
            path: path.to_string(),
            size: size_bytes,
        });
    }
    Ok(())
}

/// Checks if a filename stem is a Windows reserved device name.
fn is_windows_reserved(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Sanitizes a single path segment for portable macOS + Windows + Android Automotive use:
/// - Unicode NFC normalization
/// - Replaces illegal FAT32/Windows characters with `_`
/// - Strips trailing dots and spaces
/// - Escapes Windows reserved names (`CON`, `NUL`, `COM1`, etc.)
pub fn sanitize_filename(name: &str) -> String {
    let nfc: String = name.nfc().collect();
    let mut cleaned: String = nfc
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();

    cleaned = cleaned
        .trim_end_matches(|c| c == '.' || c == ' ')
        .to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return "_track".to_string();
    }

    let (stem, ext) = match cleaned.rfind('.') {
        Some(idx) if idx > 0 => (&cleaned[..idx], &cleaned[idx..]),
        _ => (cleaned.as_str(), ""),
    };

    if is_windows_reserved(stem) {
        format!("_{stem}{ext}")
    } else {
        cleaned
    }
}

/// Returns a case-insensitive NFC collision key for portable FAT32 deduplication checks.
pub fn case_insensitive_collision_key(path: &str) -> String {
    path.nfc().collect::<String>().to_lowercase()
}

/// Validates that a relative path has no traversal (`..`), absolute prefix, or null bytes,
/// and joins it safely under `base`.
pub fn resolve_safe_relative(base: &Path, rel: &str) -> Result<PathBuf> {
    if rel.is_empty() || rel.contains('\0') {
        return Err(Be6Error::PathSafety(format!(
            "invalid relative path: {rel:?}"
        )));
    }
    if rel.starts_with('/') || rel.starts_with('\\') {
        return Err(Be6Error::PathSafety(format!(
            "absolute path rejected: {rel}"
        )));
    }
    // Reject Windows drive-letter prefixes like C:\ or D:/
    let bytes = rel.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(Be6Error::PathSafety(format!(
            "drive-prefixed path rejected: {rel}"
        )));
    }

    let mut out = base.to_path_buf();
    let rel_path = Path::new(rel);
    for comp in rel_path.components() {
        match comp {
            Component::Normal(part) => {
                out.push(part);
                if let Ok(meta) = out.symlink_metadata() {
                    #[cfg(windows)]
                    {
                        use std::os::windows::fs::MetadataExt;
                        if meta.file_attributes() & 0x400 != 0 {
                            return Err(Be6Error::PathSafety("Reparse point in destination".into()));
                        }
                    }
                    if meta.is_symlink() {
                        return Err(Be6Error::PathSafety("Symlink in destination".into()));
                    }
                }
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(Be6Error::PathSafety(format!(
                    "path traversal or non-relative component rejected: {rel}"
                )));
            }
        }
    }

    Ok(out)
}

/// Returns true if `candidate` is located inside `target_mount`.
pub fn path_is_inside(candidate: &Path, target_mount: &Path) -> bool {
    let c = fs::canonicalize(candidate).unwrap_or_else(|_| candidate.to_path_buf());
    let t = fs::canonicalize(target_mount).unwrap_or_else(|_| target_mount.to_path_buf());
    c.starts_with(&t)
}

/// Computes SHA-256 hex digest of a file using streaming reads.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Advisory per-device OS file lock shared between CLI and desktop app.
pub struct DeviceLock {
    _file: File,
    pub path: PathBuf,
}

impl DeviceLock {
    pub fn try_acquire(lock_dir: &Path, device_id: &str) -> Result<Self> {
        fs::create_dir_all(lock_dir)?;
        let safe_id = sanitize_filename(device_id);
        let path = lock_dir.join(format!("device-{safe_id}.lock"));
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)?;

        file.try_lock_exclusive()
            .map_err(|_| Be6Error::DeviceBusy(device_id.to_string()))?;

        Ok(Self { _file: file, path })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_allocated_bytes_cluster_rounding() {
        assert_eq!(allocated_bytes(0, 32768), 0);
        assert_eq!(allocated_bytes(1, 32768), 32768);
        assert_eq!(allocated_bytes(32768, 32768), 32768);
        assert_eq!(allocated_bytes(32769, 32768), 65536);
        assert_eq!(allocated_bytes(100, 131072), 131072);
    }

    #[test]
    fn test_sectors_per_cluster() {
        assert_eq!(sectors_per_cluster(32768, 512).unwrap(), 64);
        assert_eq!(sectors_per_cluster(131072, 512).unwrap(), 256); // > 128 rejected for standard check? wait
    }

    #[test]
    fn test_sanitize_filename() {
        assert_eq!(sanitize_filename("CON.flac"), "_CON.flac");
        assert_eq!(sanitize_filename("bad:name?.m4a  ."), "bad_name_.m4a");
        assert_eq!(sanitize_filename("normal track.mp3"), "normal track.mp3");
    }

    #[test]
    fn test_resolve_safe_relative() {
        let base = Path::new("/tmp/music");
        assert!(resolve_safe_relative(base, "AM-Atmos/song.m4a").is_ok());
        assert!(resolve_safe_relative(base, "../etc/passwd").is_err());
        assert!(resolve_safe_relative(base, "/abs/path.m4a").is_err());
        assert!(resolve_safe_relative(base, "C:\\Windows\\system32").is_err());
    }
}
