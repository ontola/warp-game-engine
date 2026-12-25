//! The two cockpits as data: panels and every switch the crew can touch,
//! read from `data/cockpit.luau`. A switch has a place in the aircraft
//! (body frame, metres), a kind, and an `id` the simulation acts on.
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Seat { Pilot, Gunner }

impl Seat {
    pub fn index(self) -> usize { self as usize }
    pub fn from_index(i: usize) -> Self { if i == 0 { Seat::Pilot } else { Seat::Gunner } }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Two positions, flips on each press.
    Toggle,
    /// A toggle under a red cover: the first press lifts the cover.
    Guarded,
    /// Momentary push button.
    Button,
    /// Engine power lever: OFF, IDLE, FLY. Press moves it forward, back moves it back.
    Lever,
    /// A bezel key on a display.
    Key,
    /// The cyclic grip: press to take or hand over the flight controls.
    Grip,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Switch {
    pub id: String,
    /// Printed beside it, short.
    pub label: String,
    /// Written out, for who points at it.
    #[serde(default)]
    pub name: String,
    pub seat: Seat,
    pub kind: Kind,
    pub at: [f32; 3],
    /// The panel's face direction (towards the crew member).
    #[serde(default = "up")]
    pub face: [f32; 3],
    /// How it works, for who stays on it.
    #[serde(default)]
    pub help: String,
}
fn up() -> [f32; 3] { [0.0, 1.0, 0.0] }

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Panel {
    pub seat: Seat,
    pub at: [f32; 3],
    pub size: [f32; 3],
    /// Tilt about x in degrees (positive leans the top away from the crew).
    #[serde(default)]
    pub tilt: f32,
    /// Printed at the head of a plate.
    #[serde(default)]
    pub title: String,
    /// What the renderer shapes it as: panel, plate, shield, console or tedac.
    #[serde(default = "panel_style")]
    pub style: String,
}
fn panel_style() -> String { "panel".into() }

/// A display: which seat, which side, where its glass is.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Display {
    pub seat: Seat,
    /// 0 left, 1 right.
    pub side: usize,
    pub at: [f32; 3],
    /// Glass edge length, metres.
    pub size: f32,
    #[serde(default)]
    pub tilt: f32,
    /// First page shown.
    pub page: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Cockpit {
    /// Eye point of each seat (pilot behind and above, gunner in front).
    pub eyes: [[f32; 3]; 2],
    pub panels: Vec<Panel>,
    pub displays: Vec<Display>,
    pub switches: Vec<Switch>,
    /// Boxes in which the airframe model's canopy is cut away.
    #[serde(default)]
    pub canopy: Vec<Bounds>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct Bounds { pub min: [f32; 3], pub max: [f32; 3] }
impl Bounds {
    pub fn contains(&self, p: Vec3) -> bool { p.cmpge(Vec3::from(self.min)).all() && p.cmple(Vec3::from(self.max)).all() }
}

pub const ACTIONS: &[&str] = &[
    "battery", "boost_pump", "apu", "rotor_brake", "eng1_start", "eng2_start", "lever1", "lever2", "gen1", "gen2", "sas",
    "anti_collision", "nav_lights", "park_brake", "master_caution", "master_arm", "gun", "mfd_l", "mfd_r",
    "mfd_l_page", "mfd_r_page", "mfd_l_zoom_in", "mfd_l_zoom_out", "mfd_r_zoom_in", "mfd_r_zoom_out", "mfd_l_waypoint", "mfd_r_waypoint", "cyclic",
    "sight", "vision", "tads_zoom", "tads_lock", "head_aim", "ort",
];

impl Default for Cockpit {
    fn default() -> Self { Cockpit::read(crate::COCKPIT_SOURCE).expect("cockpit.luau") }
}

impl Cockpit {
    pub fn read(source: &str) -> Result<Self, String> {
        let c: Cockpit = script::data::read("cockpit.luau", source, "cockpit")?;
        c.validate()?;
        Ok(c)
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut seen = std::collections::HashSet::new();
        for s in &self.switches {
            if !ACTIONS.contains(&s.id.as_str()) { return Err(format!("cockpit.luau: switch {} has no action (one of {})", s.id, ACTIONS.join(", "))); }
            if !seen.insert((s.id.clone(), s.seat)) { return Err(format!("cockpit.luau: switch {} twice in the {:?} seat", s.id, s.seat)); }
        }
        for seat in [Seat::Pilot, Seat::Gunner] {
            if !self.switches.iter().any(|s| s.seat == seat && s.kind == Kind::Grip) { return Err(format!("cockpit.luau: the {seat:?} seat has no cyclic grip")); }
        }
        Ok(())
    }

    pub fn eye(&self, seat: Seat) -> Vec3 { Vec3::from(self.eyes[seat.index()]) }

    /// The switch a ray from `origin` along `dir` (body frame) points at,
    /// within reach of `seat`.
    pub fn pick(&self, seat: Seat, origin: Vec3, dir: Vec3) -> Option<usize> {
        let dir = dir.normalize_or_zero();
        let mut best: Option<(f32, usize)> = None;
        for (i, s) in self.switches.iter().enumerate() {
            if s.seat != seat { continue; }
            let radius = match s.kind { Kind::Lever => 0.05, Kind::Grip => 0.08, Kind::Key => 0.022, _ => 0.032 };
            let c = Vec3::from(s.at) - origin;
            let along = c.dot(dir);
            if along <= 0.05 || along > 1.4 { continue; }
            let miss = (c - dir * along).length();
            if miss > radius { continue; }
            // Prefer what the ray passes closest to, relative to its size.
            let score = miss / radius + along * 0.05;
            if best.is_none_or(|b| score < b.0) { best = Some((score, i)); }
        }
        best.map(|b| b.1)
    }

    pub fn find(&self, seat: Seat, id: &str) -> Option<usize> { self.switches.iter().position(|s| s.seat == seat && s.id == id) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_cockpit_reads_and_every_switch_can_be_pointed_at() {
        let c = Cockpit::read(include_str!("../../data/cockpit.luau")).unwrap();
        for (i, s) in c.switches.iter().enumerate() {
            let eye = c.eye(s.seat);
            let target = Vec3::from(s.at);
            let picked = c.pick(s.seat, eye, target - eye);
            assert_eq!(picked, Some(i), "{} in the {:?} seat is hidden by {:?}", s.id, s.seat, picked.map(|p| &c.switches[p].id));
            assert!(target.distance(eye) < 1.2, "{} is out of reach", s.id);
        }
    }

    #[test]
    fn unknown_actions_are_refused() {
        let src = "return { cockpit = { eyes = {{0,1,0},{0,1,-1}}, panels = {}, displays = {}, switches = { { id = 'warp_drive', label = 'X', seat = 'pilot', kind = 'toggle', at = {0,1,-1} } } } }";
        assert!(Cockpit::read(src).unwrap_err().contains("warp_drive"));
    }
}
