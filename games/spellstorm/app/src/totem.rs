//! The sentry's look: a magic totem (Joep, 22 December 2026: the old one, a
//! ball with a barrel, was a gun turret in a wizard game). Three carved
//! stones on a stepped foot rise out of the ground, four stone claws hold
//! the element itself: a fire, a frost crystal. Runes in the element's
//! colour go out one by one as its time runs down, a ring in the caster's
//! colour lies round its foot, and at the end the stones come apart.
use crate::fx::{uv, Cell, IMAGE};
use crate::look::{affine, linear3};
use glam::{Affine3A, Mat4, Quat, Vec3};
use render::cluster::ClusterMesh;
use render::primitives::{self, Primitive};
use render::scene::{Material, EMISSIVE};
use render::sprites::Sprite;
use render::Scene;
use spellstorm::el::{self, El};
use spellstorm::spells::Sentry;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// How high the element floats (the middle of it).
pub const CORE: f32 = 1.72;
/// Seconds it takes to rise, and to come apart at the end.
const RISE: f32 = 0.55;
const FALL: f32 = 0.7;
const TALL: f32 = 2.0;

/// Its stones from the ground up: bottom, height, half width below and above.
const STONES: [(f32, f32, f32, f32); 3] = [(0.24, 0.4, 0.4, 0.31), (0.64, 0.36, 0.3, 0.23), (1.0, 0.24, 0.23, 0.33)];

#[derive(Default)]
pub struct Totem {
    foot: usize,
    stones: [usize; 3],
    claws: usize,
    /// Three signs for each element, a hand high, facing +Z.
    runes: Vec<(El, [usize; 3])>,
    /// Fire: the same crystal in amber, burning at its crown.
    ember: usize,
    /// Frost and ice: a long crystal, and a splinter that circles it.
    crystal: usize,
}

/// Several solids, each put in its place, as one mesh.
fn carve(parts: Vec<(Primitive, Mat4)>) -> ClusterMesh {
    let parts: Vec<Primitive> = parts
        .into_iter()
        .map(|(mut p, at)| {
            let turn = at.inverse().transpose();
            for v in &mut p.vertices {
                v.pos = at.transform_point3(Vec3::from(v.pos)).to_array();
                v.normal = turn.transform_vector3(Vec3::from(v.normal)).normalize_or(Vec3::Y).to_array();
            }
            p
        })
        .collect();
    ClusterMesh::build(&parts.iter().map(Primitive::part).collect::<Vec<_>>())
}

