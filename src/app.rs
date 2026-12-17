use crate::burner::{self, format_eta, format_speed, BurnMessage, BurnPhase, BurnRequest};
use crate::drive::{self, UsbDrive};
use crate::theme::{self, ThemeKind, ThemePalette};
use eframe::egui::{self, Align, Color32, Layout, RichText, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Screen {
    Wizard,
    Burning,
    Done,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BootMode {
    DiskOrIso,
}

impl BootMode {
    fn label(self) -> &'static str {
        match self {
            BootMode::DiskOrIso => "Disk or ISO image (Please select)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImageMode {
    Standard,
    Dd,
}

impl ImageMode {
    fn label(self) -> &'static str {
        match self {
            ImageMode::Standard => "Standard ISO image",
            ImageMode::Dd => "DD image (raw write)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartitionScheme {
    Gpt,
    Mbr,
}

impl PartitionScheme {
    fn label(self) -> &'static str {
        match self {
            PartitionScheme::Gpt => "GPT",
            PartitionScheme::Mbr => "MBR",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetSystem {
    Uefi,
    BiosOrUefi,
}

impl TargetSystem {
    fn label(self) -> &'static str {
        match self {
            TargetSystem::Uefi => "UEFI (non-CSM)",
            TargetSystem::BiosOrUefi => "BIOS or UEFI",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileSystemKind {
    Fat32,
    Ntfs,
    ExFat,
}

impl FileSystemKind {
    fn label(self) -> &'static str {
        match self {
            FileSystemKind::Fat32 => "FAT32 (Default)",
            FileSystemKind::Ntfs => "NTFS",
            FileSystemKind::ExFat => "exFAT",
        }
    }
}

#[derive(Debug, Clone)]
struct BurnProgress {
    phase: BurnPhase,
    bytes_done: u64,
    bytes_total: u64,
    bytes_per_sec: f64,
    eta_secs: Option<u64>,
    status: String,
}

impl Default for BurnProgress {
    fn default() -> Self {
        Self {
            phase: BurnPhase::Preparing,
            bytes_done: 0,
            bytes_total: 0,
            bytes_per_sec: 0.0,
            eta_secs: None,
            status: "Ready".to_string(),
        }
    }
}

pub struct BurnardApp {
    theme: ThemeKind,
    palette: ThemePalette,
    dry_run: bool,

    // Image / boot selection
    boot_mode: BootMode,
    selected_image: Option<PathBuf>,
    image_size: Option<u64>,
    image_error: Option<String>,

    // Device
    drives: Vec<UsbDrive>,
    selected_drive_index: Option<usize>,
    drive_error: Option<String>,
    drives_loading: bool,
    drive_rx: Option<Receiver<Result<Vec<UsbDrive>, String>>>,

    // Options (Rufus-style controls; burn uses safe raw write + verify)
    image_mode: ImageMode,
    partition_scheme: PartitionScheme,
    target_system: TargetSystem,
    volume_label: String,
    file_system: FileSystemKind,
    cluster_size: String,
    quick_format: bool,
    verify_after_write: bool,

    // Dialogs / state
    show_settings: bool,
    show_about: bool,
    show_confirm: bool,
    hide_internal_drives: bool,
    screen: Screen,
    progress: BurnProgress,
    burn_rx: Option<Receiver<BurnMessage>>,
    last_message: Option<String>,
}

impl BurnardApp {
    pub fn new(dry_run: bool) -> Self {
        let theme = theme::load_saved_theme();
        let palette = theme::palette_for(theme);
        let mut app = Self {
            theme,
            palette,
            dry_run,
            boot_mode: BootMode::DiskOrIso,
            selected_image: None,
            image_size: None,
            image_error: None,
            drives: Vec::new(),
            selected_drive_index: None,
            drive_error: None,
            drives_loading: false,
            drive_rx: None,
            image_mode: ImageMode::Standard,
            partition_scheme: PartitionScheme::Gpt,
            target_system: TargetSystem::Uefi,
            volume_label: "BURNARD".to_string(),
            file_system: FileSystemKind::Fat32,
            cluster_size: "Default".to_string(),
            quick_format: true,
            verify_after_write: true,
            show_settings: false,
            show_about: false,
            show_confirm: false,
            hide_internal_drives: true,
            screen: Screen::Wizard,
            progress: BurnProgress::default(),
            burn_rx: None,
            last_message: None,
        };
        app.refresh_drives();
        app
    }

    fn selected_drive(&self) -> Option<&UsbDrive> {
        self.selected_drive_index.and_then(|i| self.drives.get(i))
    }

    fn refresh_drives(&mut self) {
        if self.drives_loading {
            return;
        }
        self.drives_loading = true;
        self.drive_error = None;
        let (tx, rx) = mpsc::channel();
        let include_mock = self.dry_run;
        let hide_internal = self.hide_internal_drives;
        std::thread::spawn(move || {
            let mut result = drive::list_removable_drives().map_err(|e| e.to_string());
            // Burnard always enforces safe removable-only filtering in drive.rs.
            // The settings toggle is kept for explicit user reassurance/future expansion.
            let _ = hide_internal;
            if include_mock {
                match &mut result {
                    Ok(list) => {
                        if !list.iter().any(|d| d.path.starts_with("mock://")) {
                            list.insert(0, drive::mock_drive());
                        }
                    }
                    Err(_) => {
                        result = Ok(vec![drive::mock_drive()]);
                    }
                }
            }
            let _ = tx.send(result);
        });
        self.drive_rx = Some(rx);
    }

    fn poll_drive_refresh(&mut self) {
        let Some(rx) = &self.drive_rx else { return; };
        match rx.try_recv() {
            Ok(Ok(list)) => {
                let previous_path = self.selected_drive().map(|d| d.path.clone());
                self.drives = list;
                self.selected_drive_index = previous_path
                    .and_then(|p| self.drives.iter().position(|d| d.path == p))
                    .or_else(|| if self.drives.is_empty() { None } else { Some(0) });
                self.drives_loading = false;
                self.drive_rx = None;
            }
            Ok(Err(e)) => {
                self.drive_error = Some(e);
                self.drives_loading = false;
                self.drive_rx = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.drives_loading = false;
                self.drive_rx = None;
            }
        }
    }

    fn poll_burn(&mut self) {
        let Some(rx) = &self.burn_rx else { return; };
        let mut done = false;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                BurnMessage::Status(s) => self.progress.status = s,
                BurnMessage::Progress {
                    phase,
                    bytes_done,
                    bytes_total,
                    bytes_per_sec,
                    eta_secs,
                } => {
                    self.progress.phase = phase;
                    self.progress.bytes_done = bytes_done;
                    self.progress.bytes_total = bytes_total;
                    self.progress.bytes_per_sec = bytes_per_sec;
                    self.progress.eta_secs = eta_secs;
                    self.progress.status = phase.label().to_string();
                }
                BurnMessage::Done => {
                    self.screen = Screen::Done;
                    self.progress.phase = BurnPhase::Finished;
                    self.progress.status = "Done".to_string();
                    done = true;
                }
                BurnMessage::Error(e) => {
                    self.screen = Screen::Error(e);
                    done = true;
                }
            }
        }
        if done {
            self.burn_rx = None;
        }
    }

    fn choose_image(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Disk images", &["iso", "img"])
            .add_filter("All files", &["*"])
            .set_title("Choose an ISO or IMG file");
        if let Some(home) = dirs::home_dir() {
            dialog = dialog.set_directory(home);
        }
        if let Some(path) = dialog.pick_file() {
            self.set_image(path);
        }
    }

    fn set_image(&mut self, path: PathBuf) {
        match std::fs::metadata(&path) {
            Ok(meta) => {
                self.image_size = Some(meta.len());
                self.selected_image = Some(path);
                self.image_error = None;
                // Suggest volume label from filename.
                if let Some(name) = self.selected_image.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()) {
                    let cleaned: String = name
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
                        .take(11)
                        .collect();
                    let cleaned = cleaned.trim().to_uppercase();
                    if !cleaned.is_empty() {
                        self.volume_label = cleaned;
                    }
                }
            }
            Err(e) => {
                self.image_error = Some(format!("Could not read that file: {}", e));
                self.selected_image = None;
                self.image_size = None;
            }
        }
    }

    fn clear_image(&mut self) {
        self.selected_image = None;
        self.image_size = None;
        self.image_error = None;
    }

    fn can_start(&self) -> bool {
        self.selected_image.is_some()
            && self.selected_drive().is_some()
            && matches!(self.screen, Screen::Wizard | Screen::Done | Screen::Error(_))
            && self.burn_rx.is_none()
    }

    fn is_busy(&self) -> bool {
        self.burn_rx.is_some() || matches!(self.screen, Screen::Burning)
    }

    fn start_burn(&mut self) {
        let Some(image_path) = self.selected_image.clone() else { return; };
        let Some(target) = self.selected_drive().cloned() else { return; };
        let image_size = self.image_size.unwrap_or(0);
        let (tx, rx) = mpsc::channel();
        self.burn_rx = Some(rx);
        self.progress = BurnProgress {
            bytes_total: image_size,
            status: "Preparing...".to_string(),
            ..BurnProgress::default()
        };
        self.screen = Screen::Burning;
        self.show_confirm = false;

        let req = BurnRequest {
            image_path,
            _image_size: image_size,
            target,
            verify: self.verify_after_write,
            dry_run: self.dry_run,
        };
        burner::start_burn(req, tx);
    }

    fn cancel_or_reset(&mut self) {
        // We don't force-kill a real write mid-flight; if not busy just reset.
        if !self.is_busy() {
            self.screen = Screen::Wizard;
            self.progress = BurnProgress::default();
            self.last_message = None;
        }
    }

    fn reset_after_done(&mut self) {
        self.screen = Screen::Wizard;
        self.show_confirm = false;
        self.progress = BurnProgress::default();
        self.burn_rx = None;
        self.last_message = None;
        self.refresh_drives();
    }

    fn apply_theme(&mut self, ctx: &egui::Context, kind: ThemeKind) {
        self.theme = kind;
        self.palette = theme::palette_for(kind);
        theme::apply_theme(ctx, kind);
        if let Err(e) = theme::save_theme(kind) {
            self.last_message = Some(format!("Could not save theme setting: {}", e));
        }
    }

    fn section_frame(&self, ui: &mut egui::Ui) -> egui::Frame {
        egui::Frame::group(ui.style())
            .fill(self.palette.panel)
            .stroke(Stroke::new(1.0_f32, self.palette.panel_border))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .outer_margin(egui::Margin::symmetric(0, 0))
    }

    fn section_title(&self, ui: &mut egui::Ui, title: &str) {
        ui.label(
            RichText::new(title)
                .size(13.0)
                .strong()
                .color(self.palette.header),
        );
        ui.add_space(6.0);
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // App badge
            let (rect, _) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 8.0, self.palette.accent);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "B",
                egui::FontId::proportional(18.0),
                Color32::from_rgb(25, 20, 16),
            );

            ui.vertical(|ui| {
                ui.label(RichText::new("Burnard").size(20.0).strong().color(self.palette.header));
                ui.label(RichText::new("Compact USB image writer").small().color(self.palette.muted));
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("About").clicked() {
                    self.show_about = true;
                }
                if ui.small_button("Settings").clicked() {
                    self.show_settings = true;
                }
                egui::ComboBox::from_id_salt("theme_selector")
                    .width(130.0)
                    .selected_text(self.theme.label())
                    .show_ui(ui, |ui| {
                        for kind in ThemeKind::ALL {
                            if ui.selectable_label(self.theme == kind, kind.label()).clicked() {
                                let ctx = ui.ctx().clone();
                                self.apply_theme(&ctx, kind);
                            }
                        }
                    });
                ui.label(RichText::new("Theme").small().color(self.palette.muted));
                if self.dry_run {
                    ui.label(RichText::new("DRY RUN").small().strong().color(self.palette.accent));
                }
            });
        });
    }

    fn device_card(&mut self, ui: &mut egui::Ui) {
        let frame = self.section_frame(ui);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.section_title(ui, "Device Properties");

            ui.horizontal(|ui| {
                let combo_width = (ui.available_width() - 90.0).max(120.0);
                let selected_label = self
                    .selected_drive()
                    .map(|d| format!("{} ({})", d.name, d.size_display))
                    .unwrap_or_else(|| "No removable USB drive found".to_string());
                egui::ComboBox::from_id_salt("drive_combo")
                    .width(combo_width)
                    .selected_text(selected_label)
                    .show_ui(ui, |ui| {
                        for (idx, d) in self.drives.iter().enumerate() {
                            let label = format!("{} ({})  —  {}", d.name, d.size_display, d.path);
                            if ui.selectable_label(self.selected_drive_index == Some(idx), label).clicked() {
                                self.selected_drive_index = Some(idx);
                            }
                        }
                    });

                let refresh_label = if self.drives_loading { "Refreshing..." } else { "Refresh" };
                if ui.add_enabled(!self.drives_loading, egui::Button::new(refresh_label).min_size(Vec2::new(80.0, 0.0))).clicked() {
                    self.refresh_drives();
                }
            });

            if let Some(err) = &self.drive_error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).small().color(self.palette.danger));
            }

            ui.add_space(8.0);
            let (name, vendor, capacity, connection, fs, status) = if let Some(d) = self.selected_drive() {
                (
                    d.name.clone(),
                    d.detail.clone().split('•').next().unwrap_or("USB device").trim().to_string(),
                    d.size_display.clone(),
                    if d.path.starts_with("mock://") { "Simulated (dry run)".to_string() } else { "Removable USB/SD".to_string() },
                    "Unknown / image will replace".to_string(),
                    if self.is_busy() { "Busy (writing)".to_string() } else { "Ready".to_string() },
                )
            } else {
                (
                    "No drive selected".to_string(),
                    "—".to_string(),
                    "—".to_string(),
                    "—".to_string(),
                    "—".to_string(),
                    "Insert a USB drive and click Refresh".to_string(),
                )
            };

            egui::Grid::new("device_info_grid")
                .num_columns(2)
                .spacing([16.0, 6.0])
                .min_col_width((ui.available_width() / 2.0) - 20.0)
                .show(ui, |ui| {
                    self.info_pair(ui, "Name", &name, "Vendor / Model", &vendor);
                    ui.end_row();
                    self.info_pair(ui, "Capacity", &capacity, "Connection", &connection);
                    ui.end_row();
                    self.info_pair(ui, "Filesystem", &fs, "Status", &status);
                    ui.end_row();
                });
        });
    }

    fn info_pair(&self, ui: &mut egui::Ui, l1: &str, v1: &str, l2: &str, v2: &str) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}:", l1)).small().color(self.palette.muted));
            ui.label(RichText::new(v1).small().color(self.palette.text));
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}:", l2)).small().color(self.palette.muted));
            ui.label(RichText::new(v2).small().color(self.palette.text));
        });
    }

    fn boot_card(&mut self, ui: &mut egui::Ui) {
        let frame = self.section_frame(ui);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.section_title(ui, "Boot Selection");

            egui::ComboBox::from_id_salt("boot_mode")
                .width(ui.available_width())
                .selected_text(self.boot_mode.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.boot_mode, BootMode::DiskOrIso, BootMode::DiskOrIso.label());
                });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new("Select ISO...").min_size(Vec2::new(110.0, 28.0))).clicked() {
                    self.choose_image();
                }
                if ui.add_enabled(self.selected_image.is_some(), egui::Button::new("Clear").min_size(Vec2::new(70.0, 28.0))).clicked() {
                    self.clear_image();
                }
                let (name, detail) = if let Some(path) = &self.selected_image {
                    let n = path.file_name().and_then(|s| s.to_str()).unwrap_or("Selected image").to_string();
                    let size = self.image_size.map(drive::human_size).unwrap_or_else(|| "—".to_string());
                    (n, size)
                } else {
                    ("No image selected (drop .iso/.img here)".to_string(), "".to_string())
                };
                ui.vertical(|ui| {
                    ui.label(RichText::new(name).color(self.palette.text));
                    if !detail.is_empty() {
                        ui.label(RichText::new(detail).small().color(self.palette.muted));
                    }
                });
            });

            if let Some(err) = &self.image_error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).small().color(self.palette.danger));
            }
        });

        // Drag and drop
        let dropped = ui.ctx().input(|i| i.raw.dropped_files.clone());
        if let Some(file) = dropped.into_iter().next() {
            if let Some(path) = file.path {
                let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                if ext == "iso" || ext == "img" {
                    self.set_image(path);
                } else {
                    self.image_error = Some("Please choose a file ending in .iso or .img.".to_string());
                }
            }
        }
    }

    fn options_card(&mut self, ui: &mut egui::Ui) {
        let frame = self.section_frame(ui);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.section_title(ui, "Image & Partition Options");

            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.image_mode, ImageMode::Standard, ImageMode::Standard.label());
                ui.selectable_value(&mut self.image_mode, ImageMode::Dd, ImageMode::Dd.label());
            });

            ui.add_space(8.0);
            let half = ((ui.available_width() - 12.0) / 2.0).max(120.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(half);
                    ui.label(RichText::new("Partition scheme").small().color(self.palette.muted));
                    egui::ComboBox::from_id_salt("partition_scheme")
                        .width(half)
                        .selected_text(self.partition_scheme.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.partition_scheme, PartitionScheme::Gpt, PartitionScheme::Gpt.label());
                            ui.selectable_value(&mut self.partition_scheme, PartitionScheme::Mbr, PartitionScheme::Mbr.label());
                        });
                });
                ui.vertical(|ui| {
                    ui.set_width(half);
                    ui.label(RichText::new("Target system").small().color(self.palette.muted));
                    egui::ComboBox::from_id_salt("target_system")
                        .width(half)
                        .selected_text(self.target_system.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.target_system, TargetSystem::Uefi, TargetSystem::Uefi.label());
                            ui.selectable_value(&mut self.target_system, TargetSystem::BiosOrUefi, TargetSystem::BiosOrUefi.label());
                        });
                });
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new("Note: Burnard writes the selected image as a raw USB image for maximum boot compatibility.")
                    .small()
                    .color(self.palette.muted),
            );
        });
    }

    fn format_card(&mut self, ui: &mut egui::Ui) {
        let frame = self.section_frame(ui);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.section_title(ui, "Format Options");

            let half = ((ui.available_width() - 12.0) / 2.0).max(120.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(half);
                    ui.label(RichText::new("Volume label").small().color(self.palette.muted));
                    ui.add(egui::TextEdit::singleline(&mut self.volume_label).desired_width(half));
                });
                ui.vertical(|ui| {
                    ui.set_width(half);
                    ui.label(RichText::new("File system").small().color(self.palette.muted));
                    egui::ComboBox::from_id_salt("filesystem")
                        .width(half)
                        .selected_text(self.file_system.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.file_system, FileSystemKind::Fat32, FileSystemKind::Fat32.label());
                            ui.selectable_value(&mut self.file_system, FileSystemKind::Ntfs, FileSystemKind::Ntfs.label());
                            ui.selectable_value(&mut self.file_system, FileSystemKind::ExFat, FileSystemKind::ExFat.label());
                        });
                });
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(half);
                    ui.label(RichText::new("Cluster size").small().color(self.palette.muted));
                    egui::ComboBox::from_id_salt("cluster_size")
                        .width(half)
                        .selected_text(&self.cluster_size)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.cluster_size, "Default".to_string(), "Default");
                            ui.selectable_value(&mut self.cluster_size, "4096 bytes".to_string(), "4096 bytes");
                            ui.selectable_value(&mut self.cluster_size, "8192 bytes".to_string(), "8192 bytes");
                        });
                });
                ui.vertical(|ui| {
                    ui.set_width(half);
                    ui.add_space(16.0);
                    ui.checkbox(&mut self.quick_format, "Quick format");
                    ui.checkbox(&mut self.verify_after_write, "Check USB for errors after writing");
                });
            });
        });
    }

    fn operation_card(&mut self, ui: &mut egui::Ui) {
        let frame = self.section_frame(ui);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());

            let total = self.progress.bytes_total.max(1);
            let done = self.progress.bytes_done.min(total);
            let frac = if self.progress.bytes_total == 0 && !self.is_busy() {
                if matches!(self.screen, Screen::Done) { 1.0 } else { 0.0 }
            } else {
                (done as f32 / total as f32).clamp(0.0, 1.0)
            };

            ui.horizontal(|ui| {
                let start_enabled = self.can_start() && !self.is_busy();
                let start = egui::Button::new(RichText::new("START").strong().color(Color32::from_rgb(20, 20, 20)))
                    .min_size(Vec2::new(110.0, 34.0))
                    .fill(if start_enabled { self.palette.accent } else { self.palette.muted });
                if ui.add_enabled(start_enabled, start).clicked() {
                    self.show_confirm = true;
                }

                let cancel_enabled = !self.is_busy();
                if ui.add_enabled(cancel_enabled, egui::Button::new("Cancel").min_size(Vec2::new(90.0, 34.0))).clicked() {
                    self.cancel_or_reset();
                    if matches!(self.screen, Screen::Done | Screen::Error(_)) {
                        self.reset_after_done();
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let status = match &self.screen {
                        Screen::Wizard => if self.can_start() { "Ready".to_string() } else { "Select an image and a USB drive".to_string() },
                        Screen::Burning => {
                            let speed = if self.progress.bytes_per_sec > 0.0 { format_speed(self.progress.bytes_per_sec) } else { "…".to_string() };
                            let eta = self.progress.eta_secs.map(format_eta).unwrap_or_else(|| "estimating".to_string());
                            format!("{}  •  {}  •  ETA {}", self.progress.status, speed, eta)
                        }
                        Screen::Done => "Done — safe to unplug USB".to_string(),
                        Screen::Error(_) => "Error — see details above".to_string(),
                    };
                    let color = match &self.screen {
                        Screen::Error(_) => self.palette.danger,
                        Screen::Done => self.palette.success,
                        _ => self.palette.muted,
                    };
                    ui.label(RichText::new(status).small().color(color));
                });
            });

            ui.add_space(8.0);
            let bar = egui::ProgressBar::new(frac)
                .desired_height(22.0)
                .text(format!("{:.0}%", frac * 100.0))
                .fill(if matches!(self.screen, Screen::Error(_)) { self.palette.danger } else { self.palette.accent });
            ui.add_sized([ui.available_width(), 22.0], bar);

            if let Screen::Error(msg) = &self.screen {
                ui.add_space(8.0);
                ui.label(RichText::new(msg).color(self.palette.danger));
            }
            if let Screen::Done = &self.screen {
                ui.add_space(6.0);
                ui.label(RichText::new("The image was written successfully. It is now safe to unplug your USB drive.").small().color(self.palette.success));
            }
            if let Some(msg) = &self.last_message {
                ui.add_space(4.0);
                ui.label(RichText::new(msg).small().color(self.palette.muted));
            }
        });
    }

    fn confirm_modal(&mut self, ctx: &egui::Context) {
        if !self.show_confirm { return; }
        let drive_name = self.selected_drive().map(|d| d.display_label()).unwrap_or_else(|| "the selected drive".to_string());
        let drive_path = self.selected_drive().map(|d| d.path.clone()).unwrap_or_default();
        egui::Window::new("Confirm write")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(egui::Frame::window(&ctx.style()).fill(self.palette.panel).stroke(Stroke::new(1.0_f32, self.palette.panel_border)))
            .show(ctx, |ui| {
                ui.set_min_width(420.0);
                ui.label(RichText::new("This will erase everything on this USB drive:").color(self.palette.text));
                ui.add_space(6.0);
                ui.label(RichText::new(&drive_name).strong().color(self.palette.danger));
                ui.label(RichText::new(&drive_path).small().color(self.palette.muted));
                ui.add_space(8.0);
                ui.label(RichText::new("All files on it will be permanently lost. This cannot be undone.").color(self.palette.text));
                if self.dry_run {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Dry-run mode is ON: no real drive will be changed.").color(self.palette.accent));
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.show_confirm = false;
                    }
                    let yes = egui::Button::new(RichText::new("Yes, erase and write").color(Color32::WHITE)).fill(self.palette.danger);
                    if ui.add(yes).clicked() {
                        self.start_burn();
                    }
                });
            });
    }

    fn settings_modal(&mut self, ctx: &egui::Context) {
        if !self.show_settings { return; }
        let mut open = true;
        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(egui::Frame::window(&ctx.style()).fill(self.palette.panel).stroke(Stroke::new(1.0_f32, self.palette.panel_border)))
            .show(ctx, |ui| {
                ui.set_min_width(360.0);
                ui.checkbox(&mut self.hide_internal_drives, "Hide internal/system drives (recommended)");
                ui.label(RichText::new("Burnard always filters out unsafe system drives, even if this is changed.").small().color(self.palette.muted));
                ui.add_space(8.0);
                ui.checkbox(&mut self.verify_after_write, "Verify write by default");
                ui.add_space(8.0);
                ui.label(RichText::new("Theme").small().color(self.palette.muted));
                for kind in ThemeKind::ALL {
                    if ui.selectable_label(self.theme == kind, format!("{} — {}", kind.label(), kind.description())).clicked() {
                        let ctx = ui.ctx().clone();
                        self.apply_theme(&ctx, kind);
                    }
                }
            });
        if !open { self.show_settings = false; }
    }

    fn about_modal(&mut self, ctx: &egui::Context) {
        if !self.show_about { return; }
        let mut open = true;
        egui::Window::new("About Burnard")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(egui::Frame::window(&ctx.style()).fill(self.palette.panel).stroke(Stroke::new(1.0_f32, self.palette.panel_border)))
            .show(ctx, |ui| {
                ui.set_min_width(340.0);
                ui.label(RichText::new("Burnard").size(20.0).strong().color(self.palette.header));
                ui.label(RichText::new("A simple, safe USB ISO/IMG writer.").color(self.palette.text));
                ui.add_space(8.0);
                ui.label(RichText::new("• Shows removable USB drives only").small().color(self.palette.muted));
                ui.label(RichText::new("• Confirms before erasing").small().color(self.palette.muted));
                ui.label(RichText::new("• Verifies written data (optional)").small().color(self.palette.muted));
                ui.add_space(8.0);
                ui.label(RichText::new("Version 0.1.0 • MIT License").small().color(self.palette.muted));
            });
        if !open { self.show_about = false; }
    }
}

impl eframe::App for BurnardApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        theme::apply_theme(ctx, self.theme);
        self.palette = theme::palette_for(self.theme);

        self.poll_drive_refresh();
        self.poll_burn();

        if self.drives_loading || self.burn_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        egui::TopBottomPanel::top("top_bar")
            .frame(egui::Frame::new().fill(self.palette.panel).inner_margin(egui::Margin::symmetric(12, 10)).stroke(Stroke::new(1.0_f32, self.palette.panel_border)))
            .show(ctx, |ui| {
                self.header(ui);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin::symmetric(10, 8)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.device_card(ui);
                    ui.add_space(8.0);
                    self.boot_card(ui);
                    ui.add_space(8.0);
                    self.options_card(ui);
                    ui.add_space(8.0);
                    self.format_card(ui);
                    ui.add_space(8.0);
                    self.operation_card(ui);
                    ui.add_space(6.0);
                });
            });

        self.confirm_modal(ctx);
        self.settings_modal(ctx);
        self.about_modal(ctx);
    }
}
