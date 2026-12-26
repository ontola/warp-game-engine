//! Electrics, APU, the two turboshafts and the rotor drive: what the start-up
//! procedure works through. Simplified from a modern twin-engine attack
//! helicopter so each switch has one clear job and wrong orders fail with a
//! caution instead of silently.
use serde::Serialize;

/// Engine power lever.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Lever { #[default] Off, Idle, Fly }

impl Lever {
    pub fn up(self) -> Self { match self { Lever::Off => Lever::Idle, _ => Lever::Fly } }
    pub fn down(self) -> Self { match self { Lever::Fly => Lever::Idle, _ => Lever::Off } }
    pub fn index(self) -> usize { self as usize }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum EngineState { #[default] Off, Cranking, Lighting, Running, Failed }

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Engine {
    pub state: EngineState,
    /// Gas generator speed, 1 = 100 %.
    pub ng: f32,
    /// Turbine gas temperature, °C.
    pub tgt: f32,
    /// Starter engaged (seconds left before it times out).
    pub starter: f32,
    /// Torque delivered to the rotor, 1 = this engine's maximum.
    pub torque: f32,
}

/// Cautions shown on the up-front display and the master caution lamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub enum Caution {
    ApuFuel, ApuNoPower, StartNoAir, StartLeverNotOff, RotorBrakeOn, HotStart1, HotStart2,
    EngineFailure, Gen1Off, Gen2Off, LowRotor, HighRotor, SasOff, ParkBrake, Eng1Out, Eng2Out,
}

impl Caution {
    pub fn text(self) -> &'static str {
        match self {
            Caution::ApuFuel => "APU: NO FUEL - BOOST PUMP ON",
            Caution::ApuNoPower => "APU: NO DC POWER - BATT ON",
            Caution::StartNoAir => "START: NO AIR - APU NOT RUNNING",
            Caution::StartLeverNotOff => "START: POWER LEVER MUST BE OFF",
            Caution::RotorBrakeOn => "ROTOR BRAKE ON",
            Caution::HotStart1 => "ENG 1 HOT START - LEVER OFF",
            Caution::HotStart2 => "ENG 2 HOT START - LEVER OFF",
            Caution::EngineFailure => "ENGINE 1 FAILURE",
            Caution::Gen1Off => "GEN 1 OFF",
            Caution::Gen2Off => "GEN 2 OFF",
            Caution::LowRotor => "LOW ROTOR RPM",
            Caution::HighRotor => "HIGH ROTOR RPM",
            Caution::SasOff => "SAS OFF",
            Caution::ParkBrake => "PARK BRAKE SET",
            Caution::Eng1Out => "ENG 1 OUT",
            Caution::Eng2Out => "ENG 2 OUT",
        }
    }
    /// Warnings (red) as opposed to cautions (amber).
    pub fn warning(self) -> bool { matches!(self, Caution::EngineFailure | Caution::HotStart1 | Caution::HotStart2 | Caution::LowRotor | Caution::Eng1Out | Caution::Eng2Out) }
}

#[derive(Clone, Debug, Serialize)]
pub struct Systems {
    pub battery: bool,
    pub boost_pump: bool,
    pub apu_switch: bool,
    /// APU speed 0..1.
    pub apu: f32,
    pub rotor_brake: bool,
    pub gens: [bool; 2],
    pub levers: [Lever; 2],
    pub engines: [Engine; 2],
    pub sas: bool,
    pub anti_collision: bool,
    pub nav_lights: bool,
    pub park_brake: bool,
    pub master_arm: bool,
    pub gun: bool,
    /// Multifunction displays per seat (left, right): switched on.
    pub mfd: [[bool; 2]; 2],
    /// Seconds of AC power the displays have had (they boot in 3 s).
    pub avionics: f32,
    /// Rotor speed, 1 = 100 %.
    pub nr: f32,
    /// Shot up so badly that engine 1 gives nothing. The other then gives all it
    /// has, enough to fly on, until the damage has worn off.
    pub shot_up: bool,
    /// Cautions active this tick, sorted.
    pub cautions: Vec<Caution>,
    /// Cautions from a refused action, shown for a few seconds.
    #[serde(skip)]
    pub transient: Vec<(Caution, f32)>,
    pub master_caution: bool,
    /// Cautions present when the crew last pressed the master caution lamp.
    #[serde(skip)]
    acknowledged: Vec<Caution>,
}

