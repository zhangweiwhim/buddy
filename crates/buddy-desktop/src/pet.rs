use crate::theme;
use buddy_core::festival::Festival;
pub use buddy_core::mood::Mood;
pub use buddy_core::style::PetStyle;
use eframe::egui::{
    self, Color32, FontId, Pos2, Rect, Response, Sense, Ui, Vec2,
};
use std::time::Instant;

#[allow(dead_code)]
pub trait MoodColors {
    fn primary(self) -> Color32;
    fn accent(self) -> Color32;
}

impl MoodColors for Mood {
    fn primary(self) -> Color32 {
        match self {
            Mood::Idle | Mood::Talking => theme::accent(),
            Mood::Happy => Color32::from_rgb(80, 255, 200),
            Mood::Sleepy => Color32::from_rgb(130, 100, 220),
            Mood::Thinking => theme::accent_tertiary(),
            Mood::Curious => Color32::from_rgb(120, 200, 255),
            Mood::Perched => Color32::from_rgb(160, 130, 240),
            Mood::Shy => Color32::from_rgb(255, 170, 210),
            Mood::Excited => Color32::from_rgb(255, 200, 120),
            Mood::Angry => Color32::from_rgb(255, 90, 90),
        }
    }

    fn accent(self) -> Color32 {
        match self {
            Mood::Sleepy | Mood::Perched => Color32::from_rgb(100, 80, 200),
            Mood::Happy => Color32::from_rgb(255, 130, 220),
            Mood::Shy => Color32::from_rgb(255, 110, 180),
            Mood::Excited => Color32::from_rgb(255, 90, 220),
            Mood::Angry => Color32::from_rgb(180, 30, 40),
            _ => theme::accent_secondary(),
        }
    }
}

pub trait PetStyleDisplay {
    fn display_emoji(self) -> &'static str;
}

impl PetStyleDisplay for PetStyle {
    fn display_emoji(self) -> &'static str {
        match self {
            PetStyle::Bean => "> Bean",
            PetStyle::Sprout => "> Sprout",
            PetStyle::Bloom => "> Bloom",
            PetStyle::Cobalt => "> Cobalt",
            PetStyle::Hopper => "> Hopper",
            PetStyle::Onyx => "> Onyx",
            PetStyle::Lumi => "> Lumi",
            PetStyle::Iris => "> Iris",
            PetStyle::Robot => "> Robot",
            PetStyle::Cat => "> Cat",
            PetStyle::Dog => "> Dog",
            PetStyle::Octopus => "> Octopus",
            PetStyle::Slime => "> Slime",
            PetStyle::Dino => "> Dino",
            PetStyle::Ghost => "> Ghost",
            PetStyle::Mushroom => "> Mushroom",
        }
    }
}

