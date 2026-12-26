//! Where a frame's CPU time goes, per game system, with `KERN_CPU_SPANS=1`
//! (the switch that times the renderer's phases). `--vr-bench` prints it as
//! `game_cpu_ms`. Without the switch a lap costs nothing but a branch. In a
//! headset it always runs, and names what held up a frame ([`held_up`]).

use std::{cell::RefCell, collections::BTreeMap, sync::OnceLock, sync::atomic::{AtomicBool, Ordering::Relaxed}, time::Instant};

static WATCHED: AtomicBool = AtomicBool::new(false);

thread_local! { static SPENT: RefCell<BTreeMap<&'static str, f64>> = const { RefCell::new(BTreeMap::new()) }; }

thread_local! { static SINCE: RefCell<(u32, BTreeMap<&'static str, f64>)> = const { RefCell::new((0, BTreeMap::new())) }; }

/// Runs from its last lap; every lap goes to the system it names.
pub struct Clock(Option<Instant>);

impl Clock {
    pub fn start() -> Self {
        static ON: OnceLock<bool> = OnceLock::new();
        Self((*ON.get_or_init(|| render::switches::CPU_SPANS.on()) || WATCHED.load(Relaxed)).then(Instant::now))
    }

    pub fn on(&self) -> bool { self.0.is_some() }

    /// The time since the last lap went into `system`.
    pub fn lap(&mut self, system: &'static str) {
        let Some(from) = &mut self.0 else { return };
        let now = Instant::now();
        add(system, (now - *from).as_secs_f64() * 1000.0);
        *from = now;
    }

    /// The time since the last lap was counted elsewhere.
    pub fn skip(&mut self) { if let Some(from) = &mut self.0 { *from = Instant::now(); } }

    /// Part of the running lap that was timed elsewhere, milliseconds.
    pub fn part(&self, system: &'static str, ms: f64) { if self.0.is_some() { add(system, ms); } }
}

fn add(system: &'static str, ms: f64) { SPENT.with_borrow_mut(|s| *s.entry(system).or_default() += ms); }

/// Mean milliseconds of every system from 0.1 ms since the last call, the
/// largest first, of the frames [`held_up`] has seen.
pub fn line() -> Option<String> {
    let (frames, sum) = SINCE.take();
    if frames == 0 { return None; }
    let mut list: Vec<_> = sum.into_iter().map(|(name, ms)| (name, ms / frames as f64)).filter(|s| s.1 >= 0.1).collect();
    list.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total: f64 = list.iter().map(|s| s.1).sum();
    Some(format!("game CPU ms: mean {total:.2} over {frames} frames: {}", list.iter().map(|(name, ms)| format!("{name} {ms:.2}")).collect::<Vec<_>>().join(", ")))
}

/// Time every frame from now on.
pub fn watch() { WATCHED.store(true, Relaxed); }

/// Where the last frame went if the game took more than `ms` of it. Once a frame.
pub fn held_up(ms: f64) -> Option<String> {
    if !WATCHED.load(Relaxed) { return None; }
    let spent = take();
    SINCE.with_borrow_mut(|(frames, sum)| { *frames += 1; for (name, ms) in &spent { *sum.entry(*name).or_default() += ms; } });
    (spent.values().sum::<f64>() > ms).then(|| spent.iter().filter(|s| *s.1 > 0.5).map(|(name, ms)| format!("{name} {ms:.1}")).collect::<Vec<_>>().join(", "))
}

/// Milliseconds per system since the last call.
pub fn take() -> BTreeMap<&'static str, f64> { SPENT.take() }
