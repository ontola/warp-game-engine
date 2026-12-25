//! The machine answering its crew while they wake it: what each step of the
//! start-up sounds, looks and feels like once the switch has moved. The
//! simulation knows switches and speeds; this watches them change and keeps
//! how long ago, for the sounds (`sound.rs`), the lamps and loose parts
//! (`rig.rs`), the displays (`displays.rs`) and the hands (`xr.rs`).
use rotorwash::systems::{EngineState, Lever};
use rotorwash::{mission::Phase, World, TICK_HZ};

/// The pen comes down this long after the step is done, clear of the click.
const PEN_AFTER: f32 = 0.4;
/// Seconds the pen takes over a line.
const PEN_TAKES: f32 = 0.3;
const LAMP_TEST: f32 = 1.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    /// The pen strikes a finished step through.
    Struck,
    /// The rotor brake lets go.
    Brake,
    /// A generator takes over its share of the load.
    Generator(usize),
    /// The stability system tries its servos.
    Servos,
    /// The parking brake lets go.
    Park,
    /// Fuel catches in an engine.
    LightOff(usize),
    /// A display comes up, in this seat and on this side.
    Display(usize, usize),
    /// The machine has caught up and the crew can go on: the lever wants
    /// moving, the displays want switching on, the rotor is up to speed.
    Ready,
}

#[derive(Clone, Copy)]
struct Seen { dc: bool, brake: bool, gens: [bool; 2], sas: bool, park: bool, burning: [bool; 2], displays: [[bool; 2]; 2], wanted: bool }

pub struct Wake {
    seen: Option<Seen>,
    /// What happened in the last tick.
    pub cues: Vec<Cue>,
    /// Seconds since the pen touched each step of the checklist.
    struck: Vec<f32>,
    /// Seconds since the battery came on, a generator, and the servos' test.
    power: f32,
    load: f32,
    servos: f32,
    /// Fuel pressure behind the boost pump, 0..1.
    pub fuel: f32,
}

impl Default for Wake {
    fn default() -> Self { Self { seen: None, cues: Vec::new(), struck: Vec::new(), power: 99.0, load: 99.0, servos: 99.0, fuel: 1.0 } }
}

impl Wake {
    /// After every tick of the simulation. A new sortie starts from the
    /// default: what is on by then came on unseen.
    pub fn tick(&mut self, world: &World) {
        let dt = 1.0 / TICK_HZ;
        let s = &world.systems;
        let now = Seen { dc: s.dc(), brake: s.rotor_brake, gens: [s.generator(0), s.generator(1)], sas: s.sas && s.dc(), park: s.park_brake,
            burning: [0, 1].map(|i| matches!(s.engines[i].state, EngineState::Lighting | EngineState::Running)),
            displays: [0, 1].map(|seat| [0, 1].map(|side| s.mfd_on(seat, side))), wanted: world.next_switch().is_some() };
        self.cues.clear();
        let pumping = s.boost_pump && now.dc;
        let Some(was) = self.seen.replace(now) else {
            self.struck = world.progress.done.iter().map(|d| if *d { 99.0 } else { -PEN_AFTER }).collect();
            self.fuel = f32::from(pumping);
            return;
        };
        for age in [&mut self.power, &mut self.load, &mut self.servos] { *age += dt; }
        self.fuel = (self.fuel + if pumping { dt / 1.6 } else { -dt / 2.5 }).clamp(0.0, 1.0);
        for (age, _) in self.struck.iter_mut().zip(&world.progress.done).filter(|(_, done)| **done) {
            if *age < 0.0 && *age + dt >= 0.0 { self.cues.push(Cue::Struck); }
            *age += dt;
        }
        if world.crashed { return; }
        if now.dc && !was.dc { self.power = 0.0; }
        if was.brake && !now.brake { self.cues.push(Cue::Brake); }
        if was.park && !now.park { self.cues.push(Cue::Park); }
        if now.sas && !was.sas { self.servos = 0.0; self.cues.push(Cue::Servos); }
        for i in 0..2 {
            if now.gens[i] && !was.gens[i] { self.load = 0.0; self.cues.push(Cue::Generator(i)); }
            if now.burning[i] && !was.burning[i] { self.cues.push(Cue::LightOff(i)); }
            for side in 0..2 { if now.displays[i][side] && !was.displays[i][side] { self.cues.push(Cue::Display(i, side)); } }
        }
        if now.wanted && !was.wanted { self.cues.push(Cue::Ready); }
    }

    /// How far the pen has come through step `k`, 0..1.
    pub fn stroke(&self, k: usize) -> f32 { self.struck.get(k).map_or(1.0, |age| (age / PEN_TAKES).clamp(0.0, 1.0)) }

    pub fn lamp_test(&self) -> bool { self.power < LAMP_TEST }

    /// Whether a lamp the simulation has at `lit` burns: all of them for the
    /// lamp test, none for a blink as the load moves to another generator.
    pub fn lamp(&self, lit: bool) -> bool { (lit || self.lamp_test()) && !self.dip() }

