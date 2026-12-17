use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsbDrive {
    /// Friendly display name, e.g. "SanDisk Ultra".
    pub name: String,
    /// OS device path, e.g. /dev/sdb, \\.\PhysicalDrive1, /dev/disk2
    pub path: String,
    /// Human-readable size, e.g. "32 GB"
    pub size_display: String,
    /// Size in bytes when known.
    pub size_bytes: u64,
    /// Whether the OS reports it as removable.
    pub is_removable: bool,
    /// Best-effort flag for system/boot/critical disk.
    pub is_system: bool,
    /// Optional extra detail (model/vendor/mount hint).
    pub detail: String,
}

impl UsbDrive {
    pub fn display_label(&self) -> String {
        if self.size_display.is_empty() {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.size_display)
        }
    }
}

impl fmt::Display for UsbDrive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} - {}", self.display_label(), self.path)
    }
}

/// List removable USB/SD-like drives that are safe to show to the user.
/// System/boot disks and non-removable disks are filtered out.
pub fn list_removable_drives() -> Result<Vec<UsbDrive>> {
    let mut drives = platform_list_drives()?;
    // Safety filter: only removable, not system, has a path.
    drives.retain(|d| d.is_removable && !d.is_system && !d.path.trim().is_empty());
    // Stable ordering: largest/then name.
    drives.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then(a.name.cmp(&b.name)));
    Ok(drives)
}

/// Extra safety check used right before writing.
pub fn ensure_safe_target(drive: &UsbDrive) -> Result<()> {
    if !drive.is_removable {
        return Err(anyhow!(
            "Safety check failed: '{}' is not marked as a removable drive.",
            drive.display_label()
        ));
    }
    if drive.is_system {
        return Err(anyhow!(
            "Safety check failed: '{}' looks like a system drive.",
            drive.display_label()
        ));
    }
    if drive.path.trim().is_empty() {
        return Err(anyhow!(
            "Safety check failed: the selected drive has no device path."
        ));
    }
    // Re-list and confirm the target still exists and is still considered safe.
    let current = list_removable_drives()?;
    let still_safe = current
        .iter()
        .any(|d| d.path == drive.path && d.is_removable && !d.is_system);
    // Allow mock drives used in dry-run mode.
    let is_mock = drive.path.starts_with("mock://");
    if !still_safe && !is_mock {
        return Err(anyhow!(
            "Safety check failed: '{}' is no longer detected as a safe removable drive. Please refresh and choose again.",
            drive.display_label()
        ));
    }
    Ok(())
}

pub fn mock_drive() -> UsbDrive {
    UsbDrive {
        name: "Burnard Test USB (Mock)".to_string(),
        path: "mock://test-usb".to_string(),
        size_display: "8 GB".to_string(),
        size_bytes: 8 * 1024 * 1024 * 1024,
        is_removable: true,
        is_system: false,
        detail: "Safe simulated device for --dry-run testing".to_string(),
    }
}

pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.1} TB", b / TB)
    } else if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.0} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(target_os = "linux")]
fn platform_list_drives() -> Result<Vec<UsbDrive>> {
    crate::platform::linux::list_removable_drives()
}

#[cfg(target_os = "windows")]
fn platform_list_drives() -> Result<Vec<UsbDrive>> {
    crate::platform::windows::list_removable_drives()
}

#[cfg(target_os = "macos")]
fn platform_list_drives() -> Result<Vec<UsbDrive>> {
    crate::platform::macos::list_removable_drives()
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn platform_list_drives() -> Result<Vec<UsbDrive>> {
    Ok(Vec::new())
}
