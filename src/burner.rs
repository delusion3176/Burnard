use crate::drive::{ensure_safe_target, UsbDrive};
use crate::platform;
use anyhow::{anyhow, Context, Result};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

pub const CHUNK_SIZE: usize = 4 * 1024 * 1024; // 4 MiB

#[derive(Debug, Clone)]
pub struct BurnRequest {
    pub image_path: PathBuf,
    pub _image_size: u64,
    pub target: UsbDrive,
    pub verify: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone)]
pub enum BurnMessage {
    Status(String),
    Progress {
        phase: BurnPhase,
        bytes_done: u64,
        bytes_total: u64,
        bytes_per_sec: f64,
        eta_secs: Option<u64>,
    },
    Done,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurnPhase {
    Preparing,
    Writing,
    Syncing,
    Verifying,
    Finished,
}

impl BurnPhase {
    pub fn label(self) -> &'static str {
        match self {
            BurnPhase::Preparing => "Getting things ready...",
            BurnPhase::Writing => "Writing files to the USB drive...",
            BurnPhase::Syncing => "Finishing up and making sure everything is saved...",
            BurnPhase::Verifying => "Checking the USB drive for errors...",
            BurnPhase::Finished => "Done!",
        }
    }
}

/// Start the burn in a background thread. Progress/messages are sent over `tx`.
pub fn start_burn(request: BurnRequest, tx: Sender<BurnMessage>) {
    thread::spawn(move || {
        let result = run_burn(request, &tx);
        match result {
            Ok(()) => {
                let _ = tx.send(BurnMessage::Done);
            }
            Err(e) => {
                let _ = tx.send(BurnMessage::Error(format_error(&e)));
            }
        }
    });
}

fn format_error(e: &anyhow::Error) -> String {
    // Keep it plain-English and actionable.
    let msg = e.to_string();
    if msg.contains("Permission denied") {
        return "Burnard doesn't have permission to write to this USB drive. Please allow administrator access and try again.".to_string();
    }
    if msg.contains("No space left") {
        return "The USB drive is too small for this image. Please use a larger USB drive."
            .to_string();
    }
    msg
}

fn run_burn(req: BurnRequest, tx: &Sender<BurnMessage>) -> Result<()> {
    // Safety checks (always, even in dry-run, except mock device path)
    if !req.target.path.starts_with("mock://") {
        ensure_safe_target(&req.target)?;
    }

    if !req.image_path.exists() {
        return Err(anyhow!(
            "The selected image file could not be found. It may have been moved or deleted."
        ));
    }
    let meta = std::fs::metadata(&req.image_path)
        .with_context(|| "Could not read the selected image file.")?;
    let total = meta.len();
    if total == 0 {
        return Err(anyhow!("The selected image file appears to be empty."));
    }

    // If not elevated and not dry-run/mock, use privileged helper.
    if !req.dry_run
        && !req.target.path.starts_with("mock://")
        && platform::needs_privileged_helper()
    {
        return run_via_helper(&req, tx, total);
    }

    if req.dry_run || req.target.path.starts_with("mock://") {
        return run_dry_run(&req, tx, total);
    }

    run_real_write(&req, tx, total)
}

