#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

use anyhow::Result;
use std::path::Path;

/// Best-effort check for whether the process has elevated privileges.
pub fn is_elevated() -> bool {
    #[cfg(target_os = "linux")]
    {
        return linux::is_elevated();
    }
    #[cfg(target_os = "macos")]
    {
        return macos::is_elevated();
    }
    #[cfg(target_os = "windows")]
    {
        return windows::is_elevated();
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        false
    }
}

/// Unmount/prepare a target device before raw writing.
pub fn prepare_device_for_write(device_path: &str) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        return linux::prepare_device_for_write(device_path);
    }
    #[cfg(target_os = "macos")]
    {
        return macos::prepare_device_for_write(device_path);
    }
    #[cfg(target_os = "windows")]
    {
        return windows::prepare_device_for_write(device_path);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = device_path;
        Ok(())
    }
}

/// Open the raw device path for writing (platform-specific).
pub fn open_device_for_write(device_path: &str) -> Result<std::fs::File> {
    #[cfg(target_os = "windows")]
    {
        return windows::open_device_for_write(device_path);
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::fs::OpenOptions;
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .open(device_path)
            .map_err(|e| {
                anyhow::anyhow!(
                    "Could not open device '{}': {}",
                    device_path,
                    friendly_io_error(&e)
                )
            })?;
        Ok(f)
    }
}

/// Open the raw device path for read-back verification.
pub fn open_device_for_read(device_path: &str) -> Result<std::fs::File> {
    use std::fs::OpenOptions;
    let f = OpenOptions::new()
        .read(true)
        .open(device_path)
        .map_err(|e| {
            anyhow::anyhow!(
                "Could not open device '{}' for verification: {}",
                device_path,
                friendly_io_error(&e)
            )
        })?;
    Ok(f)
}

pub fn friendly_io_error(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => {
            "Permission denied. Burnard needs administrator access to write to the USB drive."
                .to_string()
        }
        std::io::ErrorKind::NotFound => {
            "The selected drive was not found. It may have been unplugged.".to_string()
        }
        _ => {
            let msg = e.to_string();
            let lower = msg.to_lowercase();
            if lower.contains("busy") || lower.contains("in use") {
                "The drive is busy. Close other programs using it and try again.".to_string()
            } else {
                msg
            }
        }
    }
}

/// Sync file to disk.
pub fn sync_device(file: &std::fs::File) -> Result<()> {
    file.sync_all().map_err(|e| {
        anyhow::anyhow!(
            "Could not finish writing to the drive: {}",
            friendly_io_error(&e)
        )
    })
}

/// Whether we need to use a privileged helper to write.
pub fn needs_privileged_helper() -> bool {
    #[cfg(target_os = "linux")]
    {
        !is_elevated()
    }
    #[cfg(target_os = "macos")]
    {
        !is_elevated()
    }
    #[cfg(target_os = "windows")]
    {
        !is_elevated()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        false
    }
}

/// Spawn the platform-appropriate privileged helper command.
/// Returns a Child whose stdout emits progress lines.
pub fn spawn_privileged_helper(
    image: &Path,
    device: &str,
    verify: bool,
) -> Result<std::process::Child> {
    #[cfg(target_os = "linux")]
    {
        return linux::spawn_privileged_helper(image, device, verify);
    }
    #[cfg(target_os = "macos")]
    {
        return macos::spawn_privileged_helper(image, device, verify);
    }
    #[cfg(target_os = "windows")]
    {
        return windows::spawn_privileged_helper(image, device, verify);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = (image, device, verify);
        Err(anyhow::anyhow!(
            "Privileged helper is not supported on this platform."
        ))
    }
}