pub struct Pet {
    start: Instant,
    pub talking: bool,
    pub mood: Mood,
    pub name: String,
    pub style: PetStyle,
    fade: f32,
    pub festival: Option<Festival>,
    pub starving: bool,
    // ── ambient virtual-pet status (mirrored from TamaState each frame) so the
    // always-visible desktop pet conveys its state without opening chat ──
    pub alive: bool,
    pub sleeping: bool,
    pub sick: bool,
    pub poop_count: u8,
    pub needs_attention: bool,
    /// Pet hasn't hatched yet — render a wobbling egg instead of the sprite.
    pub is_egg: bool,
    /// Transient particle effects (cuddle hearts, feed crumbs, play notes).
    particles: Vec<Particle>,
    particle_seed: u32,
    /// Idle self-talk: a short status line shown in a speech bubble, with the
    /// elapsed-seconds timestamp it appeared at.
    quip: Option<String>,
    quip_born: f32,
    /// Elapsed-seconds timestamp of the last interaction reaction (squash-and-
    /// stretch hop). None = at rest.
    react_start: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ParticleKind {
    Heart,
    Crumb,
    Note,
    Confetti,
    Snow,
}

impl ParticleKind {
    /// Lifetime in seconds — crumbs fall fast, notes & festival bits linger.
    fn life(self) -> f32 {
        match self {
            ParticleKind::Heart => 1.5,
            ParticleKind::Crumb => 1.1,
            ParticleKind::Note => 1.6,
            ParticleKind::Confetti => 1.8,
            ParticleKind::Snow => 2.6,
        }
    }
}

/// Festival confetti palette, indexed by a particle's `tone`.
const CONFETTI_PALETTE: &[(u8, u8, u8)] = &[
    (255, 90, 110),
    (255, 200, 70),
    (90, 220, 140),
    (110, 180, 255),
    (220, 120, 255),
    (255, 140, 60),
];

#[derive(Clone, Copy)]
struct Particle {
    kind: ParticleKind,
    born: f32,
    x_frac: f32,
    /// Confetti colour index into CONFETTI_PALETTE; unused by other kinds.
    tone: u8,
}

impl Pet {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            talking: false,
            mood: Mood::Idle,
            name: String::new(),
            style: PetStyle::default(),
            fade: 1.0,
            festival: None,
            starving: false,
            alive: true,
            sleeping: false,
            sick: false,
            poop_count: 0,
            needs_attention: false,
            is_egg: false,
            particles: Vec::new(),
            particle_seed: 0x9E37_79B9,
            quip: None,
            quip_born: 0.0,
            react_start: None,
        }
    }

    /// Show a short self-talk line in a speech bubble for a few seconds.
    pub fn set_quip(&mut self, text: &str) {
        self.quip = Some(text.to_string());
        self.quip_born = self.elapsed();
    }

    /// True only when a normal living sprite (with a face + ambient status
    /// overlays) is on screen — i.e. hatched and alive. An un-hatched egg and a
    /// departed husk both return false. Single source of truth so face/overlay
    /// gates can't drift apart (an egg must never get the dead-pet offline X).
    fn live_sprite(&self) -> bool {
        self.alive && !self.is_egg
    }

    /// Trigger a brief springy squash-and-stretch hop — tactile feedback for an
    /// interaction (cuddle / feed / play).
    pub fn react(&mut self) {
        self.react_start = Some(self.elapsed());
    }

    fn spawn_particle(&mut self, kind: ParticleKind) {
        self.particle_seed = self.particle_seed.wrapping_mul(1664525).wrapping_add(1013904223);
        // Festival bits spread across the full width; action feedback stays
        // near the pet's centre.
        let (lo, span) = match kind {
            ParticleKind::Confetti | ParticleKind::Snow => (0.08, 0.84),
            _ => (0.28, 0.44),
        };
        let x_frac = lo + (self.particle_seed >> 24) as f32 / 255.0 * span;
        let tone = (self.particle_seed >> 8) as u8;
        // Bound the live set so a burst of actions can't grow it without limit.
        if self.particles.len() >= 40 {
            self.particles.remove(0);
        }
        self.particles.push(Particle {
            kind,
            born: self.elapsed(),
            x_frac,
            tone,
        });
    }

    /// Floating heart — cuddle / hatch feedback, visible even when chat is shut.
    pub fn spawn_heart(&mut self) {
        self.spawn_particle(ParticleKind::Heart);
    }

    /// Scattering crumbs — feedback for a successful feed.
    pub fn spawn_crumbs(&mut self) {
        for _ in 0..4 {
            self.spawn_particle(ParticleKind::Crumb);
        }
    }

    /// Rising music notes — feedback for play / mini-game.
    pub fn spawn_notes(&mut self) {
        for _ in 0..3 {
            self.spawn_particle(ParticleKind::Note);
        }
    }

    /// Celebratory heart fountain — used to mark a life-stage evolution.
    pub fn celebrate(&mut self) {
        for _ in 0..6 {
            self.spawn_heart();
        }
    }

    /// Emit a small burst of festival ambience: confetti for Birthday / CNY,
    /// snow for Christmas. Called periodically while a festival is active.
    pub fn spawn_festival(&mut self, festival: Festival) {
        match festival {
            Festival::Christmas => {
                for _ in 0..3 {
                    self.spawn_particle(ParticleKind::Snow);
                }
                self.spawn_particle(ParticleKind::Confetti);
            }
            Festival::Birthday | Festival::ChineseNewYear => {
                for _ in 0..4 {
                    self.spawn_particle(ParticleKind::Confetti);
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn poke(&mut self, _pos: Pos2) {}

    #[allow(dead_code)]
    pub fn trigger_fetch(&mut self) -> bool { false }

    #[allow(dead_code)]
    pub fn trigger_ink_splash(&mut self) {}

    fn elapsed(&self) -> f32 {
        self.start.elapsed().as_secs_f32()
    }

    fn display_name(&self) -> &str {
        if self.name.trim().is_empty() {
            "BUDDY-7700"
        } else {
            self.name.as_str()
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        size: Vec2,
        _pointer: Option<Pos2>,
        moving: bool,
    ) -> Response {
        use buddy_core::sprites;

        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let t = self.elapsed();
        let painter = ui.painter_at(rect);

        let fade_target: f32 = if moving { 0.55 } else { 1.0 };
        self.fade = self.fade * 0.85 + fade_target * 0.15;
        let fade = self.fade;
        // A departed pet renders as a dimmed husk; ambient status overlays
        // (z/!/poop) are suppressed and a faint offline marker is drawn instead.
        let body_fade = if self.alive { fade } else { fade * 0.4 };

        // Freeze the animation for a departed pet — a husk shouldn't hop/blink
        // under the offline marker. Frame 4 is a static (non-blink) Idle pose.
        // Reduce `t` modulo the 6s/120-frame cycle BEFORE scaling: `(t*20) as
        // u32` loses f32 integer precision after ~9.7 days of continuous uptime,
        // which would stutter/freeze the blink/walk cadence.
        let frame_num = if self.alive {
            (t.rem_euclid(6.0) * 20.0) as u32
        } else {
            4
        };
        let anim = sprites::pick_frame(frame_num);
        let sprite = sprites::sprite_for(&self.style, anim);

        let (mut pr, mut pg, mut pb) = self.mood.primary_rgb();
        let (mut ar, mut ag, mut ab) = self.mood.accent_rgb();
        if self.starving {
            let gray_p = ((pr as u16 + pg as u16 + pb as u16) / 3) as u8;
            pr = gray_p; pg = gray_p; pb = gray_p;
            let gray_a = ((ar as u16 + ag as u16 + ab as u16) / 3) as u8;
            ar = gray_a; ag = gray_a; ab = gray_a;
        }
        let primary_rgb = (pr, pg, pb);
        let accent_rgb = (ar, ag, ab);

        let sprite_w = sprites::W as f32;
        let sprite_h = sprites::H as f32;

        let available = rect.width().min(rect.height());
        let px = (available / sprite_w).floor().max(1.0);
        let total_w = px * sprite_w;
        let total_h = px * sprite_h;

        let ox = rect.min.x + (rect.width() - total_w) / 2.0;
        let bounce = if !self.alive {
            0.0 // a departed pet doesn't hop
        } else if anim == sprites::AnimFrame::Idle && ((t.rem_euclid(1.0) * 2.0) as u32) % 2 == 0 {
            0.0
        } else {
            px
        };
        let oy = rect.min.y + (rect.height() - total_h) / 2.0 - bounce;

        // Interaction reaction: a damped springy squash-and-stretch hop. At
        // rest sx = sy = 1 and hop = 0, so normal rendering is unchanged.
        let (sx, sy, hop) = reaction_transform(self.react_start.map(|s| t - s), px);

        // Draw the pet — a wobbling egg before it has hatched, otherwise the
        // animated sprite blocks (squash/stretch pivots on the feet & centre).
        if self.is_egg {
            draw_egg(&painter, ox, oy, total_w, px, t, primary_rgb, accent_rgb, body_fade);
        } else {
            let pivot_x = ox + 7.5 * px;
            let feet_y = oy + total_h;
            for (row, line) in sprite.iter().enumerate() {
                for (col, &idx) in line.iter().enumerate() {
                    if let Some((r, g, b)) = sprites::resolve_color(idx, primary_rgb, accent_rgb) {
                        let color = Color32::from_rgba_unmultiplied(
                            r, g, b, (255.0 * body_fade) as u8,
                        );
                        let block = Rect::from_min_size(
                            Pos2::new(
                                pivot_x + (col as f32 - 7.5) * px * sx,
                                feet_y - (sprite_h - row as f32) * px * sy - hop,
                            ),
                            Vec2::new(px * sx, px * sy),
                        );
                        painter.rect_filled(block, 0.0, color);
                    }
                }
            }
        }

        // Starving halo
        if self.starving {
            let cx = ox + total_w / 2.0;
            let cy = oy - px * 1.5;
            let radius = total_w * 0.22;
            let halo_alpha = (140.0 * fade) as u8;
            let halo_color = Color32::from_rgba_unmultiplied(180, 180, 180, halo_alpha);
            painter.circle_stroke(
                Pos2::new(cx, cy),
                radius,
                egui::Stroke::new(px * 0.6, halo_color),
            );
        }

        // Ground tiles (retro 8-bit brick floor). Add back `bounce` so the floor
        // (and the poop anchored to it) stays planted at the pet's rest feet line
        // while the sprite hops above it — the z's/sick-cross are already rect-
        // anchored for the same reason; floor + poop were the remaining hoppers.
        let ground_y = oy + bounce + total_h;
        if ground_y < rect.max.y {
            let tile_w = px * 2.0;
            let tiles = (rect.width() / tile_w).ceil() as i32;
            let dark = Color32::from_rgba_unmultiplied(
                pr / 3, pg / 3, pb / 3, (200.0 * body_fade) as u8,
            );
            let mid = Color32::from_rgba_unmultiplied(
                pr / 2, pg / 2, pb / 2, (180.0 * body_fade) as u8,
            );
            for i in 0..tiles {
                let x = rect.min.x + i as f32 * tile_w;
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x, ground_y), Vec2::new(tile_w, px)),
                    0.0, dark,
                );
                painter.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(x + 1.0, ground_y + 1.0),
                        Vec2::new(tile_w - 2.0, px - 2.0),
                    ),
                    0.0, mid,
                );
            }
        }

        // Ambient virtual-pet status overlays drawn on the sprite itself, so
        // the desktop pet conveys its state even when the chat panel is shut.
        let head_x = ox + total_w * 0.5;
        // The painter is clipped to `rect`, and the sprite fills it with no top
        // headroom — so head-area badges are anchored *inside* the rect's top.
        let bubble_top = rect.min.y + px * 0.2;
        if self.live_sprite() {
            if self.poop_count > 0 {
                draw_poop(&painter, ox, total_w, ground_y, px, self.poop_count, fade);
            }
            if self.sleeping {
                // rect-relative anchor so the rising z's stay inside the clip
                // rect regardless of the idle bounce.
                draw_sleep_zs(&painter, ox + total_w * 0.72, rect.min.y + px * 3.2, px, t, fade);
            }
            if self.sick {
                draw_sick_cross(&painter, ox + total_w * 0.18, rect.min.y + px * 2.2, px, t, fade);
            }
            if self.needs_attention {
                draw_attention(&painter, head_x, bubble_top, px, t, fade);
            }
        } else if !self.alive {
            // Only a *departed* pet gets the offline cross. An un-hatched egg is
            // alive-but-not-hatched and must NOT be crossed out — a brand-new
            // user's first sight would otherwise be a dead-looking egg.
            draw_offline_marker(&painter, ox, oy, total_w, total_h, px, fade);
        }

        // Transient particles — hearts rise (cuddle), notes rise & sway (play),
        // crumbs fall (feed). All fade out over their lifetime.
        if !self.particles.is_empty() {
            for p in &self.particles {
                let life = p.kind.life();
                let age = t - p.born;
                if age < 0.0 || age >= life {
                    continue;
                }
                let prog = age / life;
                let alpha = ((1.0 - prog) * 230.0 * fade) as u8;
                if alpha < 6 {
                    continue;
                }
                let cx = ox + total_w * p.x_frac;
                match p.kind {
                    ParticleKind::Heart => {
                        let cy = oy + total_h * 0.45 - prog * px * 6.0;
                        draw_heart(&painter, cx, cy, px, alpha);
                    }
                    ParticleKind::Note => {
                        let sway = (prog * std::f32::consts::TAU).sin() * px * 0.8;
                        let cy = oy + total_h * 0.42 - prog * px * 6.5;
                        draw_note(&painter, cx + sway, cy, px, alpha);
                    }
                    ParticleKind::Crumb => {
                        // Quadratic fall, as if dropping from the mouth.
                        let cy = oy + total_h * 0.40 + prog * prog * px * 7.0;
                        draw_crumb(&painter, cx, cy, px, alpha);
                    }
                    ParticleKind::Confetti => {
                        // Falls from the top with a sideways flutter.
                        let sway = (prog * std::f32::consts::TAU * 2.0).sin() * px * 0.9;
                        let cy = rect.min.y + px * 0.3 + prog * px * 13.0;
                        draw_confetti(&painter, cx + sway, cy, px, alpha, p.tone);
                    }
                    ParticleKind::Snow => {
                        let sway = (prog * std::f32::consts::TAU).sin() * px * 0.7;
                        let cy = rect.min.y + px * 0.2 + prog * px * 14.0;
                        draw_snow(&painter, cx + sway, cy, px, alpha);
                    }
                }
            }
            self.particles.retain(|p| t - p.born < p.kind.life());
        }

        // Mood expression: twinkling sparkles when cheerful, an anime-style
        // anger mark when upset (hungry / unhappy). Suppressed for eggs and
        // departed pets.
        if self.live_sprite() {
            match self.mood {
                Mood::Happy => {
                    draw_sparkles(&painter, ox, oy, total_w, total_h, px, t, fade, 2, 0.8, 150.0)
                }
                Mood::Excited => {
                    draw_sparkles(&painter, ox, oy, total_w, total_h, px, t, fade, 5, 1.8, 235.0)
                }
                Mood::Angry => draw_anger(
                    &painter,
                    ox + total_w * 0.78,
                    (oy + px).max(rect.min.y + px * 1.4),
                    px,
                    t,
                    fade,
                ),
                // Don't draw the hover '?' over the care '!' alert (identical
                // anchor) — the urgent attention badge takes priority.
                Mood::Curious if !self.needs_attention => {
                    draw_curious(&painter, head_x, bubble_top, px, t, fade)
                }
                _ => {}
            }
        }

        // Idle self-talk speech bubble, pinned to the top of the pet, fading
        // in and out over its lifetime.
        const QLIFE: f32 = 4.5;
        if let Some(text) = &self.quip {
            let age = t - self.quip_born;
            if age < QLIFE {
                let a_in = (age / 0.3).clamp(0.0, 1.0);
                let a_out = ((QLIFE - age) / 0.8).clamp(0.0, 1.0);
                let vis = a_in.min(a_out) * fade;
                let pad = px * 0.5;
                let max_w = (rect.width() - pad * 2.0).max(px * 4.0);
                // Theme-aware colors so the toast stays legible on both the dark
                // and light UIs (accent + deep-bg both flip with the theme).
                let with_a = |c: Color32, a: f32| {
                    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * vis) as u8)
                };
                let accent = theme::accent();
                let color = with_a(accent, 255.0);
                let mut fsize = (px * 0.95).clamp(9.0, 13.0);
                let mut galley =
                    painter.layout_no_wrap(text.clone(), FontId::monospace(fsize), color);
                // Shrink to fit so a long quip / achievement toast isn't clipped
                // by the pet rect at small window sizes.
                if galley.size().x > max_w {
                    fsize = (fsize * max_w / galley.size().x).max(6.5);
                    galley = painter.layout_no_wrap(text.clone(), FontId::monospace(fsize), color);
                }
                let tsz = galley.size();
                let bw = tsz.x + pad * 2.0;
                let bh = tsz.y + pad * 1.2;
                let bx = (ox + total_w * 0.5 - bw * 0.5)
                    .clamp(rect.min.x, (rect.max.x - bw).max(rect.min.x));
                let by = rect.min.y + px * 0.15;
                let bubble = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, bh));
                painter.rect_filled(bubble, px * 0.4, with_a(theme::bg_deeper(), 222.0));
                painter.rect_stroke(
                    bubble,
                    px * 0.4,
                    egui::Stroke::new((px * 0.14).max(1.0), with_a(accent, 210.0)),
                );
                painter.galley(Pos2::new(bx + pad, by + pad * 0.6), galley, Color32::WHITE);
            }
        }
        if self.quip.is_some() && t - self.quip_born >= QLIFE {
            self.quip = None;
        }

        // Mood + name label
        let label = format!(
            "// {} :: {}",
            self.mood.short_label().to_uppercase(),
            self.display_name().to_uppercase(),
        );
        let label_color = Color32::from_rgba_unmultiplied(pr, pg, pb, (180.0 * fade) as u8);
        painter.text(
            Pos2::new(rect.min.x + 4.0, rect.max.y - 12.0),
            egui::Align2::LEFT_BOTTOM,
            &label,
            FontId::monospace(9.0),
            label_color,
        );

        response
    }
}

