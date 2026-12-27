//! What the crew hears: the machine they wake up by hand, switch by switch,
//! and the fight outside the canopy. The sounds are patches in
//! `games/rotorwash/sounds/*.luau` for the engine's synth, plus recordings
//! of impacts, crowds and the two-seat intercom and radio (`radio.rs`).
//! This file only says when they play and lets them follow the simulation.
//!
//! Everything is placed in the aircraft's own frame, so the turbines stay
//! behind the crew whichever way they look or fly.
use audio::synth::{self, CompiledPatch, Ear, Falloff, Handle, Node, Patch, Place, Play, SoundSender, Unit};
use glam::Vec3;
use crate::wake::{Cue, Wake};
use rotorwash::cockpit::{Kind, Seat};
use rotorwash::systems::{Caution, EngineState};
use rotorwash::{Event, World, TICK_HZ, TURRET};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The recordings, and how many of each there are to pick from.
const RECORDED: [(&str, u32); 8] = [("hit", 8), ("slam", 2), ("down", 1), ("crash", 1), ("scream", 4), ("panic", 1), ("chant", 2), ("boo", 1)];
/// Seconds a crowd goes on screaming after a fright, and between two outcries.
const PANIC: [f32; 2] = [7.5, 1.6];
/// More damage than this in one blow slams instead of hits.
const SLAM: f32 = 0.1;

/// The voices that run as long as the sortie does.
struct Machine { apu: Handle, turbines: [Handle; 2], rotor: Handle, wind: Handle, avionics: Handle, pump: Handle }

pub struct Sounds {
    tx: SoundSender,
    pub radio: crate::radio::Radio,
    patches: HashMap<String, Arc<CompiledPatch>>,
    machine: Option<Machine>,
    horn: Option<Handle>,
    /// The alarm of a failed engine with the seconds it sounds, and that of a fall.
    failed: Option<(Handle, f32)>,
    down: Option<Handle>,
    /// What was true last tick, to hear it change.
    caution: bool,
    dc: bool,
    locked: bool,
    /// Whether that was on somebody or something, not on a spot of ground.
    tracked: bool,
    arm: bool,
    vel: Vec3,
    /// How hard the blades slap, eased.
    slap: f32,
    /// The missile or rocket that is flying past has been heard.
    passed: Vec<Vec3>,
    /// Seconds to the next warble of the missile warning.
    threat: f32,
    /// Seconds to the next beep of the ground warning.
    beep: f32,
    plays: u32,
    level: f32,
    /// Duck the machine gently under speech, leaving warning tones alone.
    duck: f32,
    /// The damage last tick: how hard a hit was.
    damage: f32,
    /// The seconds to when the town's people may scream again: all, and a few.
    hush: [f32; 2],
    /// How much of the bursting shells is heard now, see `Impact`.
    bursts: f32,
    /// Seconds to the marchers' next chant.
    chant: f32,
}

impl Sounds {
    pub fn new(tx: SoundSender, dir: &Path) -> Result<Self, String> {
        let mut patches = HashMap::new();
        for name in ["cockpit", "engines", "weapons"] {
            let path = dir.join(format!("{name}.luau"));
            for p in synth::lua::load_file(&path)? { patches.insert(p.name.clone(), Arc::new(p.compile()?)); }
        }
        for (name, n) in RECORDED {
            for i in 1..=n {
                let file = if n == 1 { name.to_string() } else { format!("{name}_{i}") };
                let clip = audio::sfx::load_clip(&dir.join(format!("{file}.ogg")))?;
                let node = Node { unit: Unit::Clip { name: file.clone(), samples: clip.0, looping: false }, inputs: vec![] };
                patches.insert(file.clone(), Arc::new(Patch { name: file, nodes: vec![node], ..Default::default() }.compile()?));
            }
        }
        // A small hard cabin round the crew.
        tx.room(0.35, 0.6, 0.35);
        let radio = crate::radio::Radio::load(dir)?;
        Ok(Self { tx, radio, patches, machine: None, horn: None, failed: None, down: None, caution: false, dc: false, locked: false, tracked: false, arm: false, vel: Vec3::ZERO, slap: 0.0, passed: Vec::new(), threat: 0.0, beep: 0.0, plays: 0, level: 1.0, duck: 0.0, damage: 0.0, bursts: 0.0, hush: [0.0; 2], chant: 0.0 })
    }

