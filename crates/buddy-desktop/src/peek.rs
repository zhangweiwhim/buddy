//! Peek mode: when the pet has been parked against a monitor edge and the
//! user has been idle for a while, slide the window mostly off-screen so
//! only a thin sliver remains visible. Moving the cursor over the sliver
//! brings the pet back to its anchor position.
//!
//! This keeps the desktop tidy without losing track of where you put the
//! pet.

use eframe::egui::{Pos2, Vec2};
use std::time::{Duration, Instant};

/// Pixels of the window that stay on-screen while peeked.
const PEEK_VISIBLE_PX: f32 = 28.0;
/// Idle time before triggering peek (after the pet is parked at an edge).
const PEEK_IDLE: Duration = Duration::from_secs(60);
/// How close to a monitor edge counts as "parked".
const EDGE_THRESHOLD: f32 = 8.0;

#[derive(Clone, Copy, Debug)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Debug)]
#[allow(dead_code)] // `side` is recorded for potential animation/indicator use
enum State {
    Visible,
    Peeked {
        side: Side,
        anchor: Pos2,
    },
}

pub struct Peeker {
    enabled: bool,
    state: State,
    last_user_activity: Instant,
}

impl Peeker {
    pub fn new() -> Self {
        Self {
            enabled: false,
            state: State::Visible,
            last_user_activity: Instant::now(),
        }
    }

    pub fn set_enabled(&mut self, e: bool) {
        if self.enabled != e {
            self.enabled = e;
            // Deliberately do NOT reset `state` when disabling. If the window is
            // currently `Peeked` (slid mostly off-screen), the anchor lives only
            // inside that variant — clobbering it to `Visible` here discarded the
            // anchor AND made `tick()`'s `!enabled` restore branch dead (it keys
            // off `state == Peeked`), stranding the window off-screen with no way
            // back. Leaving the state intact lets the next `tick()` emit the
            // restore-to-anchor move.
        }
    }

    pub fn mark_activity(&mut self) {
        self.last_user_activity = Instant::now();
        // Exit any peeked state so a user-initiated drag/click cancels peek
        // instead of being yanked back to the stale off-screen anchor on the
        // next hover. (Mirrors Wanderer::mark_activity.)
        self.state = State::Visible;
    }

    /// Reset the idle timer WITHOUT disturbing the peek state. Used when the
    /// window is hidden: clearing a `Peeked` state there (as `mark_activity`
    /// does) would lose the off-screen anchor and strand the window at the peek
    /// slot on re-show, while a fresh idle window still prevents an instant
    /// re-peek of a just-re-shown pet.
    pub fn touch_idle(&mut self) {
        self.last_user_activity = Instant::now();
    }

    #[allow(dead_code)] // exposed for callers that want to dim/indicate peeked state
    pub fn is_peeked(&self) -> bool {
        matches!(self.state, State::Peeked { .. })
    }

    /// Drive the state machine. Returns `Some(new_outer_pos)` if the window
    /// should be moved this frame; `None` otherwise.
    pub fn tick(
        &mut self,
        current_pos: Pos2,
        win_size: Vec2,
        monitor: Option<Vec2>,
        pointer_inside: bool,
        chat_open: bool,
    ) -> Option<Pos2> {
        // Force restore to anchor whenever peek is no longer viable.
        if !self.enabled || chat_open {
            if let State::Peeked { anchor, .. } = self.state.clone() {
                self.state = State::Visible;
                self.last_user_activity = Instant::now();
                return Some(anchor);
            }
            return None;
        }
        let Some(mon) = monitor else { return None };

        match self.state.clone() {
            State::Visible => {
                // Cursor on the pet → keep awake.
                if pointer_inside {
                    self.last_user_activity = Instant::now();
                    return None;
                }
                if self.last_user_activity.elapsed() < PEEK_IDLE {
                    return None;
                }

                // Need to be parked near an edge to peek.
                let dl = current_pos.x;
                let dt = current_pos.y;
                let dr = mon.x - (current_pos.x + win_size.x);
                let db = mon.y - (current_pos.y + win_size.y);
                let min_d = dl.min(dt).min(dr).min(db);
                if min_d > EDGE_THRESHOLD {
                    return None;
                }

                let side = if (dl - min_d).abs() < 0.5 {
                    Side::Left
                } else if (dt - min_d).abs() < 0.5 {
                    Side::Top
                } else if (dr - min_d).abs() < 0.5 {
                    Side::Right
                } else {
                    Side::Bottom
                };
                let target = match side {
                    Side::Left => Pos2::new(
                        -(win_size.x - PEEK_VISIBLE_PX),
                        current_pos.y,
                    ),
                    Side::Right => Pos2::new(
                        mon.x - PEEK_VISIBLE_PX,
                        current_pos.y,
                    ),
                    Side::Top => Pos2::new(
                        current_pos.x,
                        -(win_size.y - PEEK_VISIBLE_PX),
                    ),
                    Side::Bottom => Pos2::new(
                        current_pos.x,
                        mon.y - PEEK_VISIBLE_PX,
                    ),
                };
                self.state = State::Peeked { side, anchor: current_pos };
                Some(target)
            }
            State::Peeked { anchor, .. } => {
                if pointer_inside {
                    self.last_user_activity = Instant::now();
                    self.state = State::Visible;
                    Some(anchor)
                } else {
                    None
                }
            }
        }
    }
}
