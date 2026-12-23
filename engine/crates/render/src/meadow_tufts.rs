//! Sparse CPU counterpart of the GPU meadow fold for rooted grass cards.
use super::{Footprint, pressure::Pressure};
use crate::scene::{GpuInstance, Heightfield, Scene};
use glam::{IVec2, Mat3, Vec2, Vec3, Vec3Swizzles};
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
};

struct Bent {
    rest: GpuInstance,
    slope: Vec2,
    strength: f32,
    direction: Vec2,
}

/// One contiguous block of upright grass instances with their roots at
/// local zero. Static XZ buckets are built once. Only touched tufts have
/// saved rest transforms, and expired transforms are restored exactly.
#[derive(Default)]
pub struct TuftPressure {
    history: Pressure,
    cells: HashMap<IVec2, Vec<usize>>,
    bent: BTreeMap<usize, Bent>,
    dirty: Vec<Range<usize>>,
}

fn cell(xz: Vec2) -> IVec2 {
    (xz / 6.0).floor().as_ivec2()
}

fn root(i: &GpuInstance) -> Vec3 {
    Vec3::new(i.rows[0][3], i.rows[1][3], i.rows[2][3])
}

fn slope_at(field: &Heightfield, xz: Vec2) -> Vec2 {
    if field.cell <= 0.0 {
        return Vec2::ZERO;
    }
    let q = (xz - Vec2::from_array(field.origin)) / field.cell;
    let [x, z] = q.floor().as_ivec2().to_array();
    if x < 0 || z < 0 || x + 1 >= field.w as i32 || z + 1 >= field.h as i32 {
        return Vec2::ZERO;
    }
    let i = (z as u32 * field.w + x as u32) as usize;
    let j = i + field.w as usize;
    let [a, b, c, d] = [i, i + 1, j, j + 1].map(|n| field.heights[n]);
    if a.min(b).min(c).min(d) < -1e8 {
        return Vec2::ZERO;
    }
    let slope =
        if (q - q.floor()).element_sum() <= 1.0 { Vec2::new(b - a, c - a) } else { Vec2::new(d - c, d - b) };
    slope / field.cell
}

fn fade(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

impl Bent {
    fn pose(&self) -> GpuInstance {
        let mut i = self.rest;
        if self.strength <= 0.0 {
            return i;
        }
        // The horizontal fold has norm <= hypot(.52, .68). Adding a
        // .45-bounded terrain shear and .10 residual height keeps the full
        // transform contractive. Existing sphere radii and LOD scales hold.
        let slope = self.slope.clamp_length_max(0.45);
        let fold = |d: Vec3| {
            let xz = d.xz() * 0.52 + self.direction * (0.68 * d.y);
            d.lerp(Vec3::new(xz.x, d.y * 0.10 + slope.dot(xz), xz.y), self.strength)
        };
        let basis = Mat3::from_cols(fold(Vec3::X), fold(Vec3::Y), fold(Vec3::Z));
        let p = root(&i);
        let center = p + basis * (Vec3::from_slice(&i.sphere) - p);
        i.sphere[..3].copy_from_slice(&center.to_array());
        for axis in 0..3 {
            let col = basis * Vec3::new(i.rows[0][axis], i.rows[1][axis], i.rows[2][axis]);
            for row in 0..3 {
                i.rows[row][axis] = col[row];
            }
        }
        i
    }
}

impl TuftPressure {
    pub fn new(scene: &Scene, range: Range<usize>) -> Self {
        let mut field = Self::default();
        for n in range {
            field.cells.entry(cell(root(&scene.instances[n]).xz())).or_default().push(n);
        }
        field
    }

    /// Call once per frame before all views. Upload just the returned ranges
    /// of scene.instances with Renderer::update_instances.
    pub fn update(
        &mut self,
        scene: &mut Scene,
        seconds: f64,
        contacts: &[Footprint],
    ) -> Result<&[Range<usize>], String> {
        self.history.record(seconds, contacts)?;
        for b in self.bent.values_mut() {
            b.strength = 0.0;
        }
        for (f, strength) in self.history.samples() {
            let side = f.forward.perp();
            let pad = side.abs() * f.half_extent.x + f.forward.abs() * f.half_extent.y + Vec2::splat(0.65);
            let lo = cell(f.center.xz() - pad);
            let hi = cell(f.center.xz() + pad);
            for z in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let Some(ids) = self.cells.get(&IVec2::new(x, z)) else {
                        continue;
                    };
                    for &n in ids {
                        let i = scene.instances[n];
                        let delta = root(&i) - f.center;
                        let local = Vec2::new(delta.xz().dot(side), delta.xz().dot(f.forward));
                        let edge = (local.abs() - f.half_extent).max_element();
                        if edge >= 0.65 {
                            continue;
                        }
                        let b = self.bent.entry(n).or_insert_with(|| Bent {
                            rest: i,
                            slope: slope_at(&scene.heightfield, root(&i).xz()),
                            strength: 0.0,
                            direction: Vec2::ZERO,
                        });
                        let height = (delta.y - b.slope.dot(delta.xz())).abs();
                        let amount = strength * fade(0.4, 0.85, height) * fade(0.08, 0.65, edge);
                        if amount > b.strength {
                            let across = (local.x / f.half_extent.x).clamp(-1.0, 1.0);
                            let along = 1.6 * fade(0.55, 1.05, -local.y / f.half_extent.y) - 0.88;
                            b.direction = (side * (1.4 * across) + f.forward * along).normalize_or_zero();
                            b.strength = amount;
                        }
                    }
                }
            }
        }
        self.dirty.clear();
        self.bent.retain(|&n, b| {
            let posed = b.pose();
            if scene.instances[n].rows != posed.rows {
                scene.instances[n] = posed;
                // Small gaps cost less than an extra browser GPU queue call.
                match self.dirty.last_mut() {
                    Some(r) if n <= r.end + 4 => r.end = n + 1,
                    _ => self.dirty.push(n..n + 1),
                }
            }
            b.strength > 0.0
        });
        Ok(&self.dirty)
    }
}