fn run_dry_run(req: &BurnRequest, tx: &Sender<BurnMessage>, total: u64) -> Result<()> {
    let _ = tx.send(BurnMessage::Status(
        "Dry run mode: no real drives will be changed.".to_string(),
    ));
    let _ = tx.send(BurnMessage::Progress {
        phase: BurnPhase::Preparing,
        bytes_done: 0,
        bytes_total: total,
        bytes_per_sec: 0.0,
        eta_secs: None,
    });
    thread::sleep(Duration::from_millis(500));

    // Simulate writing
    let start = Instant::now();
    let mut done: u64 = 0;
    let step = (total / 40).max(256 * 1024);
    while done < total {
        thread::sleep(Duration::from_millis(60));
        done = (done + step).min(total);
        let elapsed = start.elapsed().as_secs_f64().max(0.001);
        let bps = done as f64 / elapsed;
        let remaining = total.saturating_sub(done);
        let eta = if bps > 0.0 {
            Some((remaining as f64 / bps) as u64)
        } else {
            None
        };
        let _ = tx.send(BurnMessage::Progress {
            phase: BurnPhase::Writing,
            bytes_done: done,
            bytes_total: total,
            bytes_per_sec: bps,
            eta_secs: eta,
        });
    }

    let _ = tx.send(BurnMessage::Progress {
        phase: BurnPhase::Syncing,
        bytes_done: total,
        bytes_total: total,
        bytes_per_sec: 0.0,
        eta_secs: Some(0),
    });
    thread::sleep(Duration::from_millis(600));

    if req.verify {
        let start = Instant::now();
        let mut vdone: u64 = 0;
        let step = (total / 30).max(256 * 1024);
        while vdone < total {
            thread::sleep(Duration::from_millis(50));
            vdone = (vdone + step).min(total);
            let elapsed = start.elapsed().as_secs_f64().max(0.001);
            let bps = vdone as f64 / elapsed;
            let remaining = total.saturating_sub(vdone);
            let eta = if bps > 0.0 {
                Some((remaining as f64 / bps) as u64)
            } else {
                None
            };
            let _ = tx.send(BurnMessage::Progress {
                phase: BurnPhase::Verifying,
                bytes_done: vdone,
                bytes_total: total,
                bytes_per_sec: bps,
                eta_secs: eta,
            });
        }
    }

    let _ = tx.send(BurnMessage::Progress {
        phase: BurnPhase::Finished,
        bytes_done: total,
        bytes_total: total,
        bytes_per_sec: 0.0,
        eta_secs: Some(0),
    });
    Ok(())
}

fn run_real_write(req: &BurnRequest, tx: &Sender<BurnMessage>, total: u64) -> Result<()> {
    let _ = tx.send(BurnMessage::Status(
        "Preparing the USB drive...".to_string(),
    ));
    let _ = tx.send(BurnMessage::Progress {
        phase: BurnPhase::Preparing,
        bytes_done: 0,
        bytes_total: total,
        bytes_per_sec: 0.0,
        eta_secs: None,
    });

    platform::prepare_device_for_write(&req.target.path)?;

    let mut src = BufReader::with_capacity(
        CHUNK_SIZE,
        File::open(&req.image_path).with_context(|| "Could not open the selected image file.")?,
    );
    let mut dst = platform::open_device_for_write(&req.target.path)?;

    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut written: u64 = 0;
    let mut hasher = Sha256::new();
    let start = Instant::now();
    let mut last_report = Instant::now();

    loop {
        let n = src
            .read(&mut buf)
            .context("Could not read the image file.")?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n]).map_err(|e| {
            anyhow!(
                "Could not write to the USB drive: {}",
                platform::friendly_io_error(&e)
            )
        })?;
        hasher.update(&buf[..n]);
        written += n as u64;

        if last_report.elapsed() >= Duration::from_millis(120) || written == total {
            last_report = Instant::now();
            let elapsed = start.elapsed().as_secs_f64().max(0.001);
            let bps = written as f64 / elapsed;
            let remaining = total.saturating_sub(written);
            let eta = if bps > 0.0 {
                Some((remaining as f64 / bps) as u64)
            } else {
                None
            };
            let _ = tx.send(BurnMessage::Progress {
                phase: BurnPhase::Writing,
                bytes_done: written,
                bytes_total: total,
                bytes_per_sec: bps,
                eta_secs: eta,
            });
        }
    }

    let _ = tx.send(BurnMessage::Progress {
        phase: BurnPhase::Syncing,
        bytes_done: written,
        bytes_total: total,
        bytes_per_sec: 0.0,
        eta_secs: None,
    });
    dst.flush().map_err(|e| {
        anyhow!(
            "Could not finish writing to the USB drive: {}",
            platform::friendly_io_error(&e)
        )
    })?;
    platform::sync_device(&dst)?;

    let source_hash = hasher.finalize();

    if req.verify {
        verify_device(&req.target.path, total, &source_hash, tx)?;
    }

    let _ = tx.send(BurnMessage::Progress {
        phase: BurnPhase::Finished,
        bytes_done: total,
        bytes_total: total,
        bytes_per_sec: 0.0,
        eta_secs: Some(0),
    });
    Ok(())
}

