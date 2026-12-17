#![cfg(target_os = "windows")]

use crate::drive::{human_size, UsbDrive};
use anyhow::{anyhow, Context, Result};
use std::ffi::OsStr;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::process::{Command, Stdio};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Ioctl::{
    FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
    IOCTL_STORAGE_GET_DEVICE_NUMBER, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR,
    STORAGE_PROPERTY_QUERY, STORAGE_QUERY_TYPE,
};

pub fn is_elevated() -> bool {
    // Simple heuristic: try opening the physical drive 0 for read/write? No, unsafe.
    // Use Shell API IsUserAnAdmin via windows-sys is not directly exposed; do a token check fallback.
    // We'll attempt to open \\.\PHYSICALDRIVE0 with write access metadata query - not reliable.
    // Conservative: check for admin by trying to open local system policy; easier to use `net session`.
    let out = Command::new("cmd")
        .args(["/C", "net session >nul 2>&1"])
        .status();
    matches!(out, Ok(s) if s.success())
}

pub fn list_removable_drives() -> Result<Vec<UsbDrive>> {
    let mut drives = Vec::new();
    for n in 0..32u32 {
        let path = format!("\\\\.\\PhysicalDrive{}", n);
        if let Some(d) = query_drive(n, &path) {
            drives.push(d);
        }
    }
    Ok(drives)
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn query_drive(n: u32, path: &str) -> Option<UsbDrive> {
    let wide = to_wide(path);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }

    let size_bytes = get_disk_size(handle).unwrap_or(0);
    let (vendor, product, removable, bus_type) = get_device_descriptor(handle).unwrap_or_default();
    unsafe {
        CloseHandle(handle);
    }

    if size_bytes == 0 {
        return None;
    }

    let mut name = format!("{} {}", vendor.trim(), product.trim())
        .trim()
        .to_string();
    if name.is_empty() {
        name = "Removable Drive".to_string();
    }

    let is_system = is_system_physical_drive(n);
    let is_removable = removable || bus_type == 7 /*USB*/ || bus_type == 5 /*SD*/;

    Some(UsbDrive {
        name,
        path: path.to_string(),
        size_display: human_size(size_bytes),
        size_bytes,
        is_removable,
        is_system,
        detail: if bus_type == 7 {
            "USB".to_string()
        } else {
            String::new()
        },
    })
}

#[repr(C)]
struct StoragePropertyQuery {
    property_id: u32,
    query_type: u32,
    additional_parameters: [u8; 1],
}

#[repr(C)]
struct DeviceNumber {
    device_type: u32,
    device_number: u32,
    partition_number: u32,
}

fn get_disk_size(handle: HANDLE) -> Option<u64> {
    // IOCTL_DISK_GET_DRIVE_GEOMETRY_EX returns DISK_GEOMETRY_EX; DiskSize is at offset of Geometry (24 bytes) + padding to 8-byte align => 32 on x64? Simpler: read bytes.
    let mut buf = [0u8; 256];
    let mut bytes_returned: u32 = 0;
    let ok = unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            handle,
            IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
            std::ptr::null(),
            0,
            buf.as_mut_ptr() as *mut _,
            buf.len() as u32,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || bytes_returned < 40 {
        return None;
    }
    // DiskSize is LARGE_INTEGER at offset 24 in DISK_GEOMETRY_EX (after 24-byte GEOMETRY)
    let size = i64::from_le_bytes(buf[24..32].try_into().ok()?);
    if size > 0 {
        Some(size as u64)
    } else {
        None
    }
}

