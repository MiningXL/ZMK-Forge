//! UF2 mass-storage bootloader discovery, `INFO_UF2.TXT` parsing, Linux `udisksctl` mounting,
//! and safe `.uf2` flashing with reboot/disconnect tolerance.

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::{FlashError, FlashEvent, InfoUf2, Uf2Drive, UnmountedBootloader};

const KNOWN_UF2_LABELS: &[&str] = &[
    "NICENANO",
    "RPI-RP2",
    "NRF52BOOT",
    "XIAO-SENSE",
    "XIAO-BLE",
    "FEATHERBOOT",
    "ITSYBOOT",
    "PRO_MICRO",
    "ADV360",
    "GLOVE80",
    "MDNRF52840",
    "CIRCUITPY",
];

/// Parses the contents of a bootloader's `INFO_UF2.TXT` metadata file.
pub fn parse_info_uf2(content: &str) -> InfoUf2 {
    let mut bootloader_version = None;
    let mut model = None;
    let mut board_id = None;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Model:") {
            model = Some(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("Board-ID:") {
            board_id = Some(rest.trim().to_string());
        } else if bootloader_version.is_none() && trimmed.to_lowercase().contains("bootloader") {
            bootloader_version = Some(trimmed.to_string());
        }
    }

    InfoUf2 {
        bootloader_version,
        model,
        board_id,
        raw: content.to_string(),
    }
}

/// Scans mounted filesystems for UF2 bootloaders containing `INFO_UF2.TXT`.
pub fn scan_uf2_drives() -> Vec<Uf2Drive> {
    let mut drives = Vec::new();
    for mount in candidate_mount_points() {
        let info_path = mount.join("INFO_UF2.TXT");
        if info_path.is_file()
            && let Ok(content) = fs::read_to_string(&info_path)
        {
            drives.push(Uf2Drive {
                mount_point: mount,
                info: parse_info_uf2(&content),
            });
        }
    }
    drives
}

