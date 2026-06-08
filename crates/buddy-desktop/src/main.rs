#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(any(feature = "tray", feature = "hotkey"))]
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, FontId, Pos2, RichText, Stroke, ViewportBuilder, ViewportCommand};

mod chat;
mod config;
mod festival;
#[cfg(feature = "hotkey")]
mod hotkey;
mod i18n;
mod llm;
mod peek;
mod pet;
mod secure;
mod sounds;
#[cfg(feature = "autostart")]
mod startup;
mod store;
mod tamagotchi;
mod theme;
#[cfg(feature = "tray")]
mod tray;
mod tts;
mod wander;

use pet::Mood;

const GAP: f32 = 6.0;
const SNAP_THRESHOLD: f32 = 40.0;
const PET_SIZE_MIN: f32 = 130.0;
const PET_SIZE_MAX: f32 = 320.0;
const TAMA_EXTRA_H: f32 = 100.0;
const EDGE_PAD: f32 = 4.0;

/// Reject obviously-bogus stored positions (negative, NaN, or wildly outside
/// any reasonable virtual-screen extent). The first-frame visibility check
/// in `BuddyApp::update` handles the more subtle "stored on a now-missing
/// monitor" case.
fn sanitize_initial_pos(p: Option<(f32, f32)>) -> (f32, f32) {
    const DEFAULT: (f32, f32) = (400.0, 300.0);
    let Some((x, y)) = p else { return DEFAULT };
    if !x.is_finite() || !y.is_finite() {
        return DEFAULT;
    }
    if !(-200.0..=10_000.0).contains(&x) || !(-200.0..=6_000.0).contains(&y) {
        return DEFAULT;
    }
    (x, y)
}

fn main() -> Result<(), eframe::Error> {
    let mut initial_config = config::Config::load();

    // Minimal CLI: --kiosk, --fps <N>
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--kiosk" => initial_config.kiosk = true,
            "--fps" => {
                // Only consume the next token if it's actually a number, so a
                // following flag (e.g. `--fps --kiosk`) isn't silently swallowed.
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<u32>().ok()) {
                    initial_config.target_fps = v;
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    let initial_pos = sanitize_initial_pos(initial_config.window_pos);
    let initial_pet_size = initial_config
        .pet_size
        .clamp(PET_SIZE_MIN, PET_SIZE_MAX);

    let viewport = if initial_config.kiosk {
        ViewportBuilder::default()
            .with_title("Cyber Buddy")
            .with_fullscreen(true)
            .with_decorations(false)
    } else {
        ViewportBuilder::default()
            .with_title("Cyber Buddy")
            .with_inner_size([initial_pet_size + EDGE_PAD * 2.0, initial_pet_size])
            .with_min_inner_size([PET_SIZE_MIN + EDGE_PAD * 2.0, PET_SIZE_MIN])
            .with_transparent(true)
            .with_decorations(false)
            .with_always_on_top()
            .with_resizable(false)
            .with_position([initial_pos.0, initial_pos.1])
    };

    let options = eframe::NativeOptions {
        viewport,
        centered: false,
        ..Default::default()
    };

    eframe::run_native(
        "Cyber Buddy",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            theme::apply_mode(&cc.egui_ctx, initial_config.theme_mode);
            Ok(Box::new(BuddyApp::new(&cc.egui_ctx, initial_config)))
        }),
    )
}

struct BuddyApp {
    config: config::Config,
    llm: llm::LlmClient,

    pet: pet::Pet,
    chat: chat::Chat,
    chat_open: bool,
    resized_to: Option<(u32, u32)>,
    animated_pet: f32,

    last_interaction: Instant,

    // edge-snap state
    last_outer_pos: Option<Pos2>,
    pos_stable_since: Option<Instant>,
    snap_pending: bool,

    // window-position persistence
    last_saved_pos: Option<Pos2>,
    pos_save_dirty: bool,
    first_frame_checked: bool,
    pos_reset_at: Option<Instant>,
    prev_outer_pos: Option<Pos2>,

    // tray
    #[cfg(feature = "tray")]
    tray: Option<tray::Tray>,
    #[cfg(feature = "tray")]
    tray_rx: Option<mpsc::Receiver<tray::TrayCommand>>,
    visible: bool,

    // global hotkey
    #[cfg(feature = "hotkey")]
    hotkey: Option<hotkey::Hotkey>,
    #[cfg(feature = "hotkey")]
    hotkey_rx: Option<mpsc::Receiver<hotkey::HotkeyCommand>>,
    #[cfg(feature = "hotkey")]
    last_known_hotkey: String,

    // chat persistence
    store: Option<store::Store>,

    // sound + wander + tts + peek
    sounds: Option<sounds::Sounds>,
    wanderer: wander::Wanderer,
    peeker: peek::Peeker,
    tts: tts::Tts,
    #[cfg(feature = "tray")]
    last_tooltip: Option<String>,

    current_lang: i18n::Lang,
    strings: &'static i18n::Strings,
    tama: tamagotchi::Tamagotchi,
    /// Last observed life stage — used to detect evolutions and celebrate them.
    last_stage: tamagotchi::LifeStage,
    /// Idle self-talk scheduling.
    next_quip_at: Instant,
    quip_idx: usize,
    /// Remaining "double-click = chat" first-touch hints for a freshly hatched
    /// pet; zeroed once the user opens chat so established users aren't nagged.
    interact_hints_left: u8,
    /// Achievements unlocked while the window was hidden, queued so the toast +
    /// chime still play the next time the pet is on screen (tray / peek users).
    pending_achievements: Vec<&'static str>,
    /// Next time to emit a puff of festival ambience (confetti / snow).
    next_festive_at: Instant,
}