    /// The supply dips twice when a generator comes on.
    pub fn dip(&self) -> bool { self.load < 0.24 && (self.load / 0.06) as u32 % 2 == 0 }

    /// How far the stick jumps in the servos' test, right and forward.
    pub fn servo_kick(&self) -> [f32; 2] {
        let t = self.servos;
        if t > 1.2 { return [0.0; 2]; }
        // One axis after the other, there and back.
        let kick = |t: f32| if (0.0..0.4).contains(&t) { (t / 0.4 * std::f32::consts::TAU).sin() } else { 0.0 };
        [kick(t - 0.1), kick(t - 0.6)]
    }

    /// How hard the parked airframe shakes, 0..1: a little with the APU, most
    /// while the rotor passes half speed, and calm again at full.
    pub fn shake(world: &World) -> f32 {
        if world.crashed || !world.on_ground { return 0.0; }
        let nr = world.systems.nr.clamp(0.0, 1.0);
        (4.0 * nr * (1.0 - nr)).powi(2).max(0.12 * world.systems.apu).max(0.10 * nr)
    }

    /// What the crew waits for, by name and progress, or the lever that wants
    /// moving now.
    pub fn waiting(world: &World) -> Option<Waiting> {
        if world.progress.phase != Phase::StartUp { return None; }
        let s = &world.systems;
        if s.apu_switch && s.apu > 0.0 && !s.apu_running() { return Some(Waiting::For("APU", s.apu)); }
        for (i, e) in s.engines.iter().enumerate() {
            match e.state {
                EngineState::Cranking if s.levers[i] == Lever::Off && e.ng > 0.2 => return Some(Waiting::Lever(i)),
                EngineState::Cranking | EngineState::Lighting => return Some(Waiting::For(["ENG 1", "ENG 2"][i], e.ng)),
                _ => {}
            }
        }
        (s.levers.contains(&Lever::Fly) && s.nr < 0.97).then_some(Waiting::For("ROTOR", s.nr))
    }
}

pub enum Waiting { For(&'static str, f32), Lever(usize) }

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use rotorwash::cockpit::{Cockpit, Seat};
    use rotorwash::mission::{Definition, Plan};
    use rotorwash::SeatInput;

    struct Flat;
    impl rotorwash::flight::Ground for Flat { fn height(&self, _: f32, _: f32) -> f32 { 0.0 } }

    /// Every step of the start-up answers with more than the switch's click.
    #[test]
    fn each_step_of_the_start_up_answers() {
        let read = |name: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data").join(name)).unwrap();
        let base = Vec3::Y * (0.02 - rotorwash::flight::Airframe::default().wheels[0].y);
        let mut world = World::new(Cockpit::read(&read("cockpit.luau")).unwrap(), Plan::place(&Definition::read(&read("mission.luau")).unwrap(), base, 0.0, |_, _| 0.0));
        let mut wake = Wake::default();
        let mut heard = Vec::new();
        let mut wait = 0;
        let (mut tested, mut waited) = (false, Vec::new());
        for _ in 0..(150.0 * TICK_HZ) as usize {
            let mut input = [SeatInput::default(); 2];
            wait += 1;
            // Half a second between switches, as a hand needs.
            if let Some((seat, id)) = world.next_switch().filter(|_| wait > 60) { input[seat.index()].press = world.cockpit.find(seat, id); wait = 0; }
            world.tick(input, &Flat);
            wake.tick(&world);
            tested |= wake.lamp_test();
            if let Some(Waiting::For(name, _)) = Wake::waiting(&world) { if waited.last() != Some(&name) { waited.push(name); } }
            heard.extend(wake.cues.iter().copied());
        }
        assert!(world.flying == Some(Seat::Pilot) && world.on_ground, "{}", world.state_json());
        let times = |cue: Cue| heard.iter().filter(|c| **c == cue).count();
        for cue in [Cue::Brake, Cue::Generator(0), Cue::Generator(1), Cue::Servos, Cue::Park, Cue::LightOff(0), Cue::LightOff(1), Cue::Display(0, 0), Cue::Display(1, 1)] { assert_eq!(times(cue), 1, "{cue:?} in {heard:?}"); }
        assert_eq!(times(Cue::Struck), world.progress.done.iter().filter(|d| **d).count());
        // The displays, two levers to idle, the next engine, generators, SAS.
        assert!((5..=8).contains(&times(Cue::Ready)), "{heard:?}");
        assert!(tested && wake.fuel == 1.0 && wake.stroke(0) == 1.0);
        assert_eq!(waited, ["APU", "ENG 1", "ENG 2", "ROTOR"]);
        // A sortie that starts running is silent.
        let mut hot = Wake::default();
        let world = world.hot();
        for _ in 0..3 { hot.tick(&world); }
        assert!(hot.cues.is_empty() && !hot.lamp_test() && hot.stroke(3) == 1.0);
    }
}
