use crate::drive::{human_size, UsbDrive};
use anyhow::{anyhow, Context, Result};
use std::path::Path;
use std::process::{Command, Stdio};

pub fn is_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}

pub fn list_removable_drives() -> Result<Vec<UsbDrive>> {
    // Use diskutil list -plist and diskutil info -plist for reliable parsing would be ideal,
    // but to avoid extra plist deps we parse `diskutil info` text output.
    let list_out = Command::new("diskutil")
        .args(["list"])
        .output()
        .context("Could not run 'diskutil list' to find drives")?;
    if !list_out.status.success() {
        return Ok(Vec::new());
    }
    let list_text = String::from_utf8_lossy(&list_out.stdout);
    let mut disks: Vec<String> = Vec::new();
    for line in list_text.lines() {
        // lines like: /dev/disk2 (external, physical):
        if line.starts_with("/dev/disk") {
            if let Some(tok) = line.split_whitespace().next() {
                // only whole disks (diskN, not diskNsM)
                let name = tok.trim_start_matches("/dev/");
                if name.starts_with("disk") && !name.contains('s') {
                    disks.push(tok.trim().to_string());
                }
            }
        }
    }

    let mut drives = Vec::new();
    for disk in disks {
        if let Some(d) = info_for_disk(&disk) {
            drives.push(d);
        }
    }
    Ok(drives)
}

fn info_for_disk(disk: &str) -> Option<UsbDrive> {
    let out = Command::new("diskutil")
        .args(["info", disk])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let map = parse_diskutil_info(&text);

    let internal = map.get("Internal").map(|s| s == "Yes").unwrap_or(false);
    let removable_media = map
        .get("Removable Media")
        .map(|s| s != "Fixed")
        .unwrap_or(false);
    let ejectable = map.get("Ejectable").map(|s| s == "Yes").unwrap_or(false);
    let is_whole = map.get("Whole").map(|s| s == "Yes").unwrap_or(true);
    let protocol = map.get("Protocol").cloned().unwrap_or_default();
    let media_name = map.get("Media Name").cloned().unwrap_or_default();
    let volume_name = map.get("Volume Name").cloned().unwrap_or_default();
    let device_location = map.get("Device / Media Name").cloned().unwrap_or_default();
    let size_bytes: u64 = map
        .get("Disk Size")
        .and_then(|s| parse_size_bytes(s))
        .or_else(|| map.get("Total Size").and_then(|s| parse_size_bytes(s)))
        .unwrap_or(0);

    if !is_whole || size_bytes == 0 {
        return None;
    }

    let mut name = if !media_name.is_empty() {
        media_name
    } else if !volume_name.is_empty() {
        volume_name
    } else if !device_location.is_empty() {
        device_location
    } else {
        "USB Drive".to_string()
    };
    if name.trim().is_empty() {
        name = "USB Drive".to_string();
    }

    let is_system = is_system_disk(disk, &map);
    let is_removable =
        (removable_media || ejectable || protocol.eq_ignore_ascii_case("USB")) && !internal;

    // Prefer /dev/rdiskN for faster raw access.
    let raw_path = disk.replace("/dev/disk", "/dev/rdisk");
    let detail = {
        let mut parts = Vec::new();
        if !protocol.is_empty() {
            parts.push(protocol);
        }
        if ejectable {
            parts.push("Ejectable".to_string());
        }
        parts.join(" • ")
    };

    Some(UsbDrive {
        name,
        path: raw_path,
        size_display: human_size(size_bytes),
        size_bytes,
        is_removable,
        is_system,
        detail,
    })
}

fn parse_diskutil_info(text: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_string();
            let val = v.trim().to_string();
            if !key.is_empty() {
                map.insert(key, val);
            }
        }
    }
    map
}

fn parse_size_bytes(s: &str) -> Option<u64> {
    // e.g. "31,914,999,808 Bytes (31.9 GB)"
    let bytes_part = s.split_whitespace().next()?;
    let digits: String = bytes_part.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn is_system_disk(_disk: &str, map: &std::collections::HashMap<String, String>) -> bool {
    // diskutil info marks system/synthesized/internal differently across versions.
    if map.get("Virtual").map(|v| v == "Yes").unwrap_or(false) {
        return true;
    }
    if map.get("OS Internal").map(|v| v == "Yes").unwrap_or(false) {
        return true;
    }
    // Mount point indicates system volume.
    if let Some(mp) = map.get("Mount Point") {
        if mp == "/" || mp.starts_with("/System") {
            return true;
        }
    }
    // Whole disk containing macOS system volume - conservative: if internal, treat as system.
    if map.get("Internal").map(|v| v == "Yes").unwrap_or(false) {
        return true;
    }
    false
}

pub fn prepare_device_for_write(device_path: &str) -> Result<()> {
    // Convert /dev/rdiskN to /dev/diskN for diskutil
    let disk = device_path.replace("/dev/rdisk", "/dev/disk");
    let status = Command::new("diskutil")
        .args(["unmountDisk", &disk])
        .status()
        .context("Could not run 'diskutil' to unmount the drive")?;
    if !status.success() {
        // Try force unmount as a fallback (still safe for removable target we validated)
        let status2 = Command::new("diskutil")
            .args(["unmountDisk", "force", &disk])
            .status();
        if !matches!(status2, Ok(s) if s.success()) {
            return Err(anyhow!(
                "Could not unmount the drive. Please close any apps using it and try again."
            ));
        }
    }
    Ok(())
}

pub fn spawn_privileged_helper(
    image: &Path,
    device: &str,
    verify: bool,
) -> Result<std::process::Child> {
    let exe = std::env::current_exe().context("Could not locate the Burnard program")?;
    let progress_file = std::env::temp_dir().join("burnard-helper-progress.log");
    let _ = std::fs::remove_file(&progress_file);

    let mut args: Vec<String> = vec![
        exe.display().to_string(),
        "--helper-write".to_string(),
        "--image".to_string(),
        image.display().to_string(),
        "--device".to_string(),
        device.to_string(),
        "--progress-file".to_string(),
        progress_file.display().to_string(),
    ];
    if verify {
        args.push("--verify".to_string());
    }
    // Build a shell-escaped command string for osascript.
    let cmd = args
        .iter()
        .map(|a| shell_escape(a))
        .collect::<Vec<_>>()
        .join(" ");

    // osascript shows a native admin password prompt.
    // The helper writes progress to --progress-file so the GUI can tail it live.
    let osa = format!(
        "do shell script \"{}\" with administrator privileges",
        cmd.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let child = Command::new("osascript")
        .arg("-e")
        .arg(osa)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Could not start the macOS administrator prompt")?;
    Ok(child)
}

fn shell_escape(s: &str) -> String {
    // For embedding inside osascript's shell script string; keep it simple & safe.
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}