impl Default for Systems {
    fn default() -> Self {
        Self { battery: false, boost_pump: false, apu_switch: false, apu: 0.0, rotor_brake: true, gens: [false; 2], levers: [Lever::Off; 2],
            engines: [Engine { tgt: 15.0, ..Default::default() }; 2], sas: false, anti_collision: false, nav_lights: false, park_brake: true, master_arm: false, gun: false,
            mfd: [[false; 2]; 2], avionics: 0.0, nr: 0.0, shot_up: false, cautions: Vec::new(), transient: Vec::new(), master_caution: false, acknowledged: Vec::new() }
    }
}

pub const AMBIENT_C: f32 = 15.0;

fn approach(x: f32, target: f32, rate: f32, dt: f32) -> f32 {
    if x < target { (x + rate * dt).min(target) } else { (x - rate * dt).max(target) }
}

impl Systems {
    /// A ready aircraft: rotor turning at 100 %, everything on (tests, `--hot`).
    pub fn running() -> Self {
        let mut s = Self { battery: true, boost_pump: true, rotor_brake: false, gens: [true; 2], levers: [Lever::Fly; 2], sas: true, anti_collision: true,
            nav_lights: true, park_brake: false, mfd: [[true; 2]; 2], avionics: 10.0, nr: 1.0, ..Default::default() };
        for e in &mut s.engines { *e = Engine { state: EngineState::Running, ng: 0.9, tgt: 640.0, starter: 0.0, torque: 0.3 }; }
        s
    }
    pub fn apu_running(&self) -> bool { self.apu >= 0.95 }
    pub fn generator(&self, i: usize) -> bool { self.gens[i] && self.engines[i].state == EngineState::Running && self.engines[i].ng > 0.6 }
    /// AC bus: the APU generator or either engine generator.
    pub fn ac(&self) -> bool { self.apu_running() || self.generator(0) || self.generator(1) }
    /// DC bus: the battery, or AC through the transformer-rectifiers.
    pub fn dc(&self) -> bool { self.battery || self.ac() }
    /// Displays and lamps that need AC are up and booted.
    pub fn avionics_up(&self) -> bool { self.ac() && self.avionics >= 3.0 }
    pub fn mfd_on(&self, seat: usize, side: usize) -> bool { self.avionics_up() && self.mfd[seat][side] }

    fn refuse(&mut self, c: Caution) {
        if let Some(t) = self.transient.iter_mut().find(|t| t.0 == c) { t.1 = 4.0; } else { self.transient.push((c, 4.0)); }
    }

    /// The crew presses an engine's start button.
    pub fn start(&mut self, i: usize) {
        if !self.dc() { return; }
        if !self.apu_running() { self.refuse(Caution::StartNoAir); return; }
        if self.levers[i] != Lever::Off { self.refuse(Caution::StartLeverNotOff); return; }
        let e = &mut self.engines[i];
        if matches!(e.state, EngineState::Off | EngineState::Failed) && e.ng < 0.15 {
            e.state = EngineState::Cranking;
            e.starter = 40.0;
        }
    }

    pub fn set_lever(&mut self, i: usize, lever: Lever) {
        let was = self.levers[i];
        self.levers[i] = lever;
        let e = &mut self.engines[i];
        if was == Lever::Off && lever != Lever::Off && e.state == EngineState::Cranking {
            // Fuel and ignition: too early and the turbine overheats.
            if e.ng < 0.12 { e.state = EngineState::Failed; e.starter = 0.0; e.tgt = 940.0; } else { e.state = EngineState::Lighting; }
        }
        if lever == Lever::Off && matches!(e.state, EngineState::Lighting | EngineState::Running) { e.state = EngineState::Off; }
        if lever == Lever::Off && e.state == EngineState::Failed { e.state = EngineState::Off; }
    }

    pub fn acknowledge(&mut self) { self.acknowledged = self.cautions.clone(); self.master_caution = false; }

