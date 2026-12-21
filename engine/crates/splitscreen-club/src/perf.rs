//! How a session plays on this machine, for Splitscreen Club's insights
//! (the cloud's `play_sessions` and `play_performance`, seen on /admin):
//! how long it ran and stood paused, and its frames with the hardware they
//! ran on, so fps can be read per hardware profile (Joep, 21 December 2026).
//!
//! One clock per process. The shell counts every frame it draws
//! ([`frame`]); only frames while the session runs are kept. Who knows the
//! session tells it here ([`session`]): the [`crate::Client`] from the
//! host's `start`/`pause`/`resume` (a native game, which sends a
//! `performance` message every 10 s like the Godot and Bevy SDKs), or the
//! browser and Android page host, which puts [`diagnostics`] in its
//! `active_session` itself.
//!
//! Nothing personal: the GPU and CPU names, the OS, the machine's memory and
//! the picture's size. Totals only grow within a session, as the cloud and
//! the native host require; a new session starts from zero.
use serde_json::{json, Value};
use std::sync::Mutex;
use web_time::Instant;

/// A frame slower than this is a slow frame (under 30 fps), as in the SDKs.
const SLOW_US: u64 = 33_333;
/// A gap longer than this (a hidden tab, a debugger, a load) is no frame.
const GAP_US: u64 = 1_000_000;
/// A native game sends its sample this often (game time, not wall time).
const SEND_EVERY_US: u64 = 10_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase { Running, Paused, Other }

/// What this machine is, for the hardware profile: set once by the shell.
#[derive(Clone, Default, Debug)]
pub struct Hardware {
    pub gpu: String,
    pub cpu: String,
    pub os: String,
    pub memory_mib: u64,
}

#[derive(Default)]
struct Clock {
    session: String,
    phase: Option<Phase>,
    since: Option<Instant>,
    active_ms: u64,
    paused_ms: u64,
    frames: u64,
    elapsed_us: u64,
    slow_frames: u64,
    max_frame_us: u64,
    size: [u32; 2],
    last_frame: Option<Instant>,
    sent_us: u64,
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
static HARDWARE: Mutex<Option<Hardware>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Clock) -> R) -> R {
    let mut slot = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    f(slot.get_or_insert_with(Clock::default))
}

/// Strip what the cloud refuses (control characters, over 128 characters).
fn clean(s: &str) -> String { s.chars().filter(|c| !c.is_control()).take(128).collect::<String>().trim().to_string() }

/// The machine's GPU, CPU, OS and memory. Empty fields stay as they were.
pub fn set_hardware(h: Hardware) {
    let mut slot = HARDWARE.lock().unwrap_or_else(|e| e.into_inner());
    let old = slot.get_or_insert_with(Hardware::default);
    if !h.gpu.is_empty() { old.gpu = clean(&h.gpu); }
    if !h.cpu.is_empty() { old.cpu = clean(&h.cpu); }
    if !h.os.is_empty() { old.os = clean(&h.os); }
    if h.memory_mib > 0 { old.memory_mib = h.memory_mib.min(16_777_216); }
}

pub fn hardware() -> Hardware { HARDWARE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default() }

/// The session and its phase now. A new id starts a new count; an empty
/// one (no session) stops the clock.
pub fn session(id: &str, phase: Phase) { with(|c| c.to(id, phase, Instant::now())) }

/// The shell drew a frame of `size` pixels.
pub fn frame(size: [u32; 2]) { with(|c| c.frame(size, Instant::now())) }

/// The page host's `active_session.diagnostics` for `id`: None for another
/// session (or none).
pub fn diagnostics(id: &str) -> Option<Value> { with(|c| c.diagnostics(id, Instant::now())) }

/// A native game's `performance` message, every 10 s of play.
pub fn due() -> Option<Value> {
    with(|c| {
        if c.session.is_empty() || c.frames == 0 || c.elapsed_us < c.sent_us + SEND_EVERY_US { return None; }
        c.sent_us = c.elapsed_us;
        Some(json!({"type": "performance", "session": c.session, "sample": c.sample()?}))
    })
}

impl Clock {
    fn to(&mut self, id: &str, phase: Phase, now: Instant) {
        if id != self.session {
            *self = Clock { session: id.to_string(), ..Clock::default() };
        } else {
            self.settle(now);
        }
        if id.is_empty() { return; }
        if self.phase != Some(phase) { self.last_frame = None; }
        self.phase = Some(phase);
        self.since = Some(now);
    }

