//! Desktop wandering state machine.
//!
//! After the user has been idle for a while, the pet picks a random target
//! within a radius of its "anchor" (the position it had when wandering
//! started), walks there, rests for a few seconds, then either picks a new
//! target or strolls back home. Any user activity (drag/click/hotkey) snaps
//! the pet out of wandering immediately.

use eframe::egui::{Pos2, Vec2};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
enum State {
    Anchored,
    Walking { target: Pos2 },
    Resting { until: Instant },
}

pub struct Wanderer {
    state: State,
    anchor: Option<Pos2>,
    speed: f32,    // pixels per frame
    enabled: bool, // master toggle from config
    /// How long the user must be inactive before wandering kicks in.
    idle_threshold: Duration,
}

impl Wanderer {
    pub fn new() -> Self {
        Self {
            state: State::Anchored,
            anchor: None,
            speed: 1.5,
            enabled: false,
            idle_threshold: Duration::from_secs(45),
        }
    }

    pub fn set_enabled(&mut self, e: bool) {
        if self.enabled != e {
            self.enabled = e;
            // Deliberately do NOT reset state/anchor when disabling: tick()'s
            // `!enabled` branch walks the pet home to its anchor on the next
            // frame. Clearing here would discard the anchor and strand the
            // window at a random roam spot — and, because is_active() would go
            // false, defeat persist_position_immediately's transient guard,
            // saving the roam coordinate as the pet's "home". (Mirrors Peeker.)
        }
    }

    /// Called when the user does anything (click, drag, hotkey). Snaps the
    /// wanderer back to a calm anchored state. The pet stays where it is — a
    /// deliberate user drag/click means the current spot is now chosen, so we
    /// drop the anchor rather than restore it.
    pub fn mark_activity(&mut self) {
        self.state = State::Anchored;
        self.anchor = None;
    }

    /// Stop wandering and return the anchor (home) the pet should snap back to,
    /// if it is currently roaming. Used when chat opens or the window hides:
    /// the pet should return to its chosen home, not be left at a random roam
    /// spot (which would also anchor the chat panel off in a corner).
    pub fn cancel_to_home(&mut self) -> Option<Pos2> {
        let home = if self.is_active() { self.anchor } else { None };
        self.state = State::Anchored;
        self.anchor = None;
        home
    }

    #[allow(dead_code)] // exposed for callers that want to render wander-mode indicators
    pub fn is_active(&self) -> bool {
        !matches!(self.state, State::Anchored)
    }

    /// Drive the state machine. Returns `Some(new_outer_pos)` if the pet
    /// should be moved this frame, `None` otherwise.
    pub fn tick(
        &mut self,
        current_pos: Pos2,
        win_size: Vec2,
        monitor: Option<Vec2>,
        user_idle: Duration,
    ) -> Option<Pos2> {
        if !self.enabled {
            // Disabled mid-roam: walk the pet straight home to its anchor (the
            // position it had when wandering began) instead of stranding it at
            // a random roam spot.
            if self.is_active() {
                let home = self.anchor.take();
                self.state = State::Anchored;
                return home;
            }
            return None;
        }
        let now = Instant::now();

        match self.state {
            State::Anchored => {
                if user_idle >= self.idle_threshold {
                    self.anchor = Some(current_pos);
                    let target = pick_target(current_pos, win_size, monitor);
                    self.state = State::Walking { target };
                }
                None
            }
            State::Walking { target } => {
                let to = target - current_pos;
                let dist = to.length();
                if dist < self.speed * 1.5 {
                    self.state = State::Resting {
                        until: now + Duration::from_secs(fastrand::u64(4..11)),
                    };
                    Some(target)
                } else {
                    Some(current_pos + to / dist * self.speed)
                }
            }
            State::Resting { until } => {
                if now >= until {
                    let next_target = if fastrand::f32() < 0.4 {
                        // ~40% chance: head back to anchor
                        self.anchor.unwrap_or(current_pos)
                    } else {
                        pick_target(current_pos, win_size, monitor)
                    };
                    self.state = State::Walking { target: next_target };
                }
                None
            }
        }
    }
}

fn pick_target(current: Pos2, win_size: Vec2, monitor: Option<Vec2>) -> Pos2 {
    // Without monitor bounds we can't keep the target on-screen, and repeated
    // unclamped steps could random-walk the window off the desktop. Stay home
    // until egui reports a monitor size.
    let Some(mon) = monitor else {
        return current;
    };
    // Pick a random offset within a circular radius around `current`. We
    // deliberately don't try to find the current monitor's origin (egui
    // doesn't expose it) — small wander radius keeps the pet close to home.
    let max_radius: f32 = 180.0;
    let angle = fastrand::f32() * std::f32::consts::TAU;
    let r = max_radius * (0.3 + fastrand::f32() * 0.7);
    let mut target = current + Vec2::new(angle.cos() * r, angle.sin() * r);

    // Best-effort clamp: assume current monitor maps to [0, mon] in global
    // coords. Works on the primary monitor; on secondary monitors this might
    // push the pet slightly toward the seam, which is preferable to nothing.
    let margin = 20.0;
    target.x = target
        .x
        .clamp(margin, (mon.x - win_size.x - margin).max(margin));
    target.y = target
        .y
        .clamp(margin, (mon.y - win_size.y - margin).max(margin));
    target
}