impl BuddyApp {
    #[allow(unused_variables)]
    fn new(ctx: &egui::Context, mut config: config::Config) -> Self {
        let strings = i18n::strings(config.lang);
        let llm = llm::LlmClient::new(config.llm.clone());

        // Kiosk mode never pumps the tray / hotkey channels (gated out of the
        // frame loop), so don't spawn those listener threads at all — otherwise
        // their unbounded mpsc queues grow on every event and a stray hotkey
        // press leaks for the process lifetime.
        #[cfg(feature = "tray")]
        let (tray, tray_rx) = if config.kiosk {
            (None, None)
        } else {
            match tray::spawn(ctx.clone(), strings) {
                Some((t, rx)) => (Some(t), Some(rx)),
                None => (None, None),
            }
        };

        #[cfg(feature = "hotkey")]
        let (hk, hk_rx) = if config.kiosk {
            (None, None)
        } else {
            match hotkey::spawn(ctx.clone(), &config.hotkey) {
                Some((h, rx)) => (Some(h), Some(rx)),
                None => (None, None),
            }
        };

        #[cfg(feature = "autostart")]
        {
            let os_autostart = startup::is_enabled();
            if config.autostart != os_autostart {
                startup::set_enabled(config.autostart);
            }
        }

        let mut pet = pet::Pet::new();
        pet.name = config.pet.name.clone();
        pet.style = config.pet_style;

        let store = store::Store::open().ok();
        let mut chat = chat::Chat::new(strings);
        if let Some(s) = store.as_ref() {
            chat.bootstrap(s, strings, &mut config);
        }

        Self {
            current_lang: config.lang,
            strings,
            llm,
            pet,
            chat,
            chat_open: false,
            resized_to: None,
            animated_pet: config.pet_size.clamp(PET_SIZE_MIN, PET_SIZE_MAX),
            last_interaction: Instant::now(),
            last_outer_pos: None,
            pos_stable_since: None,
            snap_pending: false,
            last_saved_pos: config.window_pos.map(|(x, y)| Pos2::new(x, y)),
            pos_save_dirty: false,
            first_frame_checked: false,
            pos_reset_at: None,
            prev_outer_pos: None,
            #[cfg(feature = "tray")]
            tray,
            #[cfg(feature = "tray")]
            tray_rx,
            visible: true,
            #[cfg(feature = "hotkey")]
            last_known_hotkey: config.hotkey.clone(),
            #[cfg(feature = "hotkey")]
            hotkey: hk,
            #[cfg(feature = "hotkey")]
            hotkey_rx: hk_rx,
            store,
            sounds: sounds::Sounds::new(config.enable_sound),
            wanderer: {
                let mut w = wander::Wanderer::new();
                w.set_enabled(config.enable_wander);
                w
            },
            peeker: {
                let mut p = peek::Peeker::new();
                p.set_enabled(config.enable_peek);
                p
            },
            tts: tts::Tts::new(config.enable_tts),
            #[cfg(feature = "tray")]
            last_tooltip: None,
            last_stage: config.tama.stage,
            next_quip_at: Instant::now() + Duration::from_secs(20),
            quip_idx: 0,
            interact_hints_left: 3,
            pending_achievements: Vec::new(),
            next_festive_at: Instant::now() + Duration::from_secs(2),
            tama: tamagotchi::Tamagotchi::new(config.tama.clone()),
            config,
        }
    }