fn verify_device(
    device_path: &str,
    total: u64,
    expected: &[u8],
    tx: &Sender<BurnMessage>,
) -> Result<()> {
    let mut dev =
        BufReader::with_capacity(CHUNK_SIZE, platform::open_device_for_read(device_path)?);
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut read_total: u64 = 0;
    let mut hasher = Sha256::new();
    let start = Instant::now();
    let mut last_report = Instant::now();

    while read_total < total {
        let to_read = std::cmp::min(buf.len() as u64, total - read_total) as usize;
        let n = dev
            .read(&mut buf[..to_read])
            .context("Could not read the USB drive for verification.")?;
        if n == 0 {
            return Err(anyhow!("The USB drive ended earlier than expected during verification. The write may not have completed correctly."));
        }
        hasher.update(&buf[..n]);
        read_total += n as u64;

        if last_report.elapsed() >= Duration::from_millis(120) || read_total == total {
            last_report = Instant::now();
            let elapsed = start.elapsed().as_secs_f64().max(0.001);
            let bps = read_total as f64 / elapsed;
            let remaining = total.saturating_sub(read_total);
            let eta = if bps > 0.0 {
                Some((remaining as f64 / bps) as u64)
            } else {
                None
            };
            let _ = tx.send(BurnMessage::Progress {
                phase: BurnPhase::Verifying,
                bytes_done: read_total,
                bytes_total: total,
                bytes_per_sec: bps,
                eta_secs: eta,
            });
        }
    }

    let actual = hasher.finalize();
    if actual.as_slice() != expected {
        return Err(anyhow!(
            "Verification failed: the data on the USB drive does not match the image. The USB may be faulty or was removed too early. Please try again."
        ));
    }
    Ok(())
}

fn run_via_helper(req: &BurnRequest, tx: &Sender<BurnMessage>, total: u64) -> Result<()> {
    let _ = tx.send(BurnMessage::Status(
        "Asking for permission to write to the USB drive...".to_string(),
    ));

    // macOS: osascript captures command output, so we also tail a progress file for live updates.
    #[cfg(target_os = "macos")]
    let progress_file: Option<PathBuf> =
        Some(std::env::temp_dir().join("burnard-helper-progress.log"));
    #[cfg(not(target_os = "macos"))]
    let progress_file: Option<PathBuf> = None;
    if let Some(p) = &progress_file {
        let _ = std::fs::remove_file(p);
    }

    let mut child =
        platform::spawn_privileged_helper(&req.image_path, &req.target.path, req.verify)?;

    // Drain stderr in a background thread to avoid deadlocks and to capture any message.
    let stderr_handle = child.stderr.take().map(|stderr| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = String::new();
            let mut r = std::io::BufReader::new(stderr);
            let _ = r.read_to_string(&mut buf);
            buf
        })
    });

    // On macOS, poll progress file in a thread for live updates.
    let (progress_done_tx, progress_done_rx) = std::sync::mpsc::channel::<()>();
    let tail_handle = if let Some(pf) = progress_file.clone() {
        let tx2 = tx.clone();
        Some(std::thread::spawn(move || {
            tail_progress_file(&pf, &tx2, total, progress_done_rx);
        }))
    } else {
        None
    };

    // Read stdout for progress lines: PROGRESS phase done total bps eta
    let mut saw_error: Option<String> = None;
    if let Some(stdout) = child.stdout.take() {
        use std::io::{BufRead, BufReader as IoBufReader};
        let reader = IoBufReader::new(stdout);
        for line in reader.lines() {
            let line = match line {
                Ok(l) => l,
                Err(_) => continue,
            };
            if let Some(msg) = parse_helper_line(&line, total) {
                let _ = tx.send(msg);
            } else if line.starts_with("STATUS ") {
                let _ = tx.send(BurnMessage::Status(line["STATUS ".len()..].to_string()));
            } else if line.starts_with("ERROR ") {
                saw_error = Some(line["ERROR ".len()..].to_string());
            }
        }
    }

    let status = child
        .wait()
        .context("Could not wait for the helper process.")?;
    let _ = progress_done_tx.send(());
    if let Some(h) = tail_handle {
        let _ = h.join();
    }
    let stderr_text = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    if let Some(err) = saw_error {
        return Err(anyhow!(err));
    }
    if status.success() {
        let _ = tx.send(BurnMessage::Progress {
            phase: BurnPhase::Finished,
            bytes_done: total,
            bytes_total: total,
            bytes_per_sec: 0.0,
            eta_secs: Some(0),
        });
        Ok(())
    } else {
        let stderr_lower = stderr_text.to_lowercase();
        if stderr_lower.contains("request dismissed")
            || stderr_lower.contains("not authorized")
            || stderr_lower.contains("cancel")
            || stderr_lower.contains("authentication")
            || stderr_lower.contains("user canceled")
            || stderr_lower.contains("(-128)")
        {
            Err(anyhow!(
                "The administrator permission request was cancelled. No changes were made to the USB drive."
            ))
        } else if !stderr_text.trim().is_empty() {
            Err(anyhow!(
                "The write operation did not complete successfully. Details: {}",
                stderr_text.trim()
            ))
        } else {
            Err(anyhow!(
                "The write operation did not complete successfully. Permission may have been denied, or the drive was unplugged."
            ))
        }
    }
}

