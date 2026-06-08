#!/usr/bin/env bash
# Cyber Buddy — one-command build script.
# Cargo workspace: `cyber-buddy` (egui desktop) + `buddy-esp` (ESP32 firmware).
#
# Usage:  scripts/build.sh [target] [option]
#
#   Desktop
#     (none) / current    build the desktop app for the current OS (auto-detected)
#     mac                 macOS .app bundle            (release)
#     dmg                 macOS .app + .dmg installer  (release)
#     linux               Linux release binary
#     win / windows       Windows .exe (native on Windows, else cross-compile)
#
#   Raspberry Pi / ARM (Linux)
#     arm64 / aarch64     cross-compile aarch64  (RPi 4 / 5)
#     armv7 / armhf       cross-compile armv7    (RPi 2 / 3)
#     rpi                 arm64 + armv7
#     rpi-native          native build, run on the Pi itself (no cross toolchain)
#     embedded            arm64 + armv7 with desktop features off (headless / kiosk)
#
#   ESP32 firmware
#     esp32 / esp32s3     ESP32-S3 (Xtensa)
#     esp32s2             ESP32-S2 (Xtensa)
#     esp32c3             ESP32-C3 (RISC-V)
#     esp32c6             ESP32-C6 (RISC-V)
#     esp-flash [chip]    build + flash over USB    (default chip: esp32s3)
#     esp-sim             native ASCII simulator    (no hardware needed)
#
#   Utility
#     all                 build every desktop + ARM target + the ESP simulator
#     icons               regenerate PNG/ICO icons from assets/icon.svg
#     clean               cargo clean + remove generated icons
#     list                show every target with its exact cargo command
#     help                print this help

set -euo pipefail
cd "$(dirname "$0")/.."

if [[ -t 1 ]]; then
    C_BOLD=$'\033[1m'; C_DIM=$'\033[2m'; C_OK=$'\033[32m'
    C_WARN=$'\033[33m'; C_ERR=$'\033[31m'; C_OFF=$'\033[0m'
    C_CYAN=$'\033[36m'
else
    C_BOLD=""; C_DIM=""; C_OK=""; C_WARN=""; C_ERR=""; C_OFF=""; C_CYAN=""
fi

log()  { echo "${C_BOLD}→${C_OFF} $*"; }
ok()   { echo "${C_OK}✓${C_OFF} $*"; }
warn() { echo "${C_WARN}!${C_OFF} $*"; }
err()  { echo "${C_ERR}✗${C_OFF} $*" >&2; }

detect_current() {
    case "$(uname -s)" in
        Darwin*)               echo "mac" ;;
        Linux*)                echo "linux" ;;
        CYGWIN*|MINGW*|MSYS*)  echo "win" ;;
        *)                     echo "unknown" ;;
    esac
}

ensure_cross() {
    if ! command -v cross >/dev/null 2>&1; then
        err "'cross' not found — required for ARM cross-compilation"
        echo "  ${C_DIM}cargo install cross --git https://github.com/cross-rs/cross${C_OFF}"
        return 1
    fi
    if ! (command -v docker >/dev/null 2>&1 || command -v podman >/dev/null 2>&1); then
        err "Docker or Podman required for cross-compilation"
        return 1
    fi
}

ensure_esp_toolchain() {
    if ! command -v espup >/dev/null 2>&1; then
        err "espup not found — required for ESP32 Xtensa builds"
        echo
        echo "  Install the ESP Rust toolchain:"
        echo "    ${C_DIM}cargo install espup${C_OFF}"
        echo "    ${C_DIM}espup install${C_OFF}"
        echo "    ${C_DIM}. \$HOME/export-esp.sh${C_OFF}"
        return 1
    fi
}

ensure_icons() {
    if [[ -f assets/icons/icon-256.png && -f assets/icons/icon.ico ]]; then
        return 0
    fi
    log "generating icons from assets/icon.svg"
    cargo run -p cyber-buddy --example gen_icons --quiet
    ok "icons ready"
}

