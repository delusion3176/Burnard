use anyhow::{Context, Result};
use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeKind {
    MidnightEmber,
    CleanDaylight,
    NordicFrost,
    RetroTerminal,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 4] = [
        ThemeKind::MidnightEmber,
        ThemeKind::CleanDaylight,
        ThemeKind::NordicFrost,
        ThemeKind::RetroTerminal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::MidnightEmber => "Midnight Ember",
            ThemeKind::CleanDaylight => "Clean Daylight",
            ThemeKind::NordicFrost => "Nordic Frost",
            ThemeKind::RetroTerminal => "Retro Terminal",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ThemeKind::MidnightEmber => "Dark charcoal with warm amber accents",
            ThemeKind::CleanDaylight => "Crisp light theme with blue accents",
            ThemeKind::NordicFrost => "Muted slate with icy cyan accents",
            ThemeKind::RetroTerminal => "High-contrast green phosphor look",
        }
    }
}

impl Default for ThemeKind {
    fn default() -> Self {
        ThemeKind::MidnightEmber
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub accent: Color32,
    pub _accent_soft: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub muted: Color32,
    pub panel: Color32,
    pub panel_border: Color32,
    pub text: Color32,
    pub header: Color32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ThemeConfig {
    theme: Option<ThemeKind>,
}

pub fn apply_theme(ctx: &egui::Context, kind: ThemeKind) {
    let (mut visuals, palette) = visuals_for(kind);
    // Compact, crisp controls.
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.selection.bg_fill = palette.accent;
    visuals.selection.stroke = Stroke::new(1.0_f32, palette.accent);
    visuals.hyperlink_color = palette.accent;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette.text);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette.text);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette.header);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, palette.header);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, palette.panel_border);
    visuals.override_text_color = Some(palette.text);
    ctx.set_visuals(visuals);
}

pub fn palette_for(kind: ThemeKind) -> ThemePalette {
    visuals_for(kind).1
}

fn visuals_for(kind: ThemeKind) -> (Visuals, ThemePalette) {
    match kind {
        ThemeKind::MidnightEmber => midnight_ember(),
        ThemeKind::CleanDaylight => clean_daylight(),
        ThemeKind::NordicFrost => nordic_frost(),
        ThemeKind::RetroTerminal => retro_terminal(),
    }
}

fn midnight_ember() -> (Visuals, ThemePalette) {
    let mut v = Visuals::dark();
    let bg = Color32::from_rgb(24, 23, 22);
    let panel = Color32::from_rgb(39, 37, 35);
    let panel_border = Color32::from_rgb(78, 70, 62);
    let accent = Color32::from_rgb(242, 140, 58);
    let accent_soft = Color32::from_rgb(92, 58, 35);
    let text = Color32::from_rgb(246, 241, 234);
    let header = Color32::from_rgb(255, 250, 244);
    v.override_text_color = Some(text);
    v.panel_fill = bg;
    v.window_fill = bg;
    v.extreme_bg_color = Color32::from_rgb(18, 17, 16);
    v.faint_bg_color = panel;
    v.widgets.noninteractive.bg_fill = panel;
    v.widgets.inactive.bg_fill = Color32::from_rgb(54, 50, 46);
    v.widgets.hovered.bg_fill = Color32::from_rgb(78, 61, 46);
    v.widgets.active.bg_fill = accent;
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(28, 20, 12));
    (
        v,
        ThemePalette {
            accent,
            _accent_soft: accent_soft,
            danger: Color32::from_rgb(240, 96, 96),
            success: Color32::from_rgb(132, 210, 132),
            muted: Color32::from_rgb(188, 178, 166),
            panel,
            panel_border,
            text,
            header,
        },
    )
}