    fn play(&mut self, name: &str, params: &[(&str, f32)], play: Play) -> Option<Handle> {
        self.plays += 1;
        let patch = self.patches.get(name)?;
        let mut play = Play { seed: self.plays, ..play };
        if matches!(name, "gun" | "flak" | "burst" | "explosion" | "missile" | "hydra") || name.starts_with("hit_") || name.starts_with("slam_") {
            play.gain *= 1.0 - self.duck * 0.42;
        }
        Some(self.tx.play(patch, params, play))
    }

    /// One of the recordings of this name, never the same twice running and
    /// each time a little higher or lower.
    fn recorded(&mut self, name: &str, play: Play) {
        let n = RECORDED.iter().find(|r| r.0 == name).map_or(1, |r| r.1);
        let file = if n == 1 { name.to_string() } else { format!("{name}_{}", self.plays % n + 1) };
        let pitch = 0.93 + 0.14 * ((self.plays * 37 % 16) as f32 / 15.0);
        self.play(&file, &[], Play { pitch, ..play });
    }

    /// A new sortie: silence, then the machine from cold (or running).
    pub fn restart(&mut self) {
        self.tx.stop_all();
        (self.machine, self.horn, self.failed, self.down, self.locked) = (None, None, None, None, false);
        self.radio.restart();
        self.duck = 0.0;
        (self.hush, self.chant) = ([0.0; 2], 0.0);
        self.caution = false;
    }

    /// How loud all of it is: far away behind the menu, silent while the
    /// headset lies on the table.
    pub fn level(&mut self, level: f32) {
        if level != self.level { self.level = level; self.tx.volume(level); }
    }

    /// After every tick of the simulation. `gaze` is where the listener's
    /// head points and `radio` whether a message came in.
    pub fn tick(&mut self, world: &World, wake: &Wake, seat: Seat, gaze: Vec3, outside: bool, radio: bool, arm: bool) {
        // The end is one bang, cut off (`BANG`): everything else stops at once.
        if world.fatal.is_some() {
            if world.events.iter().any(|e| matches!(e, Event::Crash)) {
                self.restart();
                // Into the limiter: full scale from the first sample to the cut.
                self.play("crash", &[], Play { lfe: 1.0, ..Default::default() }.db(9.0));
            }
            return;
        }
        self.radio.tick(world, &self.tx);
        let sys = &world.systems;
        let forward = gaze.normalize_or(Vec3::NEG_Z);
        let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);
        self.tx.ears(vec![Ear { pos: world.eye(seat).to_array(), right: right.to_array(), forward: forward.to_array() }]);
        if self.machine.is_none() {
            self.dc = sys.dc();
            let mut start = |name: &str, at: Vec3, spread: f32, tune: f32| self.play(name, &[("tune", tune)][..usize::from(name == "turbine")],
                Play { place: Place::At(at.to_array()), spread, falloff: Falloff { reference: 6.0, ..Default::default() }, ..Default::default() }.db(-4.0));
            // The engines sit beside the mast, a hair apart in tune: they beat.
            let (Some(apu), Some(left), Some(right_), Some(rotor), Some(wind), Some(avionics), Some(pump)) = (start("apu", Vec3::new(0.3, 1.4, 3.0), 0.3, 1.0),
                start("turbine", Vec3::new(-1.3, 1.2, 2.2), 0.2, 1.0), start("turbine", Vec3::new(1.3, 1.2, 2.2), 0.2, 1.013),
                start("rotor", Vec3::new(0.0, 2.6, 0.6), 0.6, 1.0), start("wind", Vec3::new(0.0, 0.6, -3.0), 0.8, 1.0), start("avionics", Vec3::new(0.0, -0.4, 0.2), 0.5, 1.0), start("pump", Vec3::new(0.2, -0.7, 1.0), 0.3, 1.0)) else { return };
            self.machine = Some(Machine { apu, turbines: [left, right_], rotor, wind, avionics, pump });
        }
        // How hard the blades bite: the load the aircraft pulls, and the wake
        // it sinks into on a steep approach.
        let pull = ((world.body.vel - self.vel) * TICK_HZ / 9.81 + Vec3::Y).length();
        self.vel = world.body.vel;
        let sink = ((-world.body.vel.y - 2.0) / 5.0).clamp(0.0, 1.0) * ((40.0 - world.body.vel.length()) / 20.0).clamp(0.0, 1.0);
        let slap = if world.on_ground { 0.0 } else { ((pull - 1.35) / 0.9).clamp(0.0, 1.0).max(sink * 0.7) };
        self.slap += (slap - self.slap) * 3.0 / TICK_HZ;
        if let Some(m) = &self.machine {
            let speaking = self.radio.caption.is_some();
            let old = self.duck;
            self.duck = if speaking { (old + 1.0 / (0.055 * TICK_HZ)).min(1.0) }
                else { (old - 1.0 / (0.55 * TICK_HZ)).max(0.0) };
            if old != self.duck {
                let gain = 10f32.powf((-4.0 - 3.5 * self.duck) / 20.0);
                for h in [&m.apu, &m.turbines[0], &m.turbines[1], &m.rotor, &m.wind] { self.tx.gain(h, gain); }
            }
            let set = |h: &Handle, k: &str, v: f32| self.tx.set(h, k, v);
            let open = f32::from(outside);
            for h in [&m.apu, &m.turbines[0], &m.turbines[1], &m.rotor] { set(h, "open", open); }
            let dead = world.crashed;
            set(&m.apu, "speed", if dead { 0.0 } else { sys.apu });
            for (h, e) in m.turbines.iter().zip(&sys.engines) {
                set(h, "ng", if dead { 0.0 } else { e.ng });
                set(h, "heat", if dead { 0.0 } else { ((e.tgt - 60.0) / 600.0).clamp(0.0, 1.0) });
                set(h, "torque", if dead { 0.0 } else { e.torque.clamp(0.0, 1.2) });
                set(h, "spark", f32::from(e.state == EngineState::Cranking && !dead));
            }
            set(&m.rotor, "nr", if dead { 0.0 } else { sys.nr });
            set(&m.rotor, "load", (sys.engines[0].torque + sys.engines[1].torque) * 0.6);
            set(&m.rotor, "slap", self.slap);
            set(&m.wind, "speed", if dead { 0.0 } else { world.body.vel.length() });
            set(&m.pump, "on", f32::from(sys.boost_pump && sys.dc() && !dead));
            set(&m.pump, "fuel", wake.fuel);
            set(&m.avionics, "on", f32::from(sys.dc()) * 0.35 + f32::from(sys.ac()) * 0.65);
        }