# ── Desktop builds ───────────────────────────────────────────────

# macOS .app bundle (no DMG — use `build_dmg` for that).
build_mac() {
    log "building macOS release"
    cargo build --release -p cyber-buddy
    ok "binary: target/release/cyber-buddy"
    if command -v cargo-bundle >/dev/null 2>&1; then
        cargo bundle --release -p cyber-buddy
        ok "bundle: target/release/bundle/osx/Cyber Buddy.app"
    else
        warn "cargo-bundle not found — creating .app manually"
        echo "  ${C_DIM}cargo install cargo-bundle${C_OFF} to enable"
        create_app_bundle
    fi
}

# macOS .app bundle + a distributable .dmg installer.
build_dmg() {
    build_mac
    create_dmg
}

create_app_bundle() {
    local app_dir="target/release/bundle/osx/Cyber Buddy.app"
    local contents="$app_dir/Contents"
    mkdir -p "$contents/MacOS" "$contents/Resources"
    cp target/release/cyber-buddy "$contents/MacOS/cyber-buddy"
    # Info.plist
    cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Cyber Buddy</string>
    <key>CFBundleIdentifier</key><string>com.cyberbuddy.app</string>
    <key>CFBundleVersion</key><string>0.1.0</string>
    <key>CFBundleShortVersionString</key><string>0.1.0</string>
    <key>CFBundleExecutable</key><string>cyber-buddy</string>
    <key>CFBundleIconFile</key><string>icon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>LSMinimumSystemVersion</key><string>10.13</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>LSUIElement</key><true/>
</dict>
</plist>
PLIST
    # .icns from PNGs
    if command -v iconutil >/dev/null 2>&1 && [[ -f assets/icons/icon-1024.png ]]; then
        local iconset
        iconset=$(mktemp -d)/icon.iconset
        mkdir -p "$iconset"
        cp assets/icons/icon-16.png   "$iconset/icon_16x16.png"
        cp assets/icons/icon-32.png   "$iconset/icon_16x16@2x.png"
        cp assets/icons/icon-32.png   "$iconset/icon_32x32.png"
        cp assets/icons/icon-64.png   "$iconset/icon_32x32@2x.png"
        cp assets/icons/icon-128.png  "$iconset/icon_128x128.png"
        cp assets/icons/icon-256.png  "$iconset/icon_128x128@2x.png"
        cp assets/icons/icon-256.png  "$iconset/icon_256x256.png"
        cp assets/icons/icon-512.png  "$iconset/icon_256x256@2x.png"
        cp assets/icons/icon-512.png  "$iconset/icon_512x512.png"
        cp assets/icons/icon-1024.png "$iconset/icon_512x512@2x.png"
        iconutil -c icns -o "$contents/Resources/icon.icns" "$iconset"
        rm -rf "$(dirname "$iconset")"
    fi
    ok "bundle: $app_dir"
}

