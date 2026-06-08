use crate::i18n::Strings;
use crate::pet::{Mood, MoodColors};
use std::sync::mpsc;
use std::thread;

use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};

pub enum TrayCommand {
    ToggleVisibility,
    OpenSettings,
    Quit,
}

pub struct Tray {
    tray: TrayIcon,
    last_mood: Option<Mood>,
}

impl Tray {
    pub fn set_tooltip(&self, text: &str) {
        let _ = self.tray.set_tooltip(Some(text));
    }

    pub fn set_mood(&mut self, mood: Mood) {
        if self.last_mood == Some(mood) {
            return;
        }
        if let Some(icon) = tint_icon(mood) {
            let _ = self.tray.set_icon(Some(icon));
        }
        self.last_mood = Some(mood);
    }
}

const ICON_PNG_32: &[u8] = include_bytes!("../../../assets/icons/icon-32.png");

pub fn spawn(
    ctx: eframe::egui::Context,
    strings: &'static Strings,
) -> Option<(Tray, mpsc::Receiver<TrayCommand>)> {
    let menu = Menu::new();
    let show_item = MenuItem::new(strings.tray_show_hide, true, None);
    let settings_item = MenuItem::new(strings.tray_settings, true, None);
    let quit_item = MenuItem::new(strings.tray_quit, true, None);
    menu.append(&show_item).ok()?;
    menu.append(&settings_item).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&quit_item).ok()?;

    let show_id = show_item.id().clone();
    let settings_id = settings_item.id().clone();
    let quit_id = quit_item.id().clone();

    let icon = make_base_icon()?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(strings.tray_tooltip)
        .with_icon(icon)
        .build()
        .ok()?;

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let menu_rx = MenuEvent::receiver();
        loop {
            match menu_rx.recv() {
                Ok(ev) => {
                    let cmd = if ev.id == show_id {
                        TrayCommand::ToggleVisibility
                    } else if ev.id == settings_id {
                        TrayCommand::OpenSettings
                    } else if ev.id == quit_id {
                        TrayCommand::Quit
                    } else {
                        continue;
                    };
                    if tx.send(cmd).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
                Err(_) => break,
            }
        }
    });

    Some((
        Tray {
            tray,
            last_mood: None,
        },
        rx,
    ))
}

fn make_base_icon() -> Option<Icon> {
    // Degrade to None (no tray) rather than panic the whole app if the bundled
    // icon can't be decoded on some platform/backend — mirrors tint_icon and
    // the rest of spawn()'s `.ok()?` fault tolerance.
    let img = image::load_from_memory(ICON_PNG_32).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Icon::from_rgba(rgba.into_raw(), w, h).ok()
}

/// Generate a mood-tinted variant of the base tray icon. Cyan accents (the
/// frame, eyes, ticks) get remapped to the mood's primary color; magenta
/// accents stay magenta. Returns `None` on decode failure (silently keep
/// the previous icon).
fn tint_icon(mood: Mood) -> Option<Icon> {
    let img = image::load_from_memory(ICON_PNG_32).ok()?;
    let mut rgba = img.to_rgba8();

    let target = mood.primary();
    let (tr, tg, tb) = (target.r() as u16, target.g() as u16, target.b() as u16);

    for pixel in rgba.pixels_mut() {
        let r = pixel[0] as u16;
        let g = pixel[1] as u16;
        let b = pixel[2] as u16;
        let a = pixel[3];
        if a == 0 {
            continue;
        }
        // Cyan-ish: high green + high blue, low red
        let cyan_ish = g > 150 && b > 150 && r < 100;
        if cyan_ish {
            let luma = (r + g + b) / 3;
            pixel[0] = ((tr * luma) / 255) as u8;
            pixel[1] = ((tg * luma) / 255) as u8;
            pixel[2] = ((tb * luma) / 255) as u8;
        }
    }

    let (w, h) = rgba.dimensions();
    Icon::from_rgba(rgba.into_raw(), w, h).ok()
}