fn at(pos: Vec3, rot: Quat, size: Vec3) -> Mat4 {
    Mat4::from_scale_rotation_translation(size, rot, pos)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(x: f32) -> f32 {
    (x * 12.9898).sin().mul_add(43758.547, 0.0).rem_euclid(1.0)
}

/// Give an element a colour of light: a material that glows with it.
fn glowing(scene: &mut Scene, c: Vec3) -> u32 {
    let peak = c.max_element().max(1e-6);
    scene.add_material(Material { tint: (c / peak).to_array(), layer: -1, roughness: 1.0, flags: EMISSIVE, scale: peak, metal: 0.0 })
}

impl Totem {
    pub fn build(scene: &mut Scene) -> Totem {
        let stone = scene.add_material(Material { tint: linear3([0.33, 0.31, 0.35]).to_array(), layer: -1, roughness: 0.85, flags: 0, scale: 1.0, metal: 0.0 });
        let dark = scene.add_material(Material { tint: linear3([0.17, 0.155, 0.2]).to_array(), layer: -1, roughness: 0.8, flags: 0, scale: 1.0, metal: 0.0 });
        let step = |r: f32, y: f32, h: f32, m: u32| (primitives::cylinder(m, r * 0.94, r, 8), at(Vec3::Y * y, Quat::from_rotation_y(PI / 8.0), Vec3::new(1.0, h, 1.0)));
        let foot = scene.add_mesh(&carve(vec![step(0.64, 0.05, 0.14, dark), step(0.52, 0.18, 0.12, stone)]));
        let mut stones = [0; 3];
        for (i, &(_, h, low, high)) in STONES.iter().enumerate() {
            let mut block = primitives::hewn_block(stone, 6, 0.09, 0.02, 11 + i as u32);
            // Wider at one end, so its carved sides show from above.
            for v in &mut block.vertices {
                let k = low + (high - low) * (v.pos[1] + 0.5);
                v.pos[0] *= 2.0 * k;
                v.pos[2] *= 2.0 * k;
            }
            // A dark band under each, where it sits on the one below.
            let band = primitives::cylinder(dark, low * 1.08, low * 1.08, 12);
            // The topmost holds a dark bowl for the element.
            let bowl = primitives::cylinder(dark, high * 0.86, high * 0.86, 12);
            let bowl_h = if i == 2 { 0.04 } else { 0.01 };
            stones[i] = scene.add_mesh(&carve(vec![(bowl, at(Vec3::Y * h, Quat::IDENTITY, Vec3::new(1.0, bowl_h, 1.0))), (block, at(Vec3::Y * h * 0.5, Quat::IDENTITY, Vec3::new(1.0, h, 1.0))), (band, at(Vec3::Y * 0.01, Quat::IDENTITY, Vec3::new(1.0, 0.05, 1.0)))]));
        }
        let mut claws = vec![];
        for i in 0..4 {
            let round = Quat::from_rotation_y(i as f32 * FRAC_PI_2 + PI / 4.0);
            for (from, to, a, b) in [(Vec3::new(0.0, 1.16, 0.34), Vec3::new(0.0, 1.4, 0.52), 0.07, 0.052), (Vec3::new(0.0, 1.385, 0.52), Vec3::new(0.0, 1.8, 0.4), 0.052, 0.006)] {
                let way = to - from;
                claws.push((primitives::cylinder(dark, b, a, 6), at(round * ((from + to) * 0.5), round * Quat::from_rotation_arc(Vec3::Y, way.normalize()), Vec3::new(1.0, way.length() * 1.06, 1.0))));
            }
        }
        let claws = scene.add_mesh(&carve(claws));
        // Each sign is a few strokes: from, to (across, up).
        const SIGNS: [&[[f32; 4]]; 3] = [
            &[[0.0, -0.5, 0.0, 0.5], [0.0, 0.5, 0.32, 0.12], [0.0, 0.12, 0.32, -0.26]],
            &[[-0.3, -0.5, -0.3, 0.5], [0.3, -0.5, 0.3, 0.5], [-0.3, 0.3, 0.3, -0.3]],
            &[[0.0, -0.5, 0.0, 0.5], [0.0, 0.1, -0.34, 0.5], [0.0, 0.1, 0.34, 0.5]],
        ];
        let runes = el::ALL
            .iter()
            .map(|&e| {
                let m = glowing(scene, linear3(e.color()) * 2.2);
                let sign = |s: &[[f32; 4]]| {
                    carve(s.iter().map(|&[x0, y0, x1, y1]| {
                        let (a, b) = (Vec3::new(x0, y0, 0.0), Vec3::new(x1, y1, 0.0));
                        (primitives::cube(m), at((a + b) * 0.5, Quat::from_rotation_arc(Vec3::Y, (b - a).normalize()), Vec3::new(0.15, (b - a).length() + 0.12, 0.12)))
                    }).collect())
                };
                (e, SIGNS.map(|s| scene.add_mesh(&sign(s))))
            })
            .collect();
        // Lit, not glowing: its facets make it a crystal. The light inside is
        // fx.rs' halo and lamp.
        let ice = scene.add_material(Material { tint: linear3([0.62, 0.88, 1.0]).to_array(), layer: -1, roughness: 0.18, flags: 0, scale: 1.0, metal: 0.0 });
        let amber = scene.add_material(Material { tint: linear3([1.0, 0.36, 0.08]).to_array(), layer: -1, roughness: 0.18, flags: 0, scale: 1.0, metal: 0.0 });
        let mut gem = |m| {
            scene.add_mesh(&carve(vec![
                (primitives::cylinder(m, 0.0, 0.5, 6), at(Vec3::Y * 0.32, Quat::IDENTITY, Vec3::new(1.0, 0.76, 1.0))),
                (primitives::cylinder(m, 0.5, 0.0, 6), at(Vec3::Y * -0.27, Quat::IDENTITY, Vec3::new(1.0, 0.42, 1.0))),
            ]))
        };
        let (crystal, ember) = (gem(ice), gem(amber));
        Totem { foot, stones, claws, runes, ember, crystal }
    }

    /// Whether `e` has a core of its own here; the others still show their
    /// plain glowing orb between the claws.
    pub fn has_core(e: El) -> bool {
        matches!(e, El::Fire | El::Frost | El::Ice)
    }

    pub fn draw(&self, sn: &Sentry, orb: Option<usize>, time: f32, out: &mut Vec<(usize, Affine3A, bool)>, sprites: &mut Vec<Sprite>) {
        let (t, whole) = (sn.t as f32, sn.spell.n.duration as f32);
        let left = (whole - t).max(0.0);
        let e = sn.spell.primary.unwrap_or(El::Fire);
        // Up out of the ground with a last little bounce; apart at the end.
        let up = (t / RISE).min(1.0);
        let up = 1.0 - (1.0 - up).powi(3) + 0.06 * (up * PI).sin();
        let fall = 1.0 - (left / FALL).min(1.0);
        let base = Mat4::from_translation(sn.pos - Vec3::Y * TALL * (1.0 - up));
        // It shakes while it rises and before it goes.
        let rattle = if t < RISE { 0.5 } else { smooth(0.0, 0.3, fall) } * 0.03;
        let part = |i: usize, y: f32| {
            let s = i as f32 * 2.4 + 0.7;
            let out = Vec3::new(s.cos(), 0.0, s.sin()) * fall * fall * (0.25 + 0.2 * i as f32);
            let jolt = Vec3::new((time * 61.0 + s).sin(), 0.0, (time * 53.0 + s).cos()) * rattle;
            let drop = (y - 0.1) * fall * fall;
            base * at(Vec3::Y * (y - drop) + out + jolt, Quat::from_axis_angle(Vec3::new(s.sin(), 0.0, -s.cos()), -fall * fall * (0.5 + 0.35 * i as f32)) * Quat::from_rotation_y([0.0, 0.14, -0.05][i.min(2)]), Vec3::ONE)
        };
        out.push((self.foot, affine(base), true));
        let runes = self.runes.iter().find(|r| r.0 == e).map(|r| r.1);
        // Twelve runes, the top ones going out first.
        let burning = 12.0 * (left / whole.max(0.1));
        for (i, &(y, h, low, high)) in STONES.iter().enumerate() {
            let m = part(i, y);
            out.push((self.stones[i], affine(m), true));
            for side in 0..4 {
                let lit = burning - (i * 4 + side) as f32;
                let Some(signs) = runes.filter(|_| lit > 0.0) else { continue };
                // The last second of each it gutters.
                if lit < 0.5 && (time * 17.0).sin() < 0.0 {
                    continue;
                }
                let lean = ((low - high) / h).atan();
                let face = Quat::from_rotation_y(side as f32 * FRAC_PI_2) * Quat::from_rotation_x(-lean);
                let mid = Quat::from_rotation_y(side as f32 * FRAC_PI_2) * Vec3::new(0.0, h * 0.52, (low + high) * 0.5 + 0.004);
                out.push((signs[(i + side) % 3], affine(m * at(mid, face, Vec3::splat(h * 0.52))), false));
            }
        }
        let top = part(2, STONES[2].0) * Mat4::from_translation(-Vec3::Y * STONES[2].0);
        out.push((self.claws, affine(top), true));

        // The element: it comes last and goes first.
        let k = smooth(RISE * 0.7, RISE * 1.5, t) * (1.0 - smooth(0.0, 0.5, fall));
        if k <= 0.0 {
            return;
        }
        // It flares as it shoots, and leans the way it shoots.
        let flare = (-sn.since_shot() as f32 * 9.0).exp();
        let aim = Vec3::new(sn.head_yaw.sin(), 0.0, sn.head_yaw.cos());
        let mid = sn.pos + Vec3::Y * (CORE + 0.05 * (time * 2.6).sin() - TALL * (1.0 - up).max(0.0)) + aim * 0.12 * flare;
        match e {
            El::Fire => {
                let lean = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y + aim * (0.35 + 0.5 * flare)).normalize());
                let size = Vec3::new(0.56, 0.95, 0.56) * k * (1.0 + 0.2 * flare);
                out.push((self.ember, affine(at(mid, lean * Quat::from_rotation_y(time * 0.9), size)), true));
                // Few and small, off its rim and crown: the crystal has to show
                // through (on a real GPU thirty big ones hid it).
                let n = 15;
                for j in 0..n {
                    let h = j as f32 * 1.73 + sn.pos.x;
                    let ph = (time / 0.55 + hash(h)).fract();
                    let a = hash(h + 0.2) * TAU + time * 0.8;
                    let r = (0.24 + 0.12 * hash(h + 0.5)) * (1.0 - 0.7 * ph);
                    let p = mid + Vec3::new(a.cos() * r, 0.05 + ph * (0.6 + 0.25 * flare), a.sin() * r) + aim * ph * ph * (0.1 + 0.5 * flare);
                    let fade = smooth(0.0, 0.12, ph) * (1.0 - smooth(0.5, 1.0, ph)) * k;
                    let c = linear3([1.0, 0.72, 0.22]).lerp(linear3([1.0, 0.22, 0.04]), smooth(0.05, 0.75, ph));
                    let size = (0.36 - 0.18 * ph) * (1.0 + 0.35 * flare) * k;
                    let mut s = Sprite::billboard(p, [size, size * 1.35], IMAGE, uv(Cell::Flame), c * (1.0 + 1.2 * flare) * fade);
                    s.additive = true;
                    s.alpha_cut = 0.0;
                    sprites.push(s);
                }
            }
            El::Frost | El::Ice => {
                // It turns its point at what it shoots, more so in the shot.
                let lean = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y + aim * (0.35 + 0.5 * flare)).normalize());
                let size = Vec3::new(0.5, 1.05, 0.5) * k * (1.0 + 0.2 * flare);
                out.push((self.crystal, affine(at(mid, lean * Quat::from_rotation_y(time * 0.7), size)), true));
                for j in 0..5 {
                    let a = time * 1.5 + j as f32 * TAU / 5.0;
                    let p = mid + Vec3::new(a.cos() * 0.4, 0.1 * (a * 2.0 + j as f32).sin() - 0.04, a.sin() * 0.4) * k;
                    out.push((self.crystal, affine(at(p, Quat::from_rotation_y(-a) * Quat::from_rotation_z(0.5), Vec3::new(0.12, 0.28, 0.12) * k)), false));
                }
                // Cold flakes sinking off it, and a glint.
                for j in 0..9 {
                    let h = j as f32 * 2.17 + sn.pos.z;
                    let ph = (time / 1.3 + hash(h)).fract();
                    let a = hash(h + 0.3) * TAU;
                    let r = 0.2 + 0.4 * ph;
                    let p = mid + Vec3::new(a.cos() * r, 0.15 - 0.8 * ph, a.sin() * r);
                    let c = linear3([0.75, 0.93, 1.0]) * 1.3 * smooth(0.0, 0.2, ph) * (1.0 - smooth(0.6, 1.0, ph)) * k;
                    let mut s = Sprite::billboard(p, [0.12, 0.12], IMAGE, uv(Cell::Flake), c);
                    s.additive = true;
                    s.alpha_cut = 0.0;
                    sprites.push(s);
                }
            }
            _ => {
                if let Some(o) = orb {
                    out.push((o, affine(at(mid, Quat::IDENTITY, Vec3::splat(0.27 * k * (1.0 + 0.25 * flare)))), false));
                }
            }
        }
    }
}