// ───────────────────────── ambient status overlays ─────────────────────────
// All drawn in the pixel-block scale (`px`) so they read as part of the sprite,
// and faded by the global `fade` so they dim while the window is being dragged.

/// Drifting "z z z" rising from a sleeping pet's head.
fn draw_sleep_zs(painter: &egui::Painter, base_x: f32, base_y: f32, px: f32, t: f32, fade: f32) {
    for i in 0..3 {
        let phase = (t * 0.6 + i as f32 * 0.34).fract();
        let zx = base_x + phase * px * 2.2 + i as f32 * px * 0.5;
        // Bounded rise so the (already-faded) top of the drift stays within the
        // clip rect — there's no headroom above the sprite.
        let zy = base_y - phase * px * 2.4 - i as f32 * px * 0.3;
        let alpha = ((1.0 - phase) * 210.0 * fade) as u8;
        if alpha == 0 {
            continue;
        }
        let size = px * (1.3 + i as f32 * 0.45);
        painter.text(
            Pos2::new(zx, zy),
            egui::Align2::CENTER_CENTER,
            "z",
            FontId::monospace(size),
            Color32::from_rgba_unmultiplied(170, 200, 255, alpha),
        );
    }
}

/// Blinking "!" alert bubble at the top of the pet when it needs care.
/// `top_y` is the y of the bubble's top edge (kept inside the clip rect).
fn draw_attention(painter: &egui::Painter, head_x: f32, top_y: f32, px: f32, t: f32, fade: f32) {
    // ~1.4 Hz blink so it reads as urgent without strobing.
    if ((t * 2.8) as u32) % 2 != 0 {
        return;
    }
    let bw = px * 2.2;
    let bh = px * 2.8;
    let bubble = Rect::from_min_size(Pos2::new(head_x - bw / 2.0, top_y), Vec2::new(bw, bh));
    let bg = Color32::from_rgba_unmultiplied(30, 18, 10, (220.0 * fade) as u8);
    let edge = Color32::from_rgba_unmultiplied(255, 210, 70, (235.0 * fade) as u8);
    painter.rect_filled(bubble, px * 0.5, bg);
    painter.rect_stroke(bubble, px * 0.5, egui::Stroke::new((px * 0.18).max(1.0), edge));
    painter.text(
        bubble.center(),
        egui::Align2::CENTER_CENTER,
        "!",
        FontId::monospace(px * 1.9),
        Color32::from_rgba_unmultiplied(255, 230, 90, (255.0 * fade) as u8),
    );
}

