use super::*;
use serde_json::Value;
#[cfg(target_os = "linux")]
use std::process::Command;

fn inventory(data: &[u8]) -> Result<Vec<DriveInfo>> {
    let json: Value = serde_json::from_slice(data)?;
    let mut drives = Vec::new();
    for disk in json["blockdevices"]
        .as_array()
        .ok_or_else(|| BevError::InspectionFailed("Invalid block inventory".into()))?
    {
        if disk["type"] != "disk" || disk["tran"] != "usb" {
            continue;
        }
        let Some(node) = disk["path"].as_str() else {
            continue;
        };
        let mut volumes = vec![];
        let mut protected = false;
        let parts = disk["children"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(disk));
        for (index, v) in parts.iter().enumerate() {
            let mount = v["mountpoint"].as_str();
            protected |= v["children"].is_array()
                || mount.is_some_and(|m| {
                    !m.starts_with("/media/")
                        && !m.starts_with("/run/media/")
                        && !m.starts_with("/mnt/")
                });
            volumes.push(VolumeInfo {
                id: v["uuid"]
                    .as_str()
                    .or(v["path"].as_str())
                    .unwrap_or_default()
                    .into(),
                label: v["label"].as_str().map(String::from),
                filesystem: v["fstype"].as_str().map(String::from),
                mount_point: mount.map(PathBuf::from),
                total_bytes: v["size"].as_u64().unwrap_or_default(),
                free_bytes: None,
                cluster_size_bytes: None,
                hidden: false,
                partition_index: index as u32 + 1,
            });
        }
        let serial = disk["serial"].as_str().map(String::from);
        drives.push(DriveInfo {
            id: node.trim_start_matches("/dev/").into(),
            device_node: node.into(),
            model: disk["model"].as_str().unwrap_or("USB").into(),
            is_ambiguous: serial.as_deref().unwrap_or("").trim().is_empty() || disk["ro"] != false,
            serial,
            total_bytes: disk["size"].as_u64().unwrap_or_default(),
            logical_sector_size: disk["log-sec"].as_u64().unwrap_or_default(),
            is_external: true,
            is_internal: false,
            is_system: protected,
            is_backup: false,
            is_virtual: false,
            is_removable: disk["rm"] == true,
            bus_protocol: Some("USB".into()),
            connection_session: disk["maj:min"].to_string(),
            partition_scheme: disk["pttype"].as_str().map(String::from),
            volumes,
        });
    }
    Ok(drives)
}

#[cfg(target_os = "linux")]
pub struct LinuxDriveBackend;
#[cfg(target_os = "linux")]
impl DriveBackend for LinuxDriveBackend {
    fn list_drives(&self) -> Result<Vec<DriveInfo>> {
        let output=Command::new("lsblk").args(["-Jb","-o","NAME,PATH,TYPE,TRAN,MODEL,SERIAL,SIZE,LOG-SEC,RO,RM,MAJ:MIN,PTTYPE,UUID,LABEL,FSTYPE,MOUNTPOINT"]).output()?;
        if !output.status.success() {
            return Err(BevError::InspectionFailed(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ));
        }
        let drives = inventory(&output.stdout)?;
        // Confirm the kernel device also exists in UDisks before exposing it.
        for drive in &drives {
            let info = Command::new("udisksctl")
                .args(["info", "-b", &drive.device_node])
                .output()?;
            if !info.status.success() {
                return Err(BevError::InspectionFailed(
                    String::from_utf8_lossy(&info.stderr).into_owned(),
                ));
            }
        }
        Ok(drives)
    }
    fn apply_plan(&self, _: &DrivePlan, _: &DriveInfo) -> Result<DriveInfo> {
        Err(BevError::Unsupported(
            "Linux formatting is disabled pending helper qualification".into(),
        ))
    }
    fn eject_drive(&self, drive: &DriveInfo) -> Result<()> {
        let run = |op: &str, path: &str| -> Result<()> {
            let out = Command::new("udisksctl").args([op, "-b", path]).output()?;
            if !out.status.success() {
                return Err(BevError::InspectionFailed(
                    String::from_utf8_lossy(&out.stderr).into_owned(),
                ));
            }
            Ok(())
        };
        for vol in &drive.volumes {
            if let Some(mount) = &vol.mount_point {
                let out = Command::new("findmnt")
                    .args(["-nr", "-o", "SOURCE", "-M"])
                    .arg(mount)
                    .output()?;
                let source = String::from_utf8_lossy(&out.stdout);
                if !out.status.success() || !source.trim().starts_with(&drive.device_node) {
                    return Err(BevError::DeviceNotFound(drive.id.clone()));
                }
                run("unmount", source.trim())?;
            }
        }
        run("power-off", &drive.device_node)
    }
}
#[test]
fn excludes_non_usb_and_marks_system() {
    let drives=inventory(br#"{"blockdevices":[{"type":"disk","tran":"sata"},{"type":"disk","tran":"usb","path":"/dev/sdc","serial":"a","ro":false,"children":[{"mountpoint":"/"}]}]}"#).unwrap();
    assert_eq!(drives.len(), 1);
    assert!(!drives[0].is_safe_target());
}