    #[cfg(feature = "hotkey")]
    fn pump_hotkeys(&mut self, ctx: &egui::Context) {
        let mut cmds: Vec<hotkey::HotkeyCommand> = Vec::new();
        if let Some(rx) = &self.hotkey_rx {
            while let Ok(c) = rx.try_recv() {
                cmds.push(c);
            }
        }
        for cmd in cmds {
            match cmd {
                hotkey::HotkeyCommand::ToggleVisibility => {
                    self.visible = !self.visible;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(self.visible));
                    if self.visible {
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                    }
                }
            }
        }
    }

    fn detect_mood(&self, hover: bool, perched: bool) -> Mood {
        // A dead pet always reads Sleepy. The death overlay is drawn separately
        // and nothing — not even a manual override — should repaint over it.
        if !self.tama.state.alive {
            return Mood::Sleepy;
        }

        // An explicit mood_override is a deliberate user lock ("force a specific
        // Mood regardless of context"), so it wins over the soft auto-states
        // (scheduled sleep / sickness) below — otherwise e.g. "always angry" is
        // silently swallowed at night. Active conversation still speaks over it.
        if let Some(forced) = self.config.mood_override {
            if self.chat_open && self.pet.talking {
                return Mood::Talking;
            }
            return forced;
        }

        // Auto-derived virtual-pet states — only when the user hasn't locked a
        // mood above.
        if self.tama.state.sleeping {
            return Mood::Sleepy;
        }
        if self.tama.state.sick {
            return Mood::Shy;
        }
        if self.chat_open {
            if self.pet.talking {
                return Mood::Talking;
            }
            return Mood::Thinking;
        }
        if hover {
            return Mood::Curious;
        }
        if perched {
            return Mood::Perched;
        }

        // Use virtual-pet stats to influence mood
        if self.tama.state.hunger < 20 || self.tama.state.happiness < 20 {
            return Mood::Angry;
        }
        if self.tama.state.happiness > 70 {
            return Mood::Happy;
        }

        let idle = self.last_interaction.elapsed().as_secs();
        if idle < 8 {
            Mood::Happy
        } else if idle > 180 {
            Mood::Sleepy
        } else {
            Mood::Idle
        }
    }

    /// True if the window is pressed up against a monitor edge.
    fn is_perched(&self, ctx: &egui::Context) -> bool {
        let info = ctx.input(|i| (i.viewport().outer_rect, i.viewport().monitor_size));
        let (Some(rect), Some(mon)) = info else { return false };
        const EDGE_THRESHOLD: f32 = 4.0;
        rect.left() <= EDGE_THRESHOLD
            || rect.top() <= EDGE_THRESHOLD
            || (mon.x - rect.right()) <= EDGE_THRESHOLD
            || (mon.y - rect.bottom()) <= EDGE_THRESHOLD
    }

    #[cfg(feature = "tray")]
    fn pump_tray(&mut self, ctx: &egui::Context) {
        let mut cmds: Vec<tray::TrayCommand> = Vec::new();
        if let Some(rx) = &self.tray_rx {
            while let Ok(c) = rx.try_recv() {
                cmds.push(c);
            }
        }
        for cmd in cmds {
            match cmd {
                tray::TrayCommand::ToggleVisibility => {
                    self.visible = !self.visible;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(self.visible));
                    if self.visible {
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                    }
                }
                tray::TrayCommand::OpenSettings => {
                    if !self.visible {
                        self.visible = true;
                        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    }
                    self.chat_open = true;
                    self.chat.mode = chat::Mode::Settings;
                    // Force the open-state resize like the other chat-open paths
                    // (double-click / close) so the window grows even if the
                    // open/closed targets ever coincide.
                    self.resized_to = None;
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                tray::TrayCommand::Quit => {
                    self.persist_position_immediately();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    /// Track outer-window position, trigger snap when stable, and queue a
    /// debounced disk save whenever the user finishes moving the window.
    fn track_position(&mut self, ctx: &egui::Context) {
        // Settle period after a forced reposition — see pos_reset_at.
        if let Some(t) = self.pos_reset_at {
            if t.elapsed() < Duration::from_millis(500) {
                return;
            }
            self.pos_reset_at = None;
        }

        let info = ctx.input(|i| (i.viewport().outer_rect, i.viewport().monitor_size));
        let (Some(rect), monitor) = info else { return };

        // While the wanderer or peeker is driving the window, its position is
        // transient — don't snap it, and NEVER persist a roam/off-screen-peek
        // coordinate as the user's home. The on-exit persist already has this
        // guard; the live debounced save below was missing it, so during the
        // multi-second Resting / Peeked plateau (where the mover returns None and
        // stops re-clearing pos_save_dirty) this path would capture the roam spot
        // / off-screen slot. Cede control fully to the movers; track_position
        // resumes once they're idle again.
        if self.wanderer.is_active() || self.peeker.is_peeked() {
            return;
        }

        let pos = rect.min;
        let moved = match self.last_outer_pos {
            Some(prev) => (prev - pos).length() > 0.5,
            None => false,
        };

        if moved || self.last_outer_pos.is_none() {
            self.last_outer_pos = Some(pos);
            self.pos_stable_since = Some(Instant::now());
            self.pos_save_dirty = true;
            return;
        }

        // Position is stable. After a short delay:
        //  (a) maybe snap to current monitor's edges
        //  (b) persist position to config
        let Some(t0) = self.pos_stable_since else { return };
        if t0.elapsed() <= Duration::from_millis(280) {
            return;
        }

        if let Some(mon) = monitor {
            self.maybe_snap_edges(ctx, rect, mon);
        }

        // Persist if changed enough since last save.
        if self.pos_save_dirty
            && self
                .last_saved_pos
                .map_or(true, |last| (last - pos).length() > 0.5)
        {
            self.config.window_pos = Some((pos.x, pos.y));
            let _ = self.config.save();
            self.last_saved_pos = Some(pos);
            self.pos_save_dirty = false;
        }
    }

    fn maybe_snap_edges(&mut self, ctx: &egui::Context, rect: egui::Rect, mon: egui::Vec2) {
        if !self.config.enable_snap {
            return;
        }
        if !self.snap_pending {
            return;
        }

        let pos = rect.min;
        let left_gap = pos.x;
        let top_gap = pos.y;
        let right_gap = mon.x - (pos.x + rect.width());
        let bottom_gap = mon.y - (pos.y + rect.height());
        let inside_current_monitor = left_gap >= 0.0
            && top_gap >= 0.0
            && right_gap >= 0.0
            && bottom_gap >= 0.0;
        if !inside_current_monitor {
            self.snap_pending = false;
            return;
        }

        let mut new_pos = pos;
        let mut hit = false;
        if left_gap < SNAP_THRESHOLD {
            new_pos.x = pos.x - left_gap;
            hit = true;
        }
        if top_gap < SNAP_THRESHOLD {
            new_pos.y = pos.y - top_gap;
            hit = true;
        }
        if right_gap < SNAP_THRESHOLD {
            new_pos.x = pos.x + right_gap;
            hit = true;
        }
        if bottom_gap < SNAP_THRESHOLD {
            new_pos.y = pos.y + bottom_gap;
            hit = true;
        }
        if hit {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(new_pos));
        }
        self.snap_pending = false;
    }

    /// On the first frame (and not again), verify that the window is at
    /// least partially within the current monitor's bounds. If not — almost
    /// certainly because `window_pos` points at a now-missing monitor —
    /// recenter to a known-safe position so the user can see the pet.
    fn ensure_window_visible(&mut self, ctx: &egui::Context) {
        if self.first_frame_checked {
            return;
        }
        let info = ctx.input(|i| (i.viewport().outer_rect, i.viewport().monitor_size));
        let (Some(rect), Some(mon)) = info else { return };
        // Got real geometry → don't re-check after this frame.
        self.first_frame_checked = true;

        // egui exposes the current monitor's SIZE but not its offset in the
        // virtual desktop, so we cannot compute true overlap on a multi-monitor
        // layout. The old check assumed the monitor sat at [0,0] and so wrongly
        // judged a window legitimately parked on a *secondary* display (whose
        // virtual coords start at e.g. x=1920) as off-screen, yanking it to the
        // primary. Instead, only recenter when the position is implausible for
        // ANY reasonable monitor placement — far outside a generous span around
        // the origin (covers ~3 monitors in each direction). A window on the
        // primary (origin) or a typical 2nd/3rd display stays put.
        let plausible_x = rect.min.x > -mon.x && rect.min.x < mon.x * 3.0;
        let plausible_y = rect.min.y > -mon.y && rect.min.y < mon.y * 3.0;
        if plausible_x && plausible_y {
            return;
        }

        let safe = Pos2::new(200.0, 200.0);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(safe));
        self.config.window_pos = Some((safe.x, safe.y));
        let _ = self.config.save();
        self.last_outer_pos = Some(safe);
        self.last_saved_pos = Some(safe);
        self.pos_save_dirty = false;
        // OuterPosition is async — give the OS a moment before re-sampling
        // outer_rect, otherwise track_position will see the stale position
        // and overwrite our save.
        self.pos_reset_at = Some(Instant::now());
    }

    fn tick_wander(&mut self, ctx: &egui::Context) {
        // Don't wander while chat is open or the window is hidden. Snap the pet
        // home (not stranded at a roam spot) so the chat panel anchors at the
        // user's chosen position rather than a random corner.
        if self.chat_open || !self.visible {
            if let Some(home) = self.wanderer.cancel_to_home() {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(home));
                self.last_outer_pos = Some(home);
                self.pos_stable_since = Some(Instant::now());
                self.pos_save_dirty = false;
                // OuterPosition is async — give it a settle window so the next
                // track_position doesn't sample the stale (pre-restore) position
                // and re-dirty the roam coordinate as the saved home.
                self.pos_reset_at = Some(Instant::now());
            }
            return;
        }
        let info = ctx.input(|i| (i.viewport().outer_rect, i.viewport().monitor_size));
        let (Some(rect), monitor) = info else { return };
        let idle = self.last_interaction.elapsed();
        let current = rect.min;
        let win_size = rect.size();
        if let Some(new_pos) = self.wanderer.tick(current, win_size, monitor, idle) {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(new_pos));
            // Bypass position-save tracking: wandering shouldn't be
            // persisted to disk as the pet's "home" position.
            self.last_outer_pos = Some(new_pos);
            self.pos_stable_since = Some(Instant::now());
            self.pos_save_dirty = false;
            // Settle window (OuterPosition is async) so the disable-restore move
            // — after which is_active() goes false and track_position resumes —
            // isn't undone by sampling the stale position.
            self.pos_reset_at = Some(Instant::now());
        }
    }

    fn tick_peek(&mut self, ctx: &egui::Context, pointer: Option<Pos2>) {
        // Peek is mutually exclusive with wandering: don't half-hide while
        // the pet is roaming.
        if self.wanderer.is_active() {
            self.peeker.mark_activity();
            return;
        }
        if !self.visible {
            // Window hidden (e.g. global-hotkey toggle): reset the idle timer but
            // do NOT clear a Peeked state — that would lose the anchor and strand
            // the window at the off-screen peek slot on re-show. Leaving the
            // state intact lets it restore on re-show (hover, or tick()'s
            // !enabled branch if peek was disabled while hidden).
            self.peeker.touch_idle();
            return;
        }
        let info = ctx.input(|i| (i.viewport().outer_rect, i.viewport().monitor_size));
        let (Some(rect), monitor) = info else { return };
        // Pointer is window-local; presence means cursor is hovering the
        // currently-visible part of our window.
        let pointer_inside = pointer.is_some();
        if let Some(target) = self.peeker.tick(
            rect.min,
            rect.size(),
            monitor,
            pointer_inside,
            self.chat_open,
        ) {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(target));
            // Same as wander: peek-driven moves shouldn't be persisted
            // as the user-chosen position.
            self.last_outer_pos = Some(target);
            self.pos_stable_since = Some(Instant::now());
            self.pos_save_dirty = false;
            // Settle window so the un-peek restore (after which is_peeked() goes
            // false) isn't undone by track_position sampling the stale position.
            self.pos_reset_at = Some(Instant::now());
        }
    }

    fn persist_position_immediately(&mut self) {
        self.config.tama = self.tama.state.clone();
        // Persist the user's chosen "home", never a transient wander/peek
        // coordinate (those set `last_outer_pos` with `pos_save_dirty = false`).
        // If the pet is mid-roam or peeked when we exit/quit/close, fall back to
        // the last committed home so the next launch doesn't reopen at the
        // wander target or the off-screen peek slot (which sanitize_initial_pos
        // would then reject and reset to the default).
        let transient = self.wanderer.is_active() || self.peeker.is_peeked();
        let home = if transient {
            self.last_saved_pos
        } else {
            self.last_outer_pos
        };
        if let Some(pos) = home {
            self.config.window_pos = Some((pos.x, pos.y));
            self.last_saved_pos = Some(pos);
        }
        let _ = self.config.save();
        self.pos_save_dirty = false;
    }
}

