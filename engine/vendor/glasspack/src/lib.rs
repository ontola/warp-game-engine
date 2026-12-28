//! Glasspack's engine core: the gas in cylinders, valves and pipes is
//! integrated, and the sound is what leaves them. The C++ in `core` and the
//! engines in `cars` are upstream's, unchanged (see WARP.md).

use std::ffi::{c_int, c_uint};
use std::sync::LazyLock;

unsafe extern "C" {
    fn engine_size() -> c_int;
    fn engine_measure(memory: *mut Block, rate: f32, spec: *const f32, count: c_int, levels: *mut f32) -> c_int;
    fn engine_create(memory: *mut Block, rate: f32, seed: c_uint, spec: *const f32, count: c_int, levels: *const f32) -> *mut Block;
    fn engine_render(e: *mut Block, out: *mut f32, frames: c_int, channels: c_int, rpm: f32, throttle: f32, spark: f32, fuel: f32) -> c_int;
    fn engine_cut(e: *mut Block, share: f32, fuel: f32) -> c_int;
    fn engine_torque(e: *mut Block) -> f32;
    fn engine_peak(e: *mut Block) -> f32;
}

/// The core's memory: it asks for 16-byte alignment.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct Block([u8; 16]);

fn memory() -> Box<[Block]> {
    // SAFETY: a plain size query.
    let bytes = unsafe { engine_size() } as usize;
    vec![Block([0; 16]); bytes.div_ceil(16)].into_boxed_slice()
}

/// Upstream's engines by file name.
const CARS: &[(&str, &str)] = &[
    ("boxer-4", include_str!("../cars/boxer-4.json")),
    ("boxer-4-aircooled", include_str!("../cars/boxer-4-aircooled.json")),
    ("boxer-4-even", include_str!("../cars/boxer-4-even.json")),
    ("flat-6", include_str!("../cars/flat-6.json")),
    ("flat-6-aircooled", include_str!("../cars/flat-6-aircooled.json")),
    ("flat-6-race", include_str!("../cars/flat-6-race.json")),
    ("inline-4", include_str!("../cars/inline-4.json")),
    ("inline-4-cam", include_str!("../cars/inline-4-cam.json")),
    ("inline-4-rally", include_str!("../cars/inline-4-rally.json")),
    ("inline-6", include_str!("../cars/inline-6.json")),
    ("inline-6-classic", include_str!("../cars/inline-6-classic.json")),
    ("inline-6-race", include_str!("../cars/inline-6-race.json")),
    ("v10-highrev", include_str!("../cars/v10-highrev.json")),
    ("v10-sport", include_str!("../cars/v10-sport.json")),
    ("v10-truck", include_str!("../cars/v10-truck.json")),
    ("v12", include_str!("../cars/v12.json")),
    ("v12-classic", include_str!("../cars/v12-classic.json")),
    ("v12-race", include_str!("../cars/v12-race.json")),
    ("v6", include_str!("../cars/v6.json")),
    ("v6-oddfire", include_str!("../cars/v6-oddfire.json")),
    ("v6-sport", include_str!("../cars/v6-sport.json")),
    ("v8", include_str!("../cars/v8.json")),
    ("v8-flat", include_str!("../cars/v8-flat.json")),
    ("v8-flat-race", include_str!("../cars/v8-flat-race.json")),
    ("v8-flat-tourer", include_str!("../cars/v8-flat-tourer.json")),
    ("v8-race", include_str!("../cars/v8-race.json")),
    ("v8-truck", include_str!("../cars/v8-truck.json")),
];

/// Version of the number list in core/engine.h (`ENGINE_VERSION`).
const SPEC_VERSION: f32 = 2.0;

/// Field names of an engine and of a cylinder, in the core's order. Upstream
/// keeps these lists readable as text for exactly this use.
static FIELDS: LazyLock<(Vec<&'static str>, Vec<&'static str>)> = LazyLock::new(|| {
    let (engine, rows) = include_str!("../core/engine.h").split_once("#define ENGINE_ROWS").expect("field lists in engine.h");
    let names = |text: &'static str| text.lines().filter_map(|l| l.strip_prefix("F(")?.split_once(',')).map(|(name, _)| name).collect();
    (names(engine), names(rows))
});

/// An engine's dimensions, loudness and driving habits.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub idle_rpm: f32,
    pub redline_rpm: f32,
    /// While the limiter cuts: share of the firings dropped, and the spark.
    pub limiter_share: f32,
    pub limiter_spark: f32,
    /// Crackle after lifting off: throttle left open, share of the firings
    /// sent out unburnt, spark of the others, longest time (0 for none).
    pub crackle_throttle: f32,
    pub crackle_share: f32,
    pub crackle_spark: f32,
    pub crackle_seconds: f32,
    spec: Vec<f32>,
    /// Gains of exhaust, intake, block and air, and peak torque, at 44.1
    /// and 48 kHz.
    levels: [[f32; 5]; 2],
}

impl Recipe {
    /// One of upstream's engines ([`names`]).
    pub fn named(id: &str) -> Option<Recipe> {
        let (_, text) = CARS.iter().find(|(name, _)| *name == id)?;
        Some(Recipe::parse(text).unwrap_or_else(|e| panic!("glasspack engine {id}: {e}")))
    }