fn tail_progress_file(
    path: &Path,
    tx: &Sender<BurnMessage>,
    total: u64,
    done_rx: std::sync::mpsc::Receiver<()>,
) {
    use std::io::{BufRead, BufReader, Seek, SeekFrom};
    let mut pos: u64 = 0;
    loop {
        if done_rx.try_recv().is_ok() {
            // one final read
        }
        if let Ok(mut f) = std::fs::File::open(path) {
            let _ = f.seek(SeekFrom::Start(pos));
            let mut reader = BufReader::new(f);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(n) => {
                        pos += n as u64;
                        let l = line.trim_end().to_string();
                        if let Some(msg) = parse_helper_line(&l, total) {
                            let _ = tx.send(msg);
                        } else if l.starts_with("STATUS ") {
                            let _ = tx.send(BurnMessage::Status(l["STATUS ".len()..].to_string()));
                        } else if l.starts_with("ERROR ") {
                            let _ = tx.send(BurnMessage::Error(l["ERROR ".len()..].to_string()));
                        }
                    }
                    Err(_) => break,
                }
            }
        }
        if done_rx.try_recv().is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn parse_helper_line(line: &str, _default_total: u64) -> Option<BurnMessage> {
    // Format: PROGRESS <phase> <done> <total> <bps> <eta|->
    let parts: Vec<&str> = line.trim().split_whitespace().collect();
    if parts.len() != 6 || parts[0] != "PROGRESS" {
        return None;
    }
    let phase = match parts[1] {
        "preparing" => BurnPhase::Preparing,
        "writing" => BurnPhase::Writing,
        "syncing" => BurnPhase::Syncing,
        "verifying" => BurnPhase::Verifying,
        "finished" => BurnPhase::Finished,
        _ => return None,
    };
    let bytes_done: u64 = parts[2].parse().ok()?;
    let bytes_total: u64 = parts[3].parse().ok()?;
    let bytes_per_sec: f64 = parts[4].parse().ok()?;
    let eta_secs = if parts[5] == "-" {
        None
    } else {
        parts[5].parse().ok()
    };
    Some(BurnMessage::Progress {
        phase,
        bytes_done,
        bytes_total,
        bytes_per_sec,
        eta_secs,
    })
}

