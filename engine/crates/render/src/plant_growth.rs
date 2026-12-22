//! Plants that grow: a species is a set of growth rules, an age in years runs
//! them, and what the plant looks like follows from what grew, died and was
//! shed. Counts come out of the simulation (a seedling has one needle tuft, an
//! old tree thousands), so age is never a scale on a finished model.
//!
//! The rules are architectural, one step per year: an apex extends, sets a
//! whorl of side buds, and carries foliage on its last few years of shoot. A
//! shaded apex slows and dies; a limb with nothing alive on it dies and is shed
//! to a stub. Same species, age and seed give the same plant.
use glam::Vec3;
use std::collections::HashMap;

/// Growth rules of one species. Lengths in metres, times in years.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Species {
    /// Height the leader approaches, and how fast: h(t) = height (1 - e^-(t/pace))^shape.
    pub height: f32,
    pub pace: f32,
    pub shape: f32,
    /// Year the first whorl of side branches appears.
    pub first_whorl: u32,
    /// Side branches per whorl, the lowest and highest count.
    pub whorl: [u32; 2],
    /// Side shoots an order-1 or finer apex sets each year.
    pub laterals: f32,
    /// Finest branch order: trunk 0, limbs 1, then twigs.
    pub max_order: u32,
    /// Yearly length of a limb's shoot when young, and of each finer order over its parent.
    pub limb_step: f32,
    pub side_length: f32,
    /// Years a limb lives at most, the shortest and longest.
    pub limb_life: [u32; 2],
    /// Live shoot tips a 1.5 m cell holds before the crowded ones die.
    pub crowding: u32,
    /// Branch angle from the parent's axis, radians, when young and old.
    pub angle: [f32; 2],
    /// Upward bend per year of a side apex, and droop of its older wood.
    pub rise: f32,
    pub droop: f32,
    /// Years foliage stays on a shoot.
    pub needle_years: u32,
    /// Light is e^-(shade * foliage above); an apex under `min_light` dies.
    pub shade: f32,
    pub min_light: f32,
    /// Radius of a twig tip, the wood laid on per year^0.93 (the trunk's; a
    /// limb takes `limb_wood` of it), and years a dead limb stands before it snaps.
    pub tip_radius: f32,
    pub wood: f32,
    pub limb_wood: f32,
    pub dead_years: u32,
    /// Wood per order 1-4 as a share of the trunk's, where set (> 0); else
    /// `limb_wood` to the power of the order. Lets a limb stay slim beside a
    /// thick trunk (Joep, 9 November: 1 m trunk, 5 cm limbs, 2 cm branches,
    /// 0.5 cm twigs carrying the plumes at 40 years).
    pub order_wood: [f32; 4],
    /// Needle brushes on each young side shoot: 1 at its tip; more sit along the
    /// shoot and splay outward (a fraction is a chance of one more).
    pub plumes: f32,
    /// Share of the tree's height, from the top, that keeps living limbs once
    /// it is `lift_years` old (1 keeps them all): an old pine sheds its lower
    /// limbs and stands on a clear trunk. The crown lifts gradually from year 10.
    pub live_crown: f32,
    pub lift_years: f32,
    /// Metres of shoot one needle brush covers: a brush at each axis tip and
    /// one every `brush_every` metres behind it. 0: one on every year's
    /// shoot, however short (a pine's tufts).
    pub brush_every: f32,
    /// How far a limb of 40 years or more hangs under its own weight, as a
    /// share of its length at its lowest point; younger limbs in proportion.
    /// The limb sweeps down from the trunk and turns up again over its outer
    /// third, ending half as low (a spruce's hanging boughs). 0: straight.
    pub sag: f32,
    /// How far a limb turns each year, any way (a finer shoot its share by order): 0 grows straight
    /// limbs (conifers), 0.5 the crooked limbs of an oak.
    pub crook: f32,
    /// 0: wood by age (wood, order_wood). Above 0, the pipe model: a
    /// stem is as thick as what it carries, radius^pipe being the sum over
    /// the shoots that leave its end (2 keeps the cross-section, Leonardo's
    /// rule). A limb that grows slowly then still ends thin.
    pub pipe: f32,
    /// Share of height at which the leader gives way to three steep
    /// limbs that carry the crown on (an oak's fork). 0: the leader runs
    /// to the top.
    pub fork: f32,
    /// Above 0: the leader's side shoots are fronds this long (metres), as
    /// on a palm, tree fern or banana. A frond unrolls at full length in
    /// the year it appears, arches out and hangs lower each year it lives
    /// (`needle_years`, by `sag`); it never branches, and its leaflets sit
    /// along it past the bare stalk. 0: limbs grow year by year.
    pub frond: f32,
    /// Share of a frond's length, from the trunk, that is bare stalk.
    pub petiole: f32,
    /// Lianas hanging from limbs high in the crown down to the ground (a
    /// rainforest tree's), on trees taller than 10 m.
    pub vines: u32,
}

impl Default for Species {
    fn default() -> Self { Self::jeffrey_pine() }
}

impl Species {
    /// Pinus jeffreyi: a straight leader, whorled limbs, long needles in
    /// tufts at the shoot ends; a cone young, a clear trunk and an open crown old.
    pub fn jeffrey_pine() -> Self {
        Self {
            height: 46.0, pace: 45.0, shape: 1.35, first_whorl: 3, whorl: [3, 5], laterals: 1.7, max_order: 2,
            limb_step: 0.32, side_length: 0.6, limb_life: [60, 150], crowding: 28, angle: [1.15, 1.5], rise: 0.05, droop: 0.012,
            needle_years: 5, shade: 0.025, min_light: 0.2, tip_radius: 0.005, wood: 0.006, limb_wood: 0.62, dead_years: 10,
            // Limbs a third of the trunk's wood: at the old 0.62 a whorl of
            // limbs was as thick as the trunk it sat on.
            order_wood: [0.38, 0.2, 0.1, 0.05],
            plumes: 2.0, live_crown: 0.6, lift_years: 60.0, brush_every: 0.5, sag: 0.15, crook: 0.0, pipe: 0.0, fork: 0.0, frond: 0.0, petiole: 0.0, vines: 0,
        }
    }

