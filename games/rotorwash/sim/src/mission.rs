//! The sortie, read from `data/mission.luau`: checklist, route, objective
//! and targets. The definition gives places as bearing and distance from
//! the base; the game resolves them on its terrain into a [`Plan`].
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Step {
    pub text: String,
    pub check: String,
    #[serde(default)] pub seat: String,
    /// The console its switch is on, `L` or `R`, printed on the paper checklist.
    #[serde(default)] pub side: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Place { pub name: String, pub bearing: f32, pub distance: f32, #[serde(default)] pub radius: f32 }
impl Place {
    /// Move it to `x` east and `z` south of the base ([`Definition::offset`]'s inverse).
    pub fn at(&mut self, x: f32, z: f32) {
        self.bearing = x.atan2(-z).to_degrees();
        self.distance = x.hypot(z);
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind { Truck, Aa }

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TargetDef { pub kind: TargetKind, pub east: f32, pub north: f32, #[serde(default)] pub heading: f32 }

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Definition {
    pub name: String,
    pub briefing: String,
    pub checklist: Vec<Step>,
    pub route: Vec<Place>,
    pub objective: Place,
    pub targets: Vec<TargetDef>,
}

pub const CHECKS: &[&str] = &["battery", "anti_collision", "boost_pump", "apu_running", "mfds", "rotor_brake_off", "eng1_idle", "eng2_idle",
    "gens", "apu_off", "levers_fly", "nr_100", "sas", "park_brake_off", "controls", "airborne"];

impl Definition {
    pub fn read(source: &str) -> Result<Self, String> {
        let d: Definition = script::data::read("mission.luau", source, "mission")?;
        for s in &d.checklist {
            if !CHECKS.contains(&s.check.as_str()) { return Err(format!("mission.luau: unknown check {} (one of {})", s.check, CHECKS.join(", "))); }
        }
        if d.objective.radius <= 0.0 { return Err("mission.luau: the objective needs a radius".into()); }
        Ok(d)
    }

    /// Bearing and distance from `base` in the horizontal plane (north is -z).
    pub fn offset(bearing_deg: f32, distance: f32) -> (f32, f32) {
        let b = bearing_deg.to_radians();
        (b.sin() * distance, -b.cos() * distance)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Waypoint { pub name: String, pub pos: Vec3 }

#[derive(Clone, Debug, Serialize)]
pub struct Target { pub kind: TargetKind, pub pos: Vec3, pub heading: f32, /// What is left of it, 1 when whole.
    pub health: f32 }
impl Target {
    pub fn alive(&self) -> bool { self.health > 0.0 }
    /// Its armour: damage is divided by it.
    pub fn armour(&self) -> f32 { match self.kind { TargetKind::Truck => 1.0, TargetKind::Aa => 1.6 } }
    /// The middle of its body, what a sight aims at.
    pub fn centre(&self) -> Vec3 { self.pos + Vec3::Y * 1.2 }
}

/// A sortie placed on the ground.
#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    pub name: String,
    pub briefing: String,
    pub checklist: Vec<Step>,
    /// Where the aircraft stands on the pad (its body origin) and its heading.
    pub base: Vec3,
    pub base_heading: f32,
    /// Route points, ending with the objective.
    pub waypoints: Vec<Waypoint>,
    pub objective: Vec3,
    pub objective_radius: f32,
    pub targets: Vec<Target>,
}

impl Plan {
    /// Place the definition around `base`, with `ground(x, z)` for heights.
    pub fn place(def: &Definition, base: Vec3, base_heading: f32, ground: impl Fn(f32, f32) -> f32) -> Self {
        let at = |bearing: f32, distance: f32| {
            let (x, z) = Definition::offset(bearing, distance);
            let (x, z) = (base.x + x, base.z + z);
            Vec3::new(x, ground(x, z), z)
        };
        let mut waypoints: Vec<Waypoint> = def.route.iter().map(|p| Waypoint { name: p.name.clone(), pos: at(p.bearing, p.distance) }).collect();
        let objective = at(def.objective.bearing, def.objective.distance);
        waypoints.push(Waypoint { name: def.objective.name.clone(), pos: objective });
        let targets = def.targets.iter().map(|t| {
            let (x, z) = (objective.x + t.east, objective.z - t.north);
            Target { kind: t.kind, pos: Vec3::new(x, ground(x, z), z), heading: t.heading.to_radians(), health: 1.0 }
        }).collect();
        Plan { name: def.name.clone(), briefing: def.briefing.clone(), checklist: def.checklist.clone(), base, base_heading,
            waypoints, objective, objective_radius: def.objective.radius, targets }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Phase { #[default] StartUp, Transit, Engage, Complete, Failed }

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub phase: Phase,
    /// Checklist steps done (latched, in order).
    pub done: Vec<bool>,
    /// The waypoint the displays steer to.
    pub waypoint: usize,
    /// Waypoints flown past.
    pub reached: Vec<bool>,
    pub seconds: f32,
}

impl Progress {
    pub fn new(plan: &Plan) -> Self {
        Self { phase: Phase::StartUp, done: vec![false; plan.checklist.len()], waypoint: 0, reached: vec![false; plan.waypoints.len()], seconds: 0.0 }
    }
    /// The first step not yet done.
    pub fn current_step(&self) -> Option<usize> { self.done.iter().position(|d| !d) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_moves_to_where_it_is_put() {
        let mut p = Place { name: "X".into(), bearing: 0.0, distance: 1.0, radius: 0.0 };
        for (x, z) in [(300.0, -400.0), (-120.0, 50.0), (0.0, 900.0)] {
            p.at(x, z);
            let (a, b) = Definition::offset(p.bearing, p.distance);
            assert!((a - x).abs() < 0.1 && (b - z).abs() < 0.1, "{a} {b}");
        }
    }
}