/// Internal helper mode: write image to device and print progress lines to stdout.
pub fn run_helper_from_args(args: &[String]) -> Result<()> {
    let mut image: Option<PathBuf> = None;
    let mut device: Option<String> = None;
    let mut verify = false;
    let mut progress_file: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--image" => {
                i += 1;
                image = args.get(i).map(PathBuf::from);
            }
            "--device" => {
                i += 1;
                device = args.get(i).cloned();
            }
            "--verify" => {
                verify = true;
            }
            "--progress-file" => {
                i += 1;
                progress_file = args.get(i).map(PathBuf::from);
            }
            _ => {}
        }
        i += 1;
    }
    let image = image.ok_or_else(|| anyhow!("Missing --image argument"))?;
    let device = device.ok_or_else(|| anyhow!("Missing --device argument"))?;

    let meta = std::fs::metadata(&image).context("Could not read the image file.")?;
    let total = meta.len();

    let (tx, rx) = std::sync::mpsc::channel::<BurnMessage>();
    let req = BurnRequest {
        image_path: image,
        _image_size: total,
        target: UsbDrive {
            name: "Target".to_string(),
            path: device.clone(),
            size_display: String::new(),
            size_bytes: 0,
            is_removable: true, // helper is invoked only after UI-side checks; real write rechecks by path safety
            is_system: false,
            detail: String::new(),
        },
        verify,
        dry_run: false,
    };

    // Run the real write in a thread so we can stream messages.
    let tx2 = tx.clone();
    let handle = thread::spawn(move || run_real_write(&req, &tx2, total));

    let mut progress_writer = progress_file
        .as_ref()
        .and_then(|p| std::fs::File::create(p).ok());

    let emit = |line: &str, writer: &mut Option<std::fs::File>| {
        println!("{}", line);
        let _ = std::io::stdout().flush();
        if let Some(w) = writer.as_mut() {
            use std::io::Write as _;
            let _ = writeln!(w, "{}", line);
            let _ = w.flush();
        }
    };

    for msg in rx {
        match msg {
            BurnMessage::Progress {
                phase,
                bytes_done,
                bytes_total,
                bytes_per_sec,
                eta_secs,
            } => {
                let phase_str = match phase {
                    BurnPhase::Preparing => "preparing",
                    BurnPhase::Writing => "writing",
                    BurnPhase::Syncing => "syncing",
                    BurnPhase::Verifying => "verifying",
                    BurnPhase::Finished => "finished",
                };
                let eta = eta_secs
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".to_string());
                let line = format!(
                    "PROGRESS {} {} {} {:.0} {}",
                    phase_str, bytes_done, bytes_total, bytes_per_sec, eta
                );
                emit(&line, &mut progress_writer);
            }
            BurnMessage::Status(s) => {
                emit(&format!("STATUS {}", s), &mut progress_writer);
            }
            BurnMessage::Error(e) => {
                emit(&format!("ERROR {}", e), &mut progress_writer);
            }
            BurnMessage::Done => {}
        }
    }

    match handle.join() {
        Ok(Ok(())) => {
            emit(
                &format!("PROGRESS finished {} {} 0 0", total, total),
                &mut progress_writer,
            );
            Ok(())
        }
        Ok(Err(e)) => {
            emit(&format!("ERROR {}", e), &mut progress_writer);
            Err(e)
        }
        Err(_) => {
            emit(
                "ERROR The write process failed unexpectedly.",
                &mut progress_writer,
            );
            Err(anyhow!("The write process failed unexpectedly."))
        }
    }
}

pub fn format_eta(secs: u64) -> String {
    if secs < 60 {
        return format!("{}s", secs);
    }
    let m = secs / 60;
    let s = secs % 60;
    if m < 60 {
        return format!("{}m {}s", m, s);
    }
    let h = m / 60;
    let m2 = m % 60;
    format!("{}h {}m", h, m2)
}

pub fn format_speed(bytes_per_sec: f64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;
    if bytes_per_sec >= MB {
        format!("{:.1} MB/s", bytes_per_sec / MB)
    } else if bytes_per_sec >= KB {
        format!("{:.0} KB/s", bytes_per_sec / KB)
    } else {
        format!("{:.0} B/s", bytes_per_sec)
    }
}