impl eframe::App for BuddyApp {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        if self.config.kiosk {
            [0.05, 0.02, 0.08, 1.0]
        } else {
            [0.0, 0.0, 0.0, 0.0]
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.persist_position_immediately();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(self.config.frame_interval_ms()));

        if self.config.lang != self.current_lang {
            self.current_lang = self.config.lang;
            self.strings = i18n::strings(self.current_lang);
        }

        // Keep pet's display name + style in sync with the config (mutated
        // from Settings).
        if self.pet.name != self.config.pet.name {
            self.pet.name = self.config.pet.name.clone();
        }
        if self.pet.style != self.config.pet_style {
            self.pet.style = self.config.pet_style;
        }

        // Holiday overlay (Christmas / CNY / birthday). Recomputed each
        // frame is cheap and keeps the overlay accurate across midnight.
        self.pet.festival = festival::today(
            Some(self.config.pet.birthday.as_str()),
            self.config.festival_overlay,
        );

        // Detect "window is moving right now" by sampling outer position
        // each frame. Independent of last_outer_pos (which is used by
        // edge-snap / position-save tracking).
        let current_outer = ctx.input(|i| i.viewport().outer_rect).map(|r| r.min);
        let moving = match (current_outer, self.prev_outer_pos) {
            (Some(cur), Some(prev)) => (cur - prev).length() > 0.5,
            _ => false,
        };
        self.prev_outer_pos = current_outer;

        // Keep runtime toggles in sync with config (Settings can flip them
        // mid-session).
        self.wanderer.set_enabled(self.config.enable_wander);
        self.peeker.set_enabled(self.config.enable_peek);
        if let Some(s) = self.sounds.as_mut() {
            s.enabled = self.config.enable_sound;
        }
        if self.tts.enabled != self.config.enable_tts {
            self.tts.enabled = self.config.enable_tts;
            if !self.tts.enabled {
                self.tts.stop();
            }
        }

        #[cfg(feature = "hotkey")]
        if self.config.hotkey != self.last_known_hotkey {
            if let Some(hk) = self.hotkey.as_mut() {
                if !hk.rebind(&self.config.hotkey) {
                    let fallback = hotkey::default_binding();
                    self.config.hotkey = fallback.clone();
                    let _ = hk.rebind(&fallback);
                }
            }
            self.last_known_hotkey = self.config.hotkey.clone();
        }

        #[cfg(feature = "tray")]
        {
            let desired_tooltip = match self.chat.active_session_title() {
                Some(t) => format!("Cyber Buddy // {}", t),
                None => "Cyber Buddy".to_string(),
            };
            if self.last_tooltip.as_deref() != Some(desired_tooltip.as_str()) {
                if let Some(tray) = self.tray.as_ref() {
                    tray.set_tooltip(&desired_tooltip);
                }
                self.last_tooltip = Some(desired_tooltip);
            }
        }

        if !self.config.kiosk {
            #[cfg(feature = "tray")]
            self.pump_tray(ctx);
            #[cfg(feature = "hotkey")]
            self.pump_hotkeys(ctx);
            self.ensure_window_visible(ctx);
            self.track_position(ctx);
            self.tick_wander(ctx);
        }
        if !self.config.kiosk {
            let pointer_for_peek = ctx.input(|i| i.pointer.hover_pos());
            self.tick_peek(ctx, pointer_for_peek);
        }

        // Clamp to the same range as the size slider / drag handle. config.toml
        // could carry a finite-but-out-of-range chat_size that sanitize_floats
        // deliberately leaves to the use-site; an unclamped value here drives an
        // absurd InnerSize (off-screen, or too narrow to render).
        let (chat_w, chat_h) = self.config.chat_size;
        let chat_w = chat_w.clamp(280.0, 600.0);
        let chat_h = chat_h.clamp(320.0, 800.0);
        let goal_pet = self
            .config
            .pet_size
            .clamp(PET_SIZE_MIN, PET_SIZE_MAX);

        // Smoothly animate toward the target pet size.
        let diff = goal_pet - self.animated_pet;
        if diff.abs() < 1.0 {
            self.animated_pet = goal_pet;
        } else {
            self.animated_pet += diff * 0.25;
            ctx.request_repaint();
        }
        let anim_pet = self.animated_pet.round();