create_dmg() {
    local app_dir="target/release/bundle/osx/Cyber Buddy.app"
    if [[ ! -d "$app_dir" ]]; then
        warn "no .app bundle found — skipping DMG"
        return
    fi
    local dmg_path="target/release/CyberBuddy.dmg"
    local tmp_dmg="target/release/CyberBuddy_tmp.dmg"
    local vol_name="Cyber Buddy"
    local staging
    staging=$(mktemp -d)

    log "creating DMG"
    cp -R "$app_dir" "$staging/"
    ln -s /Applications "$staging/Applications"

    rm -f "$tmp_dmg" "$dmg_path"
    hdiutil create -volname "$vol_name" -srcfolder "$staging" \
        -ov -format UDRW "$tmp_dmg" >/dev/null 2>&1

    # Set window size and icon layout
    local device
    device=$(hdiutil attach -readwrite -noverify -noautoopen "$tmp_dmg" | \
        grep '/Volumes/' | head -1 | awk '{print $1}')
    local mount_point="/Volumes/$vol_name"

    osascript <<APPLESCRIPT >/dev/null 2>&1 || true
tell application "Finder"
    tell disk "$vol_name"
        open
        set current view of container window to icon view
        set toolbar visible of container window to false
        set statusbar visible of container window to false
        set bounds of container window to {200, 200, 720, 520}
        set theViewOpts to icon view options of container window
        set arrangement of theViewOpts to not arranged
        set icon size of theViewOpts to 96
        set position of item "Cyber Buddy.app" of container window to {140, 160}
        set position of item "Applications" of container window to {380, 160}
        close
    end tell
end tell
APPLESCRIPT

    sync
    hdiutil detach "$device" >/dev/null 2>&1 || true
    hdiutil convert "$tmp_dmg" -format UDZO -imagekey zlib-level=9 \
        -o "$dmg_path" >/dev/null 2>&1
    rm -f "$tmp_dmg"
    rm -rf "$staging"
    ok "dmg: $dmg_path"
}

build_linux() {
    log "building Linux release"
    cargo build --release -p cyber-buddy
    ok "binary: target/release/cyber-buddy"
}

build_win_native() {
    log "building Windows release"
    cargo build --release -p cyber-buddy
    ok "binary: target\\release\\cyber-buddy.exe"
}

build_win_cross() {
    log "cross-compiling to Windows"
    if ! command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
        err "mingw-w64 not found"
        echo "  ${C_DIM}brew install mingw-w64${C_OFF}  (macOS)"
        echo "  ${C_DIM}sudo apt install mingw-w64${C_OFF}  (Linux)"
        return 1
    fi
    rustup target add x86_64-pc-windows-gnu >/dev/null 2>&1 || true
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
        cargo build --release -p cyber-buddy --target x86_64-pc-windows-gnu
    ok "binary: target/x86_64-pc-windows-gnu/release/cyber-buddy.exe"
}

# ── ARM / RPi builds ────────────────────────────────────────────

build_arm64() {
    local features="${1:-default}"
    ensure_cross || return 1
    local target="aarch64-unknown-linux-gnu"
    log "cross-compiling aarch64 (features: $features)"
    if [[ "$features" == "default" ]]; then
        cross build --release --target "$target" -p cyber-buddy
    else
        cross build --release --target "$target" -p cyber-buddy --no-default-features --features "$features"
    fi
    ok "binary: target/$target/release/cyber-buddy"
}

build_armv7() {
    local features="${1:-default}"
    ensure_cross || return 1
    local target="armv7-unknown-linux-gnueabihf"
    log "cross-compiling armv7 (features: $features)"
    if [[ "$features" == "default" ]]; then
        cross build --release --target "$target" -p cyber-buddy
    else
        cross build --release --target "$target" -p cyber-buddy --no-default-features --features "$features"
    fi
    ok "binary: target/$target/release/cyber-buddy"
}

build_rpi_native() {
    log "building natively on Raspberry Pi"
    cargo build --release -p cyber-buddy
    ok "binary: target/release/cyber-buddy"
}

# ── ESP32 builds ─────────────────────────────────────────────────

build_esp32s3() {
    ensure_esp_toolchain || return 1
    log "building ESP32-S3 (Xtensa)"
    cargo +esp build --release -p buddy-esp --target xtensa-esp32s3-espidf
    ok "firmware: target/xtensa-esp32s3-espidf/release/buddy-esp"
}

build_esp32s2() {
    ensure_esp_toolchain || return 1
    log "building ESP32-S2 (Xtensa)"
    cargo +esp build --release -p buddy-esp --target xtensa-esp32s2-espidf
    ok "firmware: target/xtensa-esp32s2-espidf/release/buddy-esp"
}

build_esp32c3() {
    log "building ESP32-C3 (RISC-V)"
    cargo build --release -p buddy-esp --target riscv32imc-esp-espidf
    ok "firmware: target/riscv32imc-esp-espidf/release/buddy-esp"
}

