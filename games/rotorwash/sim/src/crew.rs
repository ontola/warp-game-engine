//! A computer crew member for the seat no player sits in: the AI pilot
//! works the start-up checklist, lifts off, flies the route and holds a
//! hover short of the objective; the AI gunner arms the gun and engages the
//! objective's vehicles it can see. Both act through the same [`SeatInput`]
//! a player gives, a switch at a time, so the other seat sees every switch
//! move. Deterministic: the same world gives the same input.
use crate::cockpit::Seat;
use crate::flight::Ground;
use crate::systems::{EngineState, Lever};
use crate::{SeatInput, Sight, World, GUN_SPEED};
use glam::{Vec2, Vec3};

/// Seconds between two switch actions, like a person's hand.
const PACE: f32 = 0.7;
/// Cruise height above the ground and speed of the AI pilot.
const CRUISE_AGL: f32 = 70.0;
const CRUISE_SPEED: f32 = 42.0;
/// Where the AI pilot holds: this far short of the objective, this high.
const STANDOFF: f32 = 1150.0;
const HOLD_AGL: f32 = 90.0;

#[derive(Clone, Debug, Default)]
pub struct Crew {
    /// Seconds until the next switch action.
    wait: f32,
    /// Gunner: seconds left in this burst, then of the pause after it.
    burst: f32,
    pause: f32,
    /// Pilot: where to hold to engage and at what altitude, found once.
    hold: Option<(Vec2, f32)>,
}

impl Crew {
    pub fn new() -> Self { Self::default() }

    /// This tick's input for `seat`, played by the computer.
    pub fn input(&mut self, world: &World, seat: Seat, ground: &dyn Ground, dt: f32) -> SeatInput {
        self.wait = (self.wait - dt).max(0.0);
        let mut input = SeatInput { look: Vec3::NEG_Z, ..Default::default() };
        if world.crashed { return input; }
        match seat {
            Seat::Pilot => self.pilot(world, ground, &mut input),
            Seat::Gunner => self.gunner(world, ground, dt, &mut input),
        }
        input
    }

    fn press(&mut self, world: &World, seat: Seat, id: &str, input: &mut SeatInput) {
        if self.wait > 0.0 || input.press.is_some() { return; }
        if let Some(i) = world.cockpit.find(seat, id) {
            input.press = Some(i);
            self.wait = PACE;
        }
    }

    fn pilot(&mut self, world: &World, ground: &dyn Ground, input: &mut SeatInput) {
        let s = &world.systems;
        let me = Seat::Pilot;
        // The checklist, step by step (the gunner does their own displays).
        let step = world.progress.current_step().map(|k| world.plan.checklist[k].check.clone());
        let guard = |id: &str| world.cockpit.find(me, id).is_some_and(|i| world.guards[i]);
        match step.as_deref() {
            Some("battery") if !s.battery => self.press(world, me, "battery", input),
            Some("anti_collision") if !s.anti_collision => self.press(world, me, "anti_collision", input),
            Some("boost_pump") if !s.boost_pump => self.press(world, me, "boost_pump", input),
            Some("apu_running") if !s.apu_switch => self.press(world, me, "apu", input),
            Some("mfds") => {
                if s.avionics_up() {
                    if !s.mfd[0][0] { self.press(world, me, "mfd_l", input); } else if !s.mfd[0][1] { self.press(world, me, "mfd_r", input); }
                }
            }
            Some("rotor_brake_off") if s.rotor_brake => self.press(world, me, "rotor_brake", input),
            Some(step @ ("eng1_idle" | "eng2_idle")) => {
                let e = if step == "eng1_idle" { 0 } else { 1 };
                let engine = &s.engines[e];
                let (start, lever) = if e == 0 { ("eng1_start", "lever1") } else { ("eng2_start", "lever2") };
                if engine.state == EngineState::Off && s.levers[e] == Lever::Off { self.press(world, me, start, input); }
                // Fuel in once the starter has the engine turning well.
                else if engine.state == EngineState::Cranking && engine.ng > 0.2 && s.levers[e] == Lever::Off { self.press(world, me, lever, input); }
            }
            Some("gens") => {
                if !s.gens[0] { self.press(world, me, "gen1", input); } else if !s.gens[1] { self.press(world, me, "gen2", input); }
            }
            Some("apu_off") if s.apu_switch => self.press(world, me, "apu", input),
            Some("levers_fly") => {
                if s.levers[0] != Lever::Fly { self.press(world, me, "lever1", input); } else if s.levers[1] != Lever::Fly { self.press(world, me, "lever2", input); }
            }
            Some("sas") if !s.sas => self.press(world, me, "sas", input),
            Some("park_brake_off") if s.park_brake => self.press(world, me, "park_brake", input),
            Some("controls") if world.flying.is_none() => self.press(world, me, "cyclic", input),
            _ => {}
        }
        // A guard opened by the first press of a guarded switch needs a second.
        if step.as_deref() == Some("apu_running") && guard("apu") && !s.apu_switch { self.press(world, me, "apu", input); }
        if world.flying == Some(me) && s.nr > 0.9 && !s.rotor_brake {
            if destination(world).2.is_some() && self.hold.is_none() {
                let (at, _, alt) = find_hold(world, ground);
                self.hold = Some((at, alt));
            }
            fly(world, ground, self.hold, input);
        }
    }