        let pad2 = EDGE_PAD * 2.0;
        let target = if self.chat_open {
            let tama_h = anim_pet + TAMA_EXTRA_H;
            (
                (anim_pet + GAP + chat_w + pad2).round() as u32,
                chat_h.max(tama_h).round() as u32,
            )
        } else {
            ((anim_pet + pad2).round() as u32, anim_pet.round() as u32)
        };
        // Never resize in kiosk: the window is fullscreen, so an InnerSize
        // command would shrink it to pet-size and fight with_fullscreen. The
        // pet size is derived from the actual inner width below instead.
        if !self.config.kiosk && self.resized_to != Some(target) {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(
                target.0 as f32,
                target.1 as f32,
            )));
            self.resized_to = Some(target);
        }

        // Derive actual pet size from current window width so content
        // always fits, even while the async window resize is in flight.
        // Fallback when inner_rect is briefly unavailable (first frame / mid
        // async resize) must match the CURRENT layout — using the closed-chat
        // width while chat is open drove pet_size negative → PET_SIZE_MIN, a
        // one-frame shrink/pop when opening chat.
        let fallback_w = if self.chat_open {
            anim_pet + GAP + chat_w + pad2
        } else {
            anim_pet + pad2
        };
        let inner_w = ctx.input(|i| {
            i.viewport().inner_rect.map(|r| r.width()).unwrap_or(fallback_w)
        });
        let pet_size = if self.chat_open {
            (inner_w - pad2 - GAP - chat_w).clamp(PET_SIZE_MIN, PET_SIZE_MAX)
        } else {
            (inner_w - pad2).clamp(PET_SIZE_MIN, PET_SIZE_MAX)
        };

        let mut hover_pet = false;
        let pointer = ctx.input(|i| i.pointer.hover_pos());

        // Tick tamagotchi
        self.tama.tick();
        let ts = &self.tama.state;
        self.pet.starving = ts.alive && ts.hunger == 0;
        self.pet.alive = ts.alive;
        // A locked mood owns the pet's presentation: the passive sleep "z z z"
        // only shows when nothing overrides it (or the override is itself
        // Sleepy), so a forced waking mood isn't contradicted by a sleeping
        // animation. Actionable cues (sick cross, attention !, poop) still
        // surface below so the pet can be cared for.
        self.pet.sleeping = ts.alive
            && ts.sleeping
            && self.config.mood_override.map_or(true, |m| m == Mood::Sleepy);
        self.pet.sick = ts.alive && ts.sick;
        self.pet.poop_count = if ts.alive { ts.poop_count } else { 0 };
        self.pet.needs_attention = ts.alive && ts.attention_call && !ts.sleeping;
        self.pet.is_egg = ts.alive && ts.stage == tamagotchi::LifeStage::Egg;

        // Celebrate a life-stage evolution with a heart fountain + chime — only
        // on a real FORWARD step. The Egg→Baby hatch and the Senior→Baby
        // rebirth (a backward jump) are both excluded by the rank check; only
        // growth (incl. offline growth caught on launch) celebrates.
        let stage_now = self.tama.state.stage;
        if self.tama.state.alive
            && stage_now.rank() > self.last_stage.rank()
            && self.last_stage != tamagotchi::LifeStage::Egg
        {
            self.pet.celebrate();
            if let Some(s) = &self.sounds {
                s.play(sounds::Sfx::Mood);
            }
        }
        self.last_stage = stage_now;

        // Achievements: unlock any newly-earned milestones and toast the most
        // recent via the pet's speech bubble. Run BEFORE the idle quip so the
        // toast isn't clobbered (and the idle block self-skips, since
        // next_quip_at is pushed out below). The unlock is always recorded, but
        // the toast + chime only fire when visible — otherwise a hidden window
        // would play a chime into the void and lose the announcement.
        // Queue unlocks rather than toasting inline, so a milestone earned while
        // the window is hidden (tray / peeked) is still announced the next time
        // the pet is on screen instead of being silently swallowed.
        self.pending_achievements
            .extend(self.tama.check_achievements());
        if self.visible && !self.pending_achievements.is_empty() {
            let ids = std::mem::take(&mut self.pending_achievements);
            let id = *ids.last().unwrap();
            let name = i18n::achievement_label(self.strings, id);
            // If several unlocked at once (e.g. legacy-save backfill or a batch
            // earned while hidden), note the count so the rest aren't swallowed.
            let extra = if ids.len() > 1 {
                format!(" (+{})", ids.len() - 1)
            } else {
                String::new()
            };
            self.pet.set_quip(&format!(
                "// {} :: {}{}",
                self.strings.achievement_unlocked, name, extra
            ));
            if let Some(s) = &self.sounds {
                s.play(sounds::Sfx::Mood);
            }
            self.next_quip_at = Instant::now() + Duration::from_secs(10);
        }

        // Idle self-talk: occasionally murmur a short status line when calm and
        // visible. Skipped while interacting, hovering, asleep, an egg, or in
        // need of care.
        // Opening chat by ANY route (double-click, tray, hotkey) means the user
        // found it — stop the first-touch interact hint.
        if self.chat_open {
            self.interact_hints_left = 0;
        }
        if Instant::now() >= self.next_quip_at {
            // Shared "on-screen, idle, awake, alive, chat closed" precondition.
            // Every quip branch builds on it so they can't drift apart — a
            // missing !chat_open on one branch is exactly how the hatch hint once
            // leaked over an open Settings panel.
            let quiet = self.visible
                && !self.chat_open
                && !moving
                && self.tama.state.alive
                && !self.tama.state.sleeping;
            if quiet && self.tama.state.stage == tamagotchi::LifeStage::Egg {
                // First-touch: a brand-new pet is a silent wobbling egg — tell the
                // user to tap it. (Intentionally still hints while they hover the
                // egg — that's the moment they're about to act.)
                self.pet.set_quip(self.strings.hint_hatch);
                self.next_quip_at = Instant::now() + Duration::from_secs(7);
            } else if quiet
                && self.tama.state.stage == tamagotchi::LifeStage::Baby
                && self.interact_hints_left > 0
                // Only a genuinely new caretaker (zero lifetime activity, which
                // persists across rebirths) gets the interact hint — an
                // established user's freshly-rebirthed Baby is never re-nagged.
                && self.tama.state.lifetime_cuddles == 0
                && self.tama.state.lifetime_feeds == 0
                && self.tama.state.lifetime_plays == 0
                // A pet calling for care, or one the user is hovering, isn't an
                // idle moment — don't burn a hint there.
                && !self.tama.state.attention_call
                && self.pet.mood != Mood::Curious
                && self.last_interaction.elapsed() >= Duration::from_secs(5)
            {
                // Freshly hatched and chat not yet discovered — point the way a
                // few times (zeroed once chat is opened, above).
                self.pet.set_quip(self.strings.hint_interact);
                self.interact_hints_left -= 1;
                self.next_quip_at = Instant::now() + Duration::from_secs(18);
            } else {
                let calm = quiet
                    && self.tama.state.stage != tamagotchi::LifeStage::Egg
                    && !self.tama.state.attention_call
                    && self.pet.mood != Mood::Curious
                    && self.last_interaction.elapsed() >= Duration::from_secs(6);
                if calm {
                    // On a holiday the murmur becomes a festive greeting.
                    if let Some(fest) = self.pet.festival {
                        self.pet.set_quip(festive_greeting(self.strings, fest));
                    } else {
                        let quips = self.strings.idle_quips;
                        if !quips.is_empty() {
                            self.pet.set_quip(quips[self.quip_idx % quips.len()]);
                            self.quip_idx = self.quip_idx.wrapping_add(1);
                        }
                    }
                    let extra = (self.quip_idx as u64).wrapping_mul(7) % 16;
                    self.next_quip_at = Instant::now() + Duration::from_secs(30 + extra);
                } else {
                    // Not a good moment — check back shortly.
                    self.next_quip_at = Instant::now() + Duration::from_secs(8);
                }
            }
        }

        // Festival ambience: periodically rain confetti / snow while a holiday
        // is active (gated by the festival_overlay config via pet.festival). A
        // departed pet doesn't celebrate — consistent with quips going silent.
        if let Some(fest) = self.pet.festival {
            if self.visible && self.tama.state.alive && Instant::now() >= self.next_festive_at {
                self.pet.spawn_festival(fest);
                self.next_festive_at = Instant::now() + Duration::from_millis(1500);
            }
        }

        if self.tama.needs_save() {
            self.config.tama = self.tama.state.clone();
            let _ = self.config.save();
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::symmetric(EDGE_PAD, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    // Left column: pet + tama overlay + action buttons
                    ui.vertical(|ui| {
                        let pet_resp =
                            self.pet.show(ui, egui::vec2(pet_size, pet_size), pointer, moving);
                        hover_pet = pet_resp.hovered();

                        if pet_resp.dragged() && !self.config.kiosk {
                            // No window drag in kiosk — the window is fullscreen,
                            // and snap_pending would never clear (the snap path is
                            // kiosk-gated), leaving a wedged flag + an unwanted
                            // StartDrag on a fullscreen window.
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                            self.last_interaction = Instant::now();
                            let shift = ctx.input(|i| i.modifiers.shift);
                            self.snap_pending = !shift;
                            self.wanderer.mark_activity();
                            self.peeker.mark_activity();
                        }
                        // `clicked()` is also true on the SECOND click of a
                        // double-click (egui fires both), so a double-click to
                        // open chat would otherwise land a second cuddle + wrong
                        // sound. Gate it out — the first click of the pair still
                        // registers one tap (single-click = play, by design).
                        if pet_resp.clicked() && !pet_resp.double_clicked() {
                            self.last_interaction = Instant::now();
                            self.wanderer.mark_activity();
                            self.peeker.mark_activity();
                            if let Some(click_pos) = pet_resp.interact_pointer_pos() {
                                self.pet.poke(click_pos);
                            }
                            self.pet.trigger_ink_splash();
                            let _ = self.pet.trigger_fetch();

                            // Click to cuddle: an Egg hatches on any tap; a living
                            // pet gets a gentle affection boost, rate-limited so
                            // rapid clicks can't farm bond. Both pop a heart.
                            // The cooldown lives solely in do_action (last_pet_at);
                            // we detect whether the cuddle actually LANDED via the
                            // lifetime_cuddles tick, so the heart/sound match the
                            // state change instead of a second, divergent clock.
                            let was_egg = self.tama.state.alive
                                && self.tama.state.stage == tamagotchi::LifeStage::Egg;
                            let cuddles_before = self.tama.state.lifetime_cuddles;
                            if self.tama.state.alive {
                                self.tama.do_action(tamagotchi::TamaAction::Pet);
                            }
                            let cuddled = was_egg
                                || self.tama.state.lifetime_cuddles > cuddles_before;
                            if cuddled {
                                self.pet.spawn_heart();
                                self.pet.react();
                            }
                            if let Some(s) = &self.sounds {
                                s.play(if cuddled {
                                    sounds::Sfx::Cuddle
                                } else {
                                    sounds::Sfx::Click
                                });
                            }
                        }
                        if pet_resp.double_clicked() {
                            self.chat_open = !self.chat_open;
                            self.last_interaction = Instant::now();
                            self.wanderer.mark_activity();
                            self.peeker.mark_activity();
                            self.resized_to = None;
                            if self.chat_open {
                                self.chat.focus_next = true;
                                self.chat.mode = chat::Mode::Chat;
                                // (interact hint is cleared centrally whenever
                                // chat is open — see the update loop.)
                            }
                        }

                        if self.chat_open {
                            // Virtual-pet overlays
                            render_tama_overlays(ui, &self.tama.state, self.strings);

                            // Virtual-pet status panel
                            if self.tama.status_visible() {
                                render_tama_status(ui, &self.tama.state, self.strings, pet_size);
                            }

                            // Action buttons
                            let was_alive = self.tama.state.alive;
                            // Snapshot the cuddle tally so a rate-limited [Pet]
                            // press (no-op in do_action) doesn't still pop a heart.
                            let cuddles_before = self.tama.state.lifetime_cuddles;
                            let acted = render_tama_buttons(ui, &mut self.tama, self.strings, self.sounds.as_ref(), pet_size);
                            if let Some(action) = acted {
                                // Feeding a departed pet a Meal hatches the next
                                // generation — celebrate that with a heart, not
                                // eating crumbs.
                                let reborn = !was_alive && self.tama.state.alive;
                                // Pop a matching particle on the pet for actions
                                // that visibly "land" (skip ones that no-op while
                                // asleep). Pet works even on a sleeping pet.
                                let awake = self.tama.state.alive && !self.tama.state.sleeping;
                                let reacted = match action {
                                    tamagotchi::TamaAction::Feed(_) if reborn => {
                                        self.pet.spawn_heart();
                                        true
                                    }
                                    tamagotchi::TamaAction::Feed(_) if awake => {
                                        self.pet.spawn_crumbs();
                                        true
                                    }
                                    tamagotchi::TamaAction::Play
                                    | tamagotchi::TamaAction::PlayGame if awake => {
                                        self.pet.spawn_notes();
                                        true
                                    }
                                    tamagotchi::TamaAction::Praise if awake => {
                                        self.pet.spawn_heart();
                                        true
                                    }
                                    tamagotchi::TamaAction::Pet
                                        if self.tama.state.lifetime_cuddles > cuddles_before =>
                                    {
                                        self.pet.spawn_heart();
                                        true
                                    }
                                    // cross-era actions land with the same
                                    // tactile feedback as the rest: effort notes
                                    // for Workout/Battle, a bond heart for Trick.
                                    tamagotchi::TamaAction::Workout
                                    | tamagotchi::TamaAction::Battle if awake => {
                                        self.pet.spawn_notes();
                                        true
                                    }
                                    tamagotchi::TamaAction::Trick if awake => {
                                        self.pet.spawn_heart();
                                        true
                                    }
                                    _ => false,
                                };
                                if reacted {
                                    self.pet.react();
                                }
                            }
                        }
                    });

                    if self.chat_open {
                        ui.add_space(GAP);
                        let avail_chat_w = ui.available_width().max(200.0).min(chat_w);
                        let typing = self.chat.show(
                            ui,
                            egui::vec2(avail_chat_w, chat_h.max(pet_size)),
                            ctx,
                            self.strings,
                            &mut self.config,
                            &mut self.llm,
                            self.store.as_ref(),
                            self.sounds.as_ref(),
                            Some(&self.tts),
                        );
                        self.pet.talking = typing;
                        if self.chat.close_requested {
                            self.chat_open = false;
                            self.chat.close_requested = false;
                            self.pet.talking = false;
                            self.resized_to = None;
                        }
                    } else {
                        self.pet.talking = false;
                    }
                });
            });

        let perched = !self.chat_open && self.is_perched(ctx);
        self.pet.mood = self.detect_mood(hover_pet && !self.chat_open, perched);

        #[cfg(feature = "tray")]
        if let Some(tray) = self.tray.as_mut() {
            tray.set_mood(self.pet.mood);
        }

        if self.visible && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.chat_open {
                // Back out one level: Settings/Search → Chat, then Chat → close
                // the panel. (Previously Esc from any sub-mode slammed the whole
                // panel shut, losing the user's place in Settings.)
                if self.chat.mode != chat::Mode::Chat {
                    self.chat.mode = chat::Mode::Chat;
                } else {
                    self.chat_open = false;
                }
            } else {
                self.persist_position_immediately();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

}