        // The hands, and what the cockpit answers.
        let near = |at: Vec3| Play { place: Place::At(at.to_array()), falloff: Falloff { reference: 1.0, ..Default::default() }, reverb: 0.25, ..Default::default() };
        if sys.dc() != self.dc {
            self.dc = sys.dc();
            self.play("contactor", &[], near(Vec3::new(0.0, -0.3, 1.2)).db(-2.0));
        }
        for cue in &wake.cues {
            let (name, side, at, db) = match *cue {
                // On the board beside this seat's right knee.
                Cue::Struck => ("pen", 0.0, world.cockpit.eye(seat) + Vec3::new(0.25, -0.5, -0.4), -7.0),
                Cue::Brake => ("brake_release", 0.0, Vec3::new(0.0, 1.9, 0.7), 1.0),
                Cue::Generator(i) => ("generator", 0.0, Vec3::new(i as f32 - 0.5, 0.2, 1.3), -2.0),
                Cue::Servos => ("servos", 0.0, Vec3::new(0.0, -0.3, 0.2), -4.0),
                Cue::Park => ("park_release", 0.0, Vec3::new(0.0, -1.2, 0.0), 0.0),
                Cue::LightOff(i) => ("light_off", 0.0, Vec3::new(i as f32 * 2.6 - 1.3, 1.2, 2.2), 6.0),
                Cue::Display(whose, side) => ("display", side as f32, world.cockpit.eye(Seat::from_index(whose)) + Vec3::new(side as f32 * 0.3 - 0.15, -0.4, -0.6), -7.0),
                Cue::Ready => ("ready", 0.0, world.cockpit.eye(seat) - Vec3::Z * 0.6, -6.0),
            };
            self.play(name, &[("side", side)][..usize::from(name == "display")], near(at).db(db));
        }
        // One blow, one sound, however much it breaks; and as hard as it was.
        let blow = world.damage - self.damage;
        self.damage = world.damage;
        for e in &world.events {
            let local = |p: Vec3| world.body.rot.inverse() * (p - world.body.pos);
            let far = |p: Vec3, reference: f32, db: f32| Play { place: Place::At(local(p).to_array()), sound_delay: true, reverb: 0.05,
                falloff: Falloff { reference, max: 6000.0, ..Default::default() }, occlusion: if outside { 0.0 } else { 0.35 }, ..Default::default() }.db(db);
            match *e {
                Event::Touched { seat, side } => if let Some(d) = world.cockpit.display(Seat::from_index(seat), side) { self.play("switch_key", &[], near(d.at.into()).db(-5.0)); },
                Event::Click { switch, .. } | Event::Refused { switch, .. } => {
                    let Some(sw) = world.cockpit.switches.get(switch) else { continue };
                    let name = match sw.kind {
                        _ if matches!(e, Event::Refused { .. }) => "switch_dead",
                        Kind::Lever => "switch_lever",
                        Kind::Guarded => "switch_guard",
                        Kind::Key | Kind::Button => "switch_key",
                        Kind::Grip => continue,
                        _ => "switch_toggle",
                    };
                    self.play(name, &[], near(Vec3::from(sw.at)).db(-3.0));
                }
                Event::Shot { .. } => { self.play("gun", &[], Play { place: Place::At(TURRET.to_array()), spread: 0.4, lfe: 0.4, falloff: Falloff { reference: 6.0, ..Default::default() }, ..Default::default() }.db(-4.0)); }
                Event::Launch { .. } => { self.play("missile", &[], Play { place: Place::At([1.5, -0.6, -4.0]), spread: 0.5, lfe: 0.5, falloff: Falloff { reference: 6.0, ..Default::default() }, ..Default::default() }.db(-1.0)); }
                Event::Hydra { .. } => { self.play("hydra", &[], Play { place: Place::At([1.2, -0.6, -2.5]), spread: 0.5, lfe: 0.35, falloff: Falloff { reference: 6.0, ..Default::default() }, ..Default::default() }.db(-3.0)); }
                Event::Armed { .. } => { self.play("mark", &[], near(Vec3::new(0.0, 0.6, -1.0))); }
                Event::Rocket { pos } => { self.play("missile", &[], far(pos, 70.0, 0.0)); }
                Event::Incoming { pos } => { self.threat = 0.0; self.play("missile", &[], far(pos, 110.0, 0.0)); }
                Event::Pointed { .. } | Event::SpotTagged { .. } => { self.play("mark", &[], Play::default()); }
                Event::Learnt => { self.play("lock", &[], Play::default().db(-2.0)); }
                Event::Caught => { self.play("mark", &[], Play::default().db(3.0)); }
                Event::Shaken { .. } => { self.play("lock", &[], Play::default().db(-6.0)); }
                Event::RocketBurst { pos } => { self.play("explosion", &[], far(pos, 150.0, 2.0)); }
                Event::Burst { pos } => { self.play("explosion", &[], far(pos, 190.0, 3.0)); }
                Event::Impact { pos, hit } => {
                    // Of a burst that comes down together not every round is heard.
                    if self.bursts < 0.4 {
                        self.bursts += 0.1;
                        let away = pos.distance(world.body.pos);
                        let on = if hit { 2.0 } else if world.plan.houses.near(pos, pos, 9.0).next().is_some() { 1.0 } else { 0.0 };
                        self.play("burst", &[("on", on), ("far", (away / 1400.0).min(1.0))], far(pos, 75.0, 2.0));
                    }
                }
                Event::Destroyed { target } => { let p = world.plan.targets[target].pos; self.play("explosion", &[], far(p, 160.0, 2.0)); }
                Event::TeamShot { pos } => { self.play("flak", &[], far(pos, 40.0, -6.0)); }
                Event::EnemyShot { target } => { let p = world.plan.targets[target].pos; self.play("flak", &[], far(p, 50.0, 0.0)); }
                // Close and all round: it is their own machine that breaks.
                Event::Hit { pos } => {
                    let (name, db) = if blow > SLAM { ("slam", 3.0) } else { ("hit", 2.0) };
                    self.recorded(name, Play { place: Place::At(local(pos).to_array()), spread: 0.6, lfe: 0.5, falloff: Falloff { reference: 8.0, ..Default::default() }, ..Default::default() }.db(db));
                }
                Event::Scrape { pos, .. } => { self.play("scrape", &[], Play { place: Place::At(local(pos).to_array()), falloff: Falloff { reference: 8.0, ..Default::default() }, ..Default::default() }); }
                Event::Branches { pos, bite } => { self.play("branches", &[("bite", bite)], Play { place: Place::At(local(pos).to_array()), falloff: Falloff { reference: 8.0, ..Default::default() }, ..Default::default() }.db(-6.0 + 9.0 * bite)); }
                Event::Splinters { pos } => { self.play("splinter", &[], far(pos, 40.0, 0.0)); }
                Event::Timber { foot, .. } => { self.play("timber", &[], far(foot, 70.0, 0.0)); }
                Event::Crash => self.recorded("down", Play { lfe: 0.7, ..Default::default() }.db(4.0)),
                _ => {}
            }
        }
        // A building comes down.
        let falls = world.loose.iter().filter(|l| !l.blown).count();
        if falls >= 8 {
            let from = world.plan.houses[world.loose.iter().find(|l| !l.blown).unwrap().house as usize].at + Vec3::Y * 6.0;
            self.play("collapse", &[], Play { place: Place::At((world.body.rot.inverse() * (from - world.body.pos)).to_array()), sound_delay: true, reverb: 0.05, lfe: 0.8, falloff: Falloff { reference: 90.0, max: 6000.0, ..Default::default() }, occlusion: if outside { 0.0 } else { 0.25 }, ..Default::default() }.db(-3.0 + 6.0 * (falls as f32 / 90.0).min(1.0)));
        }
        self.bursts = (self.bursts - 1.0 / TICK_HZ).max(0.0);
        // Only who is there screams, from where they are: a few people one cry,
        // a crowd all of it.
        let (cries, places) = world.plan.people().map_or((0, Vec3::ZERO), |c| c.crowd.cries);
        for h in &mut self.hush { *h -= 1.0 / rotorwash::TICK_HZ; }
        if cries > 0 {
            let pos = places / cries as f32;
            let crowd = (cries as f32 / 60.0).min(1.0);
            let there = |db: f32| Play { place: Place::At((world.body.rot.inverse() * (pos - world.body.pos)).to_array()), spread: 0.4, sound_delay: true, reverb: 0.1,
                falloff: Falloff { reference: 45.0, max: 1500.0, ..Default::default() }, occlusion: if outside { 0.0 } else { 0.35 }, ..Default::default() }.db(db);
            if cries >= 15 && self.hush[0] <= 0.0 { self.hush[0] = PANIC[0]; self.recorded("panic", there(-7.0 + 7.0 * crowd)); }
            if self.hush[1] <= 0.0 { self.hush[1] = PANIC[1]; self.recorded("scream", there(-2.0 + 5.0 * crowd)); }
        }
        // The march is loud as long as it dares, and boos at the warning shots.
        if let Some(s) = world.plan.city.as_ref().and_then(|c| c.standoff.as_ref()).filter(|s| s.mood < rotorwash::city::Mood::Shooting) {
            // With the speaker's fist, or on their own when nobody speaks.
            let speech = world.plan.exfil.is_some() && s.mood == rotorwash::city::Mood::Calm;
            let now = world.clock();
            if speech { self.chant = if rotorwash::city::applause(now) > 0.02 && rotorwash::city::applause(now - 1.0 / TICK_HZ) <= 0.02 { 0.0 } else { 1.0 }; } else { self.chant -= 1.0 / TICK_HZ; }
            let warned = world.events.iter().any(|e| matches!(e, Event::Tension(rotorwash::city::Mood::Warned)));
            if (self.chant <= 0.0 || warned) && s.square.distance(world.body.pos) < 900.0 {
                self.chant = 11.0;
                let to = world.body.rot.inverse() * (s.square - world.body.pos);
                self.recorded(if warned { "boo" } else { "chant" }, Play { place: Place::At(to.to_array()), spread: 0.8, reverb: 0.15,
                    falloff: Falloff { reference: 70.0, max: 2000.0, ..Default::default() }, occlusion: if outside { 0.0 } else { 0.35 }, ..Default::default() }.db(2.0));
            }
        }
        if radio && self.radio.caption.is_none() { self.play("radio", &[], Play::default().db(-9.0)); }
        // The laser on a spot of ground, and on somebody or something.
        let (locked, tracked) = (world.locked().is_some(), world.track.is_some());
        if tracked && !self.tracked { self.play("lock", &[], Play::default().db(-6.0)); }
        else if locked && !self.locked { self.play("mark", &[], Play::default().db(-7.0)); }
        (self.locked, self.tracked) = (locked, tracked);
        if arm && !self.arm { self.play("arm", &[], Play::default().db(-14.0)); }
        self.arm = arm;
        if sys.master_caution && !self.caution && !world.crashed { self.play("caution", &[], Play::default().db(-5.0)); }
        self.caution = sys.master_caution;
        // The nearer the ground, the faster it beeps.
        self.beep -= 1.0 / TICK_HZ;
        if let Some(t) = world.closing {
            if self.beep <= 0.0 {
                self.play("ground", &[], Play::default().db(-1.0));
                self.beep = 0.11 + 0.10 * (t - 0.6).max(0.0);
            }
        }
        // From end to end, and over itself when it is almost there.
        self.threat -= 1.0 / TICK_HZ;
        // What flies past swells up to the moment it is nearest: started that much ahead.
        let me = world.body.pos;
        let shots: Vec<_> = world.seekers.up.iter().map(|s| &s.body).chain(&world.rockets).collect();
        // Known by where it was a tick ago.
        let mut heard = Vec::new();
        for m in shots {
            if self.passed.contains(&m.prev) { heard.push(m.pos); continue; }
            let (off, vel) = (m.pos - me, m.vel - world.body.vel);
            let due = -off.dot(vel) / vel.length_squared().max(1.0);
            let miss = (off + vel * due).length();
            if !(0.0..0.34).contains(&due) || miss > 60.0 || vel.length() < 50.0 { continue; }
            heard.push(m.pos);
            // On the side it passes, a little behind already.
            let at = world.body.rot.inverse() * (off + vel * (due + 0.02));
            self.play("flyby", &[], Play { place: Place::At(at.to_array()), spread: 0.5, lfe: 0.9, reverb: 0.05, falloff: Falloff { reference: 14.0, max: 6000.0, ..Default::default() }, ..Default::default() }.db(5.0));
        }
        self.passed = heard;
        if let Some((_, left)) = world.incoming() {
            if self.threat <= 0.0 {
                self.play("incoming", &[], Play::default().db(-1.0));
                self.threat = 0.36 + 0.10 * (left - 2.0).clamp(0.0, 3.0);
            }
        }
        // The horn is for the air: on the ground a slow rotor is only starting.
        // Shot down it goes on for as long as it has power, at its own steady pitch.
        let down = world.crashed && !world.on_ground && world.fatal.is_none();
        let low = !world.on_ground && (down && sys.dc() || !world.crashed && sys.cautions.contains(&Caution::LowRotor));
        if low && self.horn.is_none() { self.horn = self.play("horn", &[], Play::default().db(-7.0)); }
        if !low { if let Some(h) = self.horn.take() { self.tx.release(&h); } }
        // An engine shot out: loud at first, then it leaves room to talk.
        let failed = sys.shot_up && !world.crashed && sys.dc();
        if failed && self.failed.is_none() { self.failed = self.play("engine_fail", &[("urge", 1.0)], Play::default().db(-3.0)).map(|h| (h, 0.0)); }
        if let Some((h, since)) = &mut self.failed {
            let was = *since;
            *since += 1.0 / TICK_HZ;
            if was < ALARM && *since >= ALARM { self.tx.set(h, "urge", 0.3); }
        }
        if !failed { if let Some((h, _)) = self.failed.take() { self.tx.release(&h); } }
        // Shot down, all the way to the ground.
        if down && self.down.is_none() { self.down = self.play("falling", &[("speed", world.body.vel.length())], Play::default().db(1.0)); }
        if let Some(h) = self.down.as_ref().filter(|_| down) { self.tx.set(h, "speed", world.body.vel.length()); }
        if !down { if let Some(h) = self.down.take() { self.tx.release(&h); } }
    }
}

