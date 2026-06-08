fn main() {
    #[cfg(target_os = "windows")]
    embed_windows_icon();
}

#[cfg(target_os = "windows")]
fn embed_windows_icon() {
    let ico = "../../assets/icons/icon.ico";
    if !std::path::Path::new(ico).exists() {
        // Icon not generated yet; skip silently so the build still succeeds.
        // Run `cargo run --example gen_icons` to produce it.
        println!("cargo:warning=assets/icons/icon.ico missing — skipping icon embed");
        return;
    }
    let mut res = winres::WindowsResource::new();
    res.set_icon(ico);
    if let Err(e) = res.compile() {
        println!("cargo:warning=failed to embed icon: {e}");
    }
}