/// Pulsing green medical cross marking that the pet is sick.
fn draw_sick_cross(painter: &egui::Painter, cx: f32, cy: f32, px: f32, t: f32, fade: f32) {
    let pulse = 0.65 + 0.35 * (t * 4.0).sin().abs();
    let alpha = (pulse * 235.0 * fade) as u8;
    let arm = px * 1.4; // half-length of each arm
    let thick = px * 0.55;
    let green = Color32::from_rgba_unmultiplied(120, 230, 140, alpha);
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(thick, arm * 2.0)),
        px * 0.15,
        green,
    );
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(arm * 2.0, thick)),
        px * 0.15,
        green,
    );
}

/// Small pixel-art poop mounds resting on the ground line, one per poop unit
/// (capped at 4 so a neglected pen doesn't flood the sprite).
fn draw_poop(painter: &egui::Painter, ox: f32, total_w: f32, ground_y: f32, px: f32, count: u8, fade: f32) {
    let n = count.min(4);
    if n == 0 {
        return;
    }
    let pp = px * 0.7; // poop "pixel" size
    let body = Color32::from_rgba_unmultiplied(110, 72, 40, (235.0 * fade) as u8);
    let base = Color32::from_rgba_unmultiplied(70, 44, 24, (235.0 * fade) as u8);
    let shine = Color32::from_rgba_unmultiplied(160, 120, 80, (200.0 * fade) as u8);
    for i in 0..n {
        let frac = (i as f32 + 0.5) / n as f32;
        let cx = ox + total_w * (0.12 + 0.76 * frac);
        let top = ground_y - pp * 2.0; // base bottom aligns to the ground line
        for c in -1..=1 {
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(cx + c as f32 * pp - pp / 2.0, top + pp),
                    Vec2::splat(pp),
                ),
                0.0,
                base,
            );
        }
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(cx - pp / 2.0, top), Vec2::splat(pp)),
            0.0,
            body,
        );
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(cx - pp / 2.0 + pp * 0.2, top + pp * 0.1),
                Vec2::splat(pp * 0.35),
            ),
            0.0,
            shine,
        );
    }
}