build_esp32c6() {
    log "building ESP32-C6 (RISC-V)"
    cargo build --release -p buddy-esp --target riscv32imac-esp-espidf
    ok "firmware: target/riscv32imac-esp-espidf/release/buddy-esp"
}

build_esp_flash() {
    local chip="${1:-esp32s3}"
    log "build + flash: $chip"
    case "$chip" in
        esp32s3|s3)
            build_esp32s3
            espflash flash target/xtensa-esp32s3-espidf/release/buddy-esp
            ;;
        esp32s2|s2)
            build_esp32s2
            espflash flash target/xtensa-esp32s2-espidf/release/buddy-esp
            ;;
        esp32c3|c3)
            build_esp32c3
            espflash flash target/riscv32imc-esp-espidf/release/buddy-esp
            ;;
        esp32c6|c6)
            build_esp32c6
            espflash flash target/riscv32imac-esp-espidf/release/buddy-esp
            ;;
        *)
            err "unknown ESP chip: $chip (use: esp32s3, esp32s2, esp32c3, esp32c6)"
            return 1
            ;;
    esac
    ok "flashed!"
}

build_esp_sim() {
    log "building ESP simulator"
    cargo build -p buddy-esp
    ok "binary: target/debug/buddy-esp"
    echo "  Run: ${C_DIM}cargo run -p buddy-esp${C_OFF}"
}

# ── Utility ──────────────────────────────────────────────────────

clean_all() {
    log "cargo clean"
    cargo clean
    [[ -d assets/icons ]] && rm -rf assets/icons
    ok "cleaned"
}

print_help() {
    # Print the leading comment block (everything between the shebang and the
    # first non-comment line), stripping the leading "# ".
    awk 'NR==1 { next } /^#/ { sub(/^# ?/, ""); print; next } { exit }' "$0"
}

print_list() {
    echo "${C_BOLD}All build targets and their cargo commands:${C_OFF}"
    echo
    echo "${C_CYAN}── Desktop ──────────────────────────────────────────────────────${C_OFF}"
    echo "  mac           ${C_DIM}cargo build --release -p cyber-buddy   (+ .app bundle)${C_OFF}"
    echo "  dmg           ${C_DIM}mac build, then package into a .dmg installer${C_OFF}"
    echo "  linux         ${C_DIM}cargo build --release -p cyber-buddy${C_OFF}"
    echo "  win (native)  ${C_DIM}cargo build --release -p cyber-buddy${C_OFF}"
    echo "  win (cross)   ${C_DIM}CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc cargo build --release -p cyber-buddy --target x86_64-pc-windows-gnu${C_OFF}"
    echo
    echo "${C_CYAN}── ARM / Raspberry Pi ───────────────────────────────────────────${C_OFF}"
    echo "  arm64         ${C_DIM}cross build --release --target aarch64-unknown-linux-gnu -p cyber-buddy${C_OFF}"
    echo "  armv7         ${C_DIM}cross build --release --target armv7-unknown-linux-gnueabihf -p cyber-buddy${C_OFF}"
    echo "  rpi-native    ${C_DIM}cargo build --release -p cyber-buddy${C_OFF}  (run on the Pi itself)"
    echo "  embedded      ${C_DIM}cross build --release --target aarch64-unknown-linux-gnu -p cyber-buddy --no-default-features --features embedded${C_OFF}"
    echo
    echo "${C_CYAN}── ESP32 (embedded pet) ─────────────────────────────────────────${C_OFF}"
    echo "  esp32 / esp32s3  ${C_DIM}cargo +esp build --release -p buddy-esp --target xtensa-esp32s3-espidf${C_OFF}"
    echo "  esp32s2       ${C_DIM}cargo +esp build --release -p buddy-esp --target xtensa-esp32s2-espidf${C_OFF}"
    echo "  esp32c3       ${C_DIM}cargo build --release -p buddy-esp --target riscv32imc-esp-espidf${C_OFF}"
    echo "  esp32c6       ${C_DIM}cargo build --release -p buddy-esp --target riscv32imac-esp-espidf${C_OFF}"
    echo "  esp-flash     ${C_DIM}(build + espflash flash)${C_OFF}"
    echo "  esp-sim       ${C_DIM}cargo run -p buddy-esp${C_OFF}  (native simulator, no hardware)"
    echo
    echo "${C_CYAN}── Utility ─────────────────────────────────────────────────────${C_OFF}"
    echo "  icons         ${C_DIM}cargo run -p cyber-buddy --example gen_icons${C_OFF}"
    echo "  clean         ${C_DIM}cargo clean${C_OFF}"
    echo "  all           build all desktop + ARM + ESP sim"
    echo "  list          this list"
    echo
    echo "${C_CYAN}── Feature flags (desktop only) ─────────────────────────────────${C_OFF}"
    echo "  default       tray, hotkey, autostart, keyring, audio, dialogs"
    echo "  embedded      (no desktop features — for headless / kiosk)"
    echo "  --kiosk       fullscreen kiosk mode"
    echo "  --fps N       custom frame rate (10-60)"
}