fn candidate_mount_points() -> Vec<PathBuf> {
    let mut mounts = Vec::new();

    #[cfg(target_os = "linux")]
    {
        if let Ok(proc_mounts) = fs::read_to_string("/proc/mounts") {
            for line in proc_mounts.lines() {
                let mut cols = line.split_whitespace();
                let _dev = cols.next();
                let Some(mp) = cols.next() else { continue };
                let Some(fs_type) = cols.next() else { continue };
                let decoded = mp.replace("\\040", " ");
                if matches!(fs_type, "vfat" | "fat" | "msdos" | "exfat")
                    && (decoded.starts_with("/media/")
                        || decoded.starts_with("/run/media/")
                        || decoded.starts_with("/mnt/"))
                {
                    mounts.push(PathBuf::from(decoded));
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(entries) = fs::read_dir("/Volumes") {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    mounts.push(p);
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        for letter in b'A'..=b'Z' {
            let p = PathBuf::from(format!("{}:\\", letter as char));
            if p.is_dir() {
                mounts.push(p);
            }
        }
    }

    mounts
}

#[derive(Debug, Deserialize)]
struct LsblkOutput {
    #[serde(default)]
    blockdevices: Vec<LsblkDev>,
}

#[derive(Debug, Deserialize)]
struct LsblkDev {
    name: String,
    label: Option<String>,
    fstype: Option<String>,
    mountpoint: Option<String>,
    #[serde(default)]
    rm: bool,
    tran: Option<String>,
    #[serde(default)]
    children: Vec<LsblkDev>,
}

/// On Linux, inspects `lsblk -J` for unmounted removable FAT devices likely to be UF2 bootloaders.
pub fn scan_unmounted_bootloaders() -> Vec<UnmountedBootloader> {
    #[cfg(target_os = "linux")]
    {
        let Ok(output) = Command::new("lsblk")
            .args(["-J", "-o", "NAME,LABEL,FSTYPE,MOUNTPOINT,RM,TRAN"])
            .output()
        else {
            return Vec::new();
        };
        if !output.status.success() {
            return Vec::new();
        }
        let Ok(parsed) = serde_json::from_slice::<LsblkOutput>(&output.stdout) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for dev in &parsed.blockdevices {
            collect_unmounted(
                dev,
                dev.rm || dev.tran.as_deref() == Some("usb"),
                &mut found,
            );
        }
        found
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (KNOWN_UF2_LABELS, std::marker::PhantomData::<LsblkOutput>);
        Vec::new()
    }
}

#[cfg(target_os = "linux")]
fn collect_unmounted(dev: &LsblkDev, parent_removable: bool, out: &mut Vec<UnmountedBootloader>) {
    let removable = parent_removable || dev.rm || dev.tran.as_deref() == Some("usb");
    let unmounted = dev
        .mountpoint
        .as_deref()
        .is_none_or(|m| m.trim().is_empty());
    let is_fat = dev
        .fstype
        .as_deref()
        .is_some_and(|f| matches!(f.to_lowercase().as_str(), "vfat" | "fat" | "msdos"));
    let label = dev.label.clone().unwrap_or_default();
    let label_upper = label.to_uppercase();
    let known = KNOWN_UF2_LABELS.iter().any(|l| label_upper.contains(l));

    if unmounted && is_fat && (known || removable) {
        out.push(UnmountedBootloader {
            device_path: format!("/dev/{}", dev.name),
            label: if label.is_empty() {
                dev.name.clone()
            } else {
                label
            },
            fstype: dev.fstype.clone().unwrap_or_default(),
            size_hint: None,
        });
    }

    for child in &dev.children {
        collect_unmounted(child, removable, out);
    }
}

/// Mounts an unmounted UF2 bootloader partition on Linux using `udisksctl` (no sudo required).
pub fn mount_bootloader_udisks(device_path: &str) -> Result<PathBuf, FlashError> {
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("udisksctl")
            .args(["mount", "-b", device_path, "--no-user-interaction"])
            .output()?;
        if !out.status.success() {
            return Err(FlashError::Failed(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        // Expected: "Mounted /dev/sdb1 at /run/media/user/NICENANO."
        let path_str = stdout
            .split(" at ")
            .nth(1)
            .map(|s| s.trim().trim_end_matches('.'))
            .ok_or_else(|| {
                FlashError::Failed(format!("Could not parse udisksctl output: {stdout}"))
            })?;
        Ok(PathBuf::from(path_str))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = device_path;
        Err(FlashError::Failed(
            "udisksctl mounting is only supported on Linux".to_string(),
        ))
    }
}

/// Copies a `.uf2` file to a mounted UF2 bootloader drive, handling immediate reboot/unmount.
pub fn flash_uf2_file(
    uf2_path: &Path,
    mount_point: &Path,
    wait_for_disconnect: bool,
    emit: impl Fn(FlashEvent),
) -> Result<(), FlashError> {
    if !uf2_path.is_file() {
        return Err(FlashError::Failed(format!(
            "UF2 file not found: {}",
            uf2_path.display()
        )));
    }
    if !mount_point.is_dir() {
        return Err(FlashError::Failed(format!(
            "Mount point not accessible: {}",
            mount_point.display()
        )));
    }

    let file_name = uf2_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("firmware.uf2");
    let data = fs::read(uf2_path)?;
    let total = data.len().max(1);
    let dest = mount_point.join(file_name);

    emit(FlashEvent::Status(format!(
        "Copying {file_name} ({} KB) to {}...",
        data.len() / 1024,
        mount_point.display()
    )));
    emit(FlashEvent::Progress(0.1));

    let mut out = File::create(&dest)?;
    let chunk_size = 32 * 1024;
    let mut written = 0usize;

    for chunk in data.chunks(chunk_size) {
        match out.write_all(chunk) {
            Ok(()) => {
                written += chunk.len();
                let frac = 0.1 + 0.75 * (written as f32 / total as f32);
                emit(FlashEvent::Progress(frac));
            }
            Err(e) if written > 0 && is_expected_reboot_error(&e) => {
                emit(FlashEvent::Log(
                    "Bootloader disconnected early while rebooting — verifying...".into(),
                ));
                break;
            }
            Err(e) => return Err(FlashError::Io(e)),
        }
    }

    match out.sync_all() {
        Ok(()) => {}
        Err(e) if is_expected_reboot_error(&e) => {
            emit(FlashEvent::Log(
                "Bootloader unmounted on sync (normal UF2 reboot behavior).".into(),
            ));
        }
        Err(e) => return Err(FlashError::Io(e)),
    }
    drop(out);

    emit(FlashEvent::Progress(0.9));

    if wait_for_disconnect {
        emit(FlashEvent::Status("Waiting for board to reboot...".into()));
        let deadline = Instant::now() + Duration::from_secs(12);
        while Instant::now() < deadline {
            if !mount_point.join("INFO_UF2.TXT").is_file() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    emit(FlashEvent::Progress(1.0));
    emit(FlashEvent::Completed {
        success: true,
        message: format!("Flashed {file_name} successfully!"),
    });
    Ok(())
}

fn is_expected_reboot_error(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        ErrorKind::BrokenPipe | ErrorKind::NotFound | ErrorKind::UnexpectedEof
    ) || matches!(err.raw_os_error(), Some(5 | 6 | 19 | 30 | 107)) // EIO, ENXIO, ENODEV, EROFS, ENOTCONN
}