    /// Advance by `dt` with the rotor loaded by collective `collective`.
    pub fn step(&mut self, dt: f32, collective: f32, airborne: bool) {
        // APU: fuel from the boost pump, a battery to crank it.
        let apu_on = self.apu_switch && self.dc() && self.boost_pump;
        if self.apu_switch && !self.boost_pump && self.apu < 0.05 { self.refuse(Caution::ApuFuel); }
        if self.apu_switch && !self.dc() { self.refuse(Caution::ApuNoPower); }
        self.apu = if apu_on { approach(self.apu, 1.0, 1.0 / 11.0, dt) } else { approach(self.apu, 0.0, 1.0 / 6.0, dt) };

        // Gas generators.
        let air = self.apu_running();
        let mut torque_max = 0.0;
        for i in 0..2 {
            let lever = self.levers[i];
            let e = &mut self.engines[i];
            if e.starter > 0.0 { e.starter -= dt; }
            match e.state {
                EngineState::Cranking => {
                    if air && e.starter > 0.0 { e.ng = approach(e.ng, 0.26, 0.032, dt); } else { e.state = EngineState::Off; e.starter = 0.0; }
                    e.tgt = approach(e.tgt, AMBIENT_C + 40.0, 10.0, dt);
                }
                EngineState::Lighting => {
                    let assist = if air && e.starter > 0.0 { 0.055 } else { 0.0 };
                    e.ng = approach(e.ng, 0.7, 0.012 + assist, dt);
                    // Light-off spike, then settling.
                    let peak = if e.ng < 0.5 { 780.0 } else { 560.0 };
                    e.tgt = approach(e.tgt, peak, 180.0, dt);
                    if e.ng >= 0.6 { e.state = EngineState::Running; e.starter = 0.0; }
                    if e.ng < 0.18 && assist == 0.0 { e.state = EngineState::Failed; }
                }
                EngineState::Running => {
                    let out = self.shot_up && i == 0;
                    let target = if out { 0.3 } else { match lever { Lever::Fly => 0.86 + 0.12 * e.torque, Lever::Idle => 0.69, Lever::Off => 0.0 } };
                    e.ng = approach(e.ng, target, if out { 0.3 } else { 0.08 }, dt);
                    let tgt = if out { 910.0 } else { 520.0 + 300.0 * e.torque + if lever == Lever::Fly { 60.0 } else { 0.0 } };
                    e.tgt = approach(e.tgt, tgt, 60.0, dt);
                    torque_max += match lever { _ if out => 0.0, Lever::Fly if self.shot_up => 1.24, Lever::Fly => 0.62, Lever::Idle => 0.12, Lever::Off => 0.0 };
                }
                EngineState::Off | EngineState::Failed => {
                    e.ng = approach(e.ng, 0.0, 0.05, dt);
                    e.tgt = approach(e.tgt, AMBIENT_C, if e.tgt > 400.0 { 40.0 } else { 12.0 }, dt);
                    e.torque = 0.0;
                }
            }
        }
        if self.engines[0].state == EngineState::Failed && self.engines[0].tgt > 850.0 { self.refuse(Caution::HotStart1); }
        if self.engines[1].state == EngineState::Failed && self.engines[1].tgt > 850.0 { self.refuse(Caution::HotStart2); }

        // Rotor: the governor holds 100 % Nr in FLY (about 68 % at idle) within
        // the torque the engines have. The brake holds a stopped rotor.
        let load = crate::flight::rotor_load(collective, self.nr);
        let running: Vec<usize> = (0..2).filter(|&i| self.engines[i].state == EngineState::Running && self.levers[i] != Lever::Off && !(self.shot_up && i == 0)).collect();
        let fly = running.iter().any(|&i| self.levers[i] == Lever::Fly);
        let target = if fly { 1.0 } else if !running.is_empty() { 0.68 } else { 0.0 };
        let mut drive = 0.0;
        if !running.is_empty() && !self.rotor_brake {
            let want = load + (target - self.nr) * 4.0;
            drive = want.clamp(0.0, torque_max);
            let share = drive / running.len() as f32;
            for &i in &running {
                let per = match self.levers[i] { Lever::Fly if self.shot_up => 1.24, Lever::Fly => 0.62, _ => 0.12 };
                self.engines[i].torque = (share / per).clamp(0.0, 1.0);
            }
        }
        for i in 0..2 { if !running.contains(&i) { self.engines[i].torque = 0.0; } }
        let brake = if self.rotor_brake { 1.2 } else { 0.0 };
        let net = drive - load - brake * self.nr.signum();
        // Rotor inertia: about 9 s from rest to 100 % with full torque spare.
        self.nr = (self.nr + net / 4.5 * dt).max(0.0);
        if self.rotor_brake && self.nr < 0.02 { self.nr = 0.0; }

        // Displays boot once AC is up.
        self.avionics = if self.ac() { self.avionics + dt } else { 0.0 };

        // Cautions.
        let mut c = Vec::new();
        if self.dc() {
            if self.shot_up { c.push(Caution::EngineFailure); }
            if self.rotor_brake && !running.is_empty() { c.push(Caution::RotorBrakeOn); }
            for i in 0..2 {
                if !self.generator(i) && self.engines[i].state == EngineState::Running { c.push(if i == 0 { Caution::Gen1Off } else { Caution::Gen2Off }); }
            }
            if fly && self.nr < 0.92 && airborne { c.push(Caution::LowRotor); }
            if self.nr > 1.08 { c.push(Caution::HighRotor); }
            if !self.sas && self.nr > 0.5 { c.push(Caution::SasOff); }
            if self.park_brake && self.nr > 0.9 { c.push(Caution::ParkBrake); }
            if airborne {
                if self.engines[0].state != EngineState::Running { c.push(Caution::Eng1Out); }
                if self.engines[1].state != EngineState::Running { c.push(Caution::Eng2Out); }
            }
            for t in &mut self.transient { t.1 -= dt; }
            self.transient.retain(|t| t.1 > 0.0);
            c.extend(self.transient.iter().map(|t| t.0));
        } else {
            self.transient.clear();
        }
        c.sort();
        c.dedup();
        if c.iter().any(|x| !self.acknowledged.contains(x)) { self.master_caution = true; }
        self.acknowledged.retain(|x| c.contains(x));
        if c.is_empty() { self.master_caution = false; }
        self.cautions = c;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Systems, seconds: f32) { for _ in 0..(seconds * 120.0) as usize { s.step(1.0 / 120.0, 0.0, false); } }

