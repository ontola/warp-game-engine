//! Static, track-local festival lights. Each road chunk batches its lights
//! by colour, without allocating per-bulb light sources or frame updates.
use crate::visuals::quad;
use glam::Vec3;
use render::primitives::Primitive;
use spaceracer::{race::Race, track::Node};

pub struct Palette {
    pub paint: [f32; 3],
    pub colors: [[f32; 3]; 3],
    pub brightness: f32,
}
impl Palette {
    pub fn new(race: &Race) -> Self {
        let gold = [1., 0.48, 0.075];
        let rose = [1., 0.075, 0.29];
        let violet = [0.46, 0.20, 1.];
        let ice = [0.14, 0.82, 1.];
        let pearl = [1., 0.86, 0.61];
        let (paint, colors) = match race.biome.as_str() {
            "ocean" => ([0.075, 0.33, 0.41], [rose, ice, violet]),
            "desert" => ([0.46, 0.20, 0.095], [rose, gold, ice]),
            "forest" => ([0.09, 0.27, 0.19], [gold, pearl, rose]),
            "cell" => ([0.32, 0.12, 0.38], [violet, rose, ice]),
            _ => ([0.15, 0.19, 0.34], [rose, gold, violet]),
        };
        Self {
            paint,
            colors,
            brightness: 2f32.powf(race.environment.exposure as f32),
        }
    }
}

pub struct Decor {
    pub parts: [Primitive; 4],
}
impl Decor {
    pub fn new([a, b, c]: [u32; 3], steel: u32) -> Self {
        Self {
            parts: [a, b, c, steel].map(|material| Primitive {
                material,
                ..Default::default()
            }),
        }
    }

    fn strip(&mut self, k: usize, a: Vec3, b: Vec3, half: Vec3) {
        let normal = (b - a).cross(half).normalize_or_zero();
        if normal == Vec3::ZERO {
            return;
        }
        quad(
            &mut self.parts[k],
            [a - half, b - half, b + half, a + half],
            [normal; 4],
            [[0.; 2]; 4],
        );
    }

    // Faceted lantern with a contrasting band at the bottom.
    fn lantern(&mut self, k: usize, p: Vec3, up: Vec3, right: Vec3, radius: f32) {
        let forward = up.cross(right);
        let ring = [right, forward, -right, -forward];
        for i in 0..4 {
            let a = ring[i] * radius;
            let b = ring[(i + 1) % 4] * radius;
            let normal = (a + b).normalize();
            for (lo, hi, r0, r1, part) in [
                (-1.25, -0.5, 0.28, 1., (k + 1) % 3),
                (-0.5, 0.55, 1., 1., k),
                (0.55, 1.25, 1., 0.25, k),
            ] {
                let x = p + up * radius * lo;
                let y = p + up * radius * hi;
                quad(
                    &mut self.parts[part],
                    [x + a * r0, x + b * r0, y + b * r1, y + a * r1],
                    [normal; 4],
                    [[0.; 2]; 4],
                );
            }
        }
    }

    pub fn segment(&mut self, race: &Race, i: usize, a: &Node, b: &Node) {
        if b.air_gap || a.dead_gap || b.dead_gap || !a.rails || !b.rails {
            return;
        }
        let phase = i + race.world.track.seed as usize;
        let section = phase / 48;
        for side in [-1., 1.] {
            let x = side * a.geometry.width;
            let y = side * b.geometry.width;
            let frame = a.frame(x);
            let up = frame.y_axis;
            let out = -frame.x_axis * side as f32;
            let k = (section + usize::from(side > 0.)) % 3;
            // Pairs of studs on the inside face of the guardrail.
            if a.geometry.shape_angle < 2.9 && b.geometry.shape_angle < 2.9 {
                let p = a.point(x - side * 0.08, 1.6);
                let q = b.point(y - side * 0.08, 1.6);
                for t in [0.17, 0.36] {
                    self.strip(k, p.lerp(q, t), p.lerp(q, t + 0.095), up * 0.16);
                }
            }
            if a.is_loop
                || a.tunnel
                || b.tunnel
                || a.geometry.shape_angle > 0.1
                || b.geometry.shape_angle > 0.1
                || a.split_gap > 0.01
            {
                continue;
            }
            let base = a.point(x, 2.4) + out * 0.65;
            let next = b.point(y, 2.4) - b.frame(y).x_axis * side as f32 * 0.65;
            // Festoon cables dip between masts. Leave quiet stretches between clusters.
            let span = 6;
            if section % 3 == 0 || i < 54 {
                let sag = |j: usize| {
                    let t = (j % span) as f32 / span as f32;
                    8.5 - 12. * t * (1. - t)
                };
                let p = base + up * sag(i);
                let q = next + b.frame(y).y_axis * sag(i + 1);
                if i % span == 0 {
                    self.strip(3, base - up * 2.5, p + up * 0.4, out * 0.15);
                    self.strip(3, base - up * 2.5, p + up * 0.4, frame.z_axis * 0.15);
                }
                self.strip(3, p, q, up * 0.055);
                for j in 0..2 {
                    let at = p.lerp(q, j as f32 * 0.5);
                    let radius = if i % span == 0 && j == 0 { 0.64 } else { 0.36 };
                    self.lantern((k + i * 2 + j) % 3, at - up * radius, up, out, radius);
                }
            } else if phase % 9 == 0 {
                // Outboard marquees in small groups give the skyline a rhythm.
                let h = 6. + ((phase / 9) % 4) as f32 * 2.;
                let top = base + up * h + out * 3.;
                self.strip(3, base - up * 2.5, top, out * 0.23);
                self.strip(3, base - up * 2.5, top, frame.z_axis * 0.23);
                let petals = if race.biome == "ocean" { 8 } else { 5 };
                for j in 0..petals {
                    let angle = j as f32 * std::f32::consts::TAU / petals as f32 + h * 0.17;
                    let ray = up * angle.cos() + out * angle.sin();
                    self.strip(
                        (k + j) % 3,
                        top + ray * 1.1,
                        top + ray * 3.1,
                        frame.z_axis.cross(ray) * 0.32,
                    );
                }
                self.lantern(k, top, up, out, 0.85);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decorations_stay_outside_the_racing_line_and_skip_gaps() {
        let race = Race::new(35, "normal", "city", 1, 3);
        let mut a = race.world.track.nodes[0].clone();
        a.geometry.p = Vec3::ZERO;
        a.geometry.frame = glam::Mat3::IDENTITY.to_cols_array_2d();
        let mut b = a.clone();
        b.geometry.p = Vec3::Z * 9.;
        let mut decor = Decor::new([1, 2, 3], 0);
        decor.segment(&race, 0, &a, &b);
        assert!(decor.parts.iter().any(|p| !p.vertices.is_empty()));
        for part in decor.parts {
            for vertex in part.vertices {
                let p = Vec3::from(vertex.pos);
                assert!(p.is_finite() && p.x.abs() >= a.geometry.width as f32 - 0.1);
            }
        }
        let mut gap = Decor::new([1, 2, 3], 0);
        b.air_gap = true;
        gap.segment(&race, 0, &a, &b);
        assert!(gap.parts.iter().all(|p| p.vertices.is_empty()));
    }
}
