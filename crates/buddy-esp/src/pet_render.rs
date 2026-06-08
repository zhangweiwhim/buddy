//! Pet rendering — uses shared sprites from buddy_core::sprites.

use buddy_core::{Mood, PetStyle};
pub use buddy_core::sprites::{pick_frame, AnimFrame};

// ── ESP-IDF hardware renderer ───────────────────────────────────
#[cfg(target_os = "espidf")]
use embedded_graphics::{
    mono_font::{ascii::FONT_6X10, MonoTextStyle},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::Text,
};

#[cfg(target_os = "espidf")]
fn rgb_to_565(r: u8, g: u8, b: u8) -> Rgb565 {
    Rgb565::new(r >> 3, g >> 2, b >> 3)
}

#[cfg(target_os = "espidf")]
pub fn draw<D>(display: &mut D, style: &PetStyle, mood: &Mood, frame: u32)
where
    D: DrawTarget<Color = Rgb565>,
{
    use buddy_core::sprites;

    let bg = Rgb565::new(1, 1, 3);
    let _ = display.clear(bg);

    let primary = mood.primary_rgb();
    let accent = mood.accent_rgb();
    let anim = sprites::pick_frame(frame);
    let sprite = sprites::sprite_for(style, anim);
    let px: u32 = 8;
    let screen_w: u32 = 240;
    let screen_h: u32 = 240;

    let bounce = if anim == sprites::AnimFrame::Idle && (frame / 30) % 2 == 0 { 0i32 } else { px as i32 };
    let ox = ((screen_w - sprites::W as u32 * px) / 2) as i32;
    let oy = 32 + bounce;

    for (row, line) in sprite.iter().enumerate() {
        for (col, &idx) in line.iter().enumerate() {
            if let Some((r, g, b)) = sprites::resolve_color(idx, primary, accent) {
                let x = ox + col as i32 * px as i32;
                let y = oy + row as i32 * px as i32;
                let _ = Rectangle::new(Point::new(x, y), Size::new(px, px))
                    .into_styled(PrimitiveStyle::with_fill(rgb_to_565(r, g, b)))
                    .draw(display);
            }
        }
    }

    // Ground tiles
    let ground_y = oy + sprites::H as i32 * px as i32;
    let tile_w = px * 2;
    let tiles = screen_w / tile_w;
    let (pr, pg, pb) = primary;
    let dark = rgb_to_565(pr / 3, pg / 3, pb / 3);
    let mid = rgb_to_565(pr / 2, pg / 2, pb / 2);
    for i in 0..tiles {
        let x = (i * tile_w) as i32;
        let _ = Rectangle::new(Point::new(x, ground_y), Size::new(tile_w, px))
            .into_styled(PrimitiveStyle::with_fill(dark))
            .draw(display);
        let _ = Rectangle::new(Point::new(x + 1, ground_y + 1), Size::new(tile_w - 2, px - 2))
            .into_styled(PrimitiveStyle::with_fill(mid))
            .draw(display);
    }

    // Status bar
    let pr565 = rgb_to_565(pr, pg, pb);
    let dim = rgb_to_565(60, 70, 60);
    let status = format!("{} // {}", mood.short_label(), style.display());
    let _ = Text::new(&status, Point::new(4, 12), MonoTextStyle::new(&FONT_6X10, pr565)).draw(display);
    let _ = Rectangle::new(Point::new(0, 18), Size::new(screen_w, 1))
        .into_styled(PrimitiveStyle::with_fill(dim))
        .draw(display);

    // Bottom status
    let frame_text = format!("FRM:{:04}", frame % 10000);
    let dim_style = MonoTextStyle::new(&FONT_6X10, dim);
    let _ = Text::new(&frame_text, Point::new(4, (screen_h - 4) as i32), dim_style).draw(display);
    let _ = Text::new(
        "// CYBER BUDDY",
        Point::new((screen_w as i32) - 90, (screen_h - 4) as i32),
        dim_style,
    ).draw(display);
}

// ── Native simulator (ASCII art) ────────────────────────────────
#[cfg(not(target_os = "espidf"))]
pub fn draw_ascii(style: &PetStyle, mood: &Mood, frame: u32) {
    use buddy_core::sprites;

    let primary = mood.primary_rgb();
    let accent = mood.accent_rgb();
    let anim = sprites::pick_frame(frame);
    let sprite = sprites::sprite_for(style, anim);

    let anim_name = match anim {
        AnimFrame::Idle => "IDLE",
        AnimFrame::Walk => "WALK",
        AnimFrame::Blink => "BLINK",
    };
    println!(
        "  ┌──── {:?} // {} // {:?} ── FRM:{:04} ────┐",
        style, anim_name, mood, frame
    );
    for row in sprite.iter() {
        print!("  │");
        for &idx in row.iter() {
            let ch = match sprites::resolve_color(idx, primary, accent) {
                None => "  ",
                Some(_) => match idx {
                    1 => "██", 2 => "▓▓", 3 => "▒▒", 4 => "░░", 5 => "◆◆",
                    _ => "  ",
                },
            };
            print!("{}", ch);
        }
        println!("│");
    }
    print!("  ├");
    for _ in 0..sprites::W { print!("▄▄"); }
    println!("┤");
    println!(
        "  └──── #{:02x}{:02x}{:02x} / #{:02x}{:02x}{:02x} ──────────────────┘",
        primary.0, primary.1, primary.2, accent.0, accent.1, accent.2,
    );
}

#[cfg(not(target_os = "espidf"))]
#[allow(dead_code)]
pub fn draw<D>(_display: &mut D, _style: &PetStyle, _mood: &Mood, _frame: u32) {}