/// Procedural pixel-art egg for the pre-hatch stage. Drawn in the same 16-wide
/// block grid as the sprites, with a gentle wobble and an occasional
/// about-to-hatch shake, speckled and outlined to match the cyberpunk palette.
fn draw_egg(
    painter: &egui::Painter,
    ox: f32,
    oy: f32,
    total_w: f32,
    px: f32,
    t: f32,
    primary: (u8, u8, u8),
    accent: (u8, u8, u8),
    fade: f32,
) {
    // Filled half-width per row (cells on each side of the centre seam at 7.5),
    // top → bottom: narrow crown widening into a bulbous base.
    const HALF: [i32; 16] = [0, 2, 3, 4, 4, 5, 5, 6, 6, 6, 6, 5, 5, 4, 3, 0];
    let filled = |r: i32, c: i32| -> bool {
        if !(0..16).contains(&r) {
            return false;
        }
        let h = HALF[r as usize];
        h > 0 && c >= 8 - h && c <= 7 + h
    };

    // Idle sway, plus a brief shake every ~4s as if the chick is stirring.
    let cycle = (t * 0.25).fract(); // 0..1 over 4s
    let shake = if cycle > 0.9 {
        ((t * 30.0).sin()) * px * 0.35
    } else {
        0.0
    };
    let dx = (t * 2.0).sin() * px * 0.18 + shake;
    // The egg is 16 tall like the grid; nudge it down so it rests on the floor.
    let base_x = ox + (total_w - 16.0 * px) / 2.0 + dx;
    let base_y = oy + px;

    let speckles = [(6, 6), (9, 5), (8, 10), (11, 8), (5, 9)];
    let highlights = [(3, 5), (4, 5), (3, 6)];

    for r in 0..16i32 {
        if HALF[r as usize] == 0 {
            continue;
        }
        let h = HALF[r as usize];
        for c in (8 - h)..=(7 + h) {
            let edge = !filled(r - 1, c)
                || !filled(r + 1, c)
                || !filled(r, c - 1)
                || !filled(r, c + 1);
            let idx: u8 = if edge {
                3
            } else if highlights.contains(&(r, c)) {
                4
            } else if speckles.contains(&(r, c)) {
                2
            } else {
                1
            };
            if let Some((cr, cg, cb)) = buddy_core::sprites::resolve_color(idx, primary, accent) {
                let color = Color32::from_rgba_unmultiplied(cr, cg, cb, (255.0 * fade) as u8);
                let block = Rect::from_min_size(
                    Pos2::new(base_x + c as f32 * px, base_y + r as f32 * px),
                    Vec2::splat(px),
                );
                painter.rect_filled(block, 0.0, color);
            }
        }
    }
}