    /// Picea abies, the Norway spruce of Swiss valleys: a slim dark cone with
    /// limbs down to the ground, hanging under their own weight with the tips
    /// turned up, and each limb carrying side branchlets along its length
    /// with a flat frond of needles every 35 cm, so the crown reads as
    /// layered dark sprays instead of bare spokes with one clump at the end.
    pub fn norway_spruce() -> Self {
        Self {
            height: 42.0, pace: 40.0, shape: 1.5, first_whorl: 2, whorl: [4, 6], laterals: 1.6, max_order: 2,
            limb_step: 0.19, side_length: 0.7, limb_life: [80, 200], crowding: 30, angle: [1.2, 1.6], rise: 0.04, droop: 0.025,
            needle_years: 6, shade: 0.02, min_light: 0.15, tip_radius: 0.002, wood: 0.0065, limb_wood: 0.5, dead_years: 25,
            // At 40 years: trunk 0.4 m at the base as in the photos, limbs 7 cm,
            // branches 3 cm.
            order_wood: [0.165, 0.09, 0.00525, 0.0],
            plumes: 1.0, live_crown: 0.92, lift_years: 90.0, brush_every: 0.35, sag: 0.3, crook: 0.0, pipe: 0.0, fork: 0.0, frond: 0.0, petiole: 0.0, vines: 0,
        }
    }

    /// Betula pendula, the silver birch: a slender white leader with two or
    /// three steep limbs a year that arch out and hang at the ends, an open
    /// oval crown on a clear trunk, leaves for one season on every shoot.
    pub fn silver_birch() -> Self {
        Self {
            height: 24.0, pace: 22.0, shape: 1.2, first_whorl: 3, whorl: [2, 3], laterals: 2.6, max_order: 3,
            limb_step: 0.42, side_length: 0.7, limb_life: [40, 90], crowding: 40, angle: [0.7, 1.15], rise: 0.06, droop: 0.05,
            needle_years: 1, shade: 0.02, min_light: 0.15, tip_radius: 0.002, wood: 0.0045, limb_wood: 0.5, dead_years: 4,
            order_wood: [0.3, 0.12, 0.04, 0.0],
            plumes: 2.0, live_crown: 0.7, lift_years: 40.0, brush_every: 0.15, sag: 0.2, crook: 0.15, pipe: 0.0, fork: 0.0, frond: 0.0, petiole: 0.0, vines: 0,
        }
    }

    /// Quercus robur, the English oak grown in the open: a short thick
    /// trunk, a few heavy crooked limbs that leave it wide and carry a
    /// broad dome as wide as the tree is tall.
    pub fn english_oak() -> Self {
        Self {
            height: 22.0, pace: 35.0, shape: 0.8, first_whorl: 4, whorl: [0, 2], laterals: 2.2, max_order: 3,
            limb_step: 0.6, side_length: 0.8, limb_life: [120, 300], crowding: 40, angle: [0.95, 1.4], rise: 0.035, droop: 0.01,
            needle_years: 1, shade: 0.02, min_light: 0.12, tip_radius: 0.003, wood: 0.009, limb_wood: 0.6, dead_years: 2,
            order_wood: [0.55, 0.25, 0.08, 0.0],
            plumes: 2.0, live_crown: 0.75, lift_years: 60.0, brush_every: 0.2, sag: 0.1, crook: 0.45, pipe: 2.5, fork: 0.3, frond: 0.0, petiole: 0.0, vines: 0,
        }
    }

    /// Ceiba, the kapok of the rainforest: an emergent that stands clear of
    /// the canopy on a tall bare trunk, a few near-level crooked limbs at the
    /// top spreading into a flat umbrella of leaves.
    pub fn kapok() -> Self {
        Self {
            height: 48.0, pace: 45.0, shape: 1.25, first_whorl: 6, whorl: [1, 3], laterals: 2.6, max_order: 3,
            limb_step: 1.1, side_length: 0.75, limb_life: [80, 250], crowding: 40, angle: [1.35, 1.55], rise: 0.03, droop: 0.008,
            needle_years: 1, shade: 0.02, min_light: 0.1, tip_radius: 0.003, wood: 0.014, limb_wood: 0.6, dead_years: 2,
            order_wood: [0.4, 0.16, 0.05, 0.0],
            plumes: 2.0, live_crown: 0.3, lift_years: 25.0, brush_every: 0.2, sag: 0.05, crook: 0.35, pipe: 2.5, fork: 0.6, frond: 0.0, petiole: 0.0, vines: 10,
        }
    }

    /// A broadleaf of the closed canopy (a fig or mahogany): straight trunk,
    /// a high fork into steep crooked limbs, a deep dense dome.
    pub fn canopy_tree() -> Self {
        Self {
            height: 30.0, pace: 28.0, shape: 1.1, first_whorl: 4, whorl: [1, 3], laterals: 2.5, max_order: 3,
            limb_step: 0.55, side_length: 0.8, limb_life: [60, 200], crowding: 45, angle: [0.85, 1.3], rise: 0.04, droop: 0.01,
            needle_years: 1, shade: 0.018, min_light: 0.1, tip_radius: 0.003, wood: 0.01, limb_wood: 0.6, dead_years: 2,
            order_wood: [0.45, 0.2, 0.06, 0.0],
            plumes: 2.0, live_crown: 0.5, lift_years: 30.0, brush_every: 0.18, sag: 0.08, crook: 0.4, pipe: 2.5, fork: 0.5, frond: 0.0, petiole: 0.0, vines: 6,
        }
    }

    /// Cecropia, the pioneer of gaps and river banks: a slim pale stem and a
    /// few candelabra limbs, each ending in a cluster of huge hand leaves.
    pub fn cecropia() -> Self {
        Self {
            height: 17.0, pace: 12.0, shape: 1.0, first_whorl: 4, whorl: [2, 4], laterals: 0.6, max_order: 2,
            limb_step: 0.7, side_length: 0.6, limb_life: [10, 25], crowding: 20, angle: [0.7, 1.0], rise: 0.09, droop: 0.0,
            needle_years: 1, shade: 0.02, min_light: 0.15, tip_radius: 0.008, wood: 0.006, limb_wood: 0.5, dead_years: 1,
            order_wood: [0.35, 0.15, 0.0, 0.0],
            plumes: 1.0, live_crown: 0.35, lift_years: 12.0, brush_every: 0.0, sag: 0.0, crook: 0.1, pipe: 0.0, fork: 0.0, frond: 0.0, petiole: 0.0, vines: 0,
        }
    }

