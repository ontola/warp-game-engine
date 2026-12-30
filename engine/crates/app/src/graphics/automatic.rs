//! Startup content selection. Frame intervals are presentation timings, not GPU
//! timestamps. Learn only from steady play and never rebuild a live scene here.
use super::Level;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adapter {
    Discrete,
    Unknown,
    Constrained,
}

impl Adapter {
    pub fn classify(name: &str, mobile: bool, software: bool) -> Self {
        let name = name.to_ascii_lowercase();
        if mobile || software || ["swiftshader", "llvmpipe"].iter().any(|v| name.contains(v)) {
            return Self::Constrained;
        }
        if ["nvidia", "geforce", "radeon", "amd"]
            .iter()
            .any(|v| name.contains(v))
        {
            Self::Discrete
        } else {
            Self::Unknown
        }
    }
}

/// A demanding game can inform a lighter one, not the reverse. Only games
/// with a real alternative content path should advertise two presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cost {
    Light,
    Standard,
    Demanding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profiles {
    pub cost: Cost,
    pub floor: Level,
    pub ceiling: Level,
    /// The game can say behind its loading screen whether the ceiling fits
    /// (`Game::probe_scene`), so an unnamed GPU tries it instead of
    /// starting at the floor.
    pub trial: bool,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub game: String,
    pub players: usize,
    pub profiles: Profiles,
    pub level: Level,
    pub reason: &'static str,
    pub start_rung: usize,
    /// High is a guess, to be measured before the player sees the game.
    pub trial: bool,
    manual: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub interval_ms: f64,
    pub target_fps: f32,
    pub scale: f32,
    pub rung: usize,
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Result {
    Comfortable,
    Neutral,
    Struggling,
}

#[derive(Default)]
struct Window {
    ratios: Vec<f32>,
    rungs: Vec<usize>,
    settle: usize,
    streak: i8,
    context: Option<(bool, f32)>,
}

const WINDOW: usize = 90;

impl Window {
    fn reset(&mut self) {
        self.context = None;
        self.ratios.clear();
        self.rungs.clear();
        self.streak = 0;
        self.settle = 45;
    }

    /// Median over independent windows. A single hitch cannot decide a
    /// profile. Require more evidence to increase the workload than to cut it.
    fn sample(&mut self, f: Frame, full_room: bool) -> Option<(Result, usize)> {
        if f.busy {
            self.reset();
            return None;
        }
        if !f.interval_ms.is_finite()
            || !(1.0..100.0).contains(&f.interval_ms)
            || !(20.0..=360.0).contains(&f.target_fps)
            || !(0.1..=1.0).contains(&f.scale)
        {
            return None;
        }
        if self.context != Some((full_room, f.target_fps)) {
            self.reset();
            self.context = Some((full_room, f.target_fps));
        }
        if self.settle > 0 {
            self.settle -= 1;
            return None;
        }
        // A game barely making budget at 67% is not evidence that a
        // costlier scene will fit. Avoid assuming that all work scales as pixels.
        let ratio = f.interval_ms as f32 * f.target_fps / 1000.0;
        self.ratios.push(ratio / f.scale);
        self.rungs.push(f.rung);
        if self.ratios.len() < WINDOW {
            return None;
        }
        self.ratios.sort_unstable_by(f32::total_cmp);
        self.rungs.sort_unstable();
        let median = self.ratios[WINDOW / 2];
        let rung = self.rungs[WINDOW / 2];
        self.ratios.clear();
        self.rungs.clear();
        if median > 1.30 {
            self.streak = self.streak.min(0).saturating_sub(1);
        } else if median <= 1.07 && rung == 0 {
            self.streak = self.streak.max(0).saturating_add(1);
        } else {
            self.streak = 0;
            return Some((Result::Neutral, rung));
        }
        match self.streak {
            ..=-2 => Some((Result::Struggling, rung)),
            3.. => Some((Result::Comfortable, rung)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Evidence {
    cost: Cost,
    players: usize,
    level: Level,
    result: Result,
    rung: usize,
    failed_high: bool,
}

/// Lives for one host session. The active plan belongs to its presentation,
/// including a paused game. Preparation only reads the estimates.
#[derive(Default)]
pub struct Session {
    active: Option<Plan>,
    window: Window,
    room: Option<bool>,
    room_full: bool,
    games: std::collections::BTreeMap<(String, usize), Evidence>,
    last: Option<Evidence>,
}

impl Session {
    pub fn room_headroom(&self) -> Option<bool> {
        self.room
    }

    pub fn active(&self) -> Option<&Plan> {
        self.active.as_ref()
    }

    pub fn switch(&mut self, next: Option<Plan>) -> Option<Plan> {
        self.window.reset();
        std::mem::replace(&mut self.active, next)
    }

    pub fn choose(
        &self,
        game: &str,
        players: usize,
        profiles: Profiles,
        adapter: Adapter,
        chosen: Option<Level>,
    ) -> Plan {
        use Level::{High, Medium};
        let key = (game.to_owned(), players);
        let history = self.games.get(&key);
        let (level, reason) = if let Some(level) = chosen {
            (level, "manual")
        } else if profiles.floor == profiles.ceiling {
            (profiles.floor, "single content preset")
        } else if adapter == Adapter::Constrained {
            (Medium, "mobile or software adapter")
        } else if let Some(old) = history {
            // A successful retry at a lower cost does not undo a measured
            // failure at High. Avoid alternating presets every visit.
            if old.failed_high || old.result == Result::Struggling {
                (Medium, "previous game pressure")
            } else if old.result == Result::Comfortable {
                (High, "previous game kept up")
            } else {
                (old.level, "previous game")
            }
        } else if self.last.is_some_and(|e| {
            e.result == Result::Struggling && e.cost <= profiles.cost && e.players <= players
        }) {
            (Medium, "comparable game under pressure")
        } else if self.room == Some(false) {
            (Medium, "room under pressure")
        } else if adapter == Adapter::Discrete {
            (High, "adapter")
        } else if self.last.is_some_and(|e| {
            e.result == Result::Comfortable
                && e.cost >= profiles.cost
                && e.players >= players
                && !e.failed_high
                && (e.level == High || e.cost > profiles.cost)
        }) {
            (High, "comparable game kept up")
        } else if profiles.cost == Cost::Standard && self.room == Some(true) && self.room_full {
            (High, "full room kept up")
        } else if profiles.trial && adapter == Adapter::Unknown {
            (High, "trying the full scene")
        } else {
            (Medium, "no comparable measurement")
        };
        let trial = reason == "trying the full scene" && level <= profiles.ceiling;
        // Explicit choices can include diagnostic tiers excluded from Auto.
        let level = if chosen.is_some() {
            level
        } else {
            level.clamp(profiles.floor, profiles.ceiling)
        };
        let start_rung = history
            .filter(|e| chosen.is_none() && e.level == level)
            .map_or(0, |e| e.rung);
        Plan {
            game: key.0,
            players,
            profiles,
            level,
            reason,
            start_rung,
            trial,
            manual: chosen.is_some(),
        }
    }

    /// The active plan's trial ([`Plan::trial`]) was measured: `fits`, or
    /// the game went to its cheaper scene. Remembered for its next start.
    pub fn trial_done(&mut self, fits: bool) {
        let Some(plan) = self.active.as_mut().filter(|p| p.trial) else { return };
        plan.trial = false;
        let mut evidence = Evidence {
            cost: plan.profiles.cost,
            players: plan.players,
            level: plan.level,
            result: Result::Neutral,
            rung: 0,
            failed_high: false,
        };
        if !fits {
            evidence.result = Result::Struggling;
            evidence.failed_high = true;
            self.last = Some(evidence);
            plan.level = plan.profiles.floor;
        }
        self.games.insert((plan.game.clone(), plan.players), evidence);
    }

    pub fn observe(&mut self, frame: Frame, full_room: bool) {
        let Some((result, rung)) = self
            .window
            .sample(frame, self.active.is_none() && full_room)
        else {
            return;
        };
        let Some(plan) = self.active.as_ref() else {
            if result != Result::Neutral {
                self.room = Some(result == Result::Comfortable);
                self.room_full = full_room;
            }
            return;
        };
        if plan.manual {
            return;
        }
        let key = (plan.game.clone(), plan.players);
        let failed_high = (result == Result::Struggling && plan.level == Level::High)
            || self.games.get(&key).is_some_and(|e| e.failed_high);
        let evidence = Evidence {
            cost: plan.profiles.cost,
            players: plan.players,
            level: plan.level,
            result,
            rung,
            failed_high,
        };
        self.games.insert(key, evidence);
        if result != Result::Neutral {
            self.last = Some(evidence);
        }
    }
}

#[cfg(test)]
#[path = "automatic_tests.rs"]
mod tests;
