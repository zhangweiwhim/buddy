//! Global hotkey: user-configurable combo (default ⌘⇧B / Ctrl⇧B) → toggle
//! window visibility.
//!
//! The OS-level event channel is polled from a background thread that wakes
//! the egui event loop on each press; the main loop pulls fired hotkey IDs
//! from the returned `mpsc::Receiver`.
//!
//! The combo can be re-bound at runtime via [`Hotkey::rebind`] — old
//! registration is dropped and a new one installed against the same manager.

use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager,
};
use std::str::FromStr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;

/// The default combo if the user has not customized one yet.
pub fn default_binding() -> String {
    #[cfg(target_os = "macos")]
    {
        "super+shift+KeyB".to_string()
    }
    #[cfg(not(target_os = "macos"))]
    {
        "ctrl+shift+KeyB".to_string()
    }
}

/// Human-readable rendering of a stored hotkey string (e.g.
/// "super+shift+KeyB" → "⌘ + ⇧ + B" on macOS, "Ctrl + Shift + B" elsewhere).
pub fn display(binding: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for raw in binding.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let upper = token.to_uppercase();
        let rendered = match upper.as_str() {
            "SUPER" | "COMMAND" | "CMD" => {
                #[cfg(target_os = "macos")]
                {
                    "⌘"
                }
                #[cfg(not(target_os = "macos"))]
                {
                    "Win"
                }
            }
            "CONTROL" | "CTRL" => "Ctrl",
            "ALT" | "OPTION" => {
                #[cfg(target_os = "macos")]
                {
                    "⌥"
                }
                #[cfg(not(target_os = "macos"))]
                {
                    "Alt"
                }
            }
            "SHIFT" => {
                #[cfg(target_os = "macos")]
                {
                    "⇧"
                }
                #[cfg(not(target_os = "macos"))]
                {
                    "Shift"
                }
            }
            _ => {
                // Key codes: strip the "Key"/"Digit" prefix so the user sees
                // a friendly label.
                if let Some(rest) = upper.strip_prefix("KEY") {
                    out.push(rest.to_string());
                } else if let Some(rest) = upper.strip_prefix("DIGIT") {
                    out.push(rest.to_string());
                } else {
                    out.push(upper);
                }
                continue;
            }
        };
        out.push(rendered.to_string());
    }
    out.join(" + ")
}

/// Try to parse a binding string. Returns Some on success.
pub fn parse(binding: &str) -> Option<HotKey> {
    HotKey::from_str(binding).ok()
}

pub struct Hotkey {
    manager: GlobalHotKeyManager,
    current: Option<HotKey>,
    /// Shared with the polling thread so a re-registration is picked up
    /// without restarting the thread.
    current_id: Arc<AtomicU32>,
}

pub enum HotkeyCommand {
    ToggleVisibility,
}

impl Hotkey {
    /// Replace the current registration with `binding`. Returns true on
    /// success; on failure the previous registration is also gone (caller may
    /// fall back to the default).
    pub fn rebind(&mut self, binding: &str) -> bool {
        if let Some(old) = self.current.take() {
            let _ = self.manager.unregister(old);
        }
        let Some(hk) = parse(binding) else {
            return false;
        };
        let id = hk.id();
        match self.manager.register(hk) {
            Ok(()) => {
                self.current = Some(hk);
                self.current_id.store(id, Ordering::Relaxed);
                true
            }
            Err(_) => false,
        }
    }
}