# ── Main dispatch ────────────────────────────────────────────────

TARGET="${1:-current}"

case "$TARGET" in
    help|--help|-h) print_help; exit 0 ;;
    list|--list)    print_list; exit 0 ;;
    clean)          clean_all; exit 0 ;;
    icons)
        rm -f assets/icons/*.png assets/icons/*.ico 2>/dev/null || true
        cargo run -p cyber-buddy --example gen_icons
        ok "done"
        exit 0
        ;;
esac

# Desktop builds need icons
case "$TARGET" in
    esp32*|esp-flash|esp-sim|esp_sim) ;;
    *) ensure_icons ;;
esac

if [[ "$TARGET" == "current" ]]; then
    TARGET="$(detect_current)"
    log "detected: ${C_BOLD}${TARGET}${C_OFF}"
fi

case "$TARGET" in
    mac|macos|darwin)   build_mac ;;
    dmg)                build_dmg ;;
    linux)              build_linux ;;
    win|windows)
        if [[ "$(detect_current)" == "win" ]]; then
            build_win_native
        else
            build_win_cross
        fi
        ;;
    arm64|aarch64)      build_arm64 "default" ;;
    armv7|armhf)        build_armv7 "default" ;;
    rpi)                build_arm64 "default"; echo; build_armv7 "default" ;;
    rpi-native)         build_rpi_native ;;
    embedded)           build_arm64 "embedded"; echo; build_armv7 "embedded" ;;
    esp32|esp32s3|esp32-s3) build_esp32s3 ;;
    esp32s2|esp32-s2)   build_esp32s2 ;;
    esp32c3|esp32-c3)   build_esp32c3 ;;
    esp32c6|esp32-c6)   build_esp32c6 ;;
    esp-flash)          build_esp_flash "${2:-esp32s3}" ;;
    esp-sim|esp_sim)    build_esp_sim ;;
    all)
        case "$(detect_current)" in
            mac)
                build_mac; echo
                build_win_cross   || warn "Windows cross failed"; echo
                build_arm64 "default" || warn "ARM64 failed"; echo
                build_armv7 "default" || warn "ARMv7 failed"; echo
                build_esp_sim     || warn "ESP sim failed"
                ;;
            linux)
                build_linux; echo
                build_win_cross   || warn "Windows cross failed"; echo
                build_arm64 "default" || warn "ARM64 failed"; echo
                build_armv7 "default" || warn "ARMv7 failed"; echo
                build_esp_sim     || warn "ESP sim failed"
                ;;
            win) build_win_native ;;
        esac
        ;;
    *)
        err "unknown target: $TARGET"
        echo; print_help; exit 1
        ;;
esac

echo
ok "${C_BOLD}all done${C_OFF}"
