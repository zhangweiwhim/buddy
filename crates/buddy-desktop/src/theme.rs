use crate::config::ThemeMode;
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, Visuals};
use std::cell::Cell;
use std::path::PathBuf;

thread_local! {
    static CURRENT_MODE: Cell<ThemeMode> = const { Cell::new(ThemeMode::Dark) };
}

pub fn is_light() -> bool {
    CURRENT_MODE.with(|c| c.get() == ThemeMode::Light)
}

pub const NEON_CYAN: Color32 = Color32::from_rgb(130, 160, 255);
pub const NEON_MAGENTA: Color32 = Color32::from_rgb(255, 126, 179);
pub const NEON_YELLOW: Color32 = Color32::from_rgb(255, 209, 102);

pub const NEON_CYAN_LIGHT: Color32 = Color32::from_rgb(50, 80, 190);
pub const NEON_MAGENTA_LIGHT: Color32 = Color32::from_rgb(180, 50, 110);
pub const NEON_YELLOW_LIGHT: Color32 = Color32::from_rgb(160, 120, 10);

pub fn accent() -> Color32 {
    if is_light() { NEON_CYAN_LIGHT } else { NEON_CYAN }
}

pub fn accent_secondary() -> Color32 {
    if is_light() { NEON_MAGENTA_LIGHT } else { NEON_MAGENTA }
}

pub fn accent_tertiary() -> Color32 {
    if is_light() { NEON_YELLOW_LIGHT } else { NEON_YELLOW }
}

pub const BG_DARK: Color32 = Color32::from_rgba_premultiplied(16, 18, 30, 240);
pub const BG_DARKER: Color32 = Color32::from_rgba_premultiplied(12, 14, 24, 248);
pub const BG_PANEL: Color32 = Color32::from_rgba_premultiplied(24, 28, 48, 230);

pub const BG_LIGHT: Color32 = Color32::from_rgba_premultiplied(235, 238, 248, 248);
pub const BG_LIGHTER: Color32 = Color32::from_rgba_premultiplied(225, 230, 242, 252);
pub const BG_PANEL_LIGHT: Color32 = Color32::from_rgba_premultiplied(215, 222, 240, 240);

#[allow(dead_code)]
pub fn bg() -> Color32 { if is_light() { BG_LIGHT } else { BG_DARK } }
pub fn bg_deeper() -> Color32 { if is_light() { BG_LIGHTER } else { BG_DARKER } }
#[allow(dead_code)]
pub fn bg_panel() -> Color32 { if is_light() { BG_PANEL_LIGHT } else { BG_PANEL } }

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(232, 236, 244);
pub const TEXT_DIM: Color32 = Color32::from_rgb(139, 149, 168);

pub const TEXT_PRIMARY_LIGHT: Color32 = Color32::from_rgb(20, 24, 40);
pub const TEXT_DIM_LIGHT: Color32 = Color32::from_rgb(70, 80, 105);

pub fn text() -> Color32 { if is_light() { TEXT_PRIMARY_LIGHT } else { TEXT_PRIMARY } }
pub fn text_dim() -> Color32 { if is_light() { TEXT_DIM_LIGHT } else { TEXT_DIM } }

pub const GLASS_BORDER: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 20);
pub const GLASS_SURFACE: Color32 = Color32::from_rgba_premultiplied(30, 34, 56, 220);
#[allow(dead_code)]
pub const ACCENT_GLOW: Color32 = Color32::from_rgba_premultiplied(130, 160, 255, 30);

pub const GLASS_BORDER_LIGHT: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 40);
pub const GLASS_SURFACE_LIGHT: Color32 = Color32::from_rgba_premultiplied(245, 248, 255, 220);

pub fn glass_border() -> Color32 { if is_light() { GLASS_BORDER_LIGHT } else { GLASS_BORDER } }
pub fn glass_surface() -> Color32 { if is_light() { GLASS_SURFACE_LIGHT } else { GLASS_SURFACE } }

pub fn bubble_user() -> Color32 {
    if is_light() {
        Color32::from_rgba_premultiplied(190, 175, 220, 200)
    } else {
        Color32::from_rgba_premultiplied(60, 40, 80, 180)
    }
}

pub fn bubble_assistant() -> Color32 {
    if is_light() {
        Color32::from_rgba_premultiplied(200, 210, 235, 200)
    } else {
        Color32::from_rgba_premultiplied(30, 36, 60, 180)
    }
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    apply_mode(ctx, ThemeMode::Dark);
}

