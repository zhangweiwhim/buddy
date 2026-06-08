//! Cyber Buddy for ESP32 — retro 8-bit pixel art pet on small displays.
//!
//! Target hardware:
//!   - ESP32-S3 + ST7789 240×240 TFT (SPI)
//!   - ESP32-C3 + SSD1306 128×64 OLED (I2C)
//!   - Any ESP32 with SPI display via mipidsi
//!
//! Build:
//!   cargo +esp build -p buddy-esp --target xtensa-esp32s3-espidf --release
//!   cargo build -p buddy-esp --target riscv32imc-esp-espidf --release
//!   cargo run -p buddy-esp            # native simulator with ASCII art

mod pet_render;

#[cfg(target_os = "espidf")]
mod hw;

#[allow(unused_imports)]
use buddy_core::{Mood, PetStyle};

#[allow(dead_code)]
struct AppState {
    mood: Mood,
    mood_idx: usize,
    style: PetStyle,
    frame: u32,
    idle_timer: u32,
}

#[allow(dead_code)]
impl AppState {
    fn new() -> Self {
        Self {
            mood: Mood::Idle,
            mood_idx: 0,
            style: PetStyle::Robot,
            frame: 0,
            idle_timer: 0,
        }
    }

    fn tick(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.idle_timer += 1;

        // Auto mood cycle after ~8 seconds idle (160 frames at 20fps)
        if self.idle_timer > 160 {
            self.idle_timer = 0;
            self.next_mood();
        }
    }

    fn next_style(&mut self) {
        // Derive the button cycle from the shared style list so adding a new
        // PetStyle never requires editing this — otherwise the on-device cycle
        // would silently skip the new pet (it compiles fine without the arm).
        let all = PetStyle::all();
        let idx = all.iter().position(|&s| s == self.style).unwrap_or(0);
        self.style = all[(idx + 1) % all.len()];
        self.idle_timer = 0;
    }

    fn next_mood(&mut self) {
        // Cycle the canonical shared mood set so ESP stays in lockstep with the
        // desktop mood picker — no separate list to drift out of sync.
        let moods = Mood::all_user_selectable();
        self.mood_idx = (self.mood_idx + 1) % moods.len();
        self.mood = moods[self.mood_idx];
    }
}

// ── ESP-IDF entry point ─────────────────────────────────────────
#[cfg(target_os = "espidf")]
fn main() {
    esp_idf_svc::sys::link_patches();

    println!("// CYBER BUDDY :: ESP32 BOOT");
    println!("// retro 8-bit pixel art engine");

    let mut state = AppState::new();
    let (mut display, buttons) = hw::init();

    loop {
        if buttons.is_pressed() {
            state.next_style();
            std::thread::sleep(std::time::Duration::from_millis(200));
        }

        pet_render::draw(&mut display, &state.style, &state.mood, state.frame);
        state.tick();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

// ── Native simulator ────────────────────────────────────────────
#[cfg(not(target_os = "espidf"))]
fn main() {
    println!("╔══════════════════════════════════════════════════╗");
    println!("║  CYBER BUDDY :: ESP32 PIXEL ART SIMULATOR       ║");
    println!("║  retro 8-bit 16×16 sprites @ 8px/block          ║");
    println!("╚══════════════════════════════════════════════════╝");
    println!();

    let mut state = AppState::new();

    // Show each style in idle pose
    for &style in PetStyle::all() {
        state.style = style;
        state.frame = 0;
        pet_render::draw_ascii(&state.style, &state.mood, state.frame);
        println!();
    }

    // Show animation frames for robot
    println!("── Animation cycle (Robot) ──────────────────────────");
    state.style = PetStyle::Robot;
    state.mood = Mood::Happy;
    let key_frames = [0u32, 2, 10, 42, 50, 82, 90];
    for &f in &key_frames {
        state.frame = f;
        let anim = pet_render::pick_frame(f);
        let name = match anim {
            pet_render::AnimFrame::Idle => "IDLE",
            pet_render::AnimFrame::Walk => "WALK",
            pet_render::AnimFrame::Blink => "BLINK",
        };
        println!("  frame {:>3} → {}", f, name);
    }

    println!();
    println!("── Mood color palette ──────────────────────────────");
    for &mood in Mood::all_user_selectable() {
        let (r, g, b) = mood.primary_rgb();
        let (ar, ag, ab) = mood.accent_rgb();
        println!(
            "  {:>10} │ primary #{:02x}{:02x}{:02x} │ accent #{:02x}{:02x}{:02x}",
            mood.short_label(), r, g, b, ar, ag, ab,
        );
    }

    // Show one full render with different mood
    println!();
    println!("── Mood variants ──────────────────────────────────");
    state.style = PetStyle::Cat;
    for &mood in &[Mood::Happy, Mood::Angry, Mood::Sleepy] {
        state.mood = mood;
        state.frame = 5;
        pet_render::draw_ascii(&state.style, &state.mood, state.frame);
        println!();
    }

    println!("// BUILD FOR REAL HARDWARE:");
    println!("//   cargo +esp build -p buddy-esp --target xtensa-esp32s3-espidf");
    println!("//   espflash flash target/xtensa-esp32s3-espidf/release/buddy-esp");
    println!("// LINK TERMINATED");
}
