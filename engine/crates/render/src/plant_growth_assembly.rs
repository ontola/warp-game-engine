//! A grown plant as an Assembly: a few reusable parts (stems of three sizes,
//! needle tufts) instanced where growth put them, on a bone per main limb. Age
//! only changes counts and placement, so better part meshes drop in through
//! `Parts` and every age picks them up. Wind moves the bones and parts follow
//! rigidly; virtual members expand the same parts on the GPU.
use crate::{
    cluster::Vertex,
    foliage_assembly::{Archetype, Assembly, BranchGroup, Limits, Parameters, PartGeometry, PartInstance},
    plant_growth::Plant,
    scene::{Material, THIN_FOLIAGE, TWO_SIDED},
};
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::TAU;

/// The parts a plant is assembled from. Stems are unit cylinders along +Y
/// (radius 1, height 1); a tuft grows from its origin along +Y.
#[derive(Clone, Debug)]
pub struct Parts {
    /// Stems that narrow to 1.0, 0.94, 0.86 and 0.72 of their base radius,
    /// six-sided then ten-sided: a run picks the taper nearest its own,
    /// so consecutive runs meet at nearly the same ring. Then the same four
    /// three-sided, for twigs: 8 triangles a piece instead of 24, and most
    /// pieces of a broadleaf are twigs.
    pub stems: [PartGeometry; 12],
    /// A unit ball for joints and branch collars.
    pub collar: PartGeometry,
    pub tufts: Vec<PartGeometry>,
}

const TAPERS: [f32; 4] = [1.0, 0.94, 0.86, 0.72];

/// How far below the ground a root flare starts, in trunk radii.
const FLARE_BELOW: f32 = 1.5;

/// A root flare's two rings of taper 0.72: their base radii and their
/// heights above the ground, upper ring first. `trunk` is the trunk's own
/// radius at a height. Each ring ends exactly at the width of what it stands
/// on: 7 % wider, the lower one ended in a ledge, a dark circle round the
/// foot of every thick trunk.
fn flare(radius: f32, trunk: impl Fn(f32) -> f32) -> ([f32; 2], [f32; 2]) {
    let (high, low, below) = (radius * 2.4, radius * 0.9, radius * FLARE_BELOW);
    let upper = trunk(high) / 0.72;
    let there = upper * (1.0 - 0.28 * (low + below) / (high + below));
    ([upper, there / 0.72], [high, low])
}

fn stem(id: u64, sides: u32, taper: f32) -> PartGeometry {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    // Closed (capped) and with the seam on exactly the first ring's positions:
    // foliage optics need every edge shared by two faces.
    let ring = |i: u32| {
        let a = (i % sides) as f32 / sides as f32 * TAU;
        (a.cos(), a.sin())
    };
    for i in 0..=sides {
        let (c, s) = ring(i);
        for y in [0.0, 1.0] {
            let r = 1.0 + (taper - 1.0) * y;
            let slope = 1.0 - taper;
            let n = Vec3::new(c, slope, s).normalize();
            vertices.push(Vertex { pos: [c * r, y, s * r], normal: n.to_array(), uv: [i as f32 / sides as f32, y] });
        }
    }
    for i in 0..sides {
        let b = i * 2;
        indices.extend_from_slice(&[b, b + 1, b + 2, b + 2, b + 1, b + 3]);
    }
    for (y, normal) in [(0.0f32, -1.0f32), (1.0, 1.0)] {
        if sides == 3 {
            // A triangle closes a three-sided stem by itself.
            let first = vertices.len() as u32;
            for i in 0..3 {
                let (c, s) = ring(i);
                let r = 1.0 + (taper - 1.0) * y;
                vertices.push(Vertex { pos: [c * r, y, s * r], normal: [0.0, normal, 0.0], uv: [0.5 + 0.5 * c, 0.5 + 0.5 * s] });
            }
            indices.extend_from_slice(&if normal < 0.0 { [first, first + 1, first + 2] } else { [first, first + 2, first + 1] });
            continue;
        }
        let centre = vertices.len() as u32;
        vertices.push(Vertex { pos: [0.0, y, 0.0], normal: [0.0, normal, 0.0], uv: [0.5, y] });
        let first = vertices.len() as u32;
        for i in 0..sides {
            let (c, s) = ring(i);
            let r = 1.0 + (taper - 1.0) * y;
            vertices.push(Vertex { pos: [c * r, y, s * r], normal: [0.0, normal, 0.0], uv: [0.5 + 0.5 * c, 0.5 + 0.5 * s] });
        }
        for i in 0..sides {
            let (a, b) = (first + i, first + (i + 1) % sides);
            indices.extend_from_slice(&if normal < 0.0 { [centre, a, b] } else { [centre, b, a] });
        }
    }
    PartGeometry { id, vertices, indices }
}

/// A closed unit ball: knuckles where stem runs meet and, stretched, the\n/// collar where a branch leaves its parent.
fn collar(id: u64) -> PartGeometry {
    let (rings, sides) = (4u32, 8u32);
    let mut vertices = vec![Vertex { pos: [0.0, -1.0, 0.0], normal: [0.0, -1.0, 0.0], uv: [0.5, 0.0] }];
    for r in 1..rings {
        let a = r as f32 / rings as f32 * std::f32::consts::PI;
        for i in 0..sides {
            let b = i as f32 / sides as f32 * TAU;
            let n = Vec3::new(a.sin() * b.cos(), -a.cos(), a.sin() * b.sin());
            vertices.push(Vertex { pos: n.to_array(), normal: n.to_array(), uv: [i as f32 / sides as f32, r as f32 / rings as f32] });
        }
    }
    vertices.push(Vertex { pos: [0.0, 1.0, 0.0], normal: [0.0, 1.0, 0.0], uv: [0.5, 1.0] });
    let top = vertices.len() as u32 - 1;
    let at = |r: u32, i: u32| 1 + (r - 1) * sides + i % sides;
    let mut indices = Vec::new();
    for i in 0..sides {
        indices.extend_from_slice(&[0, at(1, i), at(1, i + 1)]);
        indices.extend_from_slice(&[top, at(rings - 1, i + 1), at(rings - 1, i)]);
        for r in 1..rings - 1 {
            indices.extend_from_slice(&[at(r, i), at(r + 1, i), at(r + 1, i + 1), at(r, i), at(r + 1, i + 1), at(r, i + 1)]);
        }
    }
    PartGeometry { id, vertices, indices }
}