    fn gunner(&mut self, world: &World, ground: &dyn Ground, dt: f32, input: &mut SeatInput) {
        let s = &world.systems;
        let me = Seat::Gunner;
        if s.avionics_up() {
            if !s.mfd[1][0] { self.press(world, me, "mfd_l", input); } else if !s.mfd[1][1] { self.press(world, me, "mfd_r", input); }
        }
        if world.sight == Sight::Tads { self.press(world, me, "sight", input); }
        // Weapons live once airborne and on the way.
        if !world.on_ground && s.ac() {
            let guard = world.cockpit.find(me, "master_arm").is_some_and(|i| world.guards[i]);
            if !s.master_arm { self.press(world, me, "master_arm", input); let _ = guard; }
            else if !s.gun { self.press(world, me, "gun", input); }
        }
        // The nearest live vehicle in reach and in sight.
        let muzzle = world.body.point(crate::TURRET);
        let target = world.plan.targets.iter().filter(|t| t.alive()).map(|t| (t, (t.pos - muzzle).length()))
            .filter(|(t, d)| *d < 2300.0 && visible(ground, muzzle, t.pos + Vec3::Y))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((t, range)) = target else { self.burst = 0.0; return; };
        // Lead: the round keeps the aircraft's velocity and drops on the way.
        let time = range / GUN_SPEED;
        let aim = t.pos + Vec3::Y * (0.8 + 0.5 * crate::flight::GRAVITY * time * time) - world.body.vel * time;
        input.look = world.body.rot.inverse() * (aim - muzzle).normalize();
        // Bursts of a second and a half, then a pause to see the hits.
        if self.pause > 0.0 { self.pause -= dt; return; }
        if self.burst <= 0.0 { self.burst = 1.5; }
        self.burst -= dt;
        input.fire = true;
        if self.burst <= 0.0 { self.pause = 1.0; }
    }
}

fn visible(ground: &dyn Ground, from: Vec3, to: Vec3) -> bool {
    (1..24).all(|s| { let p = from.lerp(to, s as f32 / 24.0); p.y > ground.height(p.x, p.z) + 0.5 })
}

