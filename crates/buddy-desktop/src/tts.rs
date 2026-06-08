//! Lightweight text-to-speech via the platform's built-in speech tool.
//!
//! - macOS:   `say` (always available)
//! - Windows: PowerShell + `System.Speech.Synthesis.SpeechSynthesizer`
//! - Linux:   `spd-say` (Speech Dispatcher), falling back to `espeak`
//!
//! `Tts::speak()` is non-blocking. The previously-running utterance (if any)
//! is killed first so a new reply interrupts the old one cleanly.

use std::process::Child;
use std::sync::Mutex;

pub struct Tts {
    current: Mutex<Option<Child>>,
    pub enabled: bool,
}

impl Tts {
    pub fn new(enabled: bool) -> Self {
        Self {
            current: Mutex::new(None),
            enabled,
        }
    }

    pub fn speak(&self, text: &str) {
        if !self.enabled {
            return;
        }
        let cleaned = clean_for_tts(text);
        if cleaned.trim().is_empty() {
            return;
        }
        // Prefix a space so the text can never be parsed as a command-line
        // option by the speech backend (say / spd-say / espeak): a reply that
        // starts with '-' (e.g. a markdown "- item" or "-- aside") would
        // otherwise be silently dropped as an "unrecognized option".
        let cleaned = format!(" {cleaned}");
        // Stop any in-flight utterance so the new one starts immediately.
        if let Ok(mut guard) = self.current.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        if let Some(child) = spawn_speaker(&cleaned) {
            if let Ok(mut guard) = self.current.lock() {
                *guard = Some(child);
            }
        }
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.current.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

impl Drop for Tts {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Strip out characters that look bad when read aloud — markdown decoration,
/// code-fence content (we trim the entire fenced block), URLs, etc.
fn clean_for_tts(s: &str) -> String {
    // Drop fenced code blocks ``` ... ```.
    let mut out = String::new();
    let mut in_fence = false;
    for line in s.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        out.push_str(line);
        out.push(' ');
    }
    // Strip inline backticks and common markdown punctuation.
    out.chars()
        .filter(|c| !matches!(c, '`' | '*' | '_' | '#' | '|' | '>' | '<'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(target_os = "macos")]
fn spawn_speaker(text: &str) -> Option<Child> {
    std::process::Command::new("say").arg(text).spawn().ok()
}

#[cfg(target_os = "windows")]
fn spawn_speaker(text: &str) -> Option<Child> {
    // Escape single quotes for PowerShell single-quoted string.
    let escaped = text.replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Speech; \
         (New-Object System.Speech.Synthesis.SpeechSynthesizer).Speak('{}')",
        escaped
    );
    std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .spawn()
        .ok()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn spawn_speaker(text: &str) -> Option<Child> {
    // Speech Dispatcher first (most desktop distros).
    if let Ok(child) = std::process::Command::new("spd-say").arg(text).spawn() {
        return Some(child);
    }
    // Fallback to espeak.
    std::process::Command::new("espeak").arg(text).spawn().ok()
}