fn unit(variant: u64, index: u64, tag: u64) -> f32 {
    let mut x = variant.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ index.wrapping_mul(0xbf58_476d_1ce4_e5b9) ^ tag.wrapping_mul(0x94d0_49bb_1331_11eb);
    x = (x ^ (x >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    ((x ^ (x >> 32)) >> 40) as f32 / (1u64 << 24) as f32
}

/// A needle base vertex's uv: its outward direction octahedron-encoded,
/// with v shifted by -4 to mark it (raster.wgsl needle_widen widens the
/// needle to a minimum on-screen width along it). Needles have no texture.
pub fn needle_base_uv(out: Vec3) -> [f32; 2] {
    let p = out / (out.x.abs() + out.y.abs() + out.z.abs()).max(1e-12);
    let xy = if p.z >= 0.0 { [p.x, p.y] } else { [(1.0 - p.y.abs()) * p.x.signum(), (1.0 - p.x.abs()) * p.y.signum()] };
    [xy[0], xy[1] - 4.0]
}

/// A bottlebrush of long needles along the last 30 cm of a shoot (+Y, ending
/// at the origin), splaying out and forward; a stand-in until a proper mesh
/// replaces it.
fn tuft(id: u64, variant: u64, b: &Look) -> PartGeometry {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let (needles, length, reach) = (b.brush_needles.clamp(1, 2000), b.needle_length.clamp(0.01, 1.0), b.brush_reach.clamp(0.01, 1.0));
    let spread = b.brush_spread.clamp(0.2, 3.0);
    let (width, round) = (b.needle_width.clamp(0.0005, 0.02), b.brush_round.clamp(0.0, 1.0));
    let b_leaf = b.leaf.clamp(0.0, 2.0);
    let joined = b.joined.clamp(0.0, 1.5);
    // The shoot (+Y, ending at the origin) and `twigs` side twigs leaving it
    // forward and outward: the needles on a spruce spray then fan away from
    // one another instead of meeting at the shoot's tip (Joep, 9 November:
    // the plumes read convergent). Without twigs: the shoot alone (pine).
    let twigs = b.twigs.min(12) as usize;
    let flat = b.flat.clamp(0.0, 1.0);
    let mut shoots = vec![(Vec3::Y * -reach, Vec3::Y, reach)];
    for k in 0..twigs {
        // Round the shoot near its tip; or, flat, down its whole length in
        // pairs left and right (x) that hang a little (-z): a spruce frond,
        // widest at the back. assemble() lays x level and z up.
        let share = (k as f32 + 0.5) / twigs as f32;
        let from = -reach * ((0.2 + 0.45 * share) * (1.0 - flat) + (0.12 + 0.8 * share) * flat);
        let around = (k as f32 / twigs as f32 + 0.15 * unit(variant, k as u64, 6)) * TAU;
        let lean = 0.55 + 0.3 * unit(variant, k as u64, 7);
        let radial = Vec3::new(around.cos(), 0.0, around.sin());
        let level = Vec3::new(if k % 2 == 0 { 1.0 } else { -1.0 }, 0.0, -0.35 + 0.3 * (unit(variant, k as u64, 12) - 0.5)).normalize();
        let out = (radial * (1.0 - flat) + level * flat).normalize_or(level);
        let dir = out * lean.sin() + Vec3::Y * lean.cos();
        shoots.push((Vec3::Y * from, dir, -from * 0.75));
    }
    // Side twigs carry their balls on a thin stalk (Joep, 9 November: the
    // plumes hang on twigs off a larger branch): a closed three-sided prism
    // in the needle material, so it needs no second material per brush.
    for &(start, dir, len) in shoots.iter().skip(1) {
        let r = width * 2.5;
        let s0 = dir.cross(if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize();
        let u0 = dir.cross(s0).normalize();
        let base = vertices.len() as u32;
        for end in [start, start + dir * len] {
            for k in 0..3 {
                let a = k as f32 / 3.0 * TAU;
                let out = s0 * a.cos() + u0 * a.sin();
                vertices.push(Vertex { pos: (end + out * r * if end == start { 1.0 } else { 0.6 }).to_array(), normal: out.to_array(), uv: needle_base_uv(out) });
            }
        }
        for k in 0..3u32 {
            let (a, b) = (base + k, base + (k + 1) % 3);
            indices.extend_from_slice(&[a, b, b + 3, a, b + 3, a + 3]);
        }
        indices.extend_from_slice(&[base, base + 2, base + 1, base + 3, base + 4, base + 5]);
    }
    let total: f32 = shoots.iter().map(|s| s.2).sum();
    for i in 0..needles {
        let v = i as u64;
        // The shoot a needle sits on, by length.
        let mut pick = unit(variant, v, 8) * total;
        let (start, dir, len) = *shoots.iter().find(|s| { pick -= s.2; pick <= 0.0 }).unwrap_or(&shoots[0]);
        // Fascicles along the shoot, denser near its tip:
        // `tip_spread` from the shoot at the tip, splaying out to `spread`
        // further back, a starburst round the bud as on a Jeffrey pine.
        let pinnate = b.pinnate > 0.0 && twigs == 0;
        let strip = pinnate && joined > 0.0;
        let pairs = needles.div_ceil(2) as f32;
        let back = if strip { len * ((v / 2) as f32 + 0.5) / pairs }
            else if pinnate { len * ((v / 2) as f32 + 0.5 * unit(variant, v, 5)) / ((needles + 1) / 2) as f32 }
            else { len * unit(variant, v, 5).powf(b.ball.clamp(0.5, 8.0)) };
        let t = back / len;
        let along = -back;
        let tip_spread = b.tip_spread.clamp(0.05, spread);
        let tilt = if pinnate { b.pinnate + if strip { 0.05 } else { 0.15 } * (unit(variant, v, 1) - 0.5) }
            else { (tip_spread + (spread - tip_spread) * t.sqrt() + 0.3 * (unit(variant, v, 1) - 0.5)).max(0.05) };
        // Pinnate: left (-x) and right (+x) in turn, a little above level
        // (+z after assemble lays the brush flat): a shallow V.
        let around = if pinnate { TAU * if v % 2 == 0 { 0.25 - 0.03 } else { 0.75 + 0.03 } } else { unit(variant, v, 2) * TAU };
        // Relative to the needle's own shoot.
        let (ds, du) = { let s = dir.cross(if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize(); (s, dir.cross(s).normalize()) };
        let axis = (dir * tilt.cos() + (ds * around.cos() + du * around.sin()) * tilt.sin()).normalize();
        // A leaflet's blade widens along its shoot (lying in the frond's
        // plane); a needle's or leaf's sideways.
        let side = if pinnate { (dir - axis * dir.dot(axis)).normalize_or(Vec3::Y) }
            else { axis.cross(if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize() };
        let up = axis.cross(side).normalize();
        let root = start + dir * (len + along) + axis * 0.006;
        let long = length * if strip { 0.92 + 0.12 * unit(variant, v, 3) } else { 0.7 + 0.5 * unit(variant, v, 3) };
        let tip = root + axis * long - Vec3::Y * 0.12 * long * unit(variant, v, 4);
        // A closed sliver (three-sided base, one tip): foliage optics need
        // every edge shared by two faces.
        // Normals lean toward the brush's outward direction (a ball round the
        // shoot's tip), so a brush shades as one mass instead of per needle.
        let ball = (tip - Vec3::Y * 0.5 * reach).normalize();
        let bend = |n: Vec3| (n * (1.0 - round) + ball * round).normalize_or(ball);
        let b = vertices.len() as u32;
        if b_leaf > 0.0 {
            // A broad leaf: a kite-shaped blade, widest two fifths of the
            // way out, folded a little along its midrib. Four corners, four
            // triangles: a very flat tetrahedron, so it is closed and costs
            // what a needle costs. (A lens with a rim of six was 12
            // triangles a leaf and a birch forest 36M in view.)
            let reach = tip - root;
            let face = side.cross(reach).normalize_or(up);
            let half = long * b_leaf * 0.5;
            let fold = face * half * 0.08;
            let mut corners = [root + reach * 0.1 - fold, root + reach * 0.42 + side * half + fold, tip - fold, root + reach * 0.42 - side * half + fold];
            let mut normals = [bend(face); 4];
            // Across and along the blade, for its veins (shade.wgsl leaf_veins).
            let mut uvs = [[0.5, 0.1], [1.0, 0.42], [0.5, 1.0], [0.0, 0.42]];
            if strip {
                // Across from 2: side by side veins, no midrib of its own.
                uvs = [[2.0, 0.0], [3.0, 0.0], [3.0, 1.0], [2.0, 1.0]];
                // Joined brushes form one paddle. Its three templates are
                // the base, middle and tip. Vary width at both corners so
                // the rim follows a curve across neighbouring strips.
                let foot = dir * (0.5 * joined * len / pairs);
                let thin = face * 0.002;
                let rim = |sign: f32| {
                    let f = 1.0 - t + 0.5 * sign / pairs;
                    let width = match variant {
                        0 => 0.16 + 0.78 * (f * (2.0 - f)),
                        2 => 0.94 - 0.89 * f * f,
                        _ => 0.94 + 0.06 * (4.0 * f * (1.0 - f)),
                    };
                    root + foot * (0.95 * sign) + reach * width - Vec3::Z * (0.05 * width * width)
                };
                corners = [root - foot - thin, root + foot + thin, rim(1.) - thin, rim(-1.) + thin];
                // The blade arches from the rib and hangs at its edge, all
                // strips alike, so the shading runs on across them.
                let upper = if face.z < 0.0 { -face } else { face };
                let (rib, edge) = ((upper - axis * 0.35).normalize(), (upper + axis * 0.35).normalize());
                normals = [rib, rib, edge, edge];
            }
            for ((corner, normal), uv) in corners.iter().zip(normals).zip(uvs) {
                vertices.push(Vertex { pos: corner.to_array(), normal: normal.to_array(), uv });
            }
            let inward = (corners[1] - corners[0]).cross(corners[2] - corners[0]).dot(corners[3] - corners[0]) > 0.0;
            for [p, q, r] in [[0u32, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]] {
                indices.extend_from_slice(&if inward { [b + p, b + r, b + q] } else { [b + p, b + q, b + r] });
            }
            continue;
        }
        for k in 0..3 {
            let a = k as f32 / 3.0 * TAU;
            let out = side * a.cos() + up * a.sin();
            // The uv carries the widening direction for the raster's
            // minimum needle width (raster.wgsl needle_widen).
            vertices.push(Vertex { pos: (root + out * width).to_array(), normal: bend(out).to_array(), uv: needle_base_uv(out) });
        }
        vertices.push(Vertex { pos: tip.to_array(), normal: bend((tip - root).normalize()).to_array(), uv: [0.5, 1.0] });
        indices.extend_from_slice(&[b, b + 2, b + 1, b, b + 1, b + 3, b + 1, b + 2, b + 3, b + 2, b, b + 3]);
    }
    PartGeometry { id, vertices, indices }
}

impl Parts {
    /// Placeholder parts for a long-needled pine.
    pub fn long_needle_pine() -> Self { Self::for_look(&Look::jeffrey_pine()) }

    /// Pine parts with the look's needle brushes (brush_needles,
    /// needle_length, brush_spread, brush_reach).
    pub fn for_look(look: &Look) -> Self {
        const STEM: u64 = 0x5047_5354_0000_0000;
        const TUFT: u64 = 0x5047_5446_0000_0000;
        // The brush's shape is part of its identity (and so of every cook key).
        // 2: needle base uvs carry the widening direction.
        // Joined paddles have their own edge profiles and assembly. Change
        // only their cook keys so large conifer catalogues stay usable.
        let mut h = TUFT ^ if look.joined > 0.0 { 3 } else { 2 };
        for x in [u64::from(look.brush_needles), u64::from(look.needle_length.to_bits()), u64::from(look.brush_spread.to_bits()), u64::from(look.brush_reach.to_bits()), u64::from(look.needle_width.to_bits()), u64::from(look.brush_round.to_bits()), u64::from(look.tip_spread.to_bits()), u64::from(look.twigs), u64::from(look.ball.to_bits()), u64::from(look.flat.to_bits()), u64::from(look.leaf.to_bits()), u64::from(look.pinnate.to_bits()), u64::from(look.joined.to_bits())] {
            h = (h ^ x).wrapping_mul(0x100_0000_01b3).rotate_left(17);
        }
        let tuft_id = (h & !0xff) | (TUFT & 0xff);
        Self {
            stems: std::array::from_fn(|k| stem(STEM + 1 + k as u64, [6, 10, 3][k / 4], TAPERS[k % 4])),
            collar: collar(STEM + 16),
            tufts: (0..3).map(|v| tuft(tuft_id + v, v, look)).collect(),
        }
    }
}

/// Members one branch may carry: virtual member ids hold 12 bits
/// (vegetation_asset), with a little headroom.
const MAX_BRANCH_MEMBERS: usize = 4000;

/// Limits for a grown plant: the recipe limits with room for an old pine's
/// ~5k stems and ~10k needle brushes.
pub fn limits() -> Limits {
    Limits { max_instances: 24576, max_parts: 18, ..crate::plant_recipe::recipe_limits() }
}

/// Colours of the wood and the needles, and the needle brushes
/// (Parts::needle_brushes takes the brush fields).
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Look {
    pub wood: [f32; 3],
    pub needles: [f32; 3],
    /// Needles in one bottlebrush.
    pub brush_needles: u32,
    /// Typical needle length, metres.
    pub needle_length: f32,
    /// How far needles splay from the shoot at the back of a brush, radians
    /// (forward at the tip; 1.6 is sideways, more points back).
    pub brush_spread: f32,
    /// Length of shoot the needles sit on behind its tip, metres.
    pub brush_reach: f32,
    /// Needle radius at its base, metres.
    pub needle_width: f32,
    /// How far needle normals bend toward the brush's outward direction, 0 to
    /// 1: 0 shades each needle on its own (speckles from afar), 1 shades the
    /// brush as one soft ball.
    pub brush_round: f32,
    /// How far needles splay from the shoot at the brush's tip, radians: 0.3
    /// closes the brush to a forward point (pine), ~1 radiates it (spruce;
    /// Joep, 9 November: the plumes read convergent).
    pub tip_spread: f32,
    /// Side twigs in each brush, leaving the shoot forward and outward with
    /// needles of their own (spruce sprays); 0 for a single shoot (pine).
    pub twigs: u32,
    /// How tightly needles crowd toward each shoot's tip: the exponent on
    /// their spread along it. 1.4 spreads them along the shoot; 3 and up
    /// gathers them into a ball at the tip, a pompom per twig (Joep, 9
    /// November: 'deze bomen zijn vooral bolletjes-gebaseerd').
    pub ball: f32,
    /// 0: side twigs leave the shoot all round it, and a brush sits at any
    /// roll. 1: they leave left and right along the whole shoot and hang a
    /// little, and the brush lies level: a flat spruce frond.
    pub flat: f32,
    /// Radius from which a limb wears the trunk's wide furrowed plates,
    /// metres; thinner limbs wear fine plates. A spruce limb keeps the fine
    /// ones however thick it grows.
    pub limb_bark: f32,
    /// 0: needles. Above: each is a broad leaf, a flat ovate blade this wide
    /// as a share of its length (needle_length).
    pub leaf: f32,
    /// Share of the placement limit the wood may take before the finest
    /// twigs are left out (their sprays stay, on their own stalks). Twig
    /// pieces cannot thin with distance, sprays can.
    pub wood_share: f32,
    /// Above 0: leaflets in pairs left and right of the shoot, this far
    /// from it (radians), spread evenly along `brush_reach`: the leaflets
    /// of a palm or fern frond, with `flat` laying them level.
    pub pinnate: f32,
    /// Above 0, on pinnate leaflets: each is a strip whose foot covers this
    /// share of its stretch of shoot, instead of a blade from one point. At
    /// 1 neighbours join into one paddle leaf, split between the strips
    /// (a banana's), for the same four triangles a leaflet.
    pub joined: f32,
    /// The bark's kind: 0 furrowed plates (pine, oak), 1 smooth with lichen
    /// (most rainforest trees), 2 smooth with a palm's leaf scars round it.
    /// Between, one turns into the next.
    pub bark: f32,
}

impl Default for Look {
    fn default() -> Self { Self::jeffrey_pine() }
}

impl Look {
    pub fn jeffrey_pine() -> Self {
        Self { wood: [0.11, 0.065, 0.045], needles: [0.083, 0.16, 0.08], brush_needles: 90, needle_length: 0.2, brush_spread: 1.7, brush_reach: 0.3, needle_width: 0.0025, brush_round: 0.7, tip_spread: 0.5, twigs: 0, ball: 1.4, flat: 0.0, limb_bark: 1.0, leaf: 0.0, wood_share: 0.6, pinnate: 0.0, joined: 0.0, bark: 0.0 }
    }
    /// The swiss conifer: each brush a flat frond, a shoot with eight short
    /// twigs in pairs left and right that hang a little, every one ending in
    /// a dense ball of needles radiating from the tip, the way Joep's
    /// references show branch ends (9 November). Needles are drawn long:
    /// true spruce length left the limbs and trunk showing.
    pub fn norway_spruce() -> Self {
        Self { wood: [0.09, 0.06, 0.045], needles: [0.07, 0.125, 0.04], brush_needles: 420, needle_length: 0.15, brush_spread: 1.9, brush_reach: 0.55, needle_width: 0.0012, brush_round: 0.8, tip_spread: 0.45, twigs: 8, ball: 3.5, flat: 1.0, limb_bark: 1.0, leaf: 0.0, wood_share: 0.6, pinnate: 0.0, joined: 0.0, bark: 0.0 }
    }
    /// The silver birch: white bark between black cracks, and on every
    /// shoot a spray of small ovate leaves instead of needles.
    pub fn silver_birch() -> Self {
        Self { wood: [0.62, 0.62, 0.58], needles: [0.105, 0.188, 0.06], brush_needles: 55, needle_length: 0.07, brush_spread: 1.6, brush_reach: 0.4, needle_width: 0.002, brush_round: 0.5, tip_spread: 1.2, twigs: 0, ball: 1.0, flat: 0.0, limb_bark: 0.03, leaf: 0.75, wood_share: 0.25, pinnate: 0.0, joined: 0.0, bark: 0.0 }
    }
    /// The English oak: grey-brown furrowed bark, larger dark leaves.
    pub fn english_oak() -> Self {
        Self { wood: [0.10, 0.085, 0.07], needles: [0.078, 0.141, 0.045], brush_needles: 45, needle_length: 0.11, brush_spread: 1.6, brush_reach: 0.4, needle_width: 0.002, brush_round: 0.6, tip_spread: 1.2, twigs: 0, ball: 1.0, flat: 0.0, limb_bark: 0.05, leaf: 0.6, wood_share: 0.25, pinnate: 0.0, joined: 0.0, bark: 0.0 }
    }
    /// Rainforest broadleaves: large glossy dark leaves, few to a shoot.
    pub fn kapok() -> Self {
        Self { wood: [0.15, 0.135, 0.105], needles: [0.05, 0.12, 0.035], brush_needles: 30, needle_length: 0.16, leaf: 0.55, bark: 1.0, ..Self::english_oak() }
    }
    pub fn canopy_tree() -> Self {
        Self { wood: [0.115, 0.092, 0.066], needles: [0.045, 0.105, 0.03], brush_needles: 38, needle_length: 0.15, leaf: 0.5, bark: 1.0, ..Self::english_oak() }
    }
    /// Cecropia: a few huge pale-green leaves at each limb end.
    pub fn cecropia() -> Self {
        Self { wood: [0.15, 0.12, 0.1], needles: [0.09, 0.17, 0.06], brush_needles: 9, needle_length: 0.55, brush_spread: 1.4, brush_reach: 0.25,
            tip_spread: 1.3, leaf: 0.9, bark: 1.5, ..Self::english_oak() }
    }
    /// A palm frond's leaflets: each brush a level pair of long narrow
    /// blades, left and right of the rachis.
    pub fn palm() -> Self {
        Self { wood: [0.11, 0.08, 0.06], needles: [0.07, 0.15, 0.04], brush_needles: 10, needle_length: 0.7, brush_spread: 1.5, brush_reach: 0.3,
            needle_width: 0.004, brush_round: 0.3, tip_spread: 1.4, twigs: 0, ball: 1.0, flat: 1.0, limb_bark: 0.5, leaf: 0.12, wood_share: 0.25, pinnate: 1.25, joined: 0.0, bark: 2.0 }
    }
    /// Tree fern fronds: finely cut, light green.
    pub fn tree_fern() -> Self {
        Self { wood: [0.07, 0.045, 0.03], needles: [0.08, 0.18, 0.05], brush_needles: 14, needle_length: 0.3, brush_reach: 0.2, leaf: 0.3, bark: 1.6, ..Self::palm() }
    }
    /// A paddle blade along each stalk's outer part: wide leaflets close
    /// enough to read as one blade, torn between them as a banana's are.
    pub fn banana() -> Self {
        Self { wood: [0.15, 0.21, 0.07], needles: [0.08, 0.2, 0.05], brush_needles: 4, needle_length: 0.42, brush_spread: 0.3, brush_reach: 0.3,
            needle_width: 0.01, brush_round: 0.2, tip_spread: 0.2, twigs: 0, ball: 1.0, flat: 1.0, limb_bark: 0.5, leaf: 1.0, wood_share: 0.25, pinnate: 1.2, joined: 1.0, bark: 1.0 }
    }
}

/// What an assembled plant came to.
#[derive(Clone, Copy, Debug, Default)]
pub struct Counts {
    pub bones: usize,
    pub stems: usize,
    pub tufts: usize,
    /// Tufts left out to stay inside the placement limit.
    pub tufts_dropped: usize,
}

/// A product of affine matrices with its last row exact again.
fn affine(mut m: Mat4) -> Mat4 {
    m.x_axis.w = 0.0;
    m.y_axis.w = 0.0;
    m.z_axis.w = 0.0;
    m.w_axis.w = 1.0;
    m
}

fn along(from: Vec3, to: Vec3) -> Quat {
    Quat::from_rotation_arc(Vec3::Y, (to - from).normalize_or(Vec3::Y))
}

/// Source tufts for a rest-pose cook, in growth order. A source that fits
/// keeps every tuft. At a hard limit, living terminal buds take priority,
/// then a stable seeded choice fills the remaining positions. Changing the
/// number of wind joints never changes these source instances.
pub fn rest_tuft_indices(plant: &Plant, seed: u64, budget: usize) -> Vec<usize> {
    let mut keep: Vec<_> = (0..plant.tufts.len()).collect();
    if keep.len() <= budget { return keep; }
    let mut end = vec![true; plant.segments.len()];
    for s in &plant.segments {
        if let Some(parent) = s.parent {
            if s.order == plant.segments[parent as usize].order { end[parent as usize] = false; }
        }
    }
    let terminal = |i: usize| {
        let t = &plant.tufts[i];
        let s = &plant.segments[t.segment as usize];
        end[t.segment as usize] && s.alive && t.at.distance_squared(s.to) < 1e-10
    };
    keep.select_nth_unstable_by_key(budget, |&i| (!terminal(i), unit(seed, i as u64, 9).to_bits(), i));
    keep.truncate(budget);
    keep.sort_unstable();
    keep
}

/// Long stem runs from year segments: consecutive shoots of one axis merge
/// until `reach` metres, so a tree is tens of trunk pieces, not one a year.
fn runs(plant: &Plant, reach: f32, leader_joints: &[bool]) -> Vec<(u32, Vec3, Vec3, f32, f32, bool)> {
    let n = plant.segments.len();
    let mut next = vec![None; n];
    for (i, s) in plant.segments.iter().enumerate() {
        if let Some(p) = s.parent {
            if plant.segments[p as usize].order == s.order && !leader_joints[i] {
                next[p as usize] = Some(i);
            }
        }
    }
    let mut out = Vec::new();
    for (i, s) in plant.segments.iter().enumerate() {
        // Start at axis starts only; the walk covers the rest of the axis.
        if !leader_joints[i] && s.parent.is_some_and(|p| plant.segments[p as usize].order == s.order) {
            continue;
        }
        let (mut start, mut radius, mut last, mut at) = (s.from, s.radius[0], i, i);
        while let Some(n) = next[at] {
            at = n;
            // A run also ends where the stem has narrowed as far as the
            // steepest stem part does: a longer one was drawn too thick, and
            // a limb that thins fast ended as a pole.
            if plant.segments[at].to.distance(start) >= reach || plant.segments[at].radius[1] < radius * TAPERS[3] {
                out.push((last as u32, start, plant.segments[at].to, radius, plant.segments[at].radius[1], last == i));
                start = plant.segments[at].to;
                radius = plant.segments[at].radius[0];
                last = at;
            }
        }
        let end = plant.segments[at].to;
        if end.distance(start) > 1e-3 {
            out.push((last as u32, start, end, radius, plant.segments[at].radius[1], last == i));
        }
    }
    out
}

/// Build `plant` from `parts`. Foliage-bearing forks share the bone budget
/// between main boughs and finer laterals. Unselected axes follow the nearest
/// selected ancestor. Twig runs merge and tufts thin to fit the instance budget.
pub fn assemble(plant: &Plant, parts: &Parts, look: Look, seed: u64, limits: Limits) -> Result<(Assembly, Counts), String> {
    let n = plant.segments.len();
    // Each axis starts where a lateral shoot forks from a different growth
    // order. Count the foliage supported by that fork, including its children.
    let mut foliage = vec![0u32; n];
    let mut highest_tuft = vec![f32::NEG_INFINITY; n];
    for tuft in &plant.tufts {
        let i = tuft.segment as usize;
        foliage[i] += 1;
        highest_tuft[i] = highest_tuft[i].max(tuft.at.y);
    }
    for (i, segment) in plant.segments.iter().enumerate().rev() {
        if let Some(p) = segment.parent {
            foliage[p as usize] += foliage[i];
            highest_tuft[p as usize] = highest_tuft[p as usize].max(highest_tuft[i]);
        }
    }
    let budget = limits.max_branches.saturating_sub(1);
    let crown_bands = (budget.div_ceil(2) as f32).sqrt().round().max(1.) as usize;
    let height = plant.height();
    let crown_base = plant.crown_base();
    let crown_depth = (height - crown_base).max(1e-5);
    // The narrowing central leader also carries living needles. Its upper
    // growth intervals flex about the actual annual joints on the trunk.
    let mut leader_joints = vec![false; n];
    for (joint, distance_from_tip) in [2.0, 0.5].into_iter().enumerate() {
        if joint >= budget / 2 { break; }
        let fraction = (1.0 - distance_from_tip / crown_bands as f32).max(0.);
        let y = crown_base + crown_depth * fraction;
        if let Some((i, _)) = plant.segments.iter().enumerate().filter(|(i,s)|
            s.order == 0 && s.parent.is_some() && foliage[*i] > 0 && s.from.y <= y)
            .max_by(|(_,a),(_,b)| a.from.y.total_cmp(&b.from.y)) {
            leader_joints[i] = true;
        }
    }
    let cut = |joints: &[bool]| {
        let mut reach = 0.6;
        loop {
            let r = runs(plant, reach, joints);
            if r.len() * 3 <= limits.max_instances || reach > 64.0 {
                break r;
            }
            reach *= 1.5;
        }
    };
    // Limbs without a bone of their own ride the trunk. One bone holds
    // MAX_BRANCH_MEMBERS members, and a grown crown has several times that on
    // limbs too many to each get a bone, so the trunk is cut into lengths
    // that each carry the whorls springing from them, the first right above
    // the foot. The trunk bends a little at every cut, so it sways along its
    // whole length and takes every limb with it.
    let mut carrier = vec![false; n];
    {
        let mut members = vec![0usize; n];
        for stem in cut(&leader_joints) { members[stem.0 as usize] += 3; }
        for tuft in &plant.tufts { members[tuft.segment as usize] += 1; }
        for (i, segment) in plant.segments.iter().enumerate().rev() {
            if let Some(p) = segment.parent { members[p as usize] += members[i]; }
        }
        let mut above = vec![None; n];
        for (i, s) in plant.segments.iter().enumerate() {
            if let (0, Some(p)) = (s.order, s.parent) { above[p as usize] = Some(i); }
        }
        let (mut load, mut carriers) = (0, 0);
        let mut at = plant.segments.iter().position(|s| s.order == 0 && s.parent.is_none());
        while let Some(i) = at {
            let own = members[i] - above[i].map_or(0, |next| members[next]);
            if leader_joints[i] {
                load = 0;
            } else if load > 0 && (carriers == 0 || load + own > MAX_BRANCH_MEMBERS / 2) && carriers < budget / 3 && plant.segments[i].parent.is_some() {
                carrier[i] = true;
                carriers += 1;
                load = 0;
            }
            load += own;
            at = above[i];
        }
    }
    for i in 0..n { leader_joints[i] |= carrier[i]; }
    let mut stems = cut(&leader_joints);
    // A big old crown has more twigs than the placement limit holds. Wood
    // (runs with their collars, knuckles and caps) may take `Look::wood_share`
    // of it, foliage needs the rest: past that the finest axes are left out
    // whole, thinnest first. Their brushes stay.
    const JOINT_RADIUS: f32 = 0.025;
    // From 12 mm a side shoot gets a collar, from 15 mm a stem is ten-sided.
    const COLLAR_RADIUS: f32 = 0.012;
    const ROUND_RADIUS: f32 = 0.015;
    // Under 8 mm a stem is a three-sided twig: round sides only show from
    // within a metre or two, and twigs are most of a crown's pieces.
    const THIN_RADIUS: f32 = 0.008;
    let wood_room = (limits.max_instances as f32 * look.wood_share.clamp(0.05, 0.9)) as usize;
    let pieces = |runs: &[(u32, Vec3, Vec3, f32, f32, bool)]| {
        runs.len() + 2 * usize::from(runs[0].3 > COLLAR_RADIUS) + runs[1..].iter().filter(|r| r.3 > JOINT_RADIUS).count()
            + usize::from(runs[runs.len() - 1].4 > JOINT_RADIUS)
    };
    {
        let order = |r: &(u32, Vec3, Vec3, f32, f32, bool)| plant.segments[r.0 as usize].order;
        let finest = stems.iter().map(order).max().unwrap_or(0);
        // Axes: a first run and the runs that continue it.
        let mut axes: Vec<(usize, usize)> = Vec::new();
        for (i, r) in stems.iter().enumerate() {
            match axes.last_mut() { Some(a) if !r.5 => a.1 = i + 1, _ => axes.push((i, i + 1)) }
        }
        let mut twigs: Vec<_> = axes.iter().copied().filter(|a| finest > 0 && order(&stems[a.0]) == finest).collect();
        twigs.sort_by(|a, c| stems[a.0].3.total_cmp(&stems[c.0].3).then(a.0.cmp(&c.0)));
        let mut gone = vec![false; stems.len()];
        let mut left: usize = axes.iter().map(|a| pieces(&stems[a.0..a.1])).sum();
        for (from, to) in twigs {
            if left <= wood_room { break; }
            gone[from..to].fill(true);
            left -= pieces(&stems[from..to]);
        }
        let mut i = 0;
        stems.retain(|_| { i += 1; !gone[i - 1] });
    }
    let stems = stems;
    let taper_of = |radius: f32, end: f32| {
        let wanted = (end / radius.max(1e-6)).clamp(0.6, 1.0);
        (0..4).min_by(|&a, &c| (TAPERS[a] - wanted).abs().total_cmp(&(TAPERS[c] - wanted).abs())).unwrap_or(0)
    };
    // What each run is drawn with: its start radius and taper class. A run
    // that continues an axis starts at the width the run before it was drawn
    // to and aims at where the next one really starts, so the pieces of a
    // trunk or limb meet without a ledge. (The four taper classes and the
    // 3 % a year's shoot narrows left a step at every joint.)
    let bits = |p: Vec3| p.to_array().map(f32::to_bits);
    let ends: std::collections::HashMap<_, _> = stems.iter().enumerate().map(|(i, s)| ((bits(s.2), plant.segments[s.0 as usize].order), i)).collect();
    let starts: std::collections::HashMap<_, _> = stems.iter().enumerate().map(|(i, s)| ((bits(s.1), plant.segments[s.0 as usize].order), i)).collect();
    let mut drawn: Vec<(f32, usize)> = Vec::with_capacity(stems.len());
    for (i, s) in stems.iter().enumerate() {
        let order = plant.segments[s.0 as usize].order;
        // Only an earlier run of the same axis: side shoots of one order can
        // spring from the same point.
        let before = ends.get(&(bits(s.1), order)).copied().filter(|&p| p < i && (!s.5 || order == 0));
        let start = before.map_or(s.3, |p: usize| drawn[p].0 * TAPERS[drawn[p].1]);
        let aim = starts.get(&(bits(s.2), order)).filter(|&&n| n > i && (!stems[n].5 || order == 0)).map_or(s.4, |&n| stems[n].3);
        drawn.push((start, taper_of(start, aim)));
    }
    let continues = |i: usize| stems.get(i + 1).is_some_and(|r| !r.5);
    let collars_for = |i: usize| {
        let r = stems[i];
        let side = r.5 && plant.segments[r.0 as usize].order > 0;
        2 * usize::from(side && drawn[i].0 > COLLAR_RADIUS) + usize::from(!side && !r.5 && drawn[i].0 > JOINT_RADIUS) + usize::from(!continues(i) && r.4 > JOINT_RADIUS)
            + 2 * usize::from(r.5 && plant.segments[r.0 as usize].parent.is_none() && r.3 > JOINT_RADIUS)
    };
    let collars: usize = (0..stems.len()).map(collars_for).sum();
    let mut forks: Vec<_> = (0..n).filter(|&i| {
        let s = plant.segments[i];
        foliage[i] > 0 && s.order > 0
            && s.parent.is_some_and(|p| plant.segments[p as usize].order < s.order)
    }).collect();
    forks.sort_unstable_by_key(|&i| (std::cmp::Reverse(foliage[i]), i));
    // Interleave height bands within each branching tier. A short new shoot
    // near the crown tip can then animate even on a tree with larger low boughs.
    let mut rank_per_band = vec![[0usize; 2]; crown_bands];
    let mut priority = vec![0usize; n];
    for &i in &forks {
        let s = plant.segments[i];
        // Upper whorls occupy successively smaller vertical spans. Classify
        // a limb by the live foliage it reaches, including upturned laterals.
        let depth = ((height - highest_tuft[i]) / crown_depth).clamp(0., 1.);
        let band = ((1.0 - depth.sqrt()) * crown_bands as f32) as usize;
        let rank = &mut rank_per_band[band.min(crown_bands - 1)][usize::from(s.order > 1)];
        priority[i] = *rank;
        *rank += 1;
    }
    forks.sort_by_key(|&i| priority[i]);
    let mut axis = vec![0; n];
    for (i, s) in plant.segments.iter().enumerate() {
        axis[i] = s.parent.map_or(i, |p| {
            if plant.segments[p as usize].order == s.order { axis[p as usize] } else { i }
        });
    }
    // Keep the supporting boughs and reserve space for their real laterals.
    // Ancestors sort before their children at equal supported foliage counts.
    let mut selected = leader_joints;
    let mut count = selected.iter().filter(|&&yes| yes).count();
    for &i in forks.iter().filter(|&&i| plant.segments[i].order == 1).take((budget - count).div_ceil(2)) {
        selected[i] = true;
        count += 1;
    }
    // Crowded specimens can have thousands of unselected woody runs on the
    // root alone. Reserve real supporting forks before spending the remaining
    // slots on finer motion, so each virtual owner still fits its member IDs.
    if stems.len() + collars > MAX_BRANCH_MEMBERS {
        let mut wood = vec![0usize; n];
        for (i, stem) in stems.iter().enumerate() {
            wood[stem.0 as usize] += 1 + collars_for(i);
        }
        let mut support = vec![0; n];
        let mut loads = vec![0usize; n + 1]; // 0 is the root, i + 1 a selected fork
        let mut subtree = wood.clone();
        for (i, seg) in plant.segments.iter().enumerate().rev() {
            if let Some(p) = seg.parent { subtree[p as usize] += subtree[i]; }
        }
        let mut axes: Vec<_> = (0..n).filter(|&i| axis[i] == i && plant.segments[i].order != 0).collect();
        axes.sort_unstable_by_key(|&i| (std::cmp::Reverse(subtree[i]), i));
        while count < budget {
            loads.fill(0);
            for (i, seg) in plant.segments.iter().enumerate() {
                support[i] = if selected[i] { i + 1 } else { seg.parent.map_or(0, |p| support[p as usize]) };
                loads[support[i]] += wood[i];
            }
            let Some(&fork) = axes.iter().find(|&&i| !selected[i] && loads[support[i]] > MAX_BRANCH_MEMBERS) else { break; };
            selected[fork] = true;
            count += 1;
        }
    }
    for &i in &forks {
        if count == budget { break; }
        let s = plant.segments[i];
        if !selected[i] && s.order > 1 && s.parent.is_some_and(|p| selected[axis[p as usize]]) {
            selected[i] = true;
            count += 1;
        }
    }
    for &i in &forks {
        if count == budget { break; }
        if !selected[i] && (plant.segments[i].order == 1 ||
            plant.segments[i].parent.is_some_and(|p| selected[axis[p as usize]])) {
            selected[i] = true;
            count += 1;
        }
    }
    let max_radius = forks.iter().map(|&i| plant.segments[i].radius[0]).fold(1e-5_f32, f32::max);
    let mut limb = vec![0; n];
    let mut branches = vec![BranchGroup { id: seed ^ 0x4252_414e_4348, parent: None, rest: Mat4::IDENTITY, stiffness: 1.0 }];
    let mut inverse = vec![Mat4::IDENTITY];
    // The stiffest a bone's children may be: its own, or for a trunk length
    // what it inherited. The trunk lengths share one joint's bend between
    // them, so many cuts do not add up to a whip.
    let trunk_cuts = carrier.iter().filter(|&&yes| yes).count().max(1) as f32;
    let mut cap = vec![1.0f32];
    for (i, s) in plant.segments.iter().enumerate() {
        let parent = s.parent.map_or(0, |p| limb[p as usize]);
        limb[i] = parent;
        if !selected[i] { continue; }
        let world = Mat4::from_rotation_translation(along(s.from, s.to), s.from);
        // A leader tapers from the trunk base. Comparing it to a lateral
        // bough would clamp even its slender upper intervals to full stiffness.
        let support_radius = if s.order == 0 { plant.trunk_radius().max(1e-5) } else { max_radius };
        let relative_radius = (s.radius[0] / support_radius).clamp(0., 1.);
        let bends = (0.16 + 0.76 * relative_radius.sqrt()).min(cap[parent as usize]);
        let stiffness = if carrier[i] { 1.0 - (1.0 - bends) / trunk_cuts } else { bends };
        cap.push(if carrier[i] { cap[parent as usize] } else { bends });
        limb[i] = branches.len() as u32;
        branches.push(BranchGroup {
            id: seed ^ 0x4252_414e_4348 ^ ((i as u64 + 1) << 20),
            parent: Some(parent),
            rest: affine(inverse[parent as usize] * world),
            stiffness,
        });
        inverse.push(world.inverse());
    }
    let bone_of = |segment: u32| limb[segment as usize];

    // One bark for every stem from 3 cm up (bands where a trunk crossed a
    // size class showed as seams), smooth young twigs below (materials 0 and
    // 2; 1 is the needles).
    // Thinner wood from 12 mm wears the same bark with plates a third the
    // size (material 3).
    let wood = |radius: f32, order: u32| if radius >= if order == 0 { 0.03 } else { look.limb_bark.max(0.03) } { 0 } else if radius >= 0.012 { 3 } else { 2 };

    let room = limits.max_instances.saturating_sub(stems.len() + collars);
    let keep = (room as f32 / plant.tufts.len().max(1) as f32).min(1.0);
    let mut instances = Vec::with_capacity(limits.max_instances);
    for (i, &(segment, from, to, _, end, first)) in stems.iter().enumerate() {
        let b = bone_of(segment);
        let (radius, taper) = drawn[i];
        // Overlap the next run a little so the rings meet without a seam.
        let length = from.distance(to) + radius.min(0.05);
        let world = Mat4::from_scale_rotation_translation(Vec3::new(radius, length, radius), along(from, to), from);
        let round = if radius > ROUND_RADIUS { 4 } else if radius < THIN_RADIUS { 8 } else { 0 };
        let part = taper as u32 + round;
        let bark = wood(radius, plant.segments[segment as usize].order);
        instances.push(PartInstance { id: seed ^ (0x5354 << 40) ^ i as u64, part, branch: b, rest: affine(inverse[b as usize] * world), material: bark });
        let mut piece = |tag: u64, part: u32, scale: Vec3, centre: Vec3| {
            let world = Mat4::from_scale_rotation_translation(scale, along(from, to), centre);
            instances.push(PartInstance { id: seed ^ (tag << 40) ^ i as u64, part, branch: b, rest: affine(inverse[b as usize] * world), material: bark });
        };
        let axis = (to - from).normalize_or(Vec3::Y);
        if first && plant.segments[segment as usize].parent.is_none() && radius > JOINT_RADIUS {
            // Root flare: the trunk widens into the ground along a hollow
            // curve: two rings of taper 0.72 that start 1.5 radii below the
            // surface, so a slope shows no gap. The upper one ends at the
            // trunk's width, the lower one ends flush on the upper one.
            let ([upper, lower], [high, low]) = flare(radius, |d| radius * (1.0 - (1.0 - TAPERS[taper]) * (d / length).min(1.0)));
            for (k, (wide, tall)) in [(upper, high), (lower, low)].into_iter().enumerate() {
                piece(0x5246 + k as u64, 7, Vec3::new(wide, tall + radius * FLARE_BELOW, wide), from - axis * radius * FLARE_BELOW);
            }
        }
        if first && plant.segments[segment as usize].order > 0 {
            if radius > COLLAR_RADIUS {
                // A branch collar: the limb leaves its parent through a
                // swelling that is widest at the parent's bark and eases
                // into the limb over three to four of its radii. Two rings of taper
                // 0.72 that start inside the parent: the long one ends at
                // the limb's width, the short one ends flush on the long one.
                let parent = plant.segments[segment as usize].parent.map_or(radius, |p| plant.segments[p as usize].radius[1]);
                let inside = parent * 0.5;
                let (long, short) = (inside + radius * 3.5, inside + radius * 1.4);
                // The limb's own width where the long ring ends, a hair proud.
                let limb = |d: f32| radius * (1.0 - (1.0 - TAPERS[taper]) * (d / length).min(1.0)) * 1.02;
                let base = limb(long) / 0.72;
                let wide = base * (1.0 - 0.28 * short / long) / 0.72;
                piece(0x434c, 3 + round, Vec3::new(base, long, base), from + axis * inside);
                piece(0x434d, 3 + round, Vec3::new(wide, short, wide), from + axis * inside);
            }
        } else if radius > JOINT_RADIUS && !first {
            // A knuckle as wide as the two meeting rings hides the crack
            // where the axis bends.
            piece(0x4b4e, 12, Vec3::splat(radius * 1.03), from);
        }
        if !continues(i) && end > JOINT_RADIUS {
            // A rounded end instead of a flat cap.
            piece(0x454e, 12, Vec3::splat(radius * TAPERS[taper]), from + axis * length);
        }
    }
    // A branch draws its members as virtual instances with 12-bit member ids
    // (vegetation_asset): crowded rules (many limbs riding the trunk's bone,
    // many plumes) thin that branch's brushes to fit, the kept ones larger.
    let mut on_branch = vec![0usize; branches.len()];
    for inst in &instances { on_branch[inst.branch as usize] += 1; }
    let mut wanted = vec![0usize; branches.len()];
    for t in &plant.tufts { wanted[bone_of(t.segment) as usize] += 1; }
    let branch_keep: Vec<f32> = (0..branches.len()).map(|b| {
        let room = MAX_BRANCH_MEMBERS.saturating_sub(on_branch[b]) as f32;
        (room / (wanted[b] as f32 * keep).max(1.0)).min(1.0)
    }).collect();
    let mut placed = 0;
    let paddle = look.joined > 0. && look.pinnate > 0. && parts.tufts.len() == 3;
    let mut bladed = Vec::new();
    if paddle {
        bladed.resize(n, false);
        for tuft in &plant.tufts { bladed[tuft.segment as usize] = true; }
    }
    for (i, t) in plant.tufts.iter().enumerate() {
        let b = bone_of(t.segment);
        let kept = keep * branch_keep[b as usize];
        // Kept at random to spread the thinning; the draw can overshoot the
        // room by chance, so stop at the limits instead of failing the plant.
        if unit(seed, i as u64, 9) >= kept || instances.len() >= limits.max_instances || on_branch[b as usize] >= MAX_BRANCH_MEMBERS {
            continue;
        }
        on_branch[b as usize] += 1;
        // Kept tufts grow to cover for the ones the limits leave out.
        // Grow a little for the left-out ones, not into balls.
        let size = (0.75 + 0.45 * t.fullness) * (1.0 / kept.sqrt()).min(1.15);
        let twist = Quat::from_axis_angle(Vec3::Y, unit(seed, i as u64, 10) * TAU);
        // A flat brush lies level: its x sideways, its z on the upper side.
        let side = t.axis.cross(Vec3::Y);
        let level = if side.length_squared() > 1e-4 {
            let x = side.normalize();
            Quat::from_mat3(&glam::Mat3::from_cols(x, t.axis.normalize(), x.cross(t.axis).normalize()))
        } else { along(Vec3::ZERO, t.axis) * twist };
        let turn = if look.flat > 0.0 { (along(Vec3::ZERO, t.axis) * twist).slerp(level, look.flat.clamp(0.0, 1.0)) } else { along(Vec3::ZERO, t.axis) * twist };
        let (scale, variant) = if paddle {
            let j = t.segment as usize;
            let segment = &plant.segments[j];
            let base = segment.parent.is_none_or(|p| !bladed[p as usize] || plant.segments[p as usize].order != segment.order);
            let shape = if foliage[j] == 1 { 2 } else if base { 0 } else { 1 };
            // Each piece spans just its own section of the rib. Older
            // blades can narrow without opening gaps across their length.
            let y = segment.from.distance(segment.to) / look.brush_reach.clamp(0.01, 1.0);
            (Vec3::new(size, y.max(0.01), size), shape)
        } else {
            (Vec3::splat(size), (unit(seed, i as u64, 11) * parts.tufts.len() as f32) as u32 % parts.tufts.len().max(1) as u32)
        };
        let world = Mat4::from_scale_rotation_translation(scale, turn, t.at);
        let part = 13 + variant;
        instances.push(PartInstance { id: seed ^ (0x5446 << 40) ^ i as u64, part, branch: b, rest: affine(inverse[b as usize] * world), material: 1 });
        placed += 1;
    }
    let counts = Counts { bones: branches.len(), stems: stems.len() + collars, tufts: placed, tufts_dropped: plant.tufts.len() - placed };
    // Wood: procedural bark (shade.wgsl bark_surface) with ridges `plate`
    // metres wide; the tint stays the plates' and furrows' mean, for voxels.
    // Twigs (plate 0) are plain smooth grey-brown wood.
    let bark = |plate: f32| Material {
        tint: if plate > 0.0 { look.wood } else { [look.wood[0] * 1.1, look.wood[1] * 1.05, look.wood[2] * 1.05] },
        layer: if plate > 0.0 { crate::scene::BARK_LAYER } else { -1 },
        roughness: 0.96,
        flags: 0,
        scale: if plate > 0.0 { plate } else { 1.0 },
        // Bark is never metal: the word carries its kind.
        metal: if plate > 0.0 { look.bark } else { 0.0 },
    };
    // A broad leaf has a waxy skin that mirrors the light over it; a needle
    // spray scatters it.
    let needles = Material { tint: look.needles, layer: -1, roughness: if look.leaf > 0.0 { 0.45 } else { 0.8 }, flags: THIN_FOLIAGE | TWO_SIDED, scale: 1.0,
        // Broad leaves pass more light than needles (shade.wgsl broad_leaf).
        metal: if look.leaf > 0.0 { 1.0 } else { 0.0 } };
    let geometry = parts.stems.iter().chain(std::iter::once(&parts.collar)).chain(&parts.tufts).cloned().collect();
    let parameters = Parameters { seed, archetype: Archetype::ConiferTwig, growth: 1.0, season: 0.5, density: placed.max(1) as u32 };
    let assembly = Assembly::from_parts(parameters, geometry, branches, instances, vec![bark(0.10), needles, bark(0.0), bark(0.035)], limits)?;
    Ok((assembly, counts))
}

#[cfg(test)]
mod tests {
    #[test]
    fn paddle_is_broad_at_the_middle_and_tapers_at_both_ends() {
        let parts = Parts::for_look(&Look::banana());
        let rim = |shape: usize, vertex: usize| parts.tufts[shape].vertices[vertex].pos[0].abs();
        for side in [0, 4] {
            // First pair sits at the tip of a piece, last at its foot.
            assert!(rim(0, 11 + side) < 0.3 * rim(0, 2 + side));
            assert!(rim(2, 2 + side) < 0.1 * rim(2, 11 + side));
            assert!(rim(1, 2 + side) > 0.3 && rim(1, 11 + side) > 0.3);
        }
    }

    #[test]
    fn joined_leaflets_make_one_blade() {
        // Down one side, each strip's foot starts where the next one ends,
        // and nothing but its length sets its edge apart.
        let look = Look { brush_needles: 6, ..Look::banana() };
        let blade = tuft(1, 0, &look);
        assert_eq!((blade.vertices.len(), blade.indices.len()), (6 * 4, 6 * 12), "a strip costs what a leaflet costs");
        let foot = |strip: usize, corner: usize| Vec3::from(blade.vertices[strip * 4 + corner].pos);
        for strip in [0, 2] {
            assert!(foot(strip, 0).distance(foot(strip + 2, 1)) < 0.01, "a gap after strip {strip}");
        }
        // shade.wgsl leaf_veins tells a strip from a leaf with a midrib by u.
        assert!(blade.vertices.iter().all(|v| v.uv[0] >= 2.0), "a strip's u starts at 2");
        let leaf = tuft(1, 0, &Look { joined: 0.0, ..look });
        assert!(leaf.vertices.iter().all(|v| (0.0..=1.0).contains(&v.uv[0])), "a leaf's u runs over 0..1");
    }

    #[test]
    fn a_root_flare_has_no_ledges() {
        let trunk = |d: f32| 0.6 * (1.0 - 0.06 * d / 2.0);
        let ([upper, lower], [high, low]) = super::flare(0.6, trunk);
        let below = 0.6 * super::FLARE_BELOW;
        let at = |base: f32, top: f32, y: f32| base * (1.0 - 0.28 * (y + below) / (top + below));
        assert!((at(upper, high, high) - trunk(high)).abs() < 1e-4, "upper ring meets the trunk");
        assert!((at(lower, low, low) - at(upper, high, low)).abs() < 1e-4, "lower ring meets the upper one");
        assert!(at(lower, low, 0.0) > 1.25 * trunk(0.0), "it widens into the ground");
    }

    #[test]
    fn needle_base_uvs_decode_to_their_direction() {
        // The decode in raster.wgsl needle_widen.
        for out in [Vec3::X, -Vec3::Y, Vec3::new(0.3, -0.5, -0.8).normalize(), Vec3::new(-0.6, 0.2, 0.77).normalize()] {
            let [x, y] = needle_base_uv(out);
            assert!(y < -2.5);
            let e = (x, y + 4.0);
            let mut d = Vec3::new(e.0, e.1, 1.0 - e.0.abs() - e.1.abs());
            if d.z < 0.0 { d = Vec3::new((1.0 - d.y.abs()) * d.x.signum(), (1.0 - d.x.abs()) * d.y.signum(), d.z); }
            assert!(d.normalize().dot(out) > 0.999, "{out} -> {d}");
        }
    }

    use super::*;
    use crate::plant_growth::{grow, Species};

    #[test]
    fn a_crowded_crown_thins_its_brushes_instead_of_failing() {
        // Pine-lab tuning that once failed at 31 years: more brushes than room,
        // and the random thinning drew a few too many.
        let species = Species { crowding: 60, height: 52.0, laterals: 2.0, whorl: [2, 12], needle_years: 7, plumes: 6.0, ..Species::jeffrey_pine() };
        let parts = Parts::long_needle_pine();
        for age in [31, 55] {
            for seed in 1..6 {
                let (assembly, counts) = assemble(&grow(&species, age, seed), &parts, Look::jeffrey_pine(), seed, limits()).unwrap();
                assert!(assembly.instances.len() <= limits().max_instances);
                assert!(counts.tufts_dropped > 0);
                // Virtual member ids: every branch fits 12 bits.
                let mut per = vec![0usize; assembly.branches.len()];
                for inst in &assembly.instances { per[inst.branch as usize] += 1; }
                assert!(per.iter().all(|&n| n <= MAX_BRANCH_MEMBERS), "{per:?}");
            }
        }
    }

    #[test]
    fn every_life_stage_fits_the_grown_limits() {
        let (species, parts) = (Species::jeffrey_pine(), Parts::long_needle_pine());
        for age in [1, 3, 6, 12, 25, 50, 80, 120, 200, 300] {
            let plant = grow(&species, age, 1);
            let (assembly, counts) = assemble(&plant, &parts, Look::jeffrey_pine(), 1, limits()).unwrap_or_else(|e| panic!("age {age}: {e} ({} segments, {} tufts)", plant.segments.len(), plant.tufts.len()));
            assert_eq!(assembly.instances.len(), counts.stems + counts.tufts);
            assert!(counts.bones <= 64);
        }
    }

    #[test]
    fn broadleaves_assemble_at_every_age_with_closed_leaves() {
        let look = Look::silver_birch();
        let parts = Parts::for_look(&look);
        for (species, look) in [(Species::silver_birch(), look), (Species::english_oak(), Look::english_oak())] {
            let parts = Parts::for_look(&look);
            for age in [1, 5, 14, 28, 55, 90, 200] {
                let plant = grow(&species, age, 1);
                let (assembly, counts) = assemble(&plant, &parts, look, 1, limits()).unwrap_or_else(|e| panic!("age {age}: {e}"));
                assert_eq!(assembly.instances.len(), counts.stems + counts.tufts);
            }
        }
        // Every edge of a leaf spray is shared by two faces.
        for part in &parts.tufts {
            let mut edges = std::collections::BTreeMap::new();
            for t in part.indices.chunks(3) {
                for k in 0..3 {
                    let (a, b) = (part.vertices[t[k] as usize].pos.map(f32::to_bits), part.vertices[t[(k + 1) % 3] as usize].pos.map(f32::to_bits));
                    *edges.entry(if a < b { (a, b) } else { (b, a) }).or_insert(0) += 1;
                }
            }
            assert!(edges.values().all(|&n| n == 2));
        }
    }

    /// Triangles a grown tree is made of at full detail, by kind of part:
    /// `cargo test -p render --lib triangle_budget -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn triangle_budget() {
        for (name, species, look) in [("spruce", Species::norway_spruce(), Look::norway_spruce()), ("pine", Species::jeffrey_pine(), Look::jeffrey_pine()), ("birch", Species::silver_birch(), Look::silver_birch()), ("oak", Species::english_oak(), Look::english_oak())] {
            let parts = Parts::for_look(&look);
            for age in [14, 28, 55] {
                let plant = grow(&species, age, 1);
                let (assembly, counts) = assemble(&plant, &parts, look, 1, limits()).unwrap();
                // [instances, triangles] for six-sided stems, ten-sided stems, three-sided twigs, collar balls, foliage.
                let mut kinds = [[0usize; 2]; 5];
                for instance in &assembly.instances {
                    let p = instance.part as usize;
                    let (kind, triangles) = if p < 12 { (p / 4, parts.stems[p].indices.len() / 3) } else if p == 12 { (3, parts.collar.indices.len() / 3) } else { (4, parts.tufts[p - 13].indices.len() / 3) };
                    kinds[kind][0] += 1;
                    kinds[kind][1] += triangles;
                }
                let total: usize = kinds.iter().map(|k| k[1]).sum();
                println!("{name} {age}: {total} triangles; stems6 {:?} stems10 {:?} twigs3 {:?} collars {:?} foliage {:?}; tufts dropped {}", kinds[0], kinds[1], kinds[2], kinds[3], kinds[4], counts.tufts_dropped);
            }
        }
    }

    #[test]
    fn parts_are_closed_with_outward_volume() {
        let parts = Parts::long_needle_pine();
        for part in parts.stems.iter().chain(std::iter::once(&parts.collar)).chain(&parts.tufts) {
            let mut edges = std::collections::BTreeMap::new();
            let mut volume = 0.0f64;
            for tri in part.indices.chunks_exact(3) {
                let p: [Vec3; 3] = std::array::from_fn(|i| Vec3::from(part.vertices[tri[i] as usize].pos));
                volume += p[0].as_dvec3().dot(p[1].as_dvec3().cross(p[2].as_dvec3())) / 6.0;
                for i in 0..3 {
                    let (a, b) = (p[i].to_array().map(f32::to_bits), p[(i + 1) % 3].to_array().map(f32::to_bits));
                    let (key, dir) = if a < b { ((a, b), 1i32) } else { ((b, a), -1) };
                    let e = edges.entry(key).or_insert((0u32, 0i32));
                    e.0 += 1;
                    e.1 += dir;
                }
            }
            assert!(volume > 0.0, "part {:x}: volume {volume}", part.id);
            assert!(edges.values().all(|&e| e == (2, 0)), "part {:x} is not closed", part.id);
        }
    }

    #[test]
    #[ignore = "prints which joints a spruce has and how its brushes move; run with --ignored --nocapture"]
    fn spruce_wind_joints() {
        for age in [24, 55] {
            let (seed, look) = (7u64, Look::norway_spruce());
            let plant = grow(&Species::norway_spruce(), age, seed);
            let (assembly, counts) = assemble(&plant, &Parts::for_look(&look), look, seed, limits()).unwrap();
            let by_id: std::collections::HashMap<_, _> = assembly.branches.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
            let mut owners = vec![0usize; plant.segments.len()];
            let mut kind = vec![9u32; assembly.branches.len()];
            for (i, s) in plant.segments.iter().enumerate() {
                let id = seed ^ 0x4252_414e_4348 ^ ((i as u64 + 1) << 20);
                owners[i] = by_id.get(&id).copied().unwrap_or_else(|| s.parent.map_or(0, |p| owners[p as usize]));
                if by_id.contains_key(&id) { kind[owners[i]] = s.order; }
            }
            // Sum of the bend angles from a brush's joint down to the root: 0 is a brush that never moves.
            let reach = |mut b: usize| { let mut a = 0.0; loop { a += crate::part_wind::growth_angle(assembly.branches[b].parent, assembly.branches[b].stiffness); match assembly.branches[b].parent { Some(p) => b = p as usize, None => break a } } };
            let hz = |stiffness: f32| { let a = 0.6 * (1.0 - stiffness); 0.30 + 3.10 * a / (a + 0.26) };
            let (mut still, mut own_limb) = (0, 0);
            for t in &plant.tufts { let b = owners[t.segment as usize]; if reach(b) == 0.0 { still += 1; } if kind[b] >= 1 && kind[b] != 9 { own_limb += 1; } }
            let limbs = plant.segments.iter().filter(|s| s.order == 1 && s.parent.is_some_and(|p| plant.segments[p as usize].order == 0)).count();
            eprintln!("age {age}: {} joints, {limbs} limbs, {} brushes: {still} never move, {own_limb} on a limb or branchlet joint", counts.bones, plant.tufts.len());
            for order in 0..3 {
                let of: Vec<_> = assembly.branches.iter().enumerate().skip(1).filter(|(i, _)| kind[*i] == order).map(|(_, b)| b.stiffness).collect();
                if of.is_empty() { continue; }
                let (lo, hi) = (of.iter().copied().fold(1.0f32, f32::min), of.iter().copied().fold(0.0f32, f32::max));
                eprintln!("  order {order}: {} joints, stiffness {lo:.2} to {hi:.2}, bend {:.3} to {:.3} rad, {:.2} to {:.2} Hz", of.len(), 0.6 * (1.0 - hi), 0.6 * (1.0 - lo), hz(hi), hz(lo));
            }
        }
    }
    #[test]
    fn smaller_forks_bend_from_their_grown_parent() {
        let plant = grow(&Species::jeffrey_pine(), 42, 23);
        let parts = Parts::for_look(&Look::jeffrey_pine());
        let (assembly, _) = assemble(&plant, &parts, Look::jeffrey_pine(), 23, limits()).unwrap();
        let world = assembly.branch_transforms().unwrap();
        let by_id: std::collections::HashMap<_, _> = assembly.branches.iter()
            .enumerate().map(|(i, joint)| (joint.id, i)).collect();
        let mut owners = vec![0; plant.segments.len()];
        let mut flexible_forks = 0;
        for (i, segment) in plant.segments.iter().enumerate() {
            let support = segment.parent.map_or(0, |p| owners[p as usize]);
            let limb_id = 23 ^ 0x4252_414e_4348 ^ ((i as u64 + 1) << 20);
            let joint = by_id.get(&limb_id).copied().unwrap_or(support);
            owners[i] = joint;
            if joint == support { continue; }
            assert_eq!(assembly.branches[joint].parent, Some(support as u32));
            assert!(world[joint].w_axis.truncate().distance(segment.from) < 1e-4);
            if support != 0 && assembly.branches[joint].stiffness < assembly.branches[support].stiffness {
                flexible_forks += 1;
            }
        }
        assert!(flexible_forks > 1);
    }

    #[test]
    fn a_limited_static_source_keeps_the_live_ends() {
        let plant = grow(&Species::norway_spruce(), 12, 23);
        let mut has_continuation = vec![false; plant.segments.len()];
        for s in &plant.segments {
            if let Some(p) = s.parent {
                if plant.segments[p as usize].order == s.order { has_continuation[p as usize] = true; }
            }
        }
        let ends: Vec<_> = plant.tufts.iter().enumerate().filter_map(|(i,t)| {
            let s = &plant.segments[t.segment as usize];
            (!has_continuation[t.segment as usize] && s.alive && t.at == s.to).then_some(i)
        }).collect();
        assert!(!ends.is_empty() && ends.len() < plant.tufts.len());
        assert_eq!(rest_tuft_indices(&plant, 23, ends.len()), ends);
        assert!(rest_tuft_indices(&plant, 23, 0).is_empty());
    }

    #[test]
    fn crown_tips_keep_their_own_growth_joints() {
        for (kind, species, look, age, seed) in [
            ("norway", Species::norway_spruce(), Look::norway_spruce(), 34, 23_u64),
            ("jeffrey", Species::jeffrey_pine(), Look::jeffrey_pine(), 46, 34),
        ] {
            let plant = grow(&species, age, seed);
            let parts = Parts::for_look(&look);
            let (assembly, _) = assemble(&plant, &parts, look, seed, limits()).unwrap();
            let by_id: std::collections::HashMap<_, _> = assembly.branches.iter()
                .enumerate().map(|(index, branch)| (branch.id, index)).collect();
            let mut owners = vec![0usize; plant.segments.len()];
            for (i, segment) in plant.segments.iter().enumerate() {
                let id = seed ^ 0x4252_414e_4348 ^ ((i as u64 + 1) << 20);
                owners[i] = by_id.get(&id).copied()
                    .unwrap_or_else(|| segment.parent.map_or(0, |parent| owners[parent as usize]));
            }
            let height = plant.height();
            let crown: std::collections::BTreeSet<_> = plant.tufts.iter()
                .filter(|t| t.at.y >= height * 0.85)
                .map(|t| owners[t.segment as usize]).collect();
            assert!(crown.len() >= 3 && !crown.contains(&0), "{kind}: {crown:?}");
            let tip: std::collections::BTreeSet<_> = plant.tufts.iter()
                .filter(|t| t.at.y >= height * 0.95)
                .map(|t| owners[t.segment as usize]).collect();
            assert!(tip.len() >= 3 && !tip.contains(&0), "{kind}: {tip:?}");
            let uppermost = plant.segments.iter().enumerate().filter(|(_, s)| s.order == 0)
                .max_by(|a, b| a.1.to.y.total_cmp(&b.1.to.y)).unwrap().0;
            let leader = owners[uppermost] as usize;
            let support = assembly.branches[leader].parent.unwrap() as usize;
            assert!(support > 0 && assembly.branches[leader].stiffness < assembly.branches[support].stiffness,
                "{kind}: upper leader should flex more than its supporting growth interval");
            assert!(crown.iter().any(|&b| b as usize != leader &&
                assembly.branches[b as usize].parent.is_some_and(|p| p > 0)));
            assert_eq!(owners[0], 0);
            assert!(assembly.branches.len() <= limits().max_branches);
        }
    }

    #[test]
    fn an_older_tree_is_more_parts_not_bigger_parts() {
        let (species, parts) = (Species::jeffrey_pine(), Parts::long_needle_pine());
        let limits = limits();
        let (young, _) = assemble(&grow(&species, 6, 1), &parts, Look::jeffrey_pine(), 1, limits).unwrap();
        let (old, _) = assemble(&grow(&species, 80, 1), &parts, Look::jeffrey_pine(), 1, limits).unwrap();
        assert_eq!(young.parts.len(), old.parts.len());
        assert!(old.instances.len() > 10 * young.instances.len());
    }
}
