use crate::drive::{human_size, UsbDrive};
use anyhow::{anyhow, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn is_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}

pub fn list_removable_drives() -> Result<Vec<UsbDrive>> {
    let mut drives = Vec::new();
    let sys_block = Path::new("/sys/block");
    if !sys_block.exists() {
        return Ok(drives);
    }

    let root_source = root_source_device();

    for entry in fs::read_dir(sys_block).context("Could not read /sys/block to find drives")? {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let name = entry.file_name().to_string_lossy().to_string();
        // Skip obvious non-disk classes
        if name.starts_with("loop")
            || name.starts_with("ram")
            || name.starts_with("zram")
            || name.starts_with("dm-")
            || name.starts_with("md")
            || name.starts_with("sr")
        {
            continue;
        }
        let dev_path = format!("/dev/{}", name);
        let block_path = entry.path();

        let removable = read_trimmed(block_path.join("removable")) == "1";
        let size_sectors: u64 = read_trimmed(block_path.join("size")).parse().unwrap_or(0);
        let size_bytes = size_sectors * 512;
        if size_bytes == 0 {
            continue;
        }

        let model = read_trimmed(block_path.join("device/model"));
        let vendor = read_trimmed(block_path.join("device/vendor"));
        let tran = read_trimmed(block_path.join("device/tran")); // usb, mmc, sata, nvme...
        let mut display_name = format!("{} {}", vendor, model).trim().to_string();
        if display_name.is_empty() {
            display_name = if tran == "mmc" {
                "SD Card".to_string()
            } else {
                "USB Drive".to_string()
            };
        }

        let is_system = is_system_disk(&name, &dev_path, root_source.as_deref());
        // Only show removable USB/mmc by default; be conservative.
        let looks_usb = tran == "usb" || tran == "mmc" || removable;

        // Collect a small detail string.
        let mut detail_parts = Vec::new();
        if !tran.is_empty() {
            detail_parts.push(tran.to_uppercase());
        }
        let mp = mounted_partitions(&name);
        if !mp.is_empty() {
            detail_parts.push(format!("mounted: {}", mp.join(", ")));
        }
        let detail = detail_parts.join(" • ");

        // Mark as removable only when it really looks removable and isn't system.
        let is_removable =
            removable || (looks_usb && !is_system && tran != "sata" && tran != "nvme");

        drives.push(UsbDrive {
            name: display_name,
            path: dev_path,
            size_display: human_size(size_bytes),
            size_bytes,
            is_removable,
            is_system,
            detail,
        });
    }

    Ok(drives)
}

fn read_trimmed(p: PathBuf) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

fn root_source_device() -> Option<String> {
    // Use findmnt to resolve the source device backing /
    let out = Command::new("findmnt")
        .args(["-no", "SOURCE", "/"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let src = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if src.is_empty() {
        return None;
    }
    Some(base_disk_name(&src))
}

fn base_disk_name(dev: &str) -> String {
    // /dev/sda1 -> sda, /dev/nvme0n1p2 -> nvme0n1, /dev/mmcblk0p1 -> mmcblk0
    let name = dev.trim().strip_prefix("/dev/").unwrap_or(dev).to_string();
    // If it's already a whole-disk name, return it.
    let sys = Path::new("/sys/block").join(&name);
    if sys.exists() {
        return name;
    }
    // Try to strip partition suffix.
    let mut base = name.clone();
    // nvme/mmcblk style: ...pN
    if let Some(pos) = base.rfind('p') {
        let (left, right) = base.split_at(pos);
        if right[1..].chars().all(|c| c.is_ascii_digit())
            && (left.contains("nvme") || left.contains("mmcblk"))
        {
            base = left.to_string();
        }
    }
    // sdX style: trailing digits
    if base.starts_with("sd")
        || base.starts_with("hd")
        || base.starts_with("vd")
        || base.starts_with("xvd")
    {
        base = base
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .to_string();
    }
    base
}

fn mounted_partitions(disk_name: &str) -> Vec<String> {
    let mut mounts = Vec::new();
    let Ok(content) = fs::read_to_string("/proc/mounts") else {
        return mounts;
    };
    for line in content.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        let src = parts[0];
        let mnt = parts[1];
        if !src.starts_with("/dev/") {
            continue;
        }
        let base = base_disk_name(src);
        if base == disk_name {
            mounts.push(mnt.to_string());
        }
    }
    mounts
}

fn is_system_disk(name: &str, dev_path: &str, root_source: Option<&str>) -> bool {
    if let Some(root) = root_source {
        if root == name {
            return true;
        }
    }
    let mounts = mounted_partitions(name);
    for m in mounts {
        if m == "/"
            || m == "/boot"
            || m == "/boot/efi"
            || m == "/home"
            || m == "/var"
            || m == "/usr"
        {
            return true;
        }
        // common immutable/system mounts
        if m.starts_with("/snap") {
            return true;
        }
    }
    // Extra guard: if device path itself is root source
    if let Some(root) = root_source {
        if dev_path.ends_with(root) {
            return true;
        }
    }
    false
}

pub fn prepare_device_for_write(device_path: &str) -> Result<()> {
    let disk_name = device_path
        .trim()
        .strip_prefix("/dev/")
        .unwrap_or(device_path)
        .to_string();
    let parts = mounted_partitions(&disk_name);
    for mnt in parts {
        // Never unmount root/system mounts (safety net; system disks should be filtered anyway)
        if mnt == "/" || mnt == "/boot" || mnt == "/boot/efi" {
            return Err(anyhow!("Refusing to unmount system mount point '{}'.", mnt));
        }
        // Try umount
        let status = Command::new("umount").arg(&mnt).status();
        match status {
            Ok(s) if s.success() => {}
            _ => {
                // Try udisksctl as non-root fallback (may prompt via polkit)
                let status2 = Command::new("udisksctl")
                    .args([
                        "unmount",
                        "-b",
                        &find_partition_for_mount(&mnt).unwrap_or_else(|| mnt.clone()),
                        "--no-user-interaction",
                    ])
                    .status();
                if !matches!(status2, Ok(s) if s.success()) {
                    // best-effort: continue, write may still fail with clear error
                }
            }
        }
    }
    // Also ask udisksctl to unmount all partitions on the disk if present.
    let _ = Command::new("sh")
        .arg("-c")
        .arg(format!("lsblk -ln -o PATH {} 2>/dev/null | tail -n +2 | while read p; do umount \"$p\" 2>/dev/null || udisksctl unmount -b \"$p\" --no-user-interaction 2>/dev/null || true; done", shell_escape(device_path)))
        .status();
    Ok(())
}

fn find_partition_for_mount(mnt: &str) -> Option<String> {
    let content = fs::read_to_string("/proc/mounts").ok()?;
    for line in content.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 && parts[1] == mnt {
            return Some(parts[0].to_string());
        }
    }
    None
}

fn shell_escape(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn spawn_privileged_helper(
    image: &Path,
    device: &str,
    verify: bool,
) -> Result<std::process::Child> {
    let exe = std::env::current_exe().context("Could not locate the Burnard program")?;
    let mut cmd = Command::new("pkexec");
    // Preserve minimal env for some polkit setups; helper is CLI-only anyway.
    cmd.arg(exe);
    cmd.arg("--helper-write");
    cmd.arg("--image").arg(image);
    cmd.arg("--device").arg(device);
    if verify {
        cmd.arg("--verify");
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow!("Could not find 'pkexec' (polkit). Please run Burnard with administrator rights or install polkit.")
        } else {
            anyhow!("Could not start the privileged helper: {}", e)
        }
    })?;
    Ok(child)
}