/// Seconds an engine's alarm is at its loudest.
const ALARM: f32 = 6.0;

#[cfg(test)]
mod tests {
    use super::*;
    use rotorwash::cockpit::Cockpit;
    use rotorwash::mission::{Definition, Plan};
    use rotorwash::SeatInput;

    struct Flat;
    impl rotorwash::flight::Ground for Flat { fn height(&self, _: f32, _: f32) -> f32 { 0.0 } }

    #[test]
    fn the_battery_wakes_a_silent_cockpit() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
        let read = |name: &str| std::fs::read_to_string(data.join(name)).unwrap();
        let base = Vec3::Y * (0.02 - rotorwash::flight::Airframe::default().wheels[0].y);
        let mut world = World::new(Cockpit::read(&read("cockpit.luau")).unwrap(), Plan::place(&Definition::read(&read("mission.luau")).unwrap(), base, 0.0, |_, _| 0.0));
        let (tx, mut mix) = synth::mixer(synth::Layout::stereo(), 96, 48_000.0);
        let mut sounds = Sounds::new(tx, &data.join("../sounds")).unwrap();
        for name in ["apu", "turbine", "rotor", "wind", "avionics", "switch_toggle", "switch_key", "switch_lever", "switch_guard", "contactor", "caution", "horn", "ground", "incoming", "flyby", "engine_fail", "falling", "lock", "mark", "arm", "radio", "gun", "burst", "explosion", "flak", "hit_1", "hit_2", "hit_3", "hit_4", "slam_1", "slam_2", "down", "crash", "branches", "collapse",
            "switch_dead", "pen", "pump", "brake_release", "generator", "servos", "park_release", "light_off", "display", "ready"] {
            assert!(sounds.patches.contains_key(name), "{name} is played but no patch has that name");
        }
        let mut wake = Wake::default();
        let mut run = |world: &mut World, press: Option<usize>, seconds: f32| {
            let mut peak = 0f32;
            for i in 0..(seconds * TICK_HZ) as usize {
                let mut input = [SeatInput::default(); 2];
                if i == 0 { input[0].press = press; }
                world.tick(input, &Flat);
                wake.tick(world);
                sounds.tick(world, &wake, Seat::Pilot, Vec3::NEG_Z, false, false, false);
                let mut pcm = [0f32; 800];
                mix.render(&mut pcm, 2);
                peak = pcm.iter().fold(peak, |p, v| p.max(v.abs()));
            }
            peak
        };
        assert!(run(&mut world, None, 1.0) < 0.002, "a cold aircraft is silent");
        let battery = world.cockpit.find(Seat::Pilot, "battery");
        assert!(battery.is_some());
        let peak = run(&mut world, battery, 0.5);
        assert!((0.05..=1.0).contains(&peak), "the switch and the contactor: {peak}");
        assert!(run(&mut world, None, 1.0) > 0.001, "and then the fans");
    }

    /// The burst of a shell is another sound than the shot: lower, and much
    /// longer, on every ground. `RW_WAVS` keeps them to listen to.
    #[test]
    fn a_shell_bursts_unlike_the_gun() {
        let render = |name: &str, params: &[(&str, f32)]| {
            let (tx, mut mix) = synth::mixer(synth::Layout::stereo(), 96, 48_000.0);
            let mut sounds = Sounds::new(tx, &Path::new(env!("CARGO_MANIFEST_DIR")).join("../sounds")).unwrap();
            sounds.play(name, params, Play::default());
            let mut pcm = vec![0f32; 48_000 * 3];
            mix.render(&mut pcm, 2);
            let x: Vec<f32> = pcm.chunks(2).map(|c| c[0]).collect();
            if let Ok(dir) = std::env::var("RW_WAVS") {
                let on = params.first().map_or(0.0, |p| p.1);
                std::fs::write(format!("{dir}/{name}-{on}.f32"), x.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
            }
            // The seconds in which nine tenths of the energy comes, and how low it is:
            // crossings of zero a second.
            let all: f32 = x.iter().map(|v| v * v).sum();
            let mut sum = 0.0;
            let long = x.iter().position(|v| { sum += v * v; sum > all * 0.9 }).unwrap() as f32 / 48_000.0;
            let part = &x[..(long * 48_000.0) as usize];
            (long, part.windows(2).filter(|w| w[0] * w[1] < 0.0).count() as f32 / long)
        };
        let gun = render("gun", &[]);
        for on in [0.0, 1.0, 2.0] {
            let burst = render("burst", &[("on", on), ("far", 0.3)]);
            assert!(burst.0 > gun.0 * 2.0 && burst.1 < gun.1 * 0.7, "on {on}: burst {burst:?}, gun {gun:?}");
        }
    }
}