/// A small pixel heart centred at (cx, cy).
fn draw_heart(painter: &egui::Painter, cx: f32, cy: f32, px: f32, alpha: u8) {
    const HEART: [[u8; 5]; 4] = [
        [0, 1, 0, 1, 0],
        [1, 1, 1, 1, 1],
        [0, 1, 1, 1, 0],
        [0, 0, 1, 0, 0],
    ];
    let hp = (px * 0.5).max(1.0);
    let color = Color32::from_rgba_unmultiplied(255, 95, 150, alpha);
    for (r, row) in HEART.iter().enumerate() {
        for (c, &on) in row.iter().enumerate() {
            if on == 0 {
                continue;
            }
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(cx + (c as f32 - 2.0) * hp, cy + r as f32 * hp),
                    Vec2::splat(hp),
                ),
                0.0,
                color,
            );
        }
    }
}

/// A small music note (round head + stem + flag) centred on its head.
fn draw_note(painter: &egui::Painter, cx: f32, cy: f32, px: f32, alpha: u8) {
    let color = Color32::from_rgba_unmultiplied(150, 220, 255, alpha);
    let w = (px * 0.3).max(1.0);
    painter.circle_filled(Pos2::new(cx, cy), px * 0.55, color);
    let stem_top = Pos2::new(cx + px * 0.5, cy - px * 2.0);
    painter.line_segment([Pos2::new(cx + px * 0.5, cy), stem_top], egui::Stroke::new(w, color));
    painter.line_segment(
        [stem_top, Pos2::new(cx + px * 1.1, cy - px * 1.3)],
        egui::Stroke::new(w, color),
    );
}