/// Localized festive greeting for an active holiday.
fn festive_greeting(s: &i18n::Strings, fest: buddy_core::festival::Festival) -> &'static str {
    use buddy_core::festival::Festival;
    match fest {
        Festival::Birthday => s.festive_birthday,
        Festival::Christmas => s.festive_christmas,
        Festival::ChineseNewYear => s.festive_cny,
    }
}

// ────────────────── Virtual-pet UI ──────────────────

fn render_tama_overlays(ui: &mut egui::Ui, state: &tamagotchi::TamaState, strings: &i18n::Strings) {
    if !state.alive {
        ui.label(
            RichText::new(strings.tama_dead)
                .color(Color32::from_rgb(255, 100, 100))
                .font(FontId::monospace(12.0))
                .strong(),
        );
        if state.died_of_old_age {
            ui.label(
                RichText::new(strings.tama_died_old_age)
                    .color(Color32::from_rgb(220, 180, 100))
                    .font(FontId::monospace(11.0)),
            );
        }
        ui.label(
            RichText::new(strings.tama_revive_hint)
                .color(theme::text_dim())
                .font(FontId::monospace(10.0)),
        );
        return;
    }
    if state.stage == tamagotchi::LifeStage::Egg {
        ui.label(
            RichText::new(strings.tama_egg_hint)
                .color(theme::text())
                .font(FontId::monospace(11.0)),
        );
        return;
    }

    let mut indicators = String::new();
    if state.sleeping {
        indicators.push_str("[");
        indicators.push_str(strings.tama_sleeping);
        indicators.push_str("]  ");
    }
    if state.sick {
        indicators.push_str("[");
        indicators.push_str(strings.tama_sick);
        indicators.push_str("]  ");
    }
    if state.poop_count > 0 {
        for _ in 0..state.poop_count.min(4) {
            indicators.push('*');
        }
        indicators.push_str(strings.tama_poop);
        indicators.push(' ');
    }
    if state.attention_call && !state.sleeping {
        indicators.push_str(" (!)");
    }
    if !indicators.is_empty() {
        ui.label(
            RichText::new(indicators.trim())
                .font(FontId::monospace(12.0)),
        );
    }

    // Always-visible compact stat bars
    render_tama_bars(ui, state, strings);
}