    fn start_engine(s: &mut Systems, i: usize) {
        s.start(i);
        run(s, 6.0);
        assert!(s.engines[i].ng > 0.18, "ng {}", s.engines[i].ng);
        s.set_lever(i, Lever::Idle);
        run(s, 15.0);
        assert_eq!(s.engines[i].state, EngineState::Running);
    }

    #[test]
    fn the_cold_start_brings_the_rotor_to_100_percent() {
        let mut s = Systems::default();
        s.battery = true;
        s.boost_pump = true;
        s.apu_switch = true;
        run(&mut s, 12.0);
        assert!(s.apu_running());
        assert!(s.ac());
        s.rotor_brake = false;
        start_engine(&mut s, 0);
        start_engine(&mut s, 1);
        assert!((s.nr - 0.68).abs() < 0.05, "idle nr {}", s.nr);
        s.gens = [true; 2];
        s.apu_switch = false;
        s.set_lever(0, Lever::Fly);
        s.set_lever(1, Lever::Fly);
        run(&mut s, 12.0);
        assert!((s.nr - 1.0).abs() < 0.02, "fly nr {}", s.nr);
        assert!(s.ac() && !s.apu_running());
        assert!(s.avionics_up());
    }

    #[test]
    fn wrong_orders_raise_cautions_and_do_nothing() {
        let mut s = Systems::default();
        s.battery = true;
        s.start(0);
        run(&mut s, 0.1);
        assert!(s.cautions.contains(&Caution::StartNoAir));
        assert_eq!(s.engines[0].state, EngineState::Off);
        s.apu_switch = true;
        run(&mut s, 0.1);
        assert!(s.cautions.contains(&Caution::ApuFuel));
        assert!(s.master_caution);
        s.acknowledge();
        assert!(!s.master_caution);
    }

    #[test]
    fn lighting_too_early_is_a_hot_start() {
        let mut s = Systems { battery: true, boost_pump: true, apu_switch: true, rotor_brake: false, ..Default::default() };
        run(&mut s, 12.0);
        s.start(1);
        run(&mut s, 0.5);
        s.set_lever(1, Lever::Idle);
        run(&mut s, 0.1);
        assert_eq!(s.engines[1].state, EngineState::Failed);
        assert!(s.cautions.contains(&Caution::HotStart2));
        s.set_lever(1, Lever::Off);
        run(&mut s, 20.0);
        start_engine(&mut s, 1);
    }

    #[test]
    fn the_rotor_brake_holds_the_rotor() {
        let mut s = Systems { battery: true, boost_pump: true, apu_switch: true, ..Default::default() };
        run(&mut s, 12.0);
        start_engine(&mut s, 0);
        assert_eq!(s.nr, 0.0);
        assert!(s.cautions.contains(&Caution::RotorBrakeOn));
    }
}
