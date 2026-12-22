//! A played scenario for the native profiler: phases in which every seat acts
//! at once, unlike a playtest script, which drives one seat per step.
//!
//! ```json
//! { "phases": [
//!     { "name": "idle", "warmup": 240, "frames": 180 },
//!     { "name": "fight", "warmup": 120, "frames": 300,
//!       "setup": ["lua state.cutscenes=false"],
//!       "every": 60, "repeat": ["lua state.heal()"],
//!       "seats": [{ "mv": [0, 1], "hold": ["LT"], "tap": ["RT"], "tap_every": 30 }],
//!       "check": ["lua assert(state.shots>0)"] }
//!   ] }
//! ```
//!
//! `setup`, `repeat` and `check` are debug commands (`Game::script_command`);
//! a failing one fails the run, so a scenario that stopped doing its work is
//! never measured as if it did. Seats beyond the list idle.
use crate::{script::button, Buttons, Controls, Game};
use render::Gpu;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tour {
    pub phases: Vec<Phase>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    pub name: String,
    /// Frames played before the samples start.
    pub warmup: u32,
    pub frames: u32,
    #[serde(default)]
    pub setup: Vec<String>,
    /// Run `repeat` every this many frames; 0 never.
    #[serde(default)]
    pub every: u32,
    #[serde(default)]
    pub repeat: Vec<String>,
    #[serde(default)]
    pub seats: Vec<Seat>,
    /// Run after the last frame.
    #[serde(default)]
    pub check: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Seat {
    pub mv: [f32; 2],
    pub look: [f32; 2],
    pub hold: Vec<String>,
    /// Pressed for one frame every `tap_every` frames.
    pub tap: Vec<String>,
    pub tap_every: u32,
}

impl Seat {
    fn controls(&self, frame: u32) -> Result<Controls, String> {
        let mask = |names: &[String]| names.iter().try_fold(0, |m, n| Ok::<_, String>(m | button(n)?));
        let tap = if self.tap_every > 0 && frame % self.tap_every == 0 { mask(&self.tap)? } else { 0 };
        let hold = mask(&self.hold)?;
        let held = hold | tap;
        Ok(Controls {
            mv: self.mv,
            look: self.look,
            triggers: [Buttons::LEFT_TRIGGER, Buttons::RIGHT_TRIGGER].map(|b| f32::from(held & b != 0)),
            held: Buttons(held),
            pressed: Buttons(if frame == 0 { held } else { tap }),
            ..Default::default()
        })
    }
}

impl Phase {
    fn run(&self, game: &mut dyn Game, commands: &[String]) -> Result<(), String> {
        for c in commands {
            game.script_command(c).map_err(|e| format!("{}: {c}: {e}", self.name))?;
        }
        Ok(())
    }

    /// Every seat's controls for `frame`, after the commands due on it.
    pub fn drive(&self, game: &mut dyn Game, frame: u32) -> Result<Vec<Controls>, String> {
        if frame == 0 { self.run(game, &self.setup)?; }
        if self.every > 0 && frame % self.every == 0 { self.run(game, &self.repeat)?; }
        let mut controls = vec![Controls::default(); game.local_players()];
        for (c, seat) in controls.iter_mut().zip(&self.seats) { *c = seat.controls(frame)?; }
        Ok(controls)
    }

    pub fn finish(&self, game: &mut dyn Game) -> Result<(), String> { self.run(game, &self.check) }
}

/// Play every phase in order; one native profile report per phase.
pub fn profile(game: &mut dyn Game, gpu: &Gpu, size: [u32; 2], tick_hz: f32, tour: &Tour) -> Result<serde_json::Value, String> {
    let mut phases = Vec::new();
    for p in &tour.phases {
        let report = crate::profile::bench_driven(game, gpu, size, p.warmup, p.frames, tick_hz, &mut |game, frame| p.drive(game, frame))?;
        p.finish(game)?;
        phases.push(serde_json::json!({"name": p.name, "report": report}));
    }
    Ok(serde_json::json!({"schema": "warp.native-profile-tour.v1", "size": size, "phases": phases}))
}