    /// A feather palm: an unbranched ringed trunk and, at its top, the last
    /// few years' fronds, long and arching, older ones lower and hanging.
    /// Each frond is a limb that never branches; its leaflets are the
    /// brushes along it (plant_growth_assembly::Look::palm). The crown
    /// lift sheds every frond below the top few metres.
    pub fn palm() -> Self {
        Self {
            height: 18.0, pace: 30.0, shape: 1.0, first_whorl: 1, whorl: [3, 4], laterals: 0.0, max_order: 1,
            limb_step: 1.4, side_length: 1.0, limb_life: [3, 5], crowding: 60, angle: [0.45, 1.1], rise: 0.0, droop: 0.05,
            needle_years: 5, shade: 0.005, min_light: 0.02, tip_radius: 0.012, wood: 0.012, limb_wood: 0.15, dead_years: 0,
            order_wood: [0.12, 0.0, 0.0, 0.0],
            plumes: 1.0, live_crown: 0.12, lift_years: 11.0, brush_every: 0.14, sag: 0.45, crook: 0.0, pipe: 0.0, fork: 0.0, frond: 4.5, petiole: 0.2, vines: 0,
        }
    }

    /// A tree fern: a short furry stem and a spreading rosette of finely cut
    /// fronds, the palm's rules at a third of its size and twice the fronds.
    pub fn tree_fern() -> Self {
        Self {
            height: 4.5, pace: 18.0, whorl: [5, 7], angle: [0.85, 1.45], live_crown: 0.2, brush_every: 0.07,
            tip_radius: 0.006, wood: 0.009, sag: 0.4, frond: 2.6, petiole: 0.15, needle_years: 3,
            ..Self::palm()
        }
    }

    /// The big-leaf understory (wild banana, heliconia): a clump of stalks,
    /// each carrying one huge paddle leaf at its end.
    pub fn banana() -> Self {
        Self {
            height: 2.6, pace: 4.0, shape: 1.0, first_whorl: 1, whorl: [2, 3], laterals: 0.0, max_order: 1,
            limb_step: 0.9, side_length: 1.0, limb_life: [2, 3], crowding: 60, angle: [0.35, 0.8], rise: 0.0, droop: 0.02,
            needle_years: 3, shade: 0.005, min_light: 0.02, tip_radius: 0.01, wood: 0.02, limb_wood: 0.3, dead_years: 0,
            order_wood: [0.2, 0.0, 0.0, 0.0],
            plumes: 1.0, live_crown: 0.5, lift_years: 11.0, brush_every: 0.0, sag: 0.35, crook: 0.05, pipe: 0.0, fork: 0.0, frond: 2.2, petiole: 0.3, vines: 0,
        }
    }
}

/// One year's length of shoot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub from: Vec3,
    pub to: Vec3,
    pub radius: [f32; 2],
    pub order: u32,
    pub born: u32,
    pub parent: Option<u32>,
    pub alive: bool,
}

/// A cluster of needles at a shoot end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuft {
    pub at: Vec3,
    pub axis: Vec3,
    /// 0..1: how much of a full tuft is left on this shoot.
    pub fullness: f32,
    pub segment: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Plant {
    pub age: u32,
    pub segments: Vec<Segment>,
    pub tufts: Vec<Tuft>,
}

impl Plant {
    pub fn height(&self) -> f32 {
        self.segments.iter().map(|s| s.to.y).fold(0.0, f32::max)
    }
    /// Height of the lowest living foliage.
    pub fn crown_base(&self) -> f32 {
        self.tufts.iter().map(|t| t.at.y).fold(f32::MAX, f32::min).min(self.height())
    }
    pub fn crown_radius(&self) -> f32 {
        self.tufts.iter().map(|t| (t.at * Vec3::new(1.0, 0.0, 1.0)).length()).fold(0.0, f32::max)
    }
    pub fn trunk_radius(&self) -> f32 {
        self.segments.first().map_or(0.0, |s| s.radius[0])
    }
}

#[derive(Clone, Copy)]
struct Apex {
    at: Vec3,
    axis: Vec3,
    order: u32,
    segment: Option<u32>,
    vigour: f32,
    /// The year this apex's limb started and the years it may live.
    limb: [u32; 2],
    /// Neighbouring crowns on this side of the tree, shared by a whole bough.
    shelter: f32,
}