/// A couple of falling food crumbs.
fn draw_crumb(painter: &egui::Painter, cx: f32, cy: f32, px: f32, alpha: u8) {
    let cp = (px * 0.4).max(1.0);
    let crumb = Color32::from_rgba_unmultiplied(225, 185, 95, alpha);
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(cx, cy), Vec2::splat(cp)),
        0.0,
        crumb,
    );
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(cx - cp * 1.4, cy + cp * 0.8), Vec2::splat(cp * 0.7)),
        0.0,
        crumb,
    );
}

/// A falling confetti fleck in a palette colour chosen by `tone`.
fn draw_confetti(painter: &egui::Painter, cx: f32, cy: f32, px: f32, alpha: u8, tone: u8) {
    let (r, g, b) = CONFETTI_PALETTE[tone as usize % CONFETTI_PALETTE.len()];
    let s = (px * 0.5).max(2.0);
    // A slightly taller-than-wide fleck reads as a fluttering ribbon.
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(cx, cy), Vec2::new(s, s * 1.4)),
        0.0,
        Color32::from_rgba_unmultiplied(r, g, b, alpha),
    );
}

/// A drifting snowflake.
fn draw_snow(painter: &egui::Painter, cx: f32, cy: f32, px: f32, alpha: u8) {
    painter.circle_filled(
        Pos2::new(cx, cy),
        (px * 0.28).max(1.5),
        Color32::from_rgba_unmultiplied(235, 245, 255, alpha),
    );
}

/// Twinkling four-point sparkles orbiting the pet's silhouette — cheerful
/// mood decoration. `bright` is the peak alpha, `speed` the twinkle/orbit rate.
fn draw_sparkles(
    painter: &egui::Painter,
    ox: f32,
    oy: f32,
    total_w: f32,
    total_h: f32,
    px: f32,
    t: f32,
    fade: f32,
    count: u32,
    speed: f32,
    bright: f32,
) {
    use std::f32::consts::TAU;
    let cx0 = ox + total_w * 0.5;
    let cy0 = oy + total_h * 0.40;
    let rx = total_w * 0.5;
    let ry = total_h * 0.42;
    for i in 0..count {
        let twinkle = 0.5 + 0.5 * (t * speed * 2.3 + i as f32 * 1.7).sin();
        let alpha = (twinkle * bright * fade) as u8;
        if alpha < 8 {
            continue;
        }
        let ang = i as f32 * (TAU / count as f32) + t * speed * 0.3;
        let cx = cx0 + ang.cos() * rx;
        let cy = cy0 + ang.sin() * ry;
        let arm = px * (0.45 + 0.45 * twinkle);
        let thin = (px * 0.26).max(1.0);
        let col = Color32::from_rgba_unmultiplied(255, 245, 180, alpha);
        painter.rect_filled(
            Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(thin, arm * 2.0)),
            0.0,
            col,
        );
        painter.rect_filled(
            Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(arm * 2.0, thin)),
            0.0,
            col,
        );
        painter.rect_filled(
            Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(thin * 1.5)),
            0.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
        );
    }
}

