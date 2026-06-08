# Cyber Buddy — one-command build script for Windows.
# Cargo workspace: `cyber-buddy` (egui desktop) + `buddy-esp` (ESP32 firmware).
#
# Usage:  .\scripts\build.ps1 [target]
#
#   (none) / current   build the desktop .exe for the current platform (Windows)
#   win / windows      Windows release .exe (with embedded icon)
#   sim                ESP32 native ASCII simulator (cargo run -p buddy-esp)
#   icons              regenerate PNG/ICO icons from assets/icon.svg
#   clean              cargo clean + remove generated icons
#   help               print this help
#
# Cross-compiling to macOS / Linux / ARM / ESP32 firmware is not supported from
# Windows — use scripts/build.sh on macOS or Linux for those targets.

param(
    [Parameter(Position = 0)]
    [string]$Target = "current"
)

$ErrorActionPreference = "Stop"

# Run from repo root regardless of where the script was invoked
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSCommandPath)
Set-Location $repoRoot

function Log     ($msg) { Write-Host "→ $msg" -ForegroundColor White }
function Ok      ($msg) { Write-Host "✓ $msg" -ForegroundColor Green }
function Warn    ($msg) { Write-Host "! $msg" -ForegroundColor Yellow }
function ErrMsg  ($msg) { Write-Host "✗ $msg" -ForegroundColor Red }

function Detect-Current {
    if ($IsWindows -or ($env:OS -like "*Windows*")) { return "win" }
    if ($IsMacOS) { return "mac" }
    return "linux"
}

function Ensure-Icons {
    if ((Test-Path "assets/icons/icon-256.png") -and (Test-Path "assets/icons/icon.ico")) {
        return
    }
    Log "generating icons from assets/icon.svg"
    cargo run -p cyber-buddy --example gen_icons --quiet
    Ok "icons ready: assets/icons/"
}

function Build-Win {
    Log "building Windows release (cyber-buddy)"
    cargo build --release -p cyber-buddy
    Ok "binary:  target\release\cyber-buddy.exe"
}

function Build-Sim {
    Log "building ESP32 native simulator (buddy-esp)"
    cargo build -p buddy-esp
    Ok "binary:  target\debug\buddy-esp.exe"
    Write-Host "  Run: cargo run -p buddy-esp"
}

function Build-Mac-Note {
    Warn "cross-compiling from Windows to macOS is not supported"
    Write-Host "  Build the macOS target on a Mac, then sign/notarize there."
}

function Clean-All {
    Log "cargo clean"
    cargo clean
    if (Test-Path "assets/icons") {
        Log "removing assets/icons/"
        Remove-Item -Recurse -Force "assets/icons"
    }
    Ok "cleaned"
}

function Print-Help {
    # Print the leading comment block (from the top to the first non-comment
    # line), stripping the leading "# ".
    foreach ($line in (Get-Content $PSCommandPath)) {
        if ($line -notmatch '^#') { break }
        $line -replace '^# ?', ''
    }
}

switch ($Target.ToLower()) {
    { $_ -in @("help", "--help", "-h") } {
        Print-Help
        exit 0
    }
    "clean" {
        Clean-All
        exit 0
    }
    { $_ -in @("sim", "esp-sim") } {
        Build-Sim
        exit 0
    }
    "icons" {
        Log "regenerating icons"
        if (Test-Path "assets/icons") {
            Get-ChildItem "assets/icons" -Include *.png, *.ico -File |
                Remove-Item -Force
        }
        cargo run -p cyber-buddy --example gen_icons
        Ok "done"
        exit 0
    }
}

# All build targets need icons in place
Ensure-Icons

if ($Target -eq "current") {
    $Target = Detect-Current
    Log "current platform detected: $Target"
}

switch ($Target.ToLower()) {
    { $_ -in @("win", "windows") } { Build-Win }
    { $_ -in @("mac", "macos", "darwin") } { Build-Mac-Note; exit 1 }
    "linux" {
        Warn "cross-compiling from Windows to Linux is not handled by this script"
        Write-Host "  Build the Linux target on a Linux machine, or use WSL."
        exit 1
    }
    "all" {
        Build-Win
        Write-Host ""
        Warn "Mac / Linux builds skipped (not supported from Windows)"
    }
    default {
        ErrMsg "unknown target: $Target"
        Write-Host ""
        Print-Help
        exit 1
    }
}

Write-Host ""
Ok "all done"