fn clean_daylight() -> (Visuals, ThemePalette) {
    let mut v = Visuals::light();
    let bg = Color32::from_rgb(242, 245, 249);
    let panel = Color32::from_rgb(255, 255, 255);
    let panel_border = Color32::from_rgb(196, 206, 220);
    let accent = Color32::from_rgb(43, 112, 255);
    let accent_soft = Color32::from_rgb(221, 233, 255);
    let text = Color32::from_rgb(28, 38, 54);
    let header = Color32::from_rgb(18, 28, 44);
    v.override_text_color = Some(text);
    v.panel_fill = bg;
    v.window_fill = bg;
    v.extreme_bg_color = Color32::from_rgb(232, 237, 244);
    v.faint_bg_color = panel;
    v.widgets.noninteractive.bg_fill = panel;
    v.widgets.inactive.bg_fill = Color32::from_rgb(236, 241, 248);
    v.widgets.hovered.bg_fill = Color32::from_rgb(220, 232, 255);
    v.widgets.active.bg_fill = accent;
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    (
        v,
        ThemePalette {
            accent,
            _accent_soft: accent_soft,
            danger: Color32::from_rgb(210, 58, 58),
            success: Color32::from_rgb(32, 145, 86),
            muted: Color32::from_rgb(92, 106, 126),
            panel,
            panel_border,
            text,
            header,
        },
    )
}

fn nordic_frost() -> (Visuals, ThemePalette) {
    let mut v = Visuals::dark();
    let bg = Color32::from_rgb(33, 41, 51);
    let panel = Color32::from_rgb(46, 57, 70);
    let panel_border = Color32::from_rgb(93, 112, 132);
    let accent = Color32::from_rgb(124, 224, 232);
    let accent_soft = Color32::from_rgb(52, 96, 108);
    let text = Color32::from_rgb(236, 243, 248);
    let header = Color32::from_rgb(248, 252, 255);
    v.override_text_color = Some(text);
    v.panel_fill = bg;
    v.window_fill = bg;
    v.extreme_bg_color = Color32::from_rgb(24, 31, 39);
    v.faint_bg_color = panel;
    v.widgets.noninteractive.bg_fill = panel;
    v.widgets.inactive.bg_fill = Color32::from_rgb(60, 74, 90);
    v.widgets.hovered.bg_fill = Color32::from_rgb(66, 100, 116);
    v.widgets.active.bg_fill = accent;
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(18, 30, 36));
    (
        v,
        ThemePalette {
            accent,
            _accent_soft: accent_soft,
            danger: Color32::from_rgb(240, 120, 120),
            success: Color32::from_rgb(150, 228, 180),
            muted: Color32::from_rgb(186, 202, 216),
            panel,
            panel_border,
            text,
            header,
        },
    )
}

fn retro_terminal() -> (Visuals, ThemePalette) {
    let mut v = Visuals::dark();
    let bg = Color32::from_rgb(8, 14, 8);
    let panel = Color32::from_rgb(14, 24, 14);
    let panel_border = Color32::from_rgb(72, 140, 72);
    let accent = Color32::from_rgb(132, 255, 132);
    let accent_soft = Color32::from_rgb(28, 72, 28);
    let text = Color32::from_rgb(196, 255, 196);
    let header = Color32::from_rgb(224, 255, 224);
    v.override_text_color = Some(text);
    v.panel_fill = bg;
    v.window_fill = bg;
    v.extreme_bg_color = Color32::from_rgb(4, 8, 4);
    v.faint_bg_color = panel;
    v.widgets.noninteractive.bg_fill = panel;
    v.widgets.inactive.bg_fill = Color32::from_rgb(20, 40, 20);
    v.widgets.hovered.bg_fill = Color32::from_rgb(30, 72, 30);
    v.widgets.active.bg_fill = accent;
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(8, 18, 8));
    (
        v,
        ThemePalette {
            accent,
            _accent_soft: accent_soft,
            danger: Color32::from_rgb(255, 132, 132),
            success: Color32::from_rgb(132, 255, 132),
            muted: Color32::from_rgb(136, 198, 136),
            panel,
            panel_border,
            text,
            header,
        },
    )
}

fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("burnard").join("config.json"))
}

pub fn load_saved_theme() -> ThemeKind {
    let Some(path) = config_path() else {
        return ThemeKind::default();
    };
    let Ok(data) = fs::read_to_string(&path) else {
        return ThemeKind::default();
    };
    let Ok(cfg) = serde_json::from_str::<ThemeConfig>(&data) else {
        return ThemeKind::default();
    };
    cfg.theme.unwrap_or_default()
}

pub fn save_theme(kind: ThemeKind) -> Result<()> {
    let Some(path) = config_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Could not create config folder: {}", parent.display()))?;
    }
    let cfg = ThemeConfig { theme: Some(kind) };
    let data = serde_json::to_string_pretty(&cfg)?;
    fs::write(&path, data)
        .with_context(|| format!("Could not save theme setting: {}", path.display()))?;
    Ok(())
}
