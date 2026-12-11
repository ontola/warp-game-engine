//! Moving cutouts for a liquid. The grid still owns the water, but the
//! colours and creases belong to individual pieces carried by the current.
use super::{BLOCK, BPC, CHUNK, Cells, Vertex, chance, hash};
use glam::{IVec2, Vec2, ivec2, vec2};
use std::collections::HashMap;

const SECTIONS: usize = 10;
const B: f32 = BLOCK as f32;

// Positions, lengths and displacement use cell units until the final mesh.
struct Piece {
    pos: Vec2,
    motion: Vec2,
    seed: u32,
}

#[derive(Default)]
pub(super) struct Flow {
    pieces: Vec<Piece>,
    // Signed displacement since the last pose. Opposite motions cancel:
    // surface cells jittering back and forth cannot scroll a whole lake.
    flux: HashMap<IVec2, Vec2>,
    tick: Option<u32>,
}

impl Flow {
    pub(super) fn record(&mut self, x: i32, y: i32, nx: i32, ny: i32) {
        let start = ivec2(x, y);
        let end = ivec2(nx, ny);
        let delta = (end - start).as_vec2();
        let a = start / BLOCK;
        let b = end / BLOCK;
        if a == b {
            *self.flux.entry(a).or_default() += delta;
        } else {
            *self.flux.entry(a).or_default() += delta * 0.5;
            *self.flux.entry(b).or_default() += delta * 0.5;
        }
    }

    pub(super) fn reset_chunk(&mut self, cx: i32, cy: i32) {
        let key = ivec2(cx, cy);
        self.pieces.retain(|p| p.pos.as_ivec2() / CHUNK != key);
        self.flux.retain(|k, _| *k / BPC != key);
    }

    // Average over nearby water, with a wider vertical footprint for
    // horizontal discharge. Even the top plies lean toward the spillway.
    fn drift(&self, pos: Vec2, mass: &HashMap<IVec2, f32>) -> Vec2 {
        let block = pos.as_ivec2() / BLOCK;
        let mut sum = Vec2::ZERO;
        let mut weight = 0.0;
        for dy in -2..=2 {
            for dx in -1..=1 {
                let key = block + ivec2(dx, dy);
                let d = key.as_vec2() + 0.5 - pos / B;
                let w = (1.0 - d.x.abs() * 0.64).max(0.0) * (1.0 - d.y.abs() * 0.42).max(0.0);
                if let Some(n) = mass.get(&key) {
                    weight += n * w;
                }
                if let Some(flow) = self.flux.get(&key) {
                    sum += *flow * w;
                }
            }
        }
        let d = sum / weight.max(12.0);
        // Accentuate the lateral motion of a wave riding the slower bulk.
        vec2(d.x * 2.7, d.y * 1.15).clamp_length_max(5.5)
    }
}

struct Basin<'a> {
    cells: &'a Cells,
    material: u8,
}