fn render_tama_bars(
    ui: &mut egui::Ui,
    state: &tamagotchi::TamaState,
    strings: &i18n::Strings,
) {
    let bar = |ui: &mut egui::Ui, icon: &str, label: &str, val: u8| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{} {}", icon, label))
                    .color(theme::text_dim())
                    .font(FontId::monospace(10.0))
                    .strong(),
            );
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(80.0, 10.0),
                egui::Sense::hover(),
            );
            let painter = ui.painter();
            painter.rect_filled(
                rect, 4.0,
                theme::glass_surface(),
            );
            let filled_w = rect.width() * (val as f32 / 100.0);
            let fill_rect = egui::Rect::from_min_size(rect.min, egui::vec2(filled_w, rect.height()));
            let fill_color = if val < 25 {
                Color32::from_rgb(255, 90, 90)
            } else if val < 50 {
                Color32::from_rgb(255, 200, 80)
            } else {
                Color32::from_rgb(100, 220, 160)
            };
            painter.rect_filled(fill_rect, 4.0, fill_color);
            ui.label(
                RichText::new(format!("{}", val))
                    .color(theme::text())
                    .font(FontId::monospace(9.0)),
            );
        });
    };
    bar(ui, ">", strings.tama_hunger, state.hunger);
    bar(ui, ">", strings.tama_happy, state.happiness);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "{}: {}  {}: {}min  {}: {}",
                strings.tama_weight, state.weight,
                strings.tama_age, state.age_minutes,
                strings.tama_stage, state.stage.label()
            ))
            .color(theme::text_dim())
            .font(FontId::monospace(9.5)),
        );
    });
}

fn render_tama_status(
    ui: &mut egui::Ui,
    state: &tamagotchi::TamaState,
    strings: &i18n::Strings,
    max_w: f32,
) {
    let frame = egui::Frame::none()
        .fill(theme::bg_deeper())
        .stroke(Stroke::new(1.0, theme::glass_border()))
        .rounding(8.0)
        .inner_margin(8.0);
    frame.show(ui, |ui| {
        ui.set_max_width(max_w - 16.0);
        ui.label(
            RichText::new(format!(
                "{}: {}  {}: {}",
                strings.tama_discipline_label, state.discipline,
                strings.tama_weight, state.weight,
            ))
            .color(theme::text())
            .font(FontId::monospace(10.0)),
        );
        ui.label(
            RichText::new(format!(
                "{}: {}min  {}: {}",
                strings.tama_age, state.age_minutes,
                strings.tama_stage, state.stage.label()
            ))
            .color(theme::text_dim())
            .font(FontId::monospace(10.0)),
        );
        ui.label(
            RichText::new(format!(
                "{}: {}  {}: {}  {}: {}",
                strings.tama_generation, state.generation,
                strings.tama_care_mistakes, state.care_mistakes,
                strings.tama_path, state.evolution_path.label(),
            ))
            .color(theme::text_dim())
            .font(FontId::monospace(10.0)),
        );
        ui.label(
            RichText::new(format!(
                "{}: {}  {}: {}  {}: {}-{}",
                strings.tama_strength, state.strength,
                strings.tama_bond, state.bond,
                strings.tama_battle_record, state.battle_wins, state.battle_losses,
            ))
            .color(theme::text_dim())
            .font(FontId::monospace(10.0)),
        );
        if !state.tricks.is_empty() {
            let tricks = state.tricks.join(", ");
            ui.label(
                RichText::new(format!("{}: {}", strings.tama_tricks_known, tricks))
                    .color(theme::text_dim())
                    .font(FontId::monospace(10.0)),
            );
        }
        // Lifetime tallies — span all rebirth-generations.
        ui.label(
            RichText::new(format!(
                "{}: {}  {}: {}  {}: {}",
                strings.tama_stat_cuddles, state.lifetime_cuddles,
                strings.tama_stat_fed, state.lifetime_feeds,
                strings.tama_stat_played, state.lifetime_plays,
            ))
            .color(theme::text_dim())
            .font(FontId::monospace(10.0)),
        );
        // Achievements — count + unlocked names.
        let total = tamagotchi::ACHIEVEMENTS.len();
        ui.label(
            RichText::new(format!(
                "{}: {}/{}",
                strings.achievements_label,
                state.achievements.len(),
                total,
            ))
            .color(theme::accent_tertiary())
            .font(FontId::monospace(10.0))
            .strong(),
        );
        if !state.achievements.is_empty() {
            let names: Vec<&str> = state
                .achievements
                .iter()
                .map(|id| i18n::achievement_label(strings, id))
                .collect();
            ui.label(
                RichText::new(names.join(" · "))
                    .color(theme::text_dim())
                    .font(FontId::monospace(9.5)),
            );
        }
        // Death cause line is rendered by render_tama_overlays so it's visible
        // without opening the Stats panel — no duplicate needed here.
    });
}

