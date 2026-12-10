//! Shared scenery collision. Swept hull tests cannot tunnel through a building
//! at racing speed; the renderer supplies the same bounds it draws.
use crate::motion::Contact;
use glam::{Vec3,Affine3A};

/// All solid scenery with a flat grid over x/z, so a short sweep tests the
/// few boxes near it, not every part of a city (every placed mesh is solid
/// since 10 December 2026, ~55k boxes in the city). Derefs to the list.
#[derive(Clone, Debug, Default)]
pub struct Obstacles {
    list: Vec<Obstacle>,
    cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
}
const CELL: f32 = 48.;
/// A sweep covering more cells than this scans the list instead.
const MAX_CELLS: i64 = 256;
fn cell_range(min: Vec3, max: Vec3) -> (i32, i32, i32, i32) {
    ((min.x / CELL).floor() as i32, (max.x / CELL).floor() as i32,
     (min.z / CELL).floor() as i32, (max.z / CELL).floor() as i32)
}
impl Obstacles {
    pub fn push(&mut self, o: Obstacle) {
        let k = self.list.len() as u32;
        let (x0, x1, z0, z1) = cell_range(o.min, o.max);
        // Huge parts (a whole-stage shell) stay in the scan list only.
        if (x1 - x0) as i64 * (z1 - z0) as i64 > 4096 {
            self.cells.entry((i32::MIN, i32::MIN)).or_default().push(k);
        } else {
            for x in x0..=x1 { for z in z0..=z1 { self.cells.entry((x, z)).or_default().push(k); } }
        }
        self.list.push(o);
    }
    /// Indices of the boxes whose cells a sweep from `a` to `b`, widened by
    /// `pad`, touches; None when the sweep is long enough to scan them all.
    fn near(&self, a: Vec3, b: Vec3, pad: f32) -> Option<Vec<u32>> {
        let (x0, x1, z0, z1) = cell_range(a.min(b) - Vec3::splat(pad), a.max(b) + Vec3::splat(pad));
        if (x1 - x0 + 1) as i64 * (z1 - z0 + 1) as i64 > MAX_CELLS { return None; }
        let mut out: Vec<u32> = self.cells.get(&(i32::MIN, i32::MIN)).cloned().unwrap_or_default();
        for x in x0..=x1 { for z in z0..=z1 {
            if let Some(c) = self.cells.get(&(x, z)) { out.extend_from_slice(c); }
        } }
        out.sort_unstable();
        out.dedup();
        Some(out)
    }
    /// The first box a sweep with this radius meets.
    pub fn sweep(&self, a: Vec3, b: Vec3, radius: f32) -> Option<(f32, Contact)> {
        let first = |it: &mut dyn Iterator<Item = &Obstacle>| it
            .filter_map(|o| o.trace_radius(a, b, radius))
            .min_by(|x, y| x.0.total_cmp(&y.0));
        match self.near(a, b, radius) {
            Some(k) => first(&mut k.iter().map(|&i| &self.list[i as usize])),
            None => first(&mut self.list.iter()),
        }
    }
    pub fn blocks(&self, a: Vec3, b: Vec3) -> bool { self.sweep(a, b, 0.).is_some() }
}
impl From<Vec<Obstacle>> for Obstacles {
    fn from(list: Vec<Obstacle>) -> Self {
        let mut o = Obstacles::default();
        for b in list { o.push(b); }
        o
    }
}
impl std::ops::Deref for Obstacles {
    type Target = [Obstacle];
    fn deref(&self) -> &[Obstacle] { &self.list }
}
#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    pub min: Vec3,
    pub max: Vec3,
    inverse: Affine3A,
    lo: Vec3,
    hi: Vec3,
}
impl Obstacle {
    pub fn bounds(min:Vec3,max:Vec3)->Self {Self::oriented(min,max,Affine3A::IDENTITY)}
    pub fn oriented(lo:Vec3,hi:Vec3,transform:Affine3A)->Self {
        let center=transform.transform_point3((lo+hi)*0.5);
        let half=(hi-lo)*0.5;
        let extent=Vec3::from(transform.matrix3.x_axis).abs()*half.x+Vec3::from(transform.matrix3.y_axis).abs()*half.y+Vec3::from(transform.matrix3.z_axis).abs()*half.z;
        Self {min:center-extent,max:center+extent,inverse:transform.inverse(),lo,hi}
    }
    pub fn trace(&self, from: Vec3, to: Vec3) -> Option<(f32, Contact)> {
        self.trace_radius(from,to,0.)
    }
    pub fn trace_radius(&self, world_from:Vec3,world_to:Vec3,radius:f32)->Option<(f32,Contact)> {
        if world_from.min(world_to).cmpgt(self.max+Vec3::splat(radius)).any() || world_from.max(world_to).cmplt(self.min-Vec3::splat(radius)).any() {return None;}
        let from=self.inverse.transform_point3(world_from);let to=self.inverse.transform_point3(world_to);
        let m=self.inverse.matrix3.transpose();
        let padding=Vec3::new(m.x_axis.length(),m.y_axis.length(),m.z_axis.length())*radius;
        let lo=self.lo-padding;let hi=self.hi+padding;
        let delta = to - from;
        let mut enter = 0.0_f32;
        let mut exit = 1.0_f32;
        let mut normal = Vec3::Y;
        for axis in 0..3 {
            if delta[axis].abs() < 1e-7 {
                if from[axis] < lo[axis] || from[axis] > hi[axis] {
                    return None;
                }
                continue;
            }
            let a = (lo[axis] - from[axis]) / delta[axis];
            let b = (hi[axis] - from[axis]) / delta[axis];
            if a.min(b) > enter {
                enter = a.min(b);
                normal = Vec3::ZERO;
                normal[axis] = -delta[axis].signum();
            }
            exit = exit.min(a.max(b));
            if exit < enter {
                return None;
            }
        }
        (enter <= 1. && exit >= 0.).then_some((
            enter,
            Contact {
                position: world_from.lerp(world_to,enter),
                normal: (self.inverse.matrix3.transpose()*normal).normalize_or_zero(),
            },
        ))
    }
}