impl Basin<'_> {
    fn wet(&self, x: i32, y: i32) -> bool {
        self.cells.get(x, y) == Some(self.material)
    }

    // Follow the same column down a receding surface. A solid interrupts
    // the search so that plates cannot cross a shelf into another pool.
    fn anchor(&self, p: Vec2) -> Option<Vec2> {
        let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
        if self.wet(x, y) {
            return Some(p);
        }
        for dy in 1..=5 {
            match self.cells.get(x, y - dy) {
                Some(m) if m == self.material => return Some(vec2(p.x, (y - dy) as f32 + 0.68)),
                Some(0) => (),
                _ => break,
            }
        }
        None
    }

    fn advance(&self, p: &mut Piece, drift: Vec2) -> bool {
        let slip = 0.80 + (p.seed & 255) as f32 * (0.44 / 255.0);
        p.motion = p.motion.lerp(drift * slip, 0.53);
        if p.motion.length_squared() < 0.0025 {
            p.motion = Vec2::ZERO;
        }
        let steps = p.motion.abs().max_element().ceil().max(1.0) as i32;
        let step = p.motion / steps as f32;
        for _ in 0..steps {
            let target = p.pos + step;
            if self.wet(target.x.floor() as i32, p.pos.y.floor() as i32) {
                p.pos.x = target.x;
            }
            if self.wet(p.pos.x.floor() as i32, target.y.floor() as i32) {
                p.pos.y = target.y;
            }
        }
        let Some(pos) = self.anchor(p.pos) else {
            return false;
        };
        p.pos = pos;
        true
    }

    // Collect occupied blocks and possible new pieces. Only exposed gaps
    // in the existing stack will actually receive one. No reseeding on draw.
    fn sample(&self, views: &[[f32; 2]], radius: f32) -> (HashMap<IVec2, f32>, Vec<(f32, Vec2)>) {
        let mut mass = HashMap::new();
        let mut gaps = Vec::new();
        let size = self.cells.size;
        let distance = |pos: Vec2| {
            views
                .iter()
                .map(|&v| (pos * size).distance_squared(Vec2::from(v)))
                .fold(f32::MAX, f32::min)
        };
        for (i, chunk) in self.cells.chunks.iter().enumerate() {
            let Some(chunk) = chunk else { continue };
            let origin = ivec2(i as i32 % self.cells.cw, i as i32 / self.cells.cw) * CHUNK;
            if distance(origin.as_vec2() + CHUNK as f32 * 0.5)
                > (radius + 0.71 * CHUNK as f32 * size).powi(2)
                || !chunk.mat.contains(&self.material)
            {
                continue;
            }
            for by in 0..BPC * 2 {
                for bx in 0..BPC {
                    let base = ivec2(bx * BLOCK, by * BLOCK / 2);
                    let mut sum = IVec2::ZERO;
                    let mut n = 0;
                    for y in base.y..base.y + BLOCK / 2 {
                        for x in base.x..base.x + BLOCK {
                            if chunk.mat[(y * CHUNK + x) as usize] == self.material {
                                sum += ivec2(x, y);
                                n += 1;
                            }
                        }
                    }
                    if n == 0 {
                        continue;
                    }
                    *mass.entry((origin + base) / BLOCK).or_default() += n as f32;
                    if n < 4 {
                        continue;
                    }
                    let mut pos = origin.as_vec2() + sum.as_vec2() / n as f32 + 0.5;
                    pos.x += (chance(origin.x + base.x, origin.y + base.y, 0, 371) - 0.5) * 5.0;
                    pos.y += (chance(origin.x + base.x, origin.y + base.y, 0, 397) - 0.5) * 1.1;
                    let d = distance(pos);
                    if d < radius * radius && self.wet(pos.x as i32, pos.y as i32) {
                        gaps.push((d, pos));
                    }
                }
            }
        }
        gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
        (mass, gaps)
    }

    // Limit a section to the connected wet span at its height. The top
    // cut can stand a little proud of the surface, like a curling lip.
    fn span(&self, x: i32, y: i32) -> Option<(f32, f32)> {
        let cy = [0, -1, 1, -2, 2]
            .into_iter()
            .map(|d| y + d)
            .find(|&j| self.wet(x, j))?;
        let mut bottom = cy;
        let mut top = cy + 1;
        while bottom > cy - 7 && self.wet(x, bottom - 1) {
            bottom -= 1;
        }
        while top < cy + 8 && self.wet(x, top) {
            top += 1;
        }
        let lip = if self.cells.get(x, top) == Some(0) {
            1.10
        } else {
            0.0
        };
        Some((bottom as f32, top as f32 + lip))
    }

    fn draw(&self, p: &Piece, light: f32, center: Vec2, scale: f32, out: &mut Vec<Vertex>) {
        let rand = |salt| chance(0, 0, p.seed, salt);
        let half_width = 11.0 + 4.5 * rand(1);
        let thickness = 2.45 + 1.25 * rand(2);
        let phase = std::f32::consts::TAU * rand(3);
        let bias = rand(4) - 0.5;
        let lift = p.motion.y.clamp(-2.0, 2.0) * p.motion.x.signum();
        let z = (self.cells.mats[self.material as usize].front + 0.021 + 0.103 * rand(5)) / scale;
        let mut sections = [None; SECTIONS + 1];
        for (i, section) in sections.iter_mut().enumerate() {
            let t = i as f32 / SECTIONS as f32;
            let x = p.pos.x + (2.0 * t - 1.0) * half_width;
            let curve = 1.30 * (6.6 * t + phase).sin() + (t - 0.5) * (3.0 * bias + lift);
            let y = p.pos.y + curve;
            let Some((floor, ceiling)) = self.span(x.floor() as i32, y.floor() as i32) else {
                continue;
            };
            let shoulder = 4.0 * t * (1.0 - t);
            let h = thickness * shoulder * (1.0 + 1.5 * bias * (t - 0.5));
            let lo = (y - h).max(floor);
            let hi = (y + h + 0.66 * (10.0 * t + phase).sin() * shoulder).min(ceiling);
            if hi < lo {
                continue;
            }
            let point = |height, v| {
                let xy = (vec2(x, height) * self.cells.size - center) / scale;
                Vertex {
                    pos: [xy.x, xy.y, z],
                    normal: [0., 0., 1.],
                    uv: [(p.seed % 32) as f32 * 2.0 + t, light + v],
                }
            };
            *section = Some([point(lo, 0.0), point(hi, 1.0)]);
        }
        // Never bridge two separate puddles with the same strip.
        let mut first = SECTIONS / 2;
        while first > 0 && sections[first - 1].is_some() {
            first -= 1;
        }
        for pair in sections[first..].windows(2) {
            let [Some([a, b]), Some([c, d])] = pair else {
                break;
            };
            out.extend_from_slice(&[*a, *c, *d, *b]);
        }
    }
}