fn hash(seed: u64, a: u64, b: u64) -> f32 {
    let mut x = seed ^ a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

fn frame(axis: Vec3) -> (Vec3, Vec3) {
    let u = axis.cross(if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize();
    (u, axis.cross(u))
}

fn leader_height(s: &Species, t: f32) -> f32 {
    s.height * (1.0 - (-t / s.pace).exp()).powf(s.shape)
}

const SHADE_CELL: f32 = 1.5;

/// Foliage above each cell of a coarse grid: counted per column from the top,
/// so an apex reads the shade it stands under in one lookup.
fn shade_map(tips: &[Apex]) -> HashMap<(i32, i32, i32), f32> {
    let mut columns: HashMap<(i32, i32), Vec<i32>> = HashMap::new();
    for a in tips {
        let k = (a.at / SHADE_CELL).floor();
        for dz in -1..=1 {
            for dx in -1..=1 {
                columns.entry((k.x as i32 + dx, k.z as i32 + dz)).or_default().push(k.y as i32);
            }
        }
    }
    let mut map = HashMap::new();
    for ((x, z), mut ys) in columns {
        ys.sort_unstable_by(|a, b| b.cmp(a));
        let mut above = 0;
        let mut i = 0;
        while i < ys.len() {
            let y = ys[i];
            map.insert((x, y, z), above as f32);
            while i < ys.len() && ys[i] == y {
                i += 1;
                above += 1;
            }
        }
    }
    map
}

fn foliage_above(map: &HashMap<(i32, i32, i32), f32>, at: Vec3) -> f32 {
    let k = (at / SHADE_CELL).floor();
    map.get(&(k.x as i32, k.y as i32, k.z as i32)).copied().unwrap_or(0.0) / 9.0
}

/// Grow `species` for `age` years. Deterministic in its arguments.
pub fn grow(species: &Species, age: u32, seed: u64) -> Plant {
    simulate(species, age, seed, None)
}

/// Grow beside neighbouring trees. Exposure runs from 0 (closed stand) to
/// 1 (open ground). The gap in the canopy lies along (cos(a), 0, sin(a)),
/// with a in radians. All shoots of a limb inherit its side of the stand.
/// Even on open ground the boughs curve and their launch angles vary.
pub fn grow_in_stand(s: &Species, age: u32, seed: u64, exposure: f32, gap_azimuth: f32) -> Plant {
    let (z, x) = gap_azimuth.sin_cos();
    let stand = Stand { density: 1.0 - exposure.clamp(0.0, 1.0), gap: Vec3::new(x, 0.0, z) };
    simulate(s, age, seed, Some(stand))
}

#[derive(Clone, Copy)]
struct Stand {
    density: f32,
    gap: Vec3,
}

impl Stand {
    fn shelter(self, out: Vec3) -> f32 {
        let facing = Vec3::new(out.x, 0.0, out.z).normalize_or_zero().dot(self.gap);
        self.density * (0.62 - 0.38 * facing)
    }

    fn bend(self, s: &Species, apex: &Apex, axis: Vec3, year: u32, seed: u64) -> Vec3 {
        if apex.order == 0 {
            return (axis + self.gap * (0.009 * self.density)).normalize_or(axis);
        }
        // A persistent turn over several annual shoots gives each bough
        // a sweep. A fresh random direction every year would kink the wood.
        let key = (u64::from(apex.limb[0]) << 32) | u64::from(apex.limb[1]);
        let phase = hash(seed, key, 102) * std::f32::consts::TAU
            + (year - apex.limb[0]) as f32 * 0.54;
        let (bend, rise) = phase.sin_cos();
        let side = Vec3::Y.cross(axis) * (0.052 * bend / apex.order as f32);
        // The main bough carries the weight of the spray. Its finer laterals
        // hang freely, most noticeably on the high-sag Norway spruce.
        let weight = if apex.order == 1 { 0.12 } else { 0.34 };
        let up = 0.035 * rise - s.sag * weight;
        let toward_light = self.gap * (0.022 * self.density);
        (axis + side + Vec3::Y * up + toward_light).normalize_or(axis)
    }
}

fn simulate(s: &Species, age: u32, seed: u64, stand: Option<Stand>) -> Plant {
    let mut segments: Vec<Segment> = Vec::new();
    let mut apices = vec![Apex { at: Vec3::ZERO, axis: Vec3::Y, order: 0, segment: None, vigour: 1.0, limb: [0, u32::MAX], shelter: 0.0 }];
    for year in 1..=age.max(1) {
        let map = shade_map(&apices);
        let mut crowd: HashMap<(i32, i32, i32), u32> = HashMap::new();
        for a in &apices {
            if a.order > 0 {
                let k = (a.at / SHADE_CELL).floor();
                *crowd.entry((k.x as i32, k.y as i32, k.z as i32)).or_default() += 1;
            }
        }
        // The crown's reach in each height band: tips near it see side light.
        let mut reach: HashMap<i32, f32> = HashMap::new();
        for a in &apices {
            let r = reach.entry((a.at.y / SHADE_CELL).floor() as i32).or_default();
            *r = r.max(Vec3::new(a.at.x, 0.0, a.at.z).length());
        }
        let height = leader_height(s, year as f32);
        let leader_step = height - leader_height(s, year as f32 - 1.0);
        let maturity = (year as f32 / 120.0).min(1.0);
        let mut next = Vec::with_capacity(apices.len() * 2);
        for (index, apex) in apices.iter().enumerate() {
            // Light from above, through the foliage over this cell, plus side
            // light for tips near the crown's edge: an open-grown pine stays
            // green low down.
            let top = (-s.shade * foliage_above(&map, apex.at)).exp();
            let edge = reach.get(&((apex.at.y / SHADE_CELL).floor() as i32)).copied().unwrap_or(0.0);
            let side = if edge > 0.5 { (Vec3::new(apex.at.x, 0.0, apex.at.z).length() / edge).clamp(0.0, 1.0).powi(2) } else { 1.0 };
            let mut light = top + (1.0 - top) * side * 0.5;
            if apex.shelter > 0.0 {
                // Neighbours block light low down, while the top can still
                // grow out of the shade. This affects both length and buds.
                let depth = (1.0 - apex.at.y / height.max(0.1)).clamp(0.0, 1.0);
                light *= 1.0 - 0.87 * depth * apex.shelter;
            }
            let id = (year as u64) << 32 | index as u64;
            if apex.order > 0 {
                let k = (apex.at / SHADE_CELL).floor();
                let crowd = *crowd.get(&(k.x as i32, k.y as i32, k.z as i32)).unwrap_or(&0);
                // Crowding prunes twigs, never a limb's own leader: a limb
                // whose leader dies stops making wood and is shed.
                let crowded = apex.order > 1 && crowd > s.crowding && hash(seed, id, 70) < 1.0 - s.crowding as f32 / crowd as f32;
                // Past its span a limb only lives on where its shoots still reach good light
                // from above: dominant lower limbs of an old pine keep going, shaded ones do not.
                let spent = year - apex.limb[0] > apex.limb[1] && top < 0.75;
                // A limb leader holds on until it is truly dark.
                let dark = light < if apex.order == 1 { s.min_light * 0.4 } else { s.min_light };
                // Crown lift: a limb set low on the trunk dies once the crown has
                // lifted past where it springs from, the whole limb at once.
                let lift = ((year as f32 - 10.0) / (s.lift_years - 10.0).max(1.0)).clamp(0.0, 1.0);
                let mut floor = height * (1.0 - s.live_crown.clamp(0.0, 1.0)) * lift;
                if apex.shelter > 0.0 {
                    // Older lower boughs lose their side light as the stand closes.
                    let closure = ((year as f32 - 5.0) / 12.0).clamp(0.0, 1.0);
                    floor = floor.max(height * 0.34 * closure * apex.shelter);
                }
                let base = leader_height(s, apex.limb[0] as f32);
                let lifted = base < floor * (0.85 + 0.3 * hash(seed, apex.limb[0] as u64 * 7919 + apex.limb[1] as u64, 71));
                if dark || crowded || spent || lifted {
                    continue;
                }
            }
            let wander = Vec3::new(hash(seed, id, 1) - 0.5, 0.0, hash(seed, id, 2) - 0.5);
            let length = if apex.order == 0 {
                leader_step.max(0.03)
            } else {
                let slowing = 1.0 / (1.0 + (year - apex.limb[0]) as f32 / 80.0);
                (s.limb_step * s.side_length.powi(apex.order as i32 - 1) * slowing * apex.vigour * light.sqrt() * (0.7 + 0.6 * hash(seed, id, 3))).max(0.02)
            };
            let axis = if apex.order == 0 {
                (apex.axis + wander * 0.05 + Vec3::Y * 0.3).normalize()
            } else {
                let lean = s.rise * (1.0 - maturity) + Vec3::Y.dot(apex.axis).max(0.0) * -s.droop * 2.0;
                let turn = Vec3::new(hash(seed, id, 91) - 0.5, hash(seed, id, 92) - 0.5, hash(seed, id, 93) - 0.5);
                (apex.axis + Vec3::Y * lean + wander * 0.22 + turn * s.crook / apex.order as f32).normalize()
            };
            let axis = stand.map_or(axis, |forest| forest.bend(s, apex, axis, year, seed));
            let to = apex.at + axis * length;
            let segment = segments.len() as u32;
            segments.push(Segment { from: apex.at, to, radius: [0.0; 2], order: apex.order, born: year, parent: apex.segment, alive: true });
            let forks = apex.order == 0 && s.fork > 0.0 && to.y >= s.fork * s.height;
            if !forks {
                next.push(Apex { at: to, axis, order: apex.order, segment: Some(segment), vigour: apex.vigour * if apex.order == 0 { 1.0 } else { 0.985 }, ..*apex });
            }
            let (u, v) = frame(axis);
            if apex.order == 0 && s.frond > 0.0 {
                if year >= s.first_whorl {
                    // Fronds: whole at birth, shaped for the years they will
                    // have hung by `age`.
                    let count = s.whorl[0] + (hash(seed, id, 4) * (s.whorl[1] - s.whorl[0] + 1) as f32) as u32;
                    let turn = hash(seed, id, 5) * std::f32::consts::TAU;
                    let old = ((age.max(1) - year) as f32 / s.needle_years.max(1) as f32).min(1.0);
                    let pieces = (s.frond / 0.3).ceil().clamp(4.0, 16.0) as u32;
                    for i in 0..count {
                        let a = turn + (i as f32 + 0.35 * hash(seed, id, 6 + i as u64)) / count as f32 * std::f32::consts::TAU;
                        let out = u * a.cos() + v * a.sin();
                        let lift = (s.angle[0] + (s.angle[1] - s.angle[0]) * old).min(1.5);
                        let mut pitch = std::f32::consts::FRAC_PI_2 - lift;
                        let droop = s.sag * (0.5 + 1.5 * old) / pieces as f32;
                        let length = s.frond * (0.8 + 0.3 * hash(seed, id, 20 + i as u64)) / pieces as f32;
                        let (mut at, mut parent) = (to, segment);
                        for _ in 0..pieces {
                            let dir = out * pitch.cos() + Vec3::Y * pitch.sin();
                            let next = at + dir * length;
                            parent = segments.len() as u32;
                            segments.push(Segment { from: at, to: next, radius: [0.0; 2], order: 1, born: year, parent: Some(if at == to { segment } else { parent - 1 }), alive: true });
                            at = next;
                            pitch -= droop * (1.0 + pitch.cos());
                        }
                        let _ = parent;
                    }
                }
                continue;
            }
            let spread = if forks { 0.5 } else { s.angle[0] + (s.angle[1] - s.angle[0]) * maturity };
            if apex.order == 0 {
                if year >= s.first_whorl || forks {
                    let count = if forks { 3 } else { s.whorl[0] + (hash(seed, id, 4) * (s.whorl[1] - s.whorl[0] + 1) as f32) as u32 };
                    let turn = hash(seed, id, 5) * std::f32::consts::TAU;
                    for i in 0..count {
                        let a = turn + i as f32 / count as f32 * std::f32::consts::TAU + (hash(seed, id, 6 + i as u64) - 0.5) * 0.5;
                        let spread = if stand.is_some() && !forks {
                            spread + (hash(seed, id, 120 + u64::from(i)) - 0.5) * 0.29
                        } else { spread };
                        let out = (u * a.cos() + v * a.sin()) * spread.sin() + axis * spread.cos();
                        // A fork replaces the leader and must survive the crown lift.
                        let shelter = if forks { 0.0 } else { stand.map_or(0.0, |forest| forest.shelter(out)) };
                        let life = if forks { s.limb_life[1] } else { s.limb_life[0] + (hash(seed, id, 60 + i as u64) * (s.limb_life[1] - s.limb_life[0]) as f32) as u32 };
                        next.push(Apex { at: to, axis: out.normalize(), order: 1, segment: Some(segment), vigour: if forks { 1.25 } else { 0.75 } + 0.5 * hash(seed, id, 20 + i as u64), limb: [year, life], shelter });
                    }
                }
            } else if apex.order < s.max_order {
                let mut count = s.laterals * light;
                let mut i = 0;
                while count > 0.0 {
                    if hash(seed, id, 30 + i) < count.min(1.0) {
                        let a = hash(seed, id, 40 + i) * std::f32::consts::TAU;
                        // Flattened sprays: mostly sideways, the crown stays layered.
                        let side = u * a.cos() + v * a.sin() * 0.45;
                        next.push(Apex { at: to, axis: (axis * 0.72 + side.normalize() * 0.7).normalize(), order: apex.order + 1, segment: Some(segment), vigour: apex.vigour * (0.7 + 0.3 * hash(seed, id, 50 + i)), ..*apex });
                    }
                    count -= 1.0;
                    i += 1;
                }
            }
        }
        apices = next;
    }
    finish(s, age.max(1), seed, segments, stand.is_some())
}

/// Lianas (`Species::vines`): each hangs from the end of a living limb in
/// the upper crown into the ground, bellying out a little and
/// turning slowly as it falls, in pieces of about 1.3 m. They are pushed
/// after every grown segment; returns the index of the first.
fn add_vines(s: &Species, age: u32, seed: u64, segments: &mut Vec<Segment>, keep: &mut Vec<bool>) -> usize {
    let first = segments.len();
    let height = segments.iter().map(|g| g.to.y).fold(0.0, f32::max);
    if s.vines == 0 || height < 10.0 { return first; }
    let hosts: Vec<usize> = (0..first).filter(|&i| keep[i] && segments[i].order == 1 && segments[i].to.y > 0.55 * height).collect();
    if hosts.is_empty() { return first; }
    for v in 0..u64::from(s.vines) {
        let host = hosts[(hash(seed, v, 140) * hosts.len() as f32) as usize % hosts.len()];
        let top = segments[host].to;
        let out = Vec3::new(top.x, 0.0, top.z).normalize_or(Vec3::X);
        // Rooted below the ground, deep enough for a slope under the crown:
        // ends above it hung in the air like sawn-off posts.
        let bottom = -1.0 - hash(seed, v, 141);
        let drop = top.y - bottom;
        let pieces = (drop / 1.3).ceil().clamp(3.0, 40.0) as u32;
        let (turn, belly) = (hash(seed, v, 142) * std::f32::consts::TAU, 0.3 + 1.2 * hash(seed, v, 143));
        let radius = 0.025 + 0.06 * hash(seed, v, 144);
        let (mut at, mut parent) = (top, host as u32);
        for k in 1..=pieces {
            let t = k as f32 / pieces as f32;
            let a = turn + 2.5 * t;
            let next = Vec3::new(top.x, top.y - drop * t, top.z) + out * (belly * (t * std::f32::consts::PI).sin())
                + Vec3::new(a.cos(), 0.0, a.sin()) * (0.5 * t);
            let order = segments[host].order + 1;
            segments.push(Segment { from: at, to: next, radius: [radius * (1.0 - 0.3 * t); 2], order, born: age, parent: Some(parent), alive: true });
            keep.push(true);
            parent = segments.len() as u32 - 1;
            at = next;
        }
    }
    first
}

/// Radii from years of wood, foliage on young shoots, dead limbs shed.
fn finish(s: &Species, age: u32, seed: u64, mut segments: Vec<Segment>, break_dead: bool) -> Plant {
    let n = segments.len();
    let mut newest = vec![0u32; n];
    for i in (0..n).rev() {
        let seg = segments[i];
        newest[i] = newest[i].max(seg.born);
        if let Some(p) = seg.parent {
            newest[p as usize] = newest[p as usize].max(newest[i]);
        }
    }
    let mut keep = vec![true; n];
    for i in 0..n {
        let dead_for = age.saturating_sub(newest[i]);
        segments[i].alive = dead_for <= s.needle_years;
        if segments[i].order > 0 && dead_for > s.needle_years {
            // Dead wood falls from the tips in, leaving a stub on the parent:
            // each finer order stands half as long (twigs go in a few years).
            let stands = s.dead_years >> segments[i].order.min(31);
            let parent_alive = segments[i].parent.is_some_and(|p| age.saturating_sub(newest[p as usize]) <= s.needle_years);
            // The stub is the limb's first shoot, on the trunk. (Any dead
            // shoot on a living one used to count, so a limb dead at the end
            // kept bare poles of several shoots.)
            let on_trunk = segments[i].parent.is_some_and(|p| segments[p as usize].order == 0);
            // Standing dead boughs can lose their outer lengths before the
            // whole limb falls. Descendants of a snapped shoot fall with it.
            let snapped = break_dead && !on_trunk && hash(seed, i as u64, 103) < 0.28;
            keep[i] = (!snapped && dead_for < stands)
                || (s.frond == 0.0 && parent_alive && on_trunk && segments[i].order == 1 && hash(seed, i as u64, 90) < 0.55);
        }
        if let Some(p) = segments[i].parent {
            keep[i] = keep[i] && keep[p as usize];
        }
    }
    if s.sag > 0.0 {
        sag(s, age, &mut segments);
    }
    let vines = add_vines(s, age, seed, &mut segments, &mut keep);
    newest.resize(segments.len(), age);
    let n = segments.len();
    // Shoot from each segment's far end to the tip of its axis.
    let mut to_tip = vec![0.0f32; n];
    for i in (0..n).rev() {
        if let Some(p) = segments[i].parent.filter(|&p| keep[i] && segments[p as usize].order == segments[i].order) {
            to_tip[p as usize] = to_tip[i] + segments[i].from.distance(segments[i].to);
        }
    }
    // Pipe model: what each segment carries, summed from the tips in.
    let mut carried = vec![0.0f32; n];
    if s.pipe > 0.0 {
        for i in (0..n).rev() {
            carried[i] += s.tip_radius.powf(s.pipe);
            if let Some(p) = segments[i].parent.filter(|_| keep[i]) {
                carried[p as usize] += carried[i];
            }
        }
    }
    // Each frond's whole length, from its first piece (on the trunk).
    let mut frond = vec![0.0f32; n];
    if s.frond > 0.0 {
        for i in 0..n {
            let g = segments[i];
            frond[i] = match g.parent {
                Some(p) if g.order > 0 && segments[p as usize].order == g.order => frond[p as usize],
                _ => to_tip[i] + g.from.distance(g.to),
            };
        }
    }
    let mut tufts = Vec::new();
    for i in 0..n {
        let seg = segments[i];
        if !keep[i] {
            continue;
        }
        // Wood is laid on every year the part stays alive, so a stem tapers
        // towards its young end by itself.
        let years = age.saturating_sub(seg.born);
        let grew = newest[i].saturating_sub(seg.born) as f32;
        let share = s.order_wood.get(seg.order.wrapping_sub(1) as usize).copied().filter(|&w| w > 0.0);
        let wood = s.wood * if seg.order == 0 { 1.0 } else { share.unwrap_or_else(|| s.limb_wood.powi(seg.order as i32)) };
        let vine = i >= vines;
        let r = if vine { seg.radius[0] } else if s.pipe > 0.0 { carried[i].powf(1.0 / s.pipe) } else { s.tip_radius + wood * grew.powf(0.93) };
        segments[i].radius = [r, r * 0.97];
        // A liana carries a leaf spray on every other piece.
        if vine {
            if (i - vines) % 2 == 1 {
                tufts.push(Tuft { at: seg.to, axis: (seg.to - seg.from).normalize_or(Vec3::NEG_Y), fullness: 0.8, segment: i as u32 });
            }
            continue;
        }
        let length = seg.from.distance(seg.to);
        let brush = s.brush_every <= 0.0 || to_tip[i] == 0.0 || (to_tip[i] / s.brush_every).floor() != ((to_tip[i] + length) / s.brush_every).floor();
        // A frond carries leaflets past its bare stalk.
        let stalk = s.frond > 0.0 && seg.order > 0 && to_tip[i] + length > frond[i] * (1.0 - s.petiole);
        // A frond keeps its leaflets until it falls.
        let leafy = years < s.needle_years || (s.frond > 0.0 && seg.order > 0 && years <= s.needle_years);
        if leafy && brush && !stalk {
            let axis = (seg.to - seg.from).normalize_or_zero();
            let fullness = 1.0 - years as f32 / s.needle_years as f32 * 0.65;
            tufts.push(Tuft { at: seg.to, axis, fullness, segment: i as u32 });
            // More brushes along side shoots, each turned outward a little
            // (the leader keeps one: a seedling stays a few tufts).
            let extra = if seg.order == 0 { 0.0 } else { (s.plumes - 1.0).max(0.0) };
            let count = extra.floor() as u32 + u32::from(hash(seed, i as u64, 91) < extra.fract());
            let (u, v) = frame(if axis == Vec3::ZERO { Vec3::Y } else { axis });
            for k in 0..count {
                let f = 1.0 - (k + 1) as f32 / (count + 1) as f32;
                let a = hash(seed, i as u64, 92 + k as u64) * std::f32::consts::TAU;
                let out = (axis + (u * a.cos() + v * a.sin()) * 0.6).normalize_or_zero();
                tufts.push(Tuft { at: seg.from.lerp(seg.to, f), axis: out, fullness: fullness * 0.85, segment: i as u32 });
            }
        }
    }
    let mut map = vec![u32::MAX; n];
    let mut kept = Vec::new();
    for i in 0..n {
        if keep[i] {
            map[i] = kept.len() as u32;
            let mut seg = segments[i];
            seg.parent = seg.parent.map(|p| map[p as usize]);
            kept.push(seg);
        }
    }
    for t in &mut tufts {
        t.segment = map[t.segment as usize];
    }
    Plant { age, segments: kept, tufts }
}

/// Limbs hang: every point of a limb drops by sag * L * (1.5 t - t^3) at the
/// share t of the limb's length L, and side shoots ride with the point they
/// spring from.
fn sag(s: &Species, age: u32, segments: &mut [Segment]) {
    let n = segments.len();
    // Each limb (order-1 axis) by its first segment; metres along it to each
    // segment's ends, side shoots taking their attachment's.
    let (mut limb, mut along) = (vec![usize::MAX; n], vec![[0.0f32; 2]; n]);
    let mut length = vec![0.0f32; n];
    for i in 0..n {
        let seg = segments[i];
        let Some(p) = seg.parent.map(|p| p as usize) else { continue };
        if seg.order == 1 {
            let first = segments[p].order == 0;
            limb[i] = if first { i } else { limb[p] };
            let from = if first { 0.0 } else { along[p][1] };
            along[i] = [from, from + seg.from.distance(seg.to)];
            length[limb[i]] = along[i][1];
        } else if seg.order > 1 {
            limb[i] = limb[p];
            along[i] = [along[p][1]; 2];
        }
    }
    for i in 0..n {
        let root = limb[i];
        if root == usize::MAX || length[root] <= 0.0 { continue; }
        let hang = s.sag * (age.saturating_sub(segments[root].born) as f32 / 40.0).min(1.0) * length[root];
        let drop = |d: f32| { let t = (d / length[root]).min(1.0); hang * (1.5 * t - t * t * t) };
        segments[i].from.y -= drop(along[i][0]);
        segments[i].to.y -= drop(along[i][1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "prints the spruce's wood per order; run with --ignored --nocapture"]
    fn spruce_wood_by_order() {
        for age in [24, 40, 55] {
            let p = grow(&Species::norway_spruce(), age, 7);
            let mut by = [(0.0f32, 0usize, 0.0f32); 5];
            for seg in &p.segments { let o = seg.order.min(4) as usize; by[o].0 = by[o].0.max(seg.radius[0]); by[o].1 += 1; by[o].2 = by[o].2.max(seg.to.y); }
            eprintln!("age {age}: tufts {} height {:.1}", p.tufts.len(), by[0].2);
            for (o, b) in by.iter().enumerate() { eprintln!("  order {o}: max diameter {:.3} m, segments {}", b.0 * 2.0, b.1); }
        }
    }

    #[test]
    fn lianas_hang_from_the_upper_crown_to_the_ground() {
        let s = Species::kapok();
        let tree = grow(&s, 70, 3);
        let height = tree.segments.iter().map(|g| g.to.y).fold(0.0, f32::max);
        // Only a liana ends near the ground.
        let ends: Vec<_> = (0..tree.segments.len())
            .filter(|&i| tree.segments[i].order >= 2 && !tree.segments.iter().any(|g| g.parent == Some(i as u32)))
            .filter(|&i| tree.segments[i].to.y < 2.0).collect();
        assert_eq!(ends.len(), s.vines as usize, "one end on the ground per liana");
        for e in ends {
            // Climb to the host, high in the crown.
            let mut i = e;
            while tree.segments[tree.segments[i].parent.unwrap() as usize].order >= 2 { i = tree.segments[i].parent.unwrap() as usize; }
            assert!(tree.segments[i].from.y > 0.5 * height, "hangs from the upper crown: {}", tree.segments[i].from.y);
        }
        assert!(tree.tufts.iter().any(|t| t.at.y < 0.4 * height), "leaves along a liana");
    }

    #[test]
    fn a_palm_carries_whole_fronds_that_hang_lower_with_age_and_fall() {
        let s = Species::palm();
        let (age, palm) = (30, grow(&Species::palm(), 30, 5));
        assert!(palm.segments.iter().all(|g| g.order <= 1), "fronds never branch");
        // Fronds: the first piece springs from the trunk, the rest follow it.
        let mut fronds: Vec<Vec<usize>> = Vec::new();
        for (i, g) in palm.segments.iter().enumerate().filter(|(_, g)| g.order == 1) {
            match g.parent.map(|p| palm.segments[p as usize].order) {
                Some(0) => fronds.push(vec![i]),
                _ => fronds.iter_mut().find(|f| Some(*f.last().unwrap() as u32) == g.parent).expect("a frond piece follows its frond").push(i),
            }
        }
        assert!(fronds.len() >= 3 * (s.needle_years as usize + 1) && fronds.len() <= 4 * (s.needle_years as usize + 1), "{} fronds", fronds.len());
        let mut droop = [0.0f32; 2];
        for f in &fronds {
            let born = palm.segments[f[0]].born;
            assert!(age - born <= s.needle_years, "a frond falls after its years");
            let length: f32 = f.iter().map(|&i| palm.segments[i].from.distance(palm.segments[i].to)).sum();
            assert!(length > 0.75 * s.frond && length < 1.15 * s.frond, "whole at birth: {length}");
            assert!(!palm.tufts.iter().any(|t| t.segment as usize == f[0]), "the stalk is bare");
            let (base, tip) = (palm.segments[f[0]].from, palm.segments[*f.last().unwrap()].to);
            if born == age { droop[0] += tip.y - base.y; }
            if age - born == s.needle_years { droop[1] += tip.y - base.y; }
        }
        assert!(droop[1] < droop[0], "old fronds hang lower than new ones: {droop:?}");
    }

    #[test]
    fn a_spruce_is_a_slim_dense_cone_beside_a_pine() {
        let (pine, spruce) = (grow(&Species::jeffrey_pine(), 50, 3), grow(&Species::norway_spruce(), 50, 3));
        for age in [20, 38, 70] { let s = grow(&Species::norway_spruce(), age, 3); eprintln!("spruce {age}y h {:.1} r {:.1} tufts {}", s.height(), s.crown_radius(), s.tufts.len()); }
        let slim = |p: &Plant| p.crown_radius() / p.height();
        let low = |p: &Plant| p.crown_base() / p.height();
        eprintln!("pine h {:.1} r {:.1} base {:.1} tufts {}; spruce h {:.1} r {:.1} base {:.1} tufts {}", pine.height(), pine.crown_radius(), pine.crown_base(),
            pine.tufts.len(), spruce.height(), spruce.crown_radius(), spruce.crown_base(), spruce.tufts.len());
        assert!(slim(&spruce) < 0.22, "a spruce crown stays a cone");
        assert!(low(&spruce) < low(&pine), "a spruce keeps limbs lower down");
        // A spruce brush is a frond of eight needle balls, a pine brush one tuft.
        assert!(spruce.tufts.len() * 8 > pine.tufts.len() * 4, "a spruce carries more foliage");
    }

    #[test]
    fn age_changes_counts_not_just_size() {
        let s = Species::jeffrey_pine();
        let (seedling, young, old) = (grow(&s, 2, 1), grow(&s, 15, 1), grow(&s, 150, 1));
        assert!(seedling.tufts.len() <= 3, "{}", seedling.tufts.len());
        assert!(young.tufts.len() > 20 * seedling.tufts.len());
        assert!(old.tufts.len() > 5 * young.tufts.len());
        assert!(old.height() > 5.0 * young.height());
    }

    #[test]
    fn an_old_tree_clears_its_trunk() {
        let s = Species::jeffrey_pine();
        let (young, old) = (grow(&s, 12, 2), grow(&s, 200, 2));
        assert!(young.crown_base() < 0.35 * young.height());
        // Old jeffreyi: a clear lower trunk under big, still living limbs.
        assert!(old.crown_base() > 0.08 * old.height(), "{} of {}", old.crown_base(), old.height());
        // About a fifth: denser crowns (crowding 16, 5 needle years) land at 0.195.
        assert!(old.crown_radius() > 0.18 * old.height(), "radius {} of {}", old.crown_radius(), old.height());
    }

    #[test]
    fn an_old_pine_sheds_its_lower_limbs_even_when_crowding_spares_them() {
        // Joep's tuning: crowding never prunes, many limbs per whorl.
        let s = Species { crowding: 60, whorl: [2, 12], laterals: 2.0, height: 52.0, ..Species::jeffrey_pine() };
        for (age, share) in [(50, 0.25), (120, 0.35)] {
            let tree = grow(&s, age, 1);
            assert!(tree.crown_base() > share * tree.height(), "age {age}: crown base {} of {}", tree.crown_base(), tree.height());
        }
        let open = grow(&Species { live_crown: 1.0, ..s }, 120, 1);
        assert!(open.crown_base() < 0.2 * open.height(), "live_crown 1 keeps low limbs: {}", open.crown_base());
    }

    #[test]
    fn stand_light_preserves_lower_limbs_on_the_gap_side() {
        // Isolate neighbour shade from self-shading and twig crowding.
        let s = Species {
            max_order: 1, whorl: [8, 8], shade: 0.0, needle_years: 1, live_crown: 1.0,
            ..Species::norway_spruce()
        };
        for quarter in 0..4 {
            let angle = quarter as f32 * std::f32::consts::FRAC_PI_2;
            let gap = Vec3::new(angle.cos(), 0.0, angle.sin());
            let tree = grow_in_stand(&s, 30, 553, 0.0, angle);
            let low = 0.24 * tree.height();
            let mut lit = 0;
            let mut shaded = 0;
            for limb in &tree.segments {
                if limb.order != 1 || !limb.alive || limb.from.y >= low { continue; }
                if tree.segments[limb.parent.unwrap() as usize].order != 0 { continue; }
                let facing = (limb.to - limb.from).normalize().dot(gap);
                if facing > 0.65 { lit += 1; }
                if facing < -0.65 { shaded += 1; }
            }
            assert!(lit > shaded, "gap {angle}: {lit} lit, {shaded} shaded");
            assert!(tree.segments.iter().any(|b| b.order == 1 && !b.alive), "some dead wood remains");
        }
    }

    #[test]
    fn stand_growth_is_repeatable_and_keeps_shoots_attached() {
        for s in [Species::norway_spruce(), Species::jeffrey_pine(), Species::silver_birch(), Species::english_oak()] {
            let a = grow_in_stand(&s, 22, 18, 0.45, 1.2);
            let b = grow_in_stand(&s, 22, 18, 0.45, 1.2);
            assert_eq!(a.segments, b.segments);
            assert_eq!(a.tufts, b.tufts);
            assert_eq!(a.segments[0].from, Vec3::ZERO);
            for (i, shoot) in a.segments.iter().enumerate().skip(1) {
                let parent = shoot.parent.unwrap() as usize;
                assert!(parent < i);
                assert_eq!(shoot.from, a.segments[parent].to);
                assert!(shoot.to.is_finite() && shoot.to != shoot.from);
            }
            assert!(!a.tufts.is_empty());
            for tuft in &a.tufts {
                assert!(a.segments[tuft.segment as usize].alive);
            }
        }
        let s = Species::norway_spruce();
        let open = grow_in_stand(&s, 21, 553, 1.0, 0.0);
        assert_eq!(open.segments, grow_in_stand(&s, 21, 553, 1.0, 2.4).segments);
        assert_ne!(open.segments, grow(&s, 21, 553).segments);
    }

    #[test]
    fn the_same_inputs_grow_the_same_plant() {
        let s = Species::jeffrey_pine();
        assert_eq!(grow(&s, 40, 7).segments, grow(&s, 40, 7).segments);
        assert_ne!(grow(&s, 40, 7).segments, grow(&s, 40, 8).segments);
    }
}
