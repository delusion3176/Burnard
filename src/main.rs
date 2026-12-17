#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod burner;
mod drive;
mod platform;
mod theme;

use anyhow::Result;
use eframe::egui;
use std::path::PathBuf;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

    // Internal helper mode: performs privileged write and emits progress lines to stdout.
    // Usage: burnard --helper-write --image <path> --device <path> [--verify]
    if args.iter().any(|a| a == "--helper-write") {
        return burner::run_helper_from_args(&args);
    }

    let dry_run = args.iter().any(|a| a == "--dry-run");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([560.0, 700.0])
            .with_min_inner_size([500.0, 620.0])
            .with_title("Burnard - USB ISO Burner")
            .with_icon(load_icon()),
        centered: true,
        ..Default::default()
    };

    let app = app::BurnardApp::new(dry_run);
    eframe::run_native(
        "Burnard",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Failed to start Burnard: {e}"))?;

    Ok(())
}

fn load_icon() -> egui::IconData {
    // Generate a simple orange "USB disk" ring icon programmatically so builds
    // never depend on external icon files being present at compile time.
    let (width, height) = (32u32, 32u32);
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let dx = x - 16;
            let dy = y - 16;
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            let idx = ((y as u32 * width + x as u32) * 4) as usize;
            let set = |rgba: &mut [u8], idx: usize, r: u8, g: u8, b: u8, a: u8| {
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = a;
            };
            if d <= 14.0 && d >= 9.0 {
                set(&mut rgba, idx, 0xF2, 0x8C, 0x3A, 0xFF); // ring
            } else if d < 9.0 {
                set(&mut rgba, idx, 0x3A, 0x2A, 0x22, 0xFF); // inner
            } else if d <= 15.0 {
                let a = ((15.0 - d) * 255.0).clamp(0.0, 255.0) as u8;
                set(&mut rgba, idx, 0xF2, 0x8C, 0x3A, a);
            }
            // USB "connector" notch
            if (12..=19).contains(&x) && (3..=7).contains(&y) {
                set(&mut rgba, idx, 0xF2, 0x8C, 0x3A, 0xFF);
            }
            if (13..=14).contains(&x) && (4..=6).contains(&y) {
                set(&mut rgba, idx, 0x3A, 0x2A, 0x22, 0xFF);
            }
            if (17..=18).contains(&x) && (4..=6).contains(&y) {
                set(&mut rgba, idx, 0x3A, 0x2A, 0x22, 0xFF);
            }
        }
    }
    egui::IconData {
        rgba,
        width,
        height,
    }
}

/// Helper to get the current executable path.
pub fn current_exe() -> Result<PathBuf> {
    std::env::current_exe().map_err(|e| anyhow::anyhow!("Could not locate Burnard executable: {e}"))
}