    /// An engine in the format of the files in `cars`, `levels` included.
    pub fn parse(json: &str) -> Result<Recipe, String> {
        let car: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let number = |part: &serde_json::Value, name: &str| part[name].as_f64().map(|v| v as f32).ok_or_else(|| format!("no number `{name}`"));
        let cylinders = car["cylinders"].as_array().ok_or("no `cylinders`")?;
        let mut spec = vec![SPEC_VERSION, cylinders.len() as f32];
        for name in &FIELDS.0 { spec.push(number(&car["engine"], name)?); }
        for row in cylinders {
            for name in &FIELDS.1 { spec.push(number(row, name)?); }
        }
        let mut levels = [[0.0; 5]; 2];
        for (rate, out) in ["44100", "48000"].into_iter().zip(&mut levels) {
            for (name, out) in ["exhaust", "intake", "block", "air", "torque"].into_iter().zip(out) {
                *out = number(&car["levels"][rate], name).map_err(|e| format!("levels at {rate} Hz: {e}"))?;
            }
        }
        let (engine, driving) = (&car["engine"], &car["driving"]);
        Ok(Recipe {
            idle_rpm: number(engine, "idleRpm")?, redline_rpm: number(engine, "redlineRpm")?,
            limiter_share: number(driving, "limiterShare")?, limiter_spark: number(driving, "limiterSpark")?,
            crackle_throttle: number(driving, "crackleThrottle")?, crackle_share: number(driving, "crackleShare")?,
            crackle_spark: number(driving, "crackleSpark")?, crackle_seconds: number(driving, "crackleSeconds")?,
            spec, levels,
        })
    }

    pub fn cylinders(&self) -> usize { self.spec[1] as usize }

    /// How loud each part is and the peak torque, for a recipe's `levels`.
    /// Runs the engine for a second of its own time: a tool's job, not a
    /// game's.
    pub fn measure(&self, rate: u32) -> Option<[f32; 5]> {
        let (mut memory, mut levels) = (memory(), [0.0; 5]);
        // SAFETY: the memory has the size and alignment the core asks for,
        // and it reads `spec` within its length and writes five levels.
        let ok = unsafe { engine_measure(memory.as_mut_ptr(), rate as f32, self.spec.as_ptr(), self.spec.len() as c_int, levels.as_mut_ptr()) };
        (ok == 1).then_some(levels)
    }
}

/// The names [`Recipe::named`] knows.
pub fn names() -> impl Iterator<Item = &'static str> { CARS.iter().map(|c| c.0) }

/// What the driver and the engine management do during one block.
#[derive(Clone, Copy, Debug)]
pub struct Drive {
    /// Crank speed at the end of the block, 0 to 20,000.
    pub rpm: f32,
    pub throttle: f32,
    /// 1 on time, 0.5 or less none, in between late.
    pub spark: f32,
    pub fuel: bool,
}

/// A running engine: mono sound at 44.1 or 48 kHz.
pub struct Engine { memory: Box<[Block]> }

impl Engine {
    /// `rate` is 44,100 or 48,000. None for another rate or for dimensions
    /// outside the core's limits.
    pub fn new(recipe: &Recipe, rate: u32, seed: u32) -> Option<Engine> {
        let levels = &recipe.levels[match rate { 44_100 => 0, 48_000 => 1, _ => return None }];
        let mut memory = memory();
        // SAFETY: as in `measure`; the core keeps no pointer to either list
        // and none into its own memory's address.
        let e = unsafe { engine_create(memory.as_mut_ptr(), rate as f32, seed, recipe.spec.as_ptr(), recipe.spec.len() as c_int, levels.as_ptr()) };
        (!e.is_null()).then_some(Engine { memory })
    }

    fn core(&mut self) -> *mut Block { self.memory.as_mut_ptr() }

    /// Overwrite `out` with the next samples.
    pub fn render(&mut self, out: &mut [f32], d: Drive) {
        let (share, frames) = (|x: f32| if x > 0.0 { x.min(1.0) } else { 0.0 }, out.len() as c_int);
        let rpm = if d.rpm > 0.0 { d.rpm.min(20_000.0) } else { 0.0 };
        // SAFETY: `memory` holds an engine since `new`, `out` has `frames` samples.
        let ok = unsafe { engine_render(self.core(), out.as_mut_ptr(), frames, 1, rpm, share(d.throttle), share(d.spark), d.fuel as u8 as f32) };
        if ok == 0 { out.fill(0.0); }
    }

    /// Drop a `share` (0..1) of the firings, spread over the cylinders. With
    /// `unburnt` they still get their fuel, which may light in the pipe.
    pub fn cut(&mut self, share: f32, unburnt: bool) {
        // SAFETY: `memory` holds an engine since `new`.
        unsafe { engine_cut(self.core(), share, unburnt as u8 as f32); }
    }

    /// Mean crank torque of the last block over the engine's best.
    pub fn torque(&mut self) -> f32 {
        // SAFETY: `memory` holds an engine since `new`.
        unsafe { engine_torque(self.core()) / engine_peak(self.core()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_engine_loads_and_its_stored_levels_are_its_own() {
        assert_eq!(names().count(), 27);
        for id in names() {
            let recipe = Recipe::named(id).unwrap();
            assert!(Engine::new(&recipe, 48_000, 1).is_some() && Engine::new(&recipe, 44_100, 1).is_some(), "{id}");
            // Field order or compiler flags that differ from upstream show here.
            let measured = recipe.measure(48_000).unwrap();
            for (m, stored) in measured.iter().zip(recipe.levels[1]) {
                assert!((m / stored - 1.0).abs() < 1e-3, "{id}: {measured:?}, stored {:?}", recipe.levels[1]);
            }
        }
        assert!(Engine::new(&Recipe::named("v8").unwrap(), 96_000, 1).is_none());
        assert!(Recipe::named("v7").is_none());
    }
}