pub fn apply_mode(ctx: &egui::Context, mode: ThemeMode) {
    CURRENT_MODE.with(|c| c.set(mode));
    install_visuals(ctx, mode);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    if let Some((bytes, idx)) = load_system_cjk() {
        let mut data = FontData::from_owned(bytes);
        data.index = idx;
        fonts.font_data.insert("cjk".to_owned(), data);
        if let Some(v) = fonts.families.get_mut(&FontFamily::Proportional) {
            v.push("cjk".to_owned());
        }
        if let Some(v) = fonts.families.get_mut(&FontFamily::Monospace) {
            v.push("cjk".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

fn install_visuals(ctx: &egui::Context, mode: ThemeMode) {
    match mode {
        ThemeMode::Dark => install_dark_visuals(ctx),
        ThemeMode::Light => install_light_visuals(ctx),
    }
}

fn install_dark_visuals(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = BG_DARK;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.extreme_bg_color = BG_DARKER;
    visuals.faint_bg_color = BG_PANEL;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = Color32::from_rgba_premultiplied(130, 160, 255, 50);
    visuals.selection.stroke.color = NEON_CYAN;
    visuals.hyperlink_color = NEON_CYAN;
    visuals.window_rounding = egui::Rounding::same(12.0);
    visuals.widgets.noninteractive.bg_fill = GLASS_SURFACE;
    visuals.widgets.noninteractive.bg_stroke.color = GLASS_BORDER;
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_premultiplied(40, 44, 68, 180);
    visuals.widgets.inactive.bg_stroke.color = Color32::from_rgba_premultiplied(255, 255, 255, 12);
    visuals.widgets.hovered.bg_fill = Color32::from_rgba_premultiplied(50, 56, 84, 200);
    visuals.widgets.hovered.bg_stroke.color = Color32::from_rgba_premultiplied(255, 255, 255, 30);
    visuals.widgets.active.bg_fill = Color32::from_rgba_premultiplied(60, 66, 100, 220);
    visuals.widgets.active.bg_stroke.color = NEON_CYAN;
    ctx.set_visuals(visuals);
}

fn install_light_visuals(ctx: &egui::Context) {
    let mut visuals = Visuals::light();
    visuals.window_fill = BG_LIGHT;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.extreme_bg_color = BG_LIGHTER;
    visuals.faint_bg_color = BG_PANEL_LIGHT;
    visuals.override_text_color = Some(TEXT_PRIMARY_LIGHT);
    visuals.selection.bg_fill = Color32::from_rgba_premultiplied(50, 80, 190, 80);
    visuals.selection.stroke.color = NEON_CYAN_LIGHT;
    visuals.hyperlink_color = NEON_CYAN_LIGHT;
    visuals.window_rounding = egui::Rounding::same(12.0);
    visuals.widgets.noninteractive.bg_fill = GLASS_SURFACE_LIGHT;
    visuals.widgets.noninteractive.bg_stroke.color = GLASS_BORDER_LIGHT;
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_premultiplied(230, 234, 248, 220);
    visuals.widgets.inactive.bg_stroke.color = Color32::from_rgba_premultiplied(0, 0, 0, 30);
    visuals.widgets.hovered.bg_fill = Color32::from_rgba_premultiplied(210, 218, 240, 235);
    visuals.widgets.hovered.bg_stroke.color = Color32::from_rgba_premultiplied(0, 0, 0, 50);
    visuals.widgets.active.bg_fill = Color32::from_rgba_premultiplied(195, 205, 235, 248);
    visuals.widgets.active.bg_stroke.color = NEON_CYAN_LIGHT;
    ctx.set_visuals(visuals);
}

/// Try to find a CJK-capable font already installed on the system.
/// Returns (font bytes, ttc face index).
fn load_system_cjk() -> Option<(Vec<u8>, u32)> {
    for (path, idx) in candidates() {
        if let Ok(bytes) = std::fs::read(&path) {
            return Some((bytes, idx));
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<(PathBuf, u32)> {
    vec![
        (PathBuf::from("/System/Library/Fonts/PingFang.ttc"), 0),
        (PathBuf::from("/System/Library/Fonts/STHeiti Medium.ttc"), 0),
        (PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"), 0),
        (PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"), 0),
        (PathBuf::from("/Library/Fonts/Songti.ttc"), 0),
    ]
}

#[cfg(target_os = "windows")]
fn candidates() -> Vec<(PathBuf, u32)> {
    let win = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let fonts = PathBuf::from(&win).join("Fonts");
    vec![
        (fonts.join("msyh.ttc"), 0),       // Microsoft YaHei
        (fonts.join("msyh.ttf"), 0),
        (fonts.join("msyhbd.ttc"), 0),
        (fonts.join("simhei.ttf"), 0),     // SimHei
        (fonts.join("simsun.ttc"), 0),     // SimSun
        (fonts.join("simsun.ttf"), 0),
        (fonts.join("NotoSansCJK-Regular.ttc"), 0),
    ]
}

#[cfg(all(unix, not(target_os = "macos")))]
fn candidates() -> Vec<(PathBuf, u32)> {
    vec![
        (PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"), 0),
        (PathBuf::from("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc"), 0),
        (PathBuf::from("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"), 0),
        (PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc"), 0),
        (PathBuf::from("/usr/share/fonts/wqy-microhei/wqy-microhei.ttc"), 0),
        (PathBuf::from("/usr/share/fonts/truetype/arphic/uming.ttc"), 0),
    ]
}

#[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
fn candidates() -> Vec<(PathBuf, u32)> {
    vec![]
}