/// Triangle-consistent scenery height field shared by rendering and crashes.
#[derive(Clone, Debug)]
pub struct Landscape {
    pub heights: Vec<f32>,
    pub cells: usize,
    pub step: f32,
    pub half: f32,
    pub outside: f32,
}
impl Landscape {
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let gx = (x + self.half) / self.step;
        let gz = (z + self.half) / self.step;
        if gx < 0. || gz < 0. || gx >= self.cells as f32 || gz >= self.cells as f32 {
            return self.outside;
        }
        let ix = gx.floor() as usize;
        let iz = gz.floor() as usize;
        let u = gx - ix as f32;
        let v = gz - iz as f32;
        let id = iz * (self.cells + 1) + ix;
        let a = self.heights[id];
        let b = self.heights[id + 1];
        let c = self.heights[id + self.cells + 1];
        let d = self.heights[id + self.cells + 2];
        if Self::split_ad(a, b, c, d) {
            // Diagonal a-d: triangles a,c,d (v >= u) and a,d,b (u > v).
            if v >= u {
                a + (d - c) * u + (c - a) * v
            } else {
                a + (b - a) * u + (d - b) * v
            }
        } else if u + v <= 1. {
            a + (b - a) * u + (c - a) * v
        } else {
            d + (c - d) * (1. - u) + (b - d) * (1. - v)
        }
    }
    /// Which diagonal a grid cell is split along (corners a = x,z, b = x+1,z,
    /// c = x,z+1, d = x+1,z+1): the one whose ends differ least in height, so
    /// steep terraces run along their contour instead of breaking into a
    /// sawtooth that casts wedge shadows (desert, Joep 5 December 2026). The
    /// stage mesh splits its quads the same way.
    pub fn split_ad(a: f32, b: f32, c: f32, d: f32) -> bool {
        (a - d).abs() + 0.01 < (b - c).abs()
    }
    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        Vec3::new(
            self.height(x - 2., z) - self.height(x + 2., z),
            4.,
            self.height(x, z - 2.) - self.height(x, z + 2.),
        )
        .normalize()
    }
}
#[derive(Clone, serde::Deserialize)]
pub struct Environment {
    #[serde(skip)]
    pub landscape: Option<std::sync::Arc<Landscape>>,
    pub ground: f32,
    pub hills: f32,
    pub spacing: f32,
    pub skip: f32,
    pub height: [f32; 2],
    #[serde(default)]
    pub ambient: f32,
    pub sun: f32,
    pub sky: f32,
    pub exposure: f32,
}
impl Environment {
    pub fn height(&self, x: f32, z: f32) -> f32 {
        if let Some(t) = &self.landscape {
            return t.height(x, z);
        }
        self.ground
            + self.hills
                * ((x * 0.0028).sin() * (z * 0.0023).cos() * 0.65 + ((x + z) * 0.006).sin() * 0.35)
    }
    pub fn trace(&self, obstacles: &Obstacles, a: Vec3, b: Vec3) -> Option<Contact> {
        let mut hit = obstacles.sweep(a, b, 1.3);
        if let Some(field) = &self.landscape {
            // Sample the whole sweep: both endpoints can be above a narrow ridge.
            let steps = (a.distance(b) / (field.step * 0.25)).ceil().max(1.) as usize;
            let mut previous = 0.;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let p = a.lerp(b, t);
                if p.y - 2. <= field.height(p.x, p.z) {
                    let mut lo = previous;
                    let mut hi = t;
                    for _ in 0..8 {
                        let mid = (lo + hi) * 0.5;
                        let q = a.lerp(b, mid);
                        if q.y - 2. > field.height(q.x, q.z) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    if hit.as_ref().is_none_or(|h| hi < h.0) {
                        let mut p = a.lerp(b, hi);
                        p.y = field.height(p.x, p.z) + 2.;
                        hit = Some((
                            hi,
                            Contact {
                                position: p,
                                normal: field.normal(p.x, p.z),
                            },
                        ));
                    }
                    break;
                }
                previous = t;
            }
            return hit.map(|h| h.1);
        }
        let before = a.y - self.height(a.x, a.z) - 2.;
        let after = b.y - self.height(b.x, b.z) - 2.;
        if after < 0. {
            let t = if before <= 0. {
                0.
            } else {
                (before / (before - after)).clamp(0., 1.)
            };
            if hit.as_ref().is_none_or(|h| t < h.0) {
                let p = a.lerp(b, t);
                let n = Vec3::new(
                    self.height(p.x - 1., p.z) - self.height(p.x + 1., p.z),
                    2.,
                    self.height(p.x, p.z - 1.) - self.height(p.x, p.z + 1.),
                )
                .normalize();
                hit = Some((
                    t,
                    Contact {
                        position: p,
                        normal: n,
                    },
                ));
            }
        }
        hit.map(|h| h.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The grid finds exactly what scanning every box finds.
    #[test]
    fn obstacle_grid_matches_a_full_scan() {
        let mut seed = 7u64;
        let mut r = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as f32 / (1u64 << 31) as f32 };
        let mut list = Vec::new();
        for _ in 0..3000 {
            let c = Vec3::new(r() * 4000. - 2000., r() * 300., r() * 4000. - 2000.);
            let h = Vec3::new(r() * 60. + 0.2, r() * 40. + 0.2, r() * 60. + 0.2);
            let t = Affine3A::from_rotation_translation(glam::Quat::from_rotation_y(r() * 6.), c);
            list.push(Obstacle::oriented(-h, h, t));
        }
        list.push(Obstacle::bounds(Vec3::splat(-9000.), Vec3::new(9000., -500., 9000.)));
        let grid = Obstacles::from(list.clone());
        let mut hits = 0;
        for k in 0..4000 {
            let a = Vec3::new(r() * 4000. - 2000., r() * 300., r() * 4000. - 2000.);
            let reach = if k % 10 == 0 { 900. } else { 12. };
            let b = a + Vec3::new(r() - 0.5, r() - 0.5, r() - 0.5) * reach;
            let scan = list.iter().filter_map(|o| o.trace_radius(a, b, 1.3)).map(|h| h.0).min_by(f32::total_cmp);
            assert_eq!(grid.sweep(a, b, 1.3).map(|h| h.0), scan, "sweep {k}");
            hits += scan.is_some() as usize;
        }
        assert!(hits > 100);
    }
    #[test]
    fn rotated_thin_wall_does_not_fill_its_world_bounds() {
        let wall=Obstacle::oriented(Vec3::new(-20.,-5.,-0.5),Vec3::new(20.,5.,0.5),
            Affine3A::from_rotation_translation(glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_4),Vec3::ZERO));
        assert!(wall.trace(Vec3::new(12.,-10.,12.),Vec3::new(12.,10.,12.)).is_none());
        assert!(wall.trace(Vec3::new(0.,-10.,0.),Vec3::new(0.,10.,0.)).is_some());
    }
    #[test]
    fn landscape_matches_triangle_diagonal() {
        let f = Landscape {
            heights: vec![0., 4., 2., 20.],
            cells: 1,
            step: 1.,
            half: 0.,
            outside: -10.,
        };
        assert_eq!(f.height(0.25, 0.25), 1.5);
        assert_eq!(f.height(0.75, 0.75), 11.5);
        assert_eq!(f.height(-1., 0.), -10.);
    }
    #[test]
    fn ground_sweep_catches_ridge_with_clear_endpoints() {
        let mut e = crate::rules::Rules::new(None)
            .unwrap()
            .environment("forest")
            .unwrap();
        e.landscape = Some(std::sync::Arc::new(Landscape {
            heights: vec![0., 20., 0., 0., 20., 0., 0., 20., 0.],
            cells: 2,
            step: 10.,
            half: 0.,
            outside: 0.,
        }));
        let hit = e
            .trace(&Default::default(), Vec3::new(0., 12., 5.), Vec3::new(19.9, 12., 5.))
            .unwrap();
        assert!((hit.position.x - 5.).abs() < 0.05);
    }
    #[test]
    fn swept_obstacles_stop_fast_flight() {
        let b = Obstacle::bounds(Vec3::new(-10., 0., -10.),Vec3::new(10.,100.,10.));
        let (_, hit) = b
            .trace(Vec3::new(-80., 50., 0.), Vec3::new(80., 50., 0.))
            .unwrap();
        assert_eq!(hit.normal, -Vec3::X);
        assert_eq!(hit.position.x, -10.);
        assert!(
            b.trace(Vec3::new(-80., 150., 0.), Vec3::new(80., 150., 0.))
                .is_none()
        );
    }
}