fn render_tama_buttons(
    ui: &mut egui::Ui,
    tama: &mut tamagotchi::Tamagotchi,
    strings: &i18n::Strings,
    sounds: Option<&sounds::Sounds>,
    max_w: f32,
) -> Option<tamagotchi::TamaAction> {
    if let Some(key) = tama.take_feedback() {
        ui.label(
            RichText::new(key.resolve(strings))
                .color(theme::accent_tertiary())
                .font(FontId::monospace(12.0))
                .strong(),
        );
    }

    // Mini-game panel takes the place of action buttons while active
    if tama.mini_game_active {
        render_tama_minigame(ui, tama, strings, sounds, max_w);
        return None;
    }

    use tamagotchi::{FoodKind, TamaAction};
    let mut acted: Option<TamaAction> = None;
    ui.set_max_width(max_w);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(6.0, 4.0);
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        let btn = |ui: &mut egui::Ui, label: &str| -> bool {
            ui.add(
                egui::Button::new(
                    RichText::new(label)
                        .font(FontId::monospace(12.0)),
                )
                .fill(theme::glass_surface())
                .stroke(Stroke::new(1.0, theme::glass_border()))
                .rounding(6.0),
            )
            .clicked()
        };

        // (label, action). ViewStatus is silent; all others get a Click tick.
        let buttons = [
            (strings.tama_feed_meal, TamaAction::Feed(FoodKind::Meal)),
            (strings.tama_feed_snack, TamaAction::Feed(FoodKind::Snack)),
            (strings.tama_play, TamaAction::Play),
            (strings.tama_play_game, TamaAction::PlayGame),
            (strings.tama_clean, TamaAction::Clean),
            (strings.tama_medicine, TamaAction::Medicine),
            (strings.tama_discipline, TamaAction::Discipline),
            (strings.tama_praise, TamaAction::Praise),
            (strings.tama_pet, TamaAction::Pet),
            (strings.tama_workout, TamaAction::Workout),
            (strings.tama_battle, TamaAction::Battle),
            (strings.tama_trick, TamaAction::Trick),
            (strings.tama_light, TamaAction::ToggleLight),
            (strings.tama_status, TamaAction::ViewStatus),
        ];
        for (label, action) in buttons {
            // A departed pet can only be revived by feeding a Meal; every other
            // action silently no-ops, so hide them and leave just the revive
            // button next to the on-screen revive hint.
            if !tama.state.alive && !matches!(action, TamaAction::Feed(FoodKind::Meal)) {
                continue;
            }
            if btn(ui, label) {
                tama.do_action(action);
                acted = Some(action);
                if !matches!(action, TamaAction::ViewStatus) {
                    if let Some(s) = sounds {
                        s.play(sounds::Sfx::Click);
                    }
                }
            }
        }
    });
    acted
}

fn render_tama_minigame(
    ui: &mut egui::Ui,
    tama: &mut tamagotchi::Tamagotchi,
    strings: &i18n::Strings,
    sounds: Option<&sounds::Sounds>,
    max_w: f32,
) {
    let frame = egui::Frame::none()
        .fill(theme::bg_deeper())
        .stroke(Stroke::new(1.0, theme::accent()))
        .rounding(8.0)
        .inner_margin(8.0);
    frame.show(ui, |ui| {
        ui.set_max_width(max_w - 16.0);
        ui.label(
            RichText::new(strings.tama_game_title)
                .color(theme::accent())
                .font(FontId::monospace(12.0))
                .strong(),
        );
        ui.label(
            RichText::new(format!(
                "{} {}/5    {}: {}-{}",
                strings.tama_game_round, tama.mini_game_round + 1,
                strings.tama_game_score,
                tama.mini_game_wins, tama.mini_game_losses,
            ))
            .color(theme::text_dim())
            .font(FontId::monospace(10.0)),
        );
        if let (Some(pet), Some(player)) = (
            tama.mini_game_last_pet_choice,
            tama.mini_game_last_player_choice,
        ) {
            let arrow = |c: tamagotchi::GuessChoice| match c {
                tamagotchi::GuessChoice::Left => "←",
                tamagotchi::GuessChoice::Right => "→",
            };
            ui.label(
                RichText::new(format!("you {}   pet {}", arrow(player), arrow(pet)))
                    .color(theme::text())
                    .font(FontId::monospace(11.0)),
            );
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(6.0, 4.0);
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
            let gbtn = |ui: &mut egui::Ui, label: &str| -> bool {
                ui.add(
                    egui::Button::new(
                        RichText::new(label).font(FontId::monospace(12.0)),
                    )
                    .fill(theme::glass_surface())
                    .stroke(Stroke::new(1.0, theme::accent()))
                    .rounding(6.0),
                )
                .clicked()
            };
            if gbtn(ui, strings.tama_game_left) {
                tama.do_action(tamagotchi::TamaAction::MiniGameGuess(
                    tamagotchi::GuessChoice::Left,
                ));
                if let Some(s) = sounds { s.play(sounds::Sfx::Click); }
            }
            if gbtn(ui, strings.tama_game_right) {
                tama.do_action(tamagotchi::TamaAction::MiniGameGuess(
                    tamagotchi::GuessChoice::Right,
                ));
                if let Some(s) = sounds { s.play(sounds::Sfx::Click); }
            }
            if gbtn(ui, strings.tama_game_quit) {
                tama.do_action(tamagotchi::TamaAction::MiniGameQuit);
            }
        });
    });
}