fn wrap(a: f32) -> f32 { (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI }

/// Where the AI pilot is going and how high: the next waypoint, or the hold
/// point short of the objective (facing it) once past the route.
fn destination(world: &World) -> (Vec2, f32, Option<Vec2>) { destination_for(world, world.progress.waypoint) }

fn destination_for(world: &World, waypoint: usize) -> (Vec2, f32, Option<Vec2>) {
    let here = Vec2::new(world.body.pos.x, world.body.pos.z);
    let obj = Vec2::new(world.plan.objective.x, world.plan.objective.z);
    let last = world.plan.waypoints.len().saturating_sub(1);
    let wp = waypoint.min(last);
    let heading_to_obj = wp == last || here.distance(obj) < STANDOFF + 600.0;
    if heading_to_obj {
        let from = world.plan.waypoints.get(last.saturating_sub(1)).map_or(Vec2::new(world.plan.base.x, world.plan.base.z), |w| Vec2::new(w.pos.x, w.pos.z));
        let back = (from - obj).normalize_or(Vec2::Y);
        return (obj + back * STANDOFF, HOLD_AGL, Some(obj));
    }
    let w = world.plan.waypoints[wp].pos;
    (Vec2::new(w.x, w.z), CRUISE_AGL, None)
}

/// Where the AI pilot holds to engage, and the point it faces (the objective).
pub fn hold_point(world: &World) -> (Vec2, Vec2) {
    let (at, _, face) = destination_for(world, usize::MAX);
    (at, face.unwrap_or(at))
}

/// Where to hold to engage: the default hold point if the targets can be
/// seen from low down there, else the spot round the objective (900 to
/// 1500 m out) that sees them from the least height. The sight line clears
/// the ground by 20 m. Returns the point, the objective and the altitude.
pub fn find_hold(world: &World, ground: &dyn Ground) -> (Vec2, Vec2, f32) {
    let (hold, face) = hold_point(world);
    let obj = world.plan.objective;
    let low = |at: Vec2| ground.height(at.x, at.y) + 1.95 + 50.0;
    let need = |at: Vec2| {
        let mut y = low(at);
        for k in 1..24 {
            let t = k as f32 / 24.0;
            let p = at.lerp(face, t);
            y = y.max((ground.height(p.x, p.y) + 20.0 - obj.y * t) / (1.0 - t));
        }
        y
    };
    let mut best = (need(hold) - low(hold), hold, need(hold));
    for r in [900.0f32, 1200.0, 1500.0] {
        for k in 0..24 {
            let a = k as f32 / 24.0 * std::f32::consts::TAU;
            let at = face + Vec2::new(a.cos(), a.sin()) * r;
            let y = need(at);
            let cost = y - low(at) + (at - hold).length() * 0.01;
            if cost < best.0 { best = (cost, at, y); }
        }
    }
    (best.1, face, best.2)
}

/// Fly towards the destination at cruise height, then hold over it (at
/// `hold`, when found, instead of the default hold point).
fn fly(world: &World, ground: &dyn Ground, hold: Option<(Vec2, f32)>, input: &mut SeatInput) {
    let b = &world.body;
    let here = Vec2::new(b.pos.x, b.pos.z);
    let agl = b.pos.y - ground.height(b.pos.x, b.pos.z) - 1.95;
    let (mut to, want_agl, face) = destination(world);
    let hold = hold.filter(|_| face.is_some());
    if let Some((at, _)) = hold { to = at; }
    let off = to - here;
    let dist = off.length();
    // Climb clear of the pad before moving off.
    let climbing_out = agl < 15.0 && world.progress.phase == crate::mission::Phase::StartUp || agl < 12.0 && b.vel.length() < 5.0;
    // Terrain ahead: the highest ground over the next few seconds of flight.
    let ahead = Vec3::new(b.vel.x, 0.0, b.vel.z);
    let mut floor = ground.height(b.pos.x, b.pos.z);
    for k in 1..=8 {
        let p = b.pos + ahead * (k as f32 * 1.5);
        floor = floor.max(ground.height(p.x, p.z));
    }
    let mut want_alt = floor + 1.95 + want_agl;
    // Near the hold, as high as the sight line to the targets needs.
    if let Some((at, alt)) = hold { if here.distance(at) < 800.0 { want_alt = want_alt.max(alt); } }
    // Speed: slow down to arrive, stopped over the hold point.
    let speed = if climbing_out { 0.0 } else { (dist * 0.06).min(CRUISE_SPEED) };
    let desired = if dist > 1.0 { off / dist * speed } else { Vec2::ZERO };
    let vel = Vec2::new(b.vel.x, b.vel.z);
    let fwd3 = b.forward();
    let fwd = Vec2::new(fwd3.x, fwd3.z).normalize_or(Vec2::NEG_Y);
    let right = Vec2::new(-fwd.y, fwd.x);
    let err = desired - vel;
    let (err_f, err_r) = (err.dot(fwd), err.dot(right));
    let v_f = vel.dot(fwd);
    // Heading: along the track when fast, at the objective when holding.
    let track = if speed > 8.0 { off.x.atan2(-off.y) } else if let Some(f) = face { let d = f - here; d.x.atan2(-d.y) } else { b.heading() };
    let turn = wrap(track - b.heading());
    if v_f > 15.0 {
        // Bank into the turn; the SAS coordinates it.
        let bank = (turn * 1.2).clamp(-0.45, 0.45) + (err_r * 0.02).clamp(-0.1, 0.1);
        input.cyclic.x = (bank / 0.52).clamp(-1.0, 1.0);
        input.pedals = 0.0;
    } else {
        input.pedals = (turn * 1.6).clamp(-1.0, 1.0);
        input.cyclic.x = (err_r * 0.12).clamp(-0.6, 0.6);
    }
    // Pitch for speed: nose down to go, up to stop.
    let pitch = (-err_f * 0.025).clamp(-0.24, 0.12);
    input.cyclic.y = (-pitch / 0.30).clamp(-1.0, 1.0);
    // Collective: a vertical speed for the height error, trimmed to hover.
    let want_vy = ((want_alt - b.pos.y) * 0.35).clamp(-4.0, if climbing_out { 3.0 } else { 6.0 });
    let target = world.frame.hover_collective + (want_vy - b.vel.y) * 0.06 - (v_f.abs() / 40.0).min(1.0) * 0.06;
    input.collective = ((target.clamp(0.05, 0.98) - world.controls.collective) * 8.0).clamp(-1.0, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::Flat;
    use crate::mission::Phase;
    use crate::TICK_HZ;

    /// An AI pilot does the whole cold start alone (the gunner's displays by
    /// an AI gunner) and flies the route to the hold point.
    #[test]
    fn an_ai_crew_starts_up_and_flies_to_the_objective() {
        let g = Flat(100.0);
        let mut w = World::on_flat(100.0);
        let (mut pilot, mut gunner) = (Crew::new(), Crew::new());
        let dt = 1.0 / TICK_HZ;
        let mut airborne_at = None;
        for tick in 0..(600.0 * TICK_HZ) as usize {
            let input = [pilot.input(&w, Seat::Pilot, &g, dt), gunner.input(&w, Seat::Gunner, &g, dt)];
            w.tick(input, &g);
            assert!(!w.crashed, "crashed at {:.0} s: {}", tick as f32 * dt, w.state_json());
            if airborne_at.is_none() && w.progress.phase == Phase::Transit { airborne_at = Some(tick as f32 * dt); }
            if matches!(w.progress.phase, Phase::Engage | Phase::Complete) && w.body.vel.length() < 3.0 { break; }
        }
        let airborne = airborne_at.expect("never lifted off");
        assert!(airborne < 180.0, "lift-off after {airborne:.0} s");
        assert!(w.progress.done.iter().all(|d| *d), "checklist: {:?}", w.progress.done);
        assert!(w.progress.reached[0], "missed WP1: {}", w.state_json());
        // On flat ground the hold sees the targets from far out: the AI
        // gunner may have finished them on the way in.
        assert!(matches!(w.progress.phase, Phase::Engage | Phase::Complete), "{}", w.state_json());
        let agl = w.body.pos.y - 100.0;
        assert!(agl > 40.0, "holding at {agl:.0} m");
    }

    /// Over the objective, an AI gunner clears it with the gun.
    #[test]
    fn an_ai_gunner_destroys_the_objective() {
        let g = Flat(100.0);
        let mut w = World::on_flat(100.0).hot();
        let obj = w.plan.objective;
        w.body.pos = obj + Vec3::new(0.0, 90.0, 900.0);
        w.body.rot = glam::Quat::IDENTITY;
        w.on_ground = false;
        w.controls.collective = w.frame.hover_collective;
        w.flying = Some(Seat::Pilot);
        let (mut pilot, mut gunner) = (Crew::new(), Crew::new());
        let dt = 1.0 / TICK_HZ;
        for _ in 0..(240.0 * TICK_HZ) as usize {
            let input = [pilot.input(&w, Seat::Pilot, &g, dt), gunner.input(&w, Seat::Gunner, &g, dt)];
            w.tick(input, &g);
            assert!(!w.crashed, "{}", w.state_json());
            if w.progress.phase == Phase::Complete { break; }
        }
        let left = w.plan.targets.iter().filter(|t| t.alive()).count();
        assert_eq!(left, 0, "{left} vehicles left: {}", w.state_json());
    }
}
