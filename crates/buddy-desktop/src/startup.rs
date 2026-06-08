//! Launch-at-login wrapper around `auto-launch`. All operations are
//! best-effort — failure logs but does not panic.

use auto_launch::{AutoLaunch, AutoLaunchBuilder};

const APP_NAME: &str = "Cyber Buddy";

fn build() -> Option<AutoLaunch> {
    let exe = std::env::current_exe().ok()?;
    let exe_str = exe.to_string_lossy().to_string();
    AutoLaunchBuilder::new()
        .set_app_name(APP_NAME)
        .set_app_path(&exe_str)
        .build()
        .ok()
}

pub fn is_enabled() -> bool {
    build()
        .and_then(|a| a.is_enabled().ok())
        .unwrap_or(false)
}

pub fn set_enabled(enabled: bool) -> bool {
    let Some(a) = build() else { return false };
    let r = if enabled { a.enable() } else { a.disable() };
    r.is_ok()
}
