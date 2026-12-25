//! Where a frame's CPU time goes, per game system, with `KERN_CPU_SPANS=1`
//! (the switch that times the renderer's phases). `--vr-bench` prints it as
//! `game_cpu_ms`. Without the switch a lap costs nothing but a branch.

use std::{cell::RefCell, collections::BTreeMap, sync::OnceLock, time::Instant};

thread_local! { static SPENT: RefCell<BTreeMap<&'static str, f64>> = const { RefCell::new(BTreeMap::new()) }; }

/// Runs from its last lap; every lap goes to the system it names.
pub struct Clock(Option<Instant>);

impl Clock {
    pub fn start() -> Self {
        static ON: OnceLock<bool> = OnceLock::new();
        Self(ON.get_or_init(|| render::switches::CPU_SPANS.on()).then(Instant::now))
    }

    pub fn on(&self) -> bool { self.0.is_some() }

    /// The time since the last lap went into `system`.
    pub fn lap(&mut self, system: &'static str) {
        let Some(from) = &mut self.0 else { return };
        let now = Instant::now();
        add(system, (now - *from).as_secs_f64() * 1000.0);
        *from = now;
    }

    /// Part of the running lap that was timed elsewhere, milliseconds.
    pub fn part(&self, system: &'static str, ms: f64) { if self.0.is_some() { add(system, ms); } }
}

fn add(system: &'static str, ms: f64) { SPENT.with_borrow_mut(|s| *s.entry(system).or_default() += ms); }

/// Milliseconds per system since the last call.
pub fn take() -> BTreeMap<&'static str, f64> { SPENT.take() }