fn get_device_descriptor(handle: HANDLE) -> Option<(String, String, bool, u32)> {
    let query = StoragePropertyQuery {
        property_id: 0, // StorageDeviceProperty
        query_type: 0,  // PropertyStandardQuery
        additional_parameters: [0],
    };
    let mut buf = [0u8; 1024];
    let mut bytes_returned: u32 = 0;
    let ok = unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &query as *const _ as *const _,
            size_of::<StoragePropertyQuery>() as u32,
            buf.as_mut_ptr() as *mut _,
            buf.len() as u32,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    // STORAGE_DEVICE_DESCRIPTOR layout (first fields)
    // DWORD Version; DWORD Size; BYTE DeviceType; BYTE DeviceTypeModifier; BOOLEAN RemovableMedia; ...
    let removable = buf[10] != 0;
    let bus_type = u32::from_le_bytes(buf[28..32].try_into().ok()?);
    let vendor_offset = u32::from_le_bytes(buf[12..16].try_into().ok()?) as usize;
    let product_offset = u32::from_le_bytes(buf[16..20].try_into().ok()?) as usize;
    let vendor = read_cstring(&buf, vendor_offset);
    let product = read_cstring(&buf, product_offset);
    Some((vendor, product, removable, bus_type))
}

fn read_cstring(buf: &[u8], offset: usize) -> String {
    if offset == 0 || offset >= buf.len() {
        return String::new();
    }
    let end = buf[offset..]
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(buf.len() - offset);
    String::from_utf8_lossy(&buf[offset..offset + end])
        .trim()
        .to_string()
}

fn is_system_physical_drive(n: u32) -> bool {
    // Heuristic: check if this physical drive contains the Windows system partition.
    // Use PowerShell to map partitions to drive letters and see if C: is on it.
    let script = format!(
        "Get-Partition -DiskNumber {} -ErrorAction SilentlyContinue | Where-Object {{$_.DriveLetter -eq 'C' -or $_.IsBoot -or $_.IsSystem}} | Measure-Object | Select-Object -ExpandProperty Count",
        n
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output();
    if let Ok(out) = out {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if let Ok(count) = s.parse::<i32>() {
            return count > 0;
        }
    }
    // Conservative fallback: if drive 0, treat as system.
    n == 0
}

pub fn prepare_device_for_write(device_path: &str) -> Result<()> {
    // Lock and dismount volumes on the physical drive using FSCTLs.
    // Extract disk number.
    let n: u32 = device_path
        .trim()
        .rsplit(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow!("Could not determine disk number from '{}'", device_path))?;

    // Find volumes on this disk and lock+dismount them.
    let script = format!(
        "Get-Partition -DiskNumber {} -ErrorAction SilentlyContinue | ForEach-Object {{ if ($_.DriveLetter) {{ $_.DriveLetter + ':' }} }}",
        n
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output();
    if let Ok(out) = out {
        let letters = String::from_utf8_lossy(&out.stdout);
        for line in letters.lines() {
            let letter = line.trim();
            if letter.is_empty() {
                continue;
            }
            let vol_path = format!("\\\\.\\{}", letter);
            let _ = lock_and_dismount_volume(&vol_path);
        }
    }
    Ok(())
}

fn lock_and_dismount_volume(vol_path: &str) -> Result<()> {
    let wide = to_wide(vol_path);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_GENERIC_READ | FILE_GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(anyhow!("Could not open volume {}", vol_path));
    }
    let mut bytes: u32 = 0;
    unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            handle,
            FSCTL_LOCK_VOLUME,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut bytes,
            std::ptr::null_mut(),
        );
        windows_sys::Win32::System::IO::DeviceIoControl(
            handle,
            FSCTL_DISMOUNT_VOLUME,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut bytes,
            std::ptr::null_mut(),
        );
        // Intentionally leak handle? No - closing releases lock; but we dismounted. Keep it simple: close.
        CloseHandle(handle);
    }
    Ok(())
}

pub fn open_device_for_write(device_path: &str) -> Result<std::fs::File> {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(0x20000000 /*FILE_FLAG_NO_BUFFERING hint not used; keep simple*/ & 0) // no-op
        .open(device_path)
        .map_err(|e| anyhow!("Could not open device '{}': {}", device_path, e))?;
    Ok(file)
}

pub fn spawn_privileged_helper(
    _image: &Path,
    _device: &str,
    _verify: bool,
) -> Result<std::process::Child> {
    // On Windows we request elevation via manifest (build.rs). If not elevated, instruct user.
    Err(anyhow!("Burnard needs to be run as Administrator to write to a USB drive. Please close Burnard and reopen it by right-clicking and choosing 'Run as administrator'."))
}
