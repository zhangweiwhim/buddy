use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Tolerant decoder for a [tama] enum field: a stale / renamed / typo'd value
/// (e.g. a `stage`/`evolution_path` from a newer build) falls back to the
/// default instead of failing the WHOLE config parse — which `Config::load`
/// would turn into a total settings reset. The fallback is self-healing:
/// `tick()` recomputes `stage` from age and re-locks `evolution_path`. Mirrors
/// the lenient decoders the top-level config enums already use.
fn de_lenient<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de> + Default,
{
    Ok(T::deserialize(d).unwrap_or_default())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LifeStage {
    Egg,
    Baby,
    Child,
    Teen,
    Adult,
    Senior,
}

impl LifeStage {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Egg => "EGG",
            Self::Baby => "BABY",
            Self::Child => "CHILD",
            Self::Teen => "TEEN",
            Self::Adult => "ADULT",
            Self::Senior => "SENIOR",
        }
    }

    /// Monotonic growth order. Used to distinguish a real forward evolution
    /// from a backward jump (rebirth resets Senior→Baby), which must not be
    /// celebrated as an evolution.
    pub fn rank(&self) -> u8 {
        match self {
            Self::Egg => 0,
            Self::Baby => 1,
            Self::Child => 2,
            Self::Teen => 3,
            Self::Adult => 4,
            Self::Senior => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EvolutionPath {
    #[default]
    Unknown,
    Good,
    Average,
    Bad,
}

impl EvolutionPath {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Unknown => "?",
            Self::Good => "GOOD",
            Self::Average => "AVG",
            Self::Bad => "BAD",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoodKind {
    Meal,
    Snack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuessChoice {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TamaAction {
    Feed(FoodKind),
    Play,
    Clean,
    Medicine,
    Discipline,
    Praise,
    PlayGame,
    MiniGameGuess(GuessChoice),
    MiniGameQuit,
    ToggleLight,
    ViewStatus,
    // ── cross-era extensions ──
    Workout,    // strength training
    Battle,     // sparring vs a CPU opponent
    Pet,        // affection cuddle
    Trick,      // trick teaching
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TamaState {
    #[serde(default = "default_hunger")]
    pub hunger: u8,
    #[serde(default = "default_happiness")]
    pub happiness: u8,
    #[serde(default)]
    pub discipline: u8,
    #[serde(default = "default_weight")]
    pub weight: u8,
    #[serde(default)]
    pub poop_count: u8,
    #[serde(default)]
    pub sick: bool,
    #[serde(default)]
    pub sleeping: bool,
    #[serde(default = "default_true")]
    pub alive: bool,
    #[serde(default, deserialize_with = "de_lenient")]
    pub stage: LifeStage,
    #[serde(default)]
    pub age_minutes: u64,
    #[serde(default = "epoch_now")]
    pub born_at: u64,
    #[serde(default = "epoch_now")]
    pub last_tick: u64,
    #[serde(default = "default_true")]
    pub light_on: bool,
    #[serde(default)]
    pub attention_call: bool,
    #[serde(default)]
    pub refused_food: bool,
    // ── extended classic virtual-pet compat ──
    #[serde(default)]
    pub care_mistakes: u32,
    #[serde(default = "default_one")]
    pub generation: u32,
    #[serde(default, deserialize_with = "de_lenient")]
    pub evolution_path: EvolutionPath,
    #[serde(default = "default_true")]
    pub sleep_schedule_enabled: bool,
    #[serde(default)]
    pub attention_started_at: u64,
    #[serde(default)]
    pub attention_penalty_applied: bool,
    #[serde(default)]
    pub died_of_old_age: bool,
    #[serde(default)]
    pub last_schedule_in_sleep: bool,
    // ── cross-era extensions ──
    #[serde(default)]
    pub strength: u8,
    #[serde(default = "default_bond")]
    pub bond: u8,
    #[serde(default)]
    pub battle_wins: u32,
    #[serde(default)]
    pub battle_losses: u32,
    #[serde(default)]
    pub tricks: Vec<String>,
    // ── lifetime tallies (persist across rebirth-generations) ──
    #[serde(default)]
    pub lifetime_cuddles: u32,
    #[serde(default)]
    pub lifetime_feeds: u32,
    #[serde(default)]
    pub lifetime_plays: u32,
    /// Unlocked achievement ids (persist across rebirth-generations).
    #[serde(default)]
    pub achievements: Vec<String>,
}

fn default_hunger() -> u8 { 50 }
fn default_happiness() -> u8 { 50 }
fn default_weight() -> u8 { 20 }
fn default_bond() -> u8 { 30 }
fn default_true() -> bool { true }
fn default_one() -> u32 { 1 }
fn epoch_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Default for TamaState {
    fn default() -> Self {
        let now = epoch_now();
        Self {
            hunger: 50,
            happiness: 50,
            discipline: 0,
            weight: 20,
            poop_count: 0,
            sick: false,
            sleeping: false,
            alive: true,
            stage: LifeStage::Egg,
            age_minutes: 0,
            born_at: now,
            last_tick: now,
            light_on: true,
            attention_call: false,
            refused_food: false,
            care_mistakes: 0,
            generation: 1,
            evolution_path: EvolutionPath::Unknown,
            sleep_schedule_enabled: true,
            attention_started_at: 0,
            attention_penalty_applied: false,
            died_of_old_age: false,
            last_schedule_in_sleep: false,
            strength: 0,
            bond: 30,
            battle_wins: 0,
            battle_losses: 0,
            tricks: Vec::new(),
            lifetime_cuddles: 0,
            lifetime_feeds: 0,
            lifetime_plays: 0,
            achievements: Vec::new(),
        }
    }
}

impl Default for LifeStage {
    fn default() -> Self { Self::Egg }
}

const SAVE_INTERVAL_SECS: f32 = 30.0;
const HUNGER_DECAY_INTERVAL_SECS: u64 = 180;
const HAPPY_DECAY_INTERVAL_SECS: u64 = 240;
const POOP_INTERVAL_SECS: u64 = 600;
const SICK_CHECK_INTERVAL_SECS: u64 = 300;
const CARE_MISTAKE_GRACE_SECS: u64 = 300; // attention_call ignored > 5min ⇒ +1 mistake

const STAGE_CHILD_MINS: u64 = 30;
const STAGE_TEEN_MINS: u64 = 180;
const STAGE_ADULT_MINS: u64 = 720;
const STAGE_SENIOR_MINS: u64 = 1440;       // 24h ⇒ becomes Senior
const STAGE_DEATH_MINS_BASE: u64 = 2880;   // 48h ⇒ natural death (modified by care_mistakes)

const TRICK_POOL: &[&str] = &[
    "sit", "shake", "roll over", "speak",
    "spin", "fetch", "dance", "high-five",
];

/// A caretaker milestone. `check` reads the current state; once true the id is
/// recorded in `TamaState::achievements` (deduped, persisted across rebirths).
/// Display names live in i18n (`crate::i18n::achievement_label`).
pub struct Achievement {
    pub id: &'static str,
    pub check: fn(&TamaState) -> bool,
}

pub const ACHIEVEMENTS: &[Achievement] = &[
    Achievement { id: "first_cuddle", check: |s| s.lifetime_cuddles >= 1 },
    Achievement { id: "gourmand", check: |s| s.lifetime_feeds >= 50 },
    Achievement { id: "playful", check: |s| s.lifetime_plays >= 50 },
    Achievement { id: "champion", check: |s| s.battle_wins >= 10 },
    Achievement { id: "polymath", check: |s| s.tricks.len() >= TRICK_POOL.len() },
    Achievement { id: "dynasty", check: |s| s.generation >= 5 },
    Achievement { id: "elder", check: |s| matches!(s.stage, LifeStage::Senior) },
    Achievement { id: "soulbond", check: |s| s.bond >= 100 },
];

pub struct Tamagotchi {
    pub state: TamaState,
    last_frame: Instant,
    save_timer: f32,
    status_visible: bool,
    pub feedback: Option<(FeedbackKey, Instant)>,
    // ── decay remainder carry (in-memory; sub-interval seconds each channel has
    // accumulated but not yet applied). Keeps every channel on its own real-time
    // cadence so a fast channel firing can't re-anchor the slow ones. ──
    hunger_acc: u64,
    happy_acc: u64,
    poop_acc: u64,
    sick_acc: u64,
    // ── cuddle rate-limit (in-memory) so the [Pet] button can't farm bond ──
    last_pet_at: Option<Instant>,
    // ── mini-game (in-memory only, not persisted) ──
    pub mini_game_active: bool,
    pub mini_game_round: u8,
    pub mini_game_wins: u8,
    pub mini_game_losses: u8,
    pub mini_game_last_pet_choice: Option<GuessChoice>,
    pub mini_game_last_player_choice: Option<GuessChoice>,
}

#[derive(Clone, Copy, Debug)]
pub enum FeedbackKey {
    Hatched, Yum, SnackHappy, Full, Nausea, Zzz, Fun, TooSick,
    Clean, AlreadyClean, Cured, NotSick, Trained, Sad,
    LightsOff, LightsOn,
    // new
    PraiseHappy, PraiseWrong, OldAgeDeath,
    GameStarted, GameRoundWin, GameRoundLose, GameWon, GameLost, GameQuit,
    // cross-era extensions
    WorkoutDone, WorkoutTooTired,
    BattleWon, BattleLost, BattleHurt, BattleTooWeak,
    PetLoved,
    TrickLearned, TrickKnowsAll, TrickNotReady,
}

impl FeedbackKey {
    pub fn resolve(self, s: &crate::i18n::Strings) -> &str {
        match self {
            Self::Hatched => s.tama_fb_hatched,
            Self::Yum => s.tama_fb_yum,
            Self::SnackHappy => s.tama_fb_snack_happy,
            Self::Full => s.tama_fb_full,
            Self::Nausea => s.tama_fb_nausea,
            Self::Zzz => s.tama_fb_zzz,
            Self::Fun => s.tama_fb_fun,
            Self::TooSick => s.tama_fb_too_sick,
            Self::Clean => s.tama_fb_clean,
            Self::AlreadyClean => s.tama_fb_already_clean,
            Self::Cured => s.tama_fb_cured,
            Self::NotSick => s.tama_fb_not_sick,
            Self::Trained => s.tama_fb_trained,
            Self::Sad => s.tama_fb_sad,
            Self::LightsOff => s.tama_fb_lights_off,
            Self::LightsOn => s.tama_fb_lights_on,
            Self::PraiseHappy => s.tama_fb_praise_happy,
            Self::PraiseWrong => s.tama_fb_praise_wrong,
            Self::OldAgeDeath => s.tama_fb_old_age,
            Self::GameStarted => s.tama_fb_game_started,
            Self::GameRoundWin => s.tama_fb_game_round_win,
            Self::GameRoundLose => s.tama_fb_game_round_lose,
            Self::GameWon => s.tama_fb_game_won,
            Self::GameLost => s.tama_fb_game_lost,
            Self::GameQuit => s.tama_fb_game_quit,
            Self::WorkoutDone => s.tama_fb_workout_done,
            Self::WorkoutTooTired => s.tama_fb_workout_tired,
            Self::BattleWon => s.tama_fb_battle_won,
            Self::BattleLost => s.tama_fb_battle_lost,
            Self::BattleHurt => s.tama_fb_battle_hurt,
            Self::BattleTooWeak => s.tama_fb_battle_too_weak,
            Self::PetLoved => s.tama_fb_pet_loved,
            Self::TrickLearned => s.tama_fb_trick_learned,
            Self::TrickKnowsAll => s.tama_fb_trick_all,
            Self::TrickNotReady => s.tama_fb_trick_not_ready,
        }
    }
}

impl Tamagotchi {
    pub fn new(state: TamaState) -> Self {
        Self {
            state,
            last_frame: Instant::now(),
            save_timer: 0.0,
            status_visible: false,
            feedback: None,
            hunger_acc: 0,
            happy_acc: 0,
            poop_acc: 0,
            sick_acc: 0,
            last_pet_at: None,
            mini_game_active: false,
            mini_game_round: 0,
            mini_game_wins: 0,
            mini_game_losses: 0,
            mini_game_last_pet_choice: None,
            mini_game_last_player_choice: None,
        }
    }

    fn set_feedback(&mut self, key: FeedbackKey) {
        self.feedback = Some((key, Instant::now()));
    }

    pub fn take_feedback(&mut self) -> Option<FeedbackKey> {
        if let Some((key, t)) = &self.feedback {
            if t.elapsed().as_secs_f32() < 1.8 {
                return Some(*key);
            }
            self.feedback = None;
        }
        None
    }

    pub fn status_visible(&self) -> bool { self.status_visible }

    /// Unlock any newly-earned achievements, returning their ids (for a toast).
    /// Cheap enough to call every frame.
    pub fn check_achievements(&mut self) -> Vec<&'static str> {
        let mut newly = Vec::new();
        for a in ACHIEVEMENTS {
            let already = self.state.achievements.iter().any(|u| u == a.id);
            if !already && (a.check)(&self.state) {
                self.state.achievements.push(a.id.to_string());
                newly.push(a.id);
            }
        }
        if !newly.is_empty() {
            self.request_save();
        }
        newly
    }

    pub fn needs_save(&mut self) -> bool {
        if self.save_timer > SAVE_INTERVAL_SECS {
            self.save_timer = 0.0;
            true
        } else {
            false
        }
    }

    /// Force a save on the next `needs_save()` poll. Centralizes the
    /// "bump the timer past the interval" idiom used by every state mutation.
    fn request_save(&mut self) {
        self.save_timer = SAVE_INTERVAL_SECS + 1.0;
    }

    /// Death age threshold extended by good care, shortened by bad care.
    fn death_threshold_mins(&self) -> u64 {
        let mistakes = self.state.care_mistakes as u64;
        let penalty = mistakes.saturating_mul(60); // each mistake shortens life by 1h
        STAGE_DEATH_MINS_BASE.saturating_sub(penalty).max(STAGE_SENIOR_MINS + 60)
    }

    pub fn tick(&mut self) {
        // Advance save_timer even when dead (fix #2: dead state must be saved)
        self.save_timer += self.last_frame.elapsed().as_secs_f32();
        self.last_frame = Instant::now();

        if !self.state.alive {
            return;
        }

        let now = epoch_now();
        let elapsed_secs = now.saturating_sub(self.state.last_tick);
        if elapsed_secs == 0 {
            return;
        }
        // Consume all elapsed real time immediately; each decay channel carries
        // its own sub-interval remainder (hunger_acc/…, applied below) so the
        // fast 180s hunger channel can't keep re-anchoring last_tick before the
        // slower happiness/poop/sickness channels reach their thresholds. The
        // previous "advance last_tick by the largest consumed interval" scheme
        // starved those slower channels entirely during continuous foreground
        // runtime (they never decayed while the window stayed open).
        self.state.last_tick = now;

        // Fix #4: force immediate save after processing a large batch (restart recovery)
        if elapsed_secs > 60 {
            self.request_save();
        }

        // Age — monotonic clamp guards against system clock rollback (NTP / DST
        // / manual change). Pet can't de-age below its previously observed age.
        let raw_age = now.saturating_sub(self.state.born_at) / 60;
        self.state.age_minutes = raw_age.max(self.state.age_minutes);

        if self.state.stage != LifeStage::Egg {
            let new_stage = if self.state.age_minutes < STAGE_CHILD_MINS {
                LifeStage::Baby
            } else if self.state.age_minutes < STAGE_TEEN_MINS {
                LifeStage::Child
            } else if self.state.age_minutes < STAGE_ADULT_MINS {
                LifeStage::Teen
            } else if self.state.age_minutes < STAGE_SENIOR_MINS {
                LifeStage::Adult
            } else {
                LifeStage::Senior
            };
            self.state.stage = new_stage;

            // Lock evolution path the first time the pet is past Baby with no
            // path yet. Covers both the natural Baby→Child transition and the
            // backfill case (legacy save loaded already past Baby).
            if new_stage != LifeStage::Baby
                && matches!(self.state.evolution_path, EvolutionPath::Unknown)
            {
                self.state.evolution_path = match self.state.care_mistakes {
                    0 => EvolutionPath::Good,
                    1..=3 => EvolutionPath::Average,
                    _ => EvolutionPath::Bad,
                };
                self.request_save();
            }
        }

        if self.state.stage == LifeStage::Egg {
            return;
        }

        // Old-age natural death (only after Senior stage)
        if self.state.stage == LifeStage::Senior
            && self.state.age_minutes >= self.death_threshold_mins()
        {
            self.state.alive = false;
            self.state.died_of_old_age = true;
            self.reset_minigame();
            self.request_save();
            self.set_feedback(FeedbackKey::OldAgeDeath);
            return;
        }

        // Apply this batch of real time to each channel's accumulator, then fire
        // one decay per whole interval that fits. Remainders carry to the next
        // tick (in-memory), so each channel keeps its own real-time cadence
        // independent of the others. The .min() caps bound a huge offline gap to
        // a sane catch-up; the modulo then drops the un-applied surplus.
        self.hunger_acc += elapsed_secs;
        self.happy_acc += elapsed_secs;
        self.poop_acc += elapsed_secs;
        self.sick_acc += elapsed_secs;
        let hunger_ticks = self.hunger_acc / HUNGER_DECAY_INTERVAL_SECS;
        let happy_ticks = self.happy_acc / HAPPY_DECAY_INTERVAL_SECS;
        let poop_ticks = self.poop_acc / POOP_INTERVAL_SECS;
        let sick_checks = self.sick_acc / SICK_CHECK_INTERVAL_SECS;
        self.hunger_acc %= HUNGER_DECAY_INTERVAL_SECS;
        self.happy_acc %= HAPPY_DECAY_INTERVAL_SECS;
        self.poop_acc %= POOP_INTERVAL_SECS;
        self.sick_acc %= SICK_CHECK_INTERVAL_SECS;

        for _ in 0..hunger_ticks.min(20) {
            self.state.hunger = self.state.hunger.saturating_sub(5);
        }
        for _ in 0..happy_ticks.min(20) {
            self.state.happiness = self.state.happiness.saturating_sub(4);
        }
        for _ in 0..poop_ticks.min(10) {
            self.state.poop_count = (self.state.poop_count + 1).min(8);
        }

        for _ in 0..sick_checks.min(5) {
            if !self.state.sick {
                let mut chance = if self.state.hunger < 20 || self.state.poop_count >= 4 {
                    30
                } else if self.state.hunger < 40 {
                    10
                } else {
                    3
                };
                // Obesity penalty: heavy pets fall ill more easily
                if self.state.weight >= 80 {
                    chance = (chance * 2).min(80);
                }
                // Senior pets are more vulnerable
                if self.state.stage == LifeStage::Senior {
                    chance = (chance + 5).min(90);
                }
                if fastrand::u32(0..100) < chance {
                    self.state.sick = true;
                }
            }
        }

        self.state.attention_call =
            self.state.hunger < 20 || self.state.sick || self.state.poop_count >= 4;

        // ── care mistake tracking ──
        // Pause the grace clock while the pet is asleep: feeding/cleaning a
        // sleeping pet returns Zzz, so the caretaker literally can't clear the
        // attention_call until it wakes. Re-anchoring the timer each sleeping
        // tick means the 5-min grace only counts awake time, so a pet that
        // auto-sleeps hungry isn't punished for an unpreventable state.
        if self.state.sleeping {
            self.state.attention_started_at = now;
            self.state.attention_penalty_applied = false;
        } else if self.state.attention_call {
            if self.state.attention_started_at == 0 {
                self.state.attention_started_at = now;
                self.state.attention_penalty_applied = false;
            } else if !self.state.attention_penalty_applied
                && now.saturating_sub(self.state.attention_started_at) >= CARE_MISTAKE_GRACE_SECS
            {
                self.state.care_mistakes = self.state.care_mistakes.saturating_add(1);
                self.state.attention_penalty_applied = true;
                self.request_save();
            }
        } else if self.state.attention_started_at != 0 {
            self.state.attention_started_at = 0;
            self.state.attention_penalty_applied = false;
        }

        // Starvation + sickness ⇒ immediate death
        if self.state.hunger == 0 && self.state.sick {
            self.state.alive = false;
            self.reset_minigame();
            self.request_save(); // fix #2: force-save death immediately
            return;
        }

        // ── sleep arbitration ──
        // Light is the master switch. The schedule auto-flips it at bedtime
        // and wake-time, but only on the transition — so a user override
        // (Light toggle during a sleep window) holds until the next change.
        // When the schedule is disabled we still track the would-be transition
        // so re-enabling later doesn't trigger a phantom flip, but we don't
        // touch the light.
        let in_sleep = self.state.sleep_schedule_enabled
            && in_sleep_hours(self.state.stage, local_hour());
        if in_sleep != self.state.last_schedule_in_sleep {
            if self.state.sleep_schedule_enabled {
                self.state.light_on = !in_sleep;
            } else if self.state.last_schedule_in_sleep {
                // The schedule was just disabled while the pet was asleep due to
                // a scheduled bedtime — wake it once, otherwise the light stays
                // off forever (sleeping = !light_on) with no automatic recovery
                // and only the manual Light toggle could rouse it.
                self.state.light_on = true;
            }
            self.state.last_schedule_in_sleep = in_sleep;
            self.request_save();
        }
        self.state.sleeping = !self.state.light_on;
    }

    /// Zero the per-channel decay accumulators so a freshly hatched / reborn pet
    /// starts a clean decay cadence instead of inheriting the previous life's
    /// sub-interval remainder (which could otherwise fire a decay tick within
    /// seconds of birth).
    fn reset_decay_cadence(&mut self) {
        self.hunger_acc = 0;
        self.happy_acc = 0;
        self.poop_acc = 0;
        self.sick_acc = 0;
    }

    /// Clear the in-memory mini-game state (it lives off TamaState). Called on
    /// death and rebirth so a guessing game in progress can't leave its overlay
    /// stuck over a dead pet or bleed into the next generation.
    fn reset_minigame(&mut self) {
        self.mini_game_active = false;
        self.mini_game_round = 0;
        self.mini_game_wins = 0;
        self.mini_game_losses = 0;
        self.mini_game_last_pet_choice = None;
        self.mini_game_last_player_choice = None;
    }

    pub fn do_action(&mut self, action: TamaAction) {
        if !self.state.alive {
            if matches!(action, TamaAction::Feed(FoodKind::Meal)) {
                // hatch new generation from departed pet's egg
                let prev_gen = self.state.generation;
                let prev_cuddles = self.state.lifetime_cuddles;
                let prev_feeds = self.state.lifetime_feeds;
                let prev_plays = self.state.lifetime_plays;
                let prev_achievements = std::mem::take(&mut self.state.achievements);
                let prev_tricks = std::mem::take(&mut self.state.tricks);
                let prev_wins = self.state.battle_wins;
                let prev_losses = self.state.battle_losses;
                self.state = TamaState::default();
                self.state.stage = LifeStage::Baby;
                self.state.generation = prev_gen.saturating_add(1);
                // Lifetime tallies & achievements span the whole caretaker history.
                self.state.lifetime_cuddles = prev_cuddles;
                self.state.lifetime_feeds = prev_feeds;
                self.state.lifetime_plays = prev_plays;
                self.state.achievements = prev_achievements;
                // Learned tricks (documented as persisting across rebirth) and the
                // battle record carry over too, so champion/polymath stay reachable
                // across generations — consistent with the lifetime tallies above
                // rather than the per-life body stats (strength/bond) which reset.
                self.state.tricks = prev_tricks;
                self.state.battle_wins = prev_wins;
                self.state.battle_losses = prev_losses;
                // Anchor the schedule tracker to the current hour so the very
                // first tick doesn't trigger a phantom bedtime transition.
                self.state.last_schedule_in_sleep =
                    in_sleep_hours(LifeStage::Baby, local_hour());
                // Fresh body begins a fresh decay cadence; drop any mini-game
                // state from the previous life.
                self.reset_decay_cadence();
                self.reset_minigame();
                self.set_feedback(FeedbackKey::Hatched);
                self.request_save();
            }
            return;
        }
        if self.state.stage == LifeStage::Egg {
            let now = epoch_now();
            self.state.stage = LifeStage::Baby;
            self.state.born_at = now;
            self.state.last_tick = now;
            self.state.age_minutes = 0;
            self.state.last_schedule_in_sleep =
                in_sleep_hours(LifeStage::Baby, local_hour());
            self.reset_decay_cadence();
            self.set_feedback(FeedbackKey::Hatched);
            self.request_save();
            return;
        }

        // Mini-game routes
        if self.mini_game_active {
            match action {
                TamaAction::MiniGameGuess(choice) => {
                    self.process_minigame_round(choice);
                    return;
                }
                TamaAction::MiniGameQuit => {
                    self.end_minigame(true);
                    return;
                }
                // Other actions cancel the game silently — the new action's
                // feedback will replace any GameQuit message anyway, so don't
                // set one. Full reset (not just the active flag) so stale
                // round/win/loss/choice counters can't leak into the next game.
                _ => {
                    self.reset_minigame();
                }
            }
        }

        match action {
            TamaAction::Feed(kind) => {
                if self.state.sleeping {
                    self.set_feedback(FeedbackKey::Zzz);
                    return;
                }
                match kind {
                    FoodKind::Meal => {
                        if self.state.hunger >= 90 && self.state.refused_food {
                            self.set_feedback(FeedbackKey::Nausea);
                        } else if self.state.hunger >= 90 {
                            self.state.refused_food = true;
                            self.set_feedback(FeedbackKey::Full);
                        } else {
                            self.state.hunger = (self.state.hunger + 20).min(100);
                            self.state.weight = (self.state.weight + 2).min(99);
                            self.state.refused_food = false;
                            self.state.lifetime_feeds = self.state.lifetime_feeds.saturating_add(1);
                            self.set_feedback(FeedbackKey::Yum);
                        }
                    }
                    FoodKind::Snack => {
                        self.state.happiness = (self.state.happiness + 10).min(100);
                        self.state.weight = (self.state.weight + 1).min(99);
                        self.state.lifetime_feeds = self.state.lifetime_feeds.saturating_add(1);
                        self.set_feedback(FeedbackKey::SnackHappy);
                    }
                }
            }
            TamaAction::Play => {
                if self.state.sleeping {
                    self.set_feedback(FeedbackKey::Zzz);
                    return;
                }
                if self.state.sick {
                    self.set_feedback(FeedbackKey::TooSick);
                    return;
                }
                self.state.happiness = (self.state.happiness + 15).min(100);
                self.state.weight = self.state.weight.saturating_sub(1);
                self.state.hunger = self.state.hunger.saturating_sub(5);
                self.state.lifetime_plays = self.state.lifetime_plays.saturating_add(1);
                self.set_feedback(FeedbackKey::Fun);
            }
            TamaAction::PlayGame => {
                if self.state.sleeping {
                    self.set_feedback(FeedbackKey::Zzz);
                    return;
                }
                if self.state.sick {
                    self.set_feedback(FeedbackKey::TooSick);
                    return;
                }
                self.start_minigame();
            }
            TamaAction::MiniGameGuess(_) | TamaAction::MiniGameQuit => {
                // No active game; nothing changed — don't trigger a save.
                return;
            }
            TamaAction::Clean => {
                if self.state.poop_count > 0 {
                    self.state.poop_count = 0;
                    self.set_feedback(FeedbackKey::Clean);
                } else {
                    self.set_feedback(FeedbackKey::AlreadyClean);
                }
            }
            TamaAction::Medicine => {
                if self.state.sick {
                    self.state.sick = false;
                    self.state.happiness = self.state.happiness.saturating_sub(10);
                    self.set_feedback(FeedbackKey::Cured);
                } else {
                    self.set_feedback(FeedbackKey::NotSick);
                }
            }
            TamaAction::Discipline => {
                if self.state.sleeping {
                    self.set_feedback(FeedbackKey::Zzz);
                    return;
                }
                if self.state.attention_call {
                    self.state.discipline = (self.state.discipline + 15).min(100);
                    self.set_feedback(FeedbackKey::Trained);
                } else {
                    self.state.happiness = self.state.happiness.saturating_sub(10);
                    self.state.care_mistakes = self.state.care_mistakes.saturating_add(1);
                    self.set_feedback(FeedbackKey::Sad);
                }
            }
            TamaAction::Praise => {
                if self.state.sleeping {
                    self.set_feedback(FeedbackKey::Zzz);
                    return;
                }
                if self.state.attention_call {
                    // Praising while pet is misbehaving is a care mistake
                    self.state.happiness = self.state.happiness.saturating_sub(5);
                    self.state.care_mistakes = self.state.care_mistakes.saturating_add(1);
                    self.set_feedback(FeedbackKey::PraiseWrong);
                } else {
                    self.state.happiness = (self.state.happiness + 10).min(100);
                    self.state.discipline = (self.state.discipline + 5).min(100);
                    self.set_feedback(FeedbackKey::PraiseHappy);
                }
            }
            TamaAction::Workout => {
                if self.state.sleeping {
                    self.set_feedback(FeedbackKey::Zzz);
                    return;
                }
                if self.state.sick {
                    self.set_feedback(FeedbackKey::TooSick);
                    return;
                }
                if self.state.hunger < 20 {
                    self.set_feedback(FeedbackKey::WorkoutTooTired);
                    return;
                }
                self.state.strength = (self.state.strength + 8).min(100);
                self.state.weight = self.state.weight.saturating_sub(1);
                self.state.hunger = self.state.hunger.saturating_sub(5);
                self.state.happiness = self.state.happiness.saturating_sub(2);
                self.set_feedback(FeedbackKey::WorkoutDone);
            }
            TamaAction::Battle => {
                if self.state.sleeping {
                    self.set_feedback(FeedbackKey::Zzz);
                    return;
                }
                if self.state.sick {
                    self.set_feedback(FeedbackKey::TooSick);
                    return;
                }
                if self.state.strength < 10 || self.state.hunger < 30 {
                    self.set_feedback(FeedbackKey::BattleTooWeak);
                    return;
                }
                // Win chance scales with trained strength so Workout actually
                // pays off: ~50% at the strength=10 minimum up to a capped 85%
                // at high strength. (The old `strength >= strength*factor/100`
                // check was a near-coin-flip skewed by integer truncation,
                // which — backwards — favoured *weaker* pets.)
                let win_chance = (45 + self.state.strength as u32 / 2).min(85); // 45..=85
                let won = fastrand::u32(0..100) < win_chance;
                if won {
                    self.state.battle_wins = self.state.battle_wins.saturating_add(1);
                    self.state.bond = (self.state.bond + 5).min(100);
                    self.state.hunger = self.state.hunger.saturating_sub(10);
                    self.set_feedback(FeedbackKey::BattleWon);
                } else {
                    self.state.battle_losses = self.state.battle_losses.saturating_add(1);
                    self.state.happiness = self.state.happiness.saturating_sub(8);
                    self.state.hunger = self.state.hunger.saturating_sub(5);
                    self.set_feedback(FeedbackKey::BattleLost);
                }
                // 20% chance to take a real injury regardless of outcome. On a
                // win, keep the win toast (the sickness overlay already signals
                // the injury) so the player still sees they won; on a loss, the
                // "hurt" line replaces the already-bad loss message.
                if fastrand::u32(0..100) < 20 {
                    self.state.sick = true;
                    if !won {
                        self.set_feedback(FeedbackKey::BattleHurt);
                    }
                }
            }
            TamaAction::Pet => {
                // Rate-limit cuddles so rapid taps can't farm bond / lifetime_
                // cuddles. Both the [Pet] button and the sprite-click route here,
                // so the guard lives here (single source of truth) rather than
                // only on the click path. No state changed ⇒ skip the save.
                if self
                    .last_pet_at
                    .map_or(false, |t| t.elapsed() < Duration::from_millis(1500))
                {
                    return;
                }
                self.last_pet_at = Some(Instant::now());
                // Cuddling works even on a sleeping pet — gently boosts bond.
                self.state.bond = (self.state.bond + 5).min(100);
                if !self.state.sleeping {
                    self.state.happiness = (self.state.happiness + 3).min(100);
                }
                self.state.lifetime_cuddles = self.state.lifetime_cuddles.saturating_add(1);
                self.set_feedback(FeedbackKey::PetLoved);
            }
            TamaAction::Trick => {
                if self.state.sleeping {
                    self.set_feedback(FeedbackKey::Zzz);
                    return;
                }
                if self.state.discipline < 30 {
                    self.set_feedback(FeedbackKey::TrickNotReady);
                    return;
                }
                // Teach the next unknown trick from the canonical pool.
                let next = TRICK_POOL.iter().find(|t| {
                    !self.state.tricks.iter().any(|known| known == *t)
                });
                match next {
                    Some(name) => {
                        self.state.tricks.push((*name).to_string());
                        self.state.discipline = self.state.discipline.saturating_sub(5);
                        self.state.bond = (self.state.bond + 3).min(100);
                        self.set_feedback(FeedbackKey::TrickLearned);
                    }
                    None => {
                        self.set_feedback(FeedbackKey::TrickKnowsAll);
                    }
                }
            }
            TamaAction::ToggleLight => {
                self.state.light_on = !self.state.light_on;
                if !self.state.light_on {
                    self.set_feedback(FeedbackKey::LightsOff);
                } else {
                    self.set_feedback(FeedbackKey::LightsOn);
                }
            }
            TamaAction::ViewStatus => {
                // status_visible is in-memory only; no need to schedule a save.
                self.status_visible = !self.status_visible;
                return;
            }
        }
        self.request_save();
    }

    // ── mini-game (best-of-5 left/right guess) ──

    fn start_minigame(&mut self) {
        self.mini_game_active = true;
        self.mini_game_round = 0;
        self.mini_game_wins = 0;
        self.mini_game_losses = 0;
        self.mini_game_last_pet_choice = None;
        self.mini_game_last_player_choice = None;
        self.set_feedback(FeedbackKey::GameStarted);
    }

    fn process_minigame_round(&mut self, player: GuessChoice) {
        if !self.mini_game_active { return; }
        // Unbiased coin flip for the pet's pick.
        let pet = if fastrand::bool() {
            GuessChoice::Left
        } else {
            GuessChoice::Right
        };
        self.mini_game_last_pet_choice = Some(pet);
        self.mini_game_last_player_choice = Some(player);
        self.mini_game_round = self.mini_game_round.saturating_add(1);
        if player == pet {
            self.mini_game_wins = self.mini_game_wins.saturating_add(1);
            self.set_feedback(FeedbackKey::GameRoundWin);
        } else {
            self.mini_game_losses = self.mini_game_losses.saturating_add(1);
            self.set_feedback(FeedbackKey::GameRoundLose);
        }
        // Best of 5 — first to 3 wins it. After 5 rounds one side is always
        // already at 3 (since wins + losses == round), so no extra round-cap
        // clause is needed.
        if self.mini_game_wins >= 3 || self.mini_game_losses >= 3 {
            self.end_minigame(false);
        }
    }

    fn end_minigame(&mut self, quit: bool) {
        let wins = self.mini_game_wins;
        let losses = self.mini_game_losses;
        let was_active = self.mini_game_active;
        self.mini_game_active = false;
        if !was_active { return; }
        if quit {
            // User abandoned the game — no reward, no penalty, no persisted
            // state changed (mini_game_* fields live on Tamagotchi, not in
            // TamaState), so don't schedule a save.
            if self.mini_game_round > 0 {
                self.set_feedback(FeedbackKey::GameQuit);
            }
        } else {
            // Natural completion — happiness scales with rounds won, regardless of W/L
            self.state.lifetime_plays = self.state.lifetime_plays.saturating_add(1);
            let happy_gain = (wins as u16) * 10;
            self.state.happiness = ((self.state.happiness as u16) + happy_gain).min(100) as u8;
            self.state.weight = self.state.weight.saturating_sub(wins.min(3));
            self.state.hunger = self.state.hunger.saturating_sub(wins.min(3) * 2);
            if wins > losses {
                self.set_feedback(FeedbackKey::GameWon);
            } else {
                self.set_feedback(FeedbackKey::GameLost);
            }
            self.request_save();
        }
    }
}

fn local_hour() -> u32 {
    use chrono::Timelike;
    chrono::Local::now().hour()
}

/// Stage-based sleep schedule: younger and older pets sleep more.
fn in_sleep_hours(stage: LifeStage, hour: u32) -> bool {
    let (start, end) = match stage {
        LifeStage::Egg => return false,
        LifeStage::Baby => (19, 8),    // 19:00 → 08:00
        LifeStage::Child => (20, 8),
        LifeStage::Teen | LifeStage::Adult => (21, 8),
        LifeStage::Senior => (18, 9),  // 18:00 → 09:00
    };
    if start <= end {
        hour >= start && hour < end
    } else {
        hour >= start || hour < end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn life_stage_rank_is_strictly_increasing() {
        let order = [
            LifeStage::Egg,
            LifeStage::Baby,
            LifeStage::Child,
            LifeStage::Teen,
            LifeStage::Adult,
            LifeStage::Senior,
        ];
        for w in order.windows(2) {
            assert!(w[0].rank() < w[1].rank(), "{:?} !< {:?}", w[0], w[1]);
        }
    }

    #[test]
    fn rebirth_is_not_a_forward_step() {
        // The evolution celebration fires only on rank increase. A rebirth
        // resets any stage back to Baby, which must NOT count as forward.
        for from in [LifeStage::Child, LifeStage::Teen, LifeStage::Adult, LifeStage::Senior] {
            assert!(
                LifeStage::Baby.rank() <= from.rank(),
                "rebirth {from:?}->Baby wrongly looks like a forward evolution"
            );
        }
        // A genuine growth step IS forward.
        assert!(LifeStage::Child.rank() > LifeStage::Baby.rank());
    }

    #[test]
    fn rebirth_preserves_lifetime_tallies_and_achievements() {
        let mut t = Tamagotchi::new(TamaState::default());
        t.state.alive = false;
        t.state.lifetime_cuddles = 7;
        t.state.lifetime_feeds = 12;
        t.state.lifetime_plays = 5;
        t.state.achievements = vec!["first_cuddle".into(), "gourmand".into()];
        t.state.generation = 3;
        // Feeding a Meal to a departed pet hatches the next generation.
        t.do_action(TamaAction::Feed(FoodKind::Meal));
        assert!(t.state.alive);
        assert_eq!(t.state.generation, 4);
        assert_eq!(t.state.lifetime_cuddles, 7);
        assert_eq!(t.state.lifetime_feeds, 12);
        assert_eq!(t.state.lifetime_plays, 5);
        assert_eq!(t.state.achievements, vec!["first_cuddle", "gourmand"]);
    }

    fn awake_adult() -> Tamagotchi {
        let mut t = Tamagotchi::new(TamaState::default());
        t.state.stage = LifeStage::Adult;
        t.state.age_minutes = 800;
        t.state.born_at = epoch_now().saturating_sub(800 * 60);
        t.state.hunger = 90;
        t.state.happiness = 90;
        t.state.poop_count = 0;
        t.state.sleep_schedule_enabled = false;
        t.state.light_on = true;
        t.state.sleeping = false;
        t
    }

    #[test]
    fn disabling_schedule_while_asleep_wakes_the_pet() {
        // Regression: turning OFF the sleep schedule while the pet is asleep due
        // to a scheduled bedtime must wake it. Previously the transition fired
        // but the `if sleep_schedule_enabled` guard skipped restoring the light,
        // so light_on stayed false forever (sleeping = !light_on) and only the
        // manual Light toggle could recover it.
        let mut t = awake_adult();
        t.state.sleep_schedule_enabled = false;
        t.state.light_on = false;
        t.state.last_schedule_in_sleep = true;
        t.state.sleeping = true;
        // A couple of seconds elapsed so tick() runs past its `elapsed==0` guard
        // and reaches the sleep arbitration (too short to decay/age anything).
        t.state.last_tick = epoch_now().saturating_sub(2);
        t.tick();
        assert!(t.state.light_on, "pet must wake when schedule disabled mid-sleep");
        assert!(!t.state.sleeping, "sleeping must clear once the light is back on");
    }

    #[test]
    fn slow_channel_accumulates_across_short_ticks() {
        // Regression: two 130s ticks (260s total) must fire the 240s happiness
        // decay even though neither tick alone reaches 240s. The old scheme
        // advanced last_tick by the largest consumed interval, so the 180s
        // hunger channel kept re-anchoring it and the slower happiness/poop/
        // sickness channels never accumulated during continuous runtime.
        let mut t = awake_adult();
        t.state.last_tick = epoch_now().saturating_sub(130);
        t.tick();
        t.state.last_tick = epoch_now().saturating_sub(130);
        t.tick();
        assert!(
            t.state.happiness <= 86,
            "happiness should decay ~once across two 130s ticks, got {}",
            t.state.happiness
        );
        assert!(
            t.state.hunger <= 85,
            "hunger should decay ~once across two 130s ticks, got {}",
            t.state.hunger
        );
    }

    #[test]
    fn single_batch_decays_each_channel_at_most_per_interval() {
        // 240s in one tick: hunger (180s) and happiness (240s) fire once each;
        // poop (600s) does not yet.
        let mut t = awake_adult();
        t.state.last_tick = epoch_now().saturating_sub(240);
        t.tick();
        assert_eq!(t.state.hunger, 85, "hunger −5 once at 240s");
        assert_eq!(t.state.happiness, 86, "happiness −4 once at 240s");
        assert_eq!(t.state.poop_count, 0, "poop interval (600s) not reached");
    }
}