    /// Book the time since the last change on the phase it was in.
    fn settle(&mut self, now: Instant) {
        if let Some(since) = self.since {
            let ms = now.saturating_duration_since(since).as_millis() as u64;
            match self.phase {
                Some(Phase::Running) => self.active_ms += ms,
                Some(Phase::Paused) => self.paused_ms += ms,
                _ => {}
            }
            self.since = Some(now);
        }
    }

    fn frame(&mut self, size: [u32; 2], now: Instant) {
        if self.session.is_empty() || self.phase != Some(Phase::Running) { self.last_frame = None; return; }
        let last = self.last_frame.replace(now);
        self.size = size;
        let Some(last) = last else { return };
        let us = now.saturating_duration_since(last).as_micros() as u64;
        if us == 0 || us > GAP_US { return; }
        self.frames += 1;
        self.elapsed_us += us;
        self.slow_frames += u64::from(us > SLOW_US);
        self.max_frame_us = self.max_frame_us.max(us);
    }

    fn sample(&self) -> Option<Value> {
        if self.frames == 0 { return None; }
        let h = hardware();
        Some(json!({"frames": self.frames, "elapsed_us": self.elapsed_us, "slow_frames": self.slow_frames,
            "max_frame_us": self.max_frame_us, "cpu": h.cpu, "gpu": h.gpu, "os": h.os, "memory_mib": h.memory_mib,
            "width": self.size[0].min(32768), "height": self.size[1].min(32768)}))
    }

    fn diagnostics(&mut self, id: &str, now: Instant) -> Option<Value> {
        if id.is_empty() || id != self.session { return None; }
        self.settle(now);
        let mut d = json!({"active_ms": self.active_ms, "paused_ms": self.paused_ms, "rounds_reported": 0});
        if let Some(sample) = self.sample() { d["performance"] = sample; }
        Some(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn running_frames_count_and_paused_time_does_not() {
        let t = Instant::now();
        let mut c = Clock::default();
        c.to("s1", Phase::Running, t);
        for i in 0..=60 { c.frame([1920, 1080], t + Duration::from_millis(i * 10)); }
        c.frame([1920, 1080], t + Duration::from_millis(650)); // one slow frame of 50 ms
        c.to("s1", Phase::Paused, t + Duration::from_millis(1000));
        c.frame([1920, 1080], t + Duration::from_millis(1010)); // the room, not the game
        let d = c.diagnostics("s1", t + Duration::from_millis(3000)).unwrap();
        assert_eq!(d["active_ms"], 1000);
        assert_eq!(d["paused_ms"], 2000);
        assert_eq!(d["performance"]["frames"], 61);
        assert_eq!(d["performance"]["slow_frames"], 1);
        assert_eq!(d["performance"]["max_frame_us"], 50_000);
        assert_eq!(d["performance"]["width"], 1920);
        // Back to the game: the first frame after resume is no frame (the pause).
        c.to("s1", Phase::Running, t + Duration::from_millis(3000));
        c.frame([1920, 1080], t + Duration::from_millis(3010));
        c.frame([1920, 1080], t + Duration::from_millis(3020));
        assert_eq!(c.frames, 62);
        assert!(c.diagnostics("other", t + Duration::from_millis(3030)).is_none());
    }

    #[test]
    fn a_new_session_starts_from_zero_and_gaps_are_not_frames() {
        let t = Instant::now();
        let mut c = Clock::default();
        c.to("s1", Phase::Running, t);
        c.frame([800, 600], t);
        c.frame([800, 600], t + Duration::from_secs(5)); // a hidden tab
        assert_eq!(c.frames, 0);
        c.to("s2", Phase::Running, t + Duration::from_secs(5));
        let d = c.diagnostics("s2", t + Duration::from_secs(6)).unwrap();
        assert_eq!(d["active_ms"], 1000);
        assert!(d.get("performance").is_none());
        c.to("", Phase::Other, t + Duration::from_secs(7));
        assert!(c.diagnostics("s2", t + Duration::from_secs(8)).is_none());
    }

    #[test]
    fn hardware_names_are_cleaned() {
        assert_eq!(clean(" NVIDIA\u{0} RTX 5070 Ti "), "NVIDIA RTX 5070 Ti");
        assert_eq!(clean(&"x".repeat(300)).len(), 128);
    }
}