/// Steady cyan "?" thought bubble that gently bobs at the top of the pet —
/// shown while the cursor hovers the pet (Curious mood). `top_y` is the y of
/// the bubble's top edge (kept inside the clip rect).
fn draw_curious(painter: &egui::Painter, head_x: f32, top_y: f32, px: f32, t: f32, fade: f32) {
    let bob = (t * 3.0).sin() * px * 0.2 + px * 0.2;
    let bw = px * 2.2;
    let bh = px * 2.8;
    let bubble = Rect::from_min_size(
        Pos2::new(head_x - bw / 2.0, top_y + bob),
        Vec2::new(bw, bh),
    );
    let bg = Color32::from_rgba_unmultiplied(10, 22, 30, (210.0 * fade) as u8);
    let edge = Color32::from_rgba_unmultiplied(120, 230, 255, (230.0 * fade) as u8);
    painter.rect_filled(bubble, px * 0.5, bg);
    painter.rect_stroke(bubble, px * 0.5, egui::Stroke::new((px * 0.18).max(1.0), edge));
    painter.text(
        bubble.center(),
        egui::Align2::CENTER_CENTER,
        "?",
        FontId::monospace(px * 1.7),
        Color32::from_rgba_unmultiplied(170, 240, 255, (255.0 * fade) as u8),
    );
}

/// Pulsing red "vein-pop" anger starburst near the head — shown when the pet
/// is in an Angry mood (hungry / unhappy).
fn draw_anger(painter: &egui::Painter, cx: f32, cy: f32, px: f32, t: f32, fade: f32) {
    let pulse = 0.6 + 0.4 * (t * 5.0).sin().abs();
    let alpha = (pulse * 240.0 * fade) as u8;
    let red = Color32::from_rgba_unmultiplied(255, 70, 70, alpha);
    let w = (px * 0.32).max(1.5);
    let r = px * 1.3;
    for deg in [25.0_f32, 90.0, 150.0, 215.0, 320.0] {
        let rad = deg.to_radians();
        painter.line_segment(
            [Pos2::new(cx, cy), Pos2::new(cx + rad.cos() * r, cy + rad.sin() * r)],
            egui::Stroke::new(w, red),
        );
    }
}

/// Faint diagonal cross over a departed pet — an "offline" marker.
fn draw_offline_marker(painter: &egui::Painter, ox: f32, oy: f32, total_w: f32, total_h: f32, px: f32, fade: f32) {
    let gray = Color32::from_rgba_unmultiplied(150, 150, 160, (110.0 * fade) as u8);
    let w = (px * 0.45).max(1.5);
    let pad = px * 1.5;
    let tl = Pos2::new(ox + pad, oy + pad);
    let br = Pos2::new(ox + total_w - pad, oy + total_h - pad);
    let tr = Pos2::new(ox + total_w - pad, oy + pad);
    let bl = Pos2::new(ox + pad, oy + total_h - pad);
    painter.line_segment([tl, br], egui::Stroke::new(w, gray));
    painter.line_segment([tr, bl], egui::Stroke::new(w, gray));
}

/// Springy squash-and-stretch transform for the interaction reaction.
/// `age` is elapsed seconds since the reaction started (None / out of the
/// [0, 0.5) window ⇒ at rest). Returns `(scale_x, scale_y, hop_pixels)`.
/// Volume is preserved (`scale_x + scale_y == 2`), so a tall stretch is thin
/// and a squash is wide.
fn reaction_transform(age: Option<f32>, px: f32) -> (f32, f32, f32) {
    match age {
        Some(a) if (0.0..0.5).contains(&a) => {
            let p = a / 0.5;
            let env = 1.0 - p;
            let s = (p * std::f32::consts::PI * 2.5).sin() * env * 0.18;
            (1.0 - s, 1.0 + s, env * px * 1.2)
        }
        _ => (1.0, 1.0, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::reaction_transform;

    #[test]
    fn reaction_rest_is_identity() {
        assert_eq!(reaction_transform(None, 10.0), (1.0, 1.0, 0.0));
        assert_eq!(reaction_transform(Some(0.6), 10.0), (1.0, 1.0, 0.0)); // expired
        assert_eq!(reaction_transform(Some(-0.1), 10.0), (1.0, 1.0, 0.0)); // not started
    }

    #[test]
    fn reaction_active_preserves_volume_and_bounds() {
        for i in 0..50 {
            let a = i as f32 / 100.0; // 0.0 .. 0.49
            let (sx, sy, hop) = reaction_transform(Some(a), 10.0);
            assert!((0.5..1.5).contains(&sx), "sx out of range: {sx}");
            assert!((0.5..1.5).contains(&sy), "sy out of range: {sy}");
            assert!((sx + sy - 2.0).abs() < 1e-5, "volume not preserved: {sx}+{sy}");
            assert!((0.0..=12.0).contains(&hop), "hop out of range: {hop}");
        }
    }
}