pub fn spawn(
    ctx: eframe::egui::Context,
    binding: &str,
) -> Option<(Hotkey, mpsc::Receiver<HotkeyCommand>)> {
    let manager = GlobalHotKeyManager::new().ok()?;

    let parsed = parse(binding).or_else(|| parse(&default_binding()))?;
    let id = parsed.id();
    manager.register(parsed).ok()?;

    let current_id = Arc::new(AtomicU32::new(id));
    let listen_id = current_id.clone();

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let receiver = GlobalHotKeyEvent::receiver();
        loop {
            match receiver.recv() {
                Ok(ev) => {
                    // Only react to "Pressed" state to avoid firing twice
                    // (some platforms emit both Pressed and Released).
                    if ev.state != global_hotkey::HotKeyState::Pressed {
                        continue;
                    }
                    if ev.id == listen_id.load(Ordering::Relaxed) {
                        if tx.send(HotkeyCommand::ToggleVisibility).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                }
                Err(_) => break,
            }
        }
    });

    Some((
        Hotkey {
            manager,
            current: Some(parsed),
            current_id,
        },
        rx,
    ))
}

/// Convert an egui `Key` + currently-pressed modifiers into a binding
/// string that `parse()` accepts. Returns None for keys we don't expose in
/// the capture UI (modifier-only events, non-character keys outside the
/// curated whitelist, etc).
pub fn egui_capture_to_binding(
    key: eframe::egui::Key,
    mods: eframe::egui::Modifiers,
) -> Option<String> {
    let code_name = egui_key_to_code_name(key)?;
    let mut parts: Vec<&str> = Vec::new();
    // Use SUPER → Cmd on macOS / Windows key on others (this is what the
    // global_hotkey parser already maps).
    #[cfg(target_os = "macos")]
    {
        if mods.mac_cmd || mods.command {
            parts.push("super");
        }
        if mods.ctrl {
            parts.push("ctrl");
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        if mods.ctrl || mods.command {
            parts.push("ctrl");
        }
    }
    if mods.alt {
        parts.push("alt");
    }
    if mods.shift {
        parts.push("shift");
    }
    parts.push(code_name);
    if parts.len() < 2 {
        // Refuse bare-key bindings — we don't want a single 'B' press to
        // toggle the window globally.
        return None;
    }
    Some(parts.join("+"))
}

/// Keys we expose in the capture UI. Modifier-only presses are ignored on
/// purpose (they fall through to `None`).
fn egui_key_to_code_name(key: eframe::egui::Key) -> Option<&'static str> {
    use eframe::egui::Key::*;
    Some(match key {
        A => "KeyA", B => "KeyB", C => "KeyC", D => "KeyD", E => "KeyE",
        F => "KeyF", G => "KeyG", H => "KeyH", I => "KeyI", J => "KeyJ",
        K => "KeyK", L => "KeyL", M => "KeyM", N => "KeyN", O => "KeyO",
        P => "KeyP", Q => "KeyQ", R => "KeyR", S => "KeyS", T => "KeyT",
        U => "KeyU", V => "KeyV", W => "KeyW", X => "KeyX", Y => "KeyY",
        Z => "KeyZ",
        Num0 => "Digit0", Num1 => "Digit1", Num2 => "Digit2",
        Num3 => "Digit3", Num4 => "Digit4", Num5 => "Digit5",
        Num6 => "Digit6", Num7 => "Digit7", Num8 => "Digit8",
        Num9 => "Digit9",
        F1 => "F1", F2 => "F2", F3 => "F3", F4 => "F4", F5 => "F5",
        F6 => "F6", F7 => "F7", F8 => "F8", F9 => "F9", F10 => "F10",
        F11 => "F11", F12 => "F12",
        Space => "Space",
        Backslash => "Backslash",
        Slash => "Slash",
        Comma => "Comma",
        Period => "Period",
        Semicolon => "Semicolon",
        Minus => "Minus",
        Equals => "Equal",
        OpenBracket => "BracketLeft",
        CloseBracket => "BracketRight",
        Backtick => "Backquote",
        _ => return None,
    })
}

// Reserved for future "import config" paths that may need to validate a
// stored binding before handing it to spawn().
#[allow(dead_code)]
pub fn is_valid(binding: &str) -> bool {
    parse(binding).is_some()
}

/// Suppress the unused-import warning for `Code`/`Modifiers` when this file
/// is built on platforms where `parse()` ends up as the only consumer.
#[allow(dead_code)]
fn _keep_imports_alive(_c: Code, _m: Modifiers) {}