impl Cells {
    /// Pose the same pieces once per simulation tick, even when a mesh is
    /// requested again for a material change. All cameras share one stack.
    pub(crate) fn sheets(
        &mut self,
        material: u8,
        center: [f32; 2],
        radius: f32,
        max_quads: usize,
        views: &[[f32; 2]],
    ) -> (Vec<Vertex>, usize, f32) {
        let capacity = max_quads / SECTIONS;
        if capacity == 0
            || radius <= 0.0
            || self.mats[material as usize].kind != super::Kind::Liquid
        {
            return (Vec::new(), 0, 1.0);
        }
        let views = if views.is_empty() {
            std::slice::from_ref(&center)
        } else {
            views
        };
        let mut flow = self.sheet_flows.remove(&material).unwrap_or_default();
        let basin = Basin {
            cells: self,
            material,
        };
        let (mass, gaps) = basin.sample(views, radius);
        let mut pieces: Vec<Piece> =
            Vec::with_capacity(capacity.min(gaps.len() + flow.pieces.len()));
        let fits = |pieces: &[Piece], pos: Vec2, spacing: Vec2| {
            !pieces
                .iter()
                .any(|q| ((pos - q.pos) / spacing).length_squared() < 1.0)
        };
        for mut p in std::mem::take(&mut flow.pieces) {
            if pieces.len() >= capacity {
                break;
            }
            if flow.tick != Some(self.tick) {
                let d = flow.drift(p.pos, &mass);
                if !basin.advance(&mut p, d) {
                    continue;
                }
            }
            if views
                .iter()
                .any(|&v| (p.pos * self.size).distance_squared(Vec2::from(v)) < radius * radius)
                && fits(&pieces, p.pos, vec2(6.5, 2.4))
            {
                pieces.push(p);
            }
        }
        for (_, pos) in gaps {
            if pieces.len() >= capacity {
                break;
            }
            if fits(&pieces, pos, vec2(10.0, 3.45)) {
                let seed = hash(pos.x as i32, pos.y as i32, self.tick, 313);
                pieces.push(Piece {
                    pos,
                    motion: Vec2::ZERO,
                    seed,
                });
            }
        }
        flow.pieces = pieces;
        flow.flux.clear();
        flow.tick = Some(self.tick);
        let origin = Vec2::from(center);
        let spread = views
            .iter()
            .map(|&v| origin.distance(Vec2::from(v)))
            .fold(0., f32::max);
        let front = self.mats[material as usize].front;
        let scale = 1.0 + (spread + 18.0 * self.size + front.abs() + 0.13) / radius;
        let mut lights = HashMap::new();
        let mut out = Vec::new();
        for p in &flow.pieces {
            let block = p.pos.as_ivec2() / BLOCK;
            let k = block / BPC;
            let (sky, emit) = lights.entry(k).or_insert_with(|| self.light_grid(k.x, k.y));
            let index = ((block.y % BPC + 1) * (BPC + 2) + block.x % BPC + 1) as usize;
            let light = 2.0 * ((15.0 * sky[index]).round() + 16.0 * (15.0 * emit[index]).round());
            basin.draw(p, light, origin, scale, &mut out);
        }
        self.sheet_flows.insert(material, flow);
        let quads = out.len() / 4;
        if quads != 0 {
            out.resize(
                max_quads * 4,
                Vertex {
                    pos: [0.; 3],
                    normal: [0., 0., 1.],
                    uv: [0.; 2],
                },
            );
        }
        (out, quads, scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cells::{Kind, Material};
    const ROCK: u8 = 1;
    const WATER: u8 = 2;

    fn basin() -> Cells {
        let mut world = Cells::new(128, 64, 0.125);
        world.define(
            ROCK,
            Material {
                kind: Kind::Solid,
                density: 10.,
                ..Default::default()
            },
        );
        world.define(
            WATER,
            Material {
                kind: Kind::Liquid,
                density: 1.,
                flow: 4,
                front: 0.3,
                ..Default::default()
            },
        );
        for x in 0..2 {
            world.fill(x, 0, &[0; 100], 8, 0.0, None).unwrap();
        }
        world.rect(0., 0., 16., 3., ROCK, None);
        world.rect(7.75, 3., 8.25, 8., ROCK, None);
        world
    }

    #[test]
    fn current_carries_individual_sheets_through_either_side_of_a_breach() {
        for left_pool in [false, true] {
            let mut world = basin();
            let (xmin, xmax) = if left_pool { (0., 7.75) } else { (8.25, 16.) };
            let n = world.rect(xmin, 3., xmax, 6., WATER, None);
            let draw = |w: &mut Cells| w.sheets(WATER, [8., 4.], 12., 1000, &[]);
            let snapshot = |w: &Cells| {
                w.sheet_flows[&WATER]
                    .pieces
                    .iter()
                    .map(|p| (p.seed, p.pos))
                    .collect::<Vec<_>>()
            };
            draw(&mut world);
            let initial = snapshot(&world);
            assert!(initial.len() > 10);
            for _ in 0..5 {
                world.step();
            }
            draw(&mut world);
            assert_eq!(snapshot(&world), initial, "a still pool must not scroll");
            world.rect(7.75, 3., 8.25, 4.75, 0, None);
            let mut crossing = false;
            for _ in 0..24 {
                for _ in 0..5 {
                    world.step();
                }
                draw(&mut world);
                let current = snapshot(&world);
                draw(&mut world);
                assert_eq!(snapshot(&world), current, "two draws can't advance a pose");
                for (id, pos) in current {
                    let sign = if left_pool { 1.0 } else { -1.0 };
                    if (pos.x - 64.0) * sign > 4.0
                        && initial
                            .iter()
                            .any(|&(seed, p)| seed == id && (p.x - 64.0) * sign < -5.0)
                    {
                        crossing = true;
                    }
                    assert_eq!(world.get(pos.x as i32, pos.y as i32), Some(WATER));
                }
            }
            assert!(
                crossing,
                "a cutout from well inside the reservoir must cross the hole, left_pool={left_pool}"
            );
            assert_eq!(world.count(0., 0., 16., 8., Some(WATER)), n);
        }
    }

    #[test]
    fn changing_depth_preserves_the_pose_and_rebuilds_both_sides_of_a_seam() {
        let mut world = basin();
        world.rect(8.25, 3., 16., 6., WATER, None);
        for x in 0..2 {
            world.mesh(x, 0, 1000);
        }
        assert!(world.dirty().is_empty());
        let draw = |w: &mut Cells| w.sheets(WATER, [8., 4.], 12., 1000, &[]);
        let (paper, n, a) = draw(&mut world);
        let water = world.mats[WATER as usize];
        world.define(WATER, Material { front: 0., ..water });
        assert_eq!(world.dirty(), vec![(0, 0), (1, 0)]);
        let (film, m, b) = draw(&mut world);
        assert!(n > 0);
        assert_eq!(n, m);
        for (old, new) in paper.iter().zip(&film).take(n * 4) {
            let delta = glam::Vec3::from(old.pos) * a - glam::Vec3::from(new.pos) * b;
            assert!((delta - glam::Vec3::Z * water.front).length() < 1e-5);
            assert_eq!(old.uv, new.uv);
        }
    }

    #[test]
    fn bounded_stack_fits_separated_views_and_clears_on_refill() {
        let mut world = basin();
        world.rect(0., 3., 16., 6., WATER, Some(0));
        let center = [8., 4.5];
        let views = [[1., 4.5], [15., 4.5]];
        let (vertices, quads, scale) = world.sheets(WATER, center, 1.8, 45, &views);
        assert!(quads > 0 && quads <= 40);
        assert_eq!(vertices.len(), 45 * 4);
        for v in &vertices[..quads * 4] {
            assert!(glam::Vec3::from(v.pos).length() <= 1.8);
        }
        for view in views {
            assert!(
                vertices[..quads * 4]
                    .iter()
                    .any(|v| (v.pos[0] * scale + center[0] - view[0]).abs() < 1.8)
            );
        }
        for x in 0..2 {
            world.fill(x, 0, &[0; 100], 8, 0.0, None).unwrap();
        }
        assert!(world.sheet_flows[&WATER].pieces.is_empty());
        assert_eq!(world.sheets(WATER, center, 1.8, 45, &views).1, 0);
    }
}
