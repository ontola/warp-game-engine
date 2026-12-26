use super::face_shapes::FaceShape;
use super::Far;
use crate::primitives::{self, Primitive};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Vertex {
    pos: [f32; 3],
    material: u32,
    normal: [f32; 3],
    arm: f32,
    edge: f32,
    center: [f32; 3],
    bin: u32,
    bones: [u8; 4],
    morphs: [[i8; 4]; 4],
}

// All crowd tiers share a compact GPU layout. Position covers +/-1.2 body heights.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct PackedVertex {
    position: [i16; 4],
    normal: [i8; 4],
    center: [i16; 4],
    tags: [u8; 4],
    bones: [u8; 4],
    morphs: [[i8; 4]; 4],
}
impl Vertex {
    pub(super) fn packed(&self) -> PackedVertex {
        let xyz = |p: [f32; 3], scale: f32| {
            let [x, y, z] = p.map(|v| ((v / scale).clamp(-1., 1.) * 32767.).round() as i16);
            [x, y, z, 0]
        };
        let [x, y, z] = self.normal.map(|v| (v.clamp(-1., 1.) * 127.).round() as i8);
        // Bake the masks once into spare components of the existing layout.
        let [clearance, drop] = if self.material & 31 == 12 {
            super::Garment::weights(self.material == PULLOVER, self.pos[1],
                self.bones[0] as f32 / 255., self.bones[1] as f32 / 255.)
        } else { [0.; 2] };
        let mut position = xyz(self.pos, 1.2);
        position[3] = (clearance * 32767.).round() as i16;
        PackedVertex {
            position,
            normal: [x, y, z, (drop * 127.).round() as i8],
            center: {
                let mut pivot = xyz(self.center, 1.);
                pivot[3] = (self.edge * 32767.).round() as i16;
                pivot
            },
            tags: [
                self.material as u8,
                (self.arm + 1.) as u8,
                self.bin as u8,
                0,
            ],
            bones: self.bones,
            morphs: self.morphs,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
/// The anatomical body with fewer triangles, for a person who is not close:
/// the bin that draws it, and how far its surface may lie from the full body
/// in body heights, which is about one pixel at the largest size it is
/// drawn at (`reserve_slot` in humans.wgsl).
/// Bin 2 has the same body too: with one of its own, people changed shape where
/// it took over.
pub(super) const REDUCED: [(u32, f32); 3] = [(5, 0.003), (6, 0.001), (2, 0.008)];
/// person-reduced.bin starts with a SHA-256 of what it was made from.
const SOURCE_BYTES: usize = 32;
#[cfg(test)]
const EYE: u32 = 6;
#[cfg(test)]
const BROW: u32 = 13;
const PULLOVER: u32 = 12 | (1 << 5);
const PULLOVER_PANTS: u32 = 14 | (1 << 5);

impl Mesh {
    fn part(
        &mut self,
        shape: Primitive,
        center: Vec3,
        scale: Vec3,
        material: u32,
        arm: f32,
        bin: u32,
    ) {
        let start = self.vertices.len() as u32;
        self.vertices.extend(shape.vertices.iter().map(|v| Vertex {
            pos: (center + Vec3::from(v.pos) * scale).into(),
            material,
            normal: (Vec3::from(v.normal) / scale).normalize().into(),
            arm,
            center: center.into(),
            bin,
            ..Vertex::zeroed()
        }));
        self.indices.extend(shape.indices.iter().map(|i| start + i));
    }
    // Share the knee row between shin and thigh. At stadium distance each
    // row is just the two sides of a ribbon facing the camera.
    fn trouser_leg(&mut self, bin: u32, far: Far, side: f32) {
        let ribbon = bin == 1 && far == Far::Impostor;
        let sides = match (bin, far) {
            (1, Far::Impostor) => 2,
            (1, Far::Cells) => 4,
            (1, Far::Mesh) => 5,
            _ => 8,
        };
        // Height, centre offset, half width and half depth in body heights.
        let rows: &[(f32, f32, f32, f32)] = if bin == 1 {
            &[
                (0.042, 0.060, 0.035, 0.040),
                (0.269, 0.059, 0.037, 0.043),
                (0.452, 0.051, 0.047, 0.055),
            ]
        } else {
            &[
                (0.043, 0.058, 0.034, 0.040),
                (0.090, 0.058, 0.032, 0.036),
                (0.185, 0.057, 0.036, 0.042),
                (0.269, 0.056, 0.033, 0.040),
                (0.342, 0.054, 0.041, 0.049),
                (0.415, 0.052, 0.047, 0.056),
                (0.459, 0.050, 0.047, 0.055),
            ]
        };
        let start = self.vertices.len() as u32;
        for (row, &(y, x, rx, rz)) in rows.iter().enumerate() {
            for k in 0..sides {
                let angle = std::f32::consts::TAU * k as f32 / sides as f32;
                let (sin, cos) = angle.sin_cos();
                let normal = if ribbon {
                    Vec3::Z
                } else {
                    Vec3::new(cos, 0., sin * rx / rz).normalize()
                };
                self.vertices.push(Vertex {
                    pos: [side * x + rx * cos, y, rz * sin],
                    center: [side * x, y, 0.],
                    normal: normal.into(),
                    material: 2,
                    bin,
                    ..Vertex::zeroed()
                });
                if row > 0 && (!ribbon || k == 0) {
                    let a = start + (row as u32 - 1) * sides + k;
                    let b = start + (row as u32 - 1) * sides + (k + 1) % sides;
                    self.indices
                        .extend([a, a + sides, b, b, a + sides, b + sides]);
                }
            }
        }
    }

    // Closed rings form the hem, shoulder line and collar of one pullover.
    fn pullover(&mut self, bin: u32) {
        let rings = [
            (0.465, 0.102, 0.066),
            (0.475, 0.109, 0.071),
            (0.525, 0.105, 0.072),
            (0.620, 0.100, 0.071),
            (0.716, 0.107, 0.069),
            (0.763, 0.111, 0.066),
            (0.790, 0.104, 0.059),
            (0.810, 0.085, 0.050),
            (0.829, 0.045, 0.042),
            (0.840, 0.041, 0.038),
        ];
        let sides = if bin >= 4 { 24 } else { 12 };
        let first = self.vertices.len() as u32;
        for (j, &(y, rx, rz)) in rings.iter().enumerate() {
            let (prev, next) = (
                rings[j.saturating_sub(1)],
                rings[(j + 1).min(rings.len() - 1)],
            );
            for k in 0..sides {
                let (sin, cos) = (std::f32::consts::TAU * k as f32 / sides as f32).sin_cos();
                let slope = ((prev.1 - next.1) * cos * cos + (prev.2 - next.2) * sin * sin)
                    / (next.0 - prev.0);
                self.vertices.push(Vertex {
                    pos: [rx * cos, y, rz * sin],
                    normal: Vec3::new(cos, slope, sin * rx / rz).normalize().into(),
                    center: [0., 0.65, 0.],
                    material: 1,
                    arm: 0.,
                    bin,
                    ..Vertex::zeroed()
                });
                if j > 0 {
                    let a = first + (j as u32 - 1) * sides + k;
                    let b = first + (j as u32 - 1) * sides + (k + 1) % sides;
                    self.indices
                        .extend([a, a + sides, b, b, a + sides, b + sides]);
                }
            }
        }
    }
    // Measure along the fabric, welding UV splits only for this calculation.
    // The collar, cuffs, hem and jacket opening all have free edges.
    fn tailor(vertices: &mut [Vertex], indices: &[u32]) {
        use std::collections::HashMap;
        let mut weld = HashMap::new();
        let mut ids = vec![0; vertices.len()];
        for (i, v) in vertices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.material & 31 == 12)
        {
            ids[i] = *weld
                .entry((v.material, v.pos.map(f32::to_bits)))
                .or_insert(i);
        }
        let mut edges = HashMap::new();
        for tri in indices.chunks_exact(3) {
            if vertices[tri[0] as usize].material & 31 != 12 {
                continue;
            }
            let [a, b, c] = [0, 1, 2].map(|i| ids[tri[i] as usize]);
            for (i, j) in [(a, b), (b, c), (c, a)] {
                *edges.entry((i.min(j), i.max(j))).or_insert(0u32) += 1;
            }
        }
        let mut distance = vec![0.032_f32; vertices.len()];
        let mut links = Vec::with_capacity(edges.len());
        for ((i, j), count) in edges {
            if count == 1 {
                distance[i] = 0.;
                distance[j] = 0.;
            }
            let len = Vec3::from(vertices[i].pos).distance(vertices[j].pos.into());
            links.push((i, j, len));
        }
        for _ in 0..5 {
            let prev = distance.clone();
            for &(i, j, len) in &links {
                distance[i] = distance[i].min(prev[j] + len);
                distance[j] = distance[j].min(prev[i] + len);
            }
        }
        for (i, v) in vertices
            .iter_mut()
            .enumerate()
            .filter(|(_, v)| v.material & 31 == 12)
        {
            let p = Vec3::from(v.pos);
            let n = Vec3::from(v.normal);
            let d = distance[ids[i]];
            v.edge = d / 0.032;
            let (ease, thickness) = match v.material >> 5 {
                1 => (0.0040, 0.0024),
                2 => (0.0022, 0.0012),
                _ => (0.0050, 0.0030),
            };
            // Broader folds gather above the waistband. Keep the neckline pinned.
            let trunk = 1. - v.bones[0] as f32 / 255.;
            let waist = trunk * (1. - ((p.y - 0.58) / 0.123).powi(2)).max(0.);
            let phase = 128. * p.y + 3.2 * (19. * p.x + 0.7).sin() + 11. * p.z;
            let (wave, slope) = phase.sin_cos();
            let fold = waist * ease * 0.63;
            let grad = Vec3::new(60.8 * (19. * p.x + 0.7).cos(), 128., 11.) * (fold * slope);
            let room = ease * ((0.84 - p.y) / 0.12).clamp(0., 1.);
            let trim = thickness * (1. - d / 0.012).max(0.);
            let free = if v.material == PULLOVER {
                ((p.y - 0.523) / 0.04).clamp(0., 1.)
            } else {
                1.
            };
            v.pos = (p + n * (free * (room + trim + fold * wave))).into();
            v.normal = (n - free * (grad - n * n.dot(grad))).normalize_or(n).into();
        }
    }

    /// The full body and its [`REDUCED`] versions, in the order of bins 4 to 6 and 2.
    pub(super) fn anatomical_levels() -> [Self; 4] {
        let full = Self::anatomical();
        let bytes = include_bytes!("../../../../assets/humans/person-reduced.bin");
        let word = |i: usize| u32::from_le_bytes(bytes[SOURCE_BYTES + i * 4..][..4].try_into().unwrap()) as usize;
        let mut cursor = SOURCE_BYTES + 4 * REDUCED.len();
        let reduced = std::array::from_fn::<_, 3, _>(|level| {
            let end = cursor + 2 * word(level);
            let indices: Vec<u32> = bytes[cursor..end].chunks_exact(2).map(|v| u32::from(u16::from_le_bytes([v[0], v[1]]))).collect();
            cursor = end;
            full.subset(&indices, REDUCED[level].0)
        });
        assert_eq!(cursor, bytes.len());
        let [middle, near, far] = reduced;
        [full, middle, near, far]
    }

    /// Only the vertices these triangles use, tagged for `bin`.
    fn subset(&self, indices: &[u32], bin: u32) -> Self {
        let mut place = vec![u32::MAX; self.vertices.len()];
        let mut out = Self::default();
        for &i in indices {
            let slot = &mut place[i as usize];
            if *slot == u32::MAX {
                *slot = out.vertices.len() as u32;
                out.vertices.push(Vertex { bin, ..self.vertices[i as usize] });
            }
            out.indices.push(*slot);
        }
        out
    }

    pub(super) fn anatomical() -> Self {
        let bytes = include_bytes!("../../../../assets/humans/person.bin");
        let u32_at = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(&bytes[..4], b"WH04");
        let count = u32_at(4);
        let split = 32 + count * 22;
        let mut vertices: Vec<Vertex> = bytes[32..split]
            .chunks_exact(22)
            .map(|s| {
                let signed = |i| i16::from_le_bytes([s[i], s[i + 1]]) as f32 / 32767.;
                let word = |i| u16::from_le_bytes([s[i], s[i + 1]]);
                Vertex {
                    pos: [0, 2, 4].map(|i| signed(i) * 1.2),
                    normal: [6, 8, 10].map(signed),
                    center: [word(12) as f32 / 65535., word(14) as f32 / 65535., -1.],
                    bones: s[16..20].try_into().unwrap(),
                    morphs: {
                        let mut fields = [[0; 4]; 4];
                        fields[3][3] = (s[21] as f32 * (127. / 255.)).round() as i8;
                        fields
                    },
                    bin: 4,
                    material: s[20] as u32,
                    edge: 0.,
                    arm: 0.,
                }
            })
            .collect();
        let mut cursor = split + u32_at(8) * 2;
        let indices = bytes[split..cursor]
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes(v.try_into().unwrap()) as u32)
            .collect::<Vec<_>>();
        for channel in 0..4 {
            let end = cursor + u32_at(12 + channel * 4) * 5;
            for entry in bytes[cursor..end].chunks_exact(5) {
                let index = u16::from_le_bytes([entry[0], entry[1]]) as usize;
                vertices[index].morphs[channel][..3].copy_from_slice(&[entry[2] as i8, entry[3] as i8, entry[4] as i8]);
            }
            cursor = end;
        }
        // The pullover and trousers share a continuous waist. Compress the
        // jagged material boundary on both sides without reversing triangles.
        for v in &mut vertices {
            if matches!(v.material, PULLOVER | PULLOVER_PANTS) {
                let y = v.pos[1] - 0.519;
                let weight = ((0.054 - y.abs()) / 0.036).clamp(0., 1.);
                v.pos[1] -= 0.85 * weight * y;
            }
        }
        // Store the closure target in unused components of the four GPU morphs.
        let end = cursor + u32_at(28) * 5;
        for entry in bytes[cursor..end].chunks_exact(5) {
            let v = &mut vertices[u16::from_le_bytes([entry[0], entry[1]]) as usize];
            for axis in 0..3 { v.morphs[axis][3] = entry[2 + axis] as i8; }
        }
        assert_eq!(end, bytes.len());
        Self::tailor(&mut vertices, &indices);
        Self { vertices, indices }
    }
}

/// Bind-pose geometry for a full-size actor using the same face morphs and
/// selected hair as the crowd. Arm/leg masks are cumulative along each limb.
#[derive(Clone, Copy)]
pub struct BodyVertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
    pub limb_weights: [f32; 4],
    pub lid_closure: Vec3,
    /// Mouth/cheek and brow masks in the common bind pose.
    pub expression: [f32; 2],
    pub head_weight: f32,
    pub material: u32,
}

/// hm08 palm axes: along the fingers, out of the back of the hand, across it.
pub fn hand_frame(left: bool) -> glam::Quat {
    let sign = if left { 1. } else { -1. };
    let along = Vec3::new(sign * 0.011, -0.035, 0.032).normalize();
    let back = Vec3::new(sign * 0.83, 0.55, 0.11);
    let back = (back - along * along.dot(back)).normalize();
    glam::Quat::from_mat3(&glam::Mat3::from_cols(along, back, along.cross(back)))
}

// Bend the distal fingers around the grip at roster fitting time. The thumb
// is outside the knuckle band; the trigger finger stays more extended.
fn curled_hand(p: Vec3, n: Vec3, frame: glam::Quat) -> (Vec3, Vec3) {
    let sign = p.x.signum();
    let knuckle = Vec3::new(sign * 0.276, 0.603, 0.128);
    let local = frame.inverse() * (p - knuckle);
    let across = sign * local.z;
    if local.x <= 0. || across > 0.030 { return (p, n); }
    let radius = if sign < 0. && across > 0.010 { 0.041 } else { 0.022 };
    let angle = (local.x / radius).min(2.3);
    let (sin, cos) = angle.sin_cos();
    let tip = (local.x - radius * angle).max(0.);
    let bent = Vec3::new((radius + local.y) * sin + tip * cos,
        (radius + local.y) * cos - radius - tip * sin, local.z);
    (knuckle + frame * bent, frame * glam::Quat::from_rotation_z(-angle) * frame.inverse() * n)
}

impl super::Instance {
    // Nonnegative weights keep every landmark inside the four registered
    // reference heads. Squaring twice still allows distinctive individuals.
    pub fn head_weights(&self) -> [f32; 4] {
        let mut identity = self.identity;
        identity[1] = self.pigment();
        identity[2] = self.hair_mix();
        identity[3] = self.face_mix();
        let w = identity.map(|x| { let x2 = x * x; x2 * x2 + 0.001 });
        let sum = w.iter().sum::<f32>();
        w.map(|x| x / sum)
    }

    // XY cross-sections use the same shape as the instanced crowd shader.
    fn regional_breadths(&self) -> [f32; 3] {
        let bits = |value: f32| (value * 16777216.) as u32 & 4095;
        let packed = bits(self.size_phase[2]) | (bits(self.size_phase[3]) << 12);
        [0, 8, 16].map(|shift| (((packed >> shift) & 255u32) as f32 - 128.) * (0.15 / 127.))
    }

    fn section(&self, regions: [f32; 3], y: f32) -> (f32, f32) {
        let zone = |center: f32, span: f32| {
            let t = (1. - (y - center).abs() / span).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        // Keep in sync with pose_vertex. Front-to-back fullness peaks
        // below the pecs and above the hip, tapering to zero at the knees.
        let chest = regions[0] * zone(0.78, 0.12);
        let waist = regions[1] * zone(0.615, 0.15);
        let hips = regions[2] * zone(0.46, 0.105);
        let thigh = (self.muscle() - 0.5) * zone(0.365, 0.12);
        // Continue a broad rib cage down to the belt. The shirt mesh
        // otherwise flares out at the hem even on a straight torso.
        let ribs = (regions[0] - regions[2]).max(0.);
        let trunk = (0.42 * ribs + 0.30 * regions[1].max(0.) - 0.012) * zone(0.62, 0.175);
        // Take in the flared shirt hem and upper trousers together.
        let taper = 0.08 * zone(0.48, 0.20);
        (1. + chest + waist + hips + trunk - taper,
         1. + 0.65 * chest + 1.35 * waist + 0.45 * hips + 0.18 * thigh)
    }
    pub fn body_mesh(&self) -> (Vec<BodyVertex>, Vec<u32>) {
        self.fitted_mesh(false)
    }

    pub fn fitted_mesh(&self, gripping: bool) -> (Vec<BodyVertex>, Vec<u32>) {
        self.fitted_mesh_with_anatomy(gripping, None)
    }

    pub fn fitted_mesh_with_anatomy(&self, gripping: bool, anatomy: Option<super::Anatomy>) -> (Vec<BodyVertex>, Vec<u32>) {
        self.fitted_mesh_shaped(gripping, anatomy, None)
    }

    /// Where a shape moves the point of the face nearest to `at`, measured in
    /// bind coordinates from the middle between the eyes.
    pub fn shaped_point(shape: &FaceShape, at: Vec3) -> Vec3 {
        let mesh = anatomical_body();
        let eyes = mesh.vertices.iter().filter(|v| v.material & 31 == 6).map(|v| Vec3::from(v.pos));
        let (lo, hi) = eyes.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let at = (lo + hi) * 0.5 + at;
        let near = mesh.vertices.iter().enumerate().filter(|(_, v)| v.material & 31 == 11)
            .min_by(|(_, a), (_, b)| Vec3::from(a.pos).distance_squared(at).total_cmp(&Vec3::from(b.pos).distance_squared(at)));
        near.map_or(Vec3::ZERO, |(i, _)| shape.of(i))
    }

    pub fn fitted_mesh_shaped(&self, gripping: bool, anatomy: Option<super::Anatomy>, shape: Option<&FaceShape>) -> (Vec<BodyVertex>, Vec<u32>) {
        let garment = self.garment();
        let hands = [hand_frame(false), hand_frame(true)];
        let mesh = anatomical_body();
        let hair = 20 + self.hair_mesh();
        let weights = anatomy.map_or_else(|| self.head_weights(), |p| p.weights(self.head_weights()));
        let regions = self.regional_breadths();
        let (androgen, angularity) = self.facial_traits();
        let mut vertices = Vec::new();
        let mut remap = vec![u32::MAX; mesh.vertices.len()];
        for (i, v) in mesh.vertices.iter().enumerate() {
            let mask = v.material >> 5;
            let material = v.material & 31;
            if (mask != 0 && mask & (1 << self.outfit()) == 0)
                || (material >= 20 && material != hair)
            {
                continue;
            }
            let mut p = Vec3::from(v.pos);
            if material == 12 {
                p = garment.drape(p, v.normal.into(), v.bones[0] as f32 / 255., v.bones[1] as f32 / 255.);
            }
            for (morph, weight) in v.morphs.iter().zip(weights) {
                let d = Vec3::new(morph[0] as f32, morph[1] as f32, morph[2] as f32);
                p += d * (0.055 / 127.0 * weight);
            }
            if let Some(shape) = shape {
                p += shape.of(i);
            }
            if material == 14 && p.y < 0.18 {
                let cuff = (1. - ((p.y - 0.071) / 0.095).abs()).clamp(0., 1.);
                let axis = p.x.signum() * (0.132 - (p.y - 0.043) * 0.16);
                p.x += (p.x - axis) * 0.25 * cuff;
                p.z += (p.z + 0.015) * 0.18 * cuff;
            }
            let mut n = Vec3::from(v.normal);
            if gripping && material == 4 && v.bones[1] > 220 && p.x.abs() > 0.22 {
                (p, n) = curled_hand(p, n, hands[usize::from(p.x > 0.)]);
            }
            let head = v.morphs[3][3] as f32 / 127.;
            // Work in bind coordinates, shared by skin, brows and garments.
            // Keep the eye line and scalp fixed across all settings.
            if v.pos[1] > 0.79 {
                let band = |y: f32, radius: f32| (1. - ((v.pos[1] - y) / radius).powi(2)).max(0.).powi(2);
                let jaw = band(0.886, 0.040);
                let neck = band(0.843, 0.047) * (1. - (v.pos[0] / 0.06).powi(2)).max(0.);
                let maturity = ((self.age_years() - 40.) / 40.).clamp(0., 1.);
                let cheek = band(0.911, 0.011) - band(0.898, 0.015);
                let jaw_width = 0.065 * maturity + 0.10 * (self.muscle() - 0.5)
                    + 0.10 * (self.face_phase() - 0.5) + 0.105 * androgen;
                let front = (v.pos[2] / 0.05).clamp(0., 1.) * head;
                p.x *= 1. + head * jaw * jaw_width + 0.050 * front * angularity * cheek + 0.14 * androgen * neck;
                p.z += front * androgen * (0.004 * band(0.876, 0.017) + 0.0025 * band(0.936, 0.009));
            }
            let skull = 1. + head * (self.size_phase[1] / self.size_phase[0] - 1.);
            // Grow the upper arm around its own axis. Apply to sleeves too.
            let arm = v.bones[0] as f32 / 255.;
            if arm > 0. {
                let side = p.x.signum();
                let shoulder = Vec3::new(side * 0.1008, 0.805, -0.012);
                let axis = Vec3::new(side * 0.087, -0.1056, -0.0012);
                let t = (p - shoulder).dot(axis) / axis.length_squared();
                let bulge = (1. - ((t - 0.66) / 0.66).powi(2)).max(0.);
                p += (p - shoulder - t * axis) * (arm * bulge * (self.muscle() - 0.4) * 0.68);
            }
            // Keep fullness on the front of the abdomen and off the forearms.
            let belly = (1. - ((p.y - 0.60) / 0.125).powi(2)).max(0.);
            p.z += belly * belly * regions[1].max(0.) * p.z.max(0.) * (1. - arm) * 2.;
            let (width, depth) = self.section(regions, v.pos[1]);
            let width = 1. + (1. - head) * (width - 1.) * (1. - 0.85 * arm);
            let depth = 1. + (1. - head) * (depth - 1.) * (1. - arm);
            p.x *= width * skull;
            p.z *= depth * skull;
            n.x /= width * skull;
            n.z /= depth * skull;
            remap[i] = vertices.len() as u32;
            vertices.push(BodyVertex {
                position: p,
                normal: n.normalize_or(Vec3::Y),
                uv: [v.center[0], v.center[1]],
                head_weight: head,
                lid_closure: Vec3::from_array([0, 1, 2].map(|axis| v.morphs[axis][3] as f32 * (0.012 / 127.))),
                expression: if material == 11 {
                    let [x, y, z] = v.pos;
                    let band = |x: f32, c: f32, r: f32| (1. - ((x - c) / r).powi(2)).max(0.).powi(2);
                    let f = ((z - 0.028) / 0.024).clamp(0., 1.);
                    let front = f * f * (3. - 2. * f);
                    let lip = band(x.abs(), 0.016, 0.016) * band(y, 0.887, 0.014);
                    let cheek = band(x.abs(), 0.026, 0.018) * band(y, 0.905, 0.017);
                    let brow = band(x.abs(), 0.019, 0.021) * band(y, 0.935, 0.008);
                    [front * (lip + 0.43 * cheek), front * brow]
                } else { [0.; 2] },
                limb_weights: v.bones.map(|w| w as f32 / 255.0),
                material,
            });
        }
        // Rotate the artist's smooth normal by the change in surface orientation.
        // Vertices split for UVs share the same position key at a face seam.
        let mut normals = std::collections::HashMap::<[i16; 3], [Vec3; 2]>::new();
        let key = |v: &Vertex| v.pos.map(|p| (p * (32767. / 1.2)).round() as i16);
        for tri in mesh.indices.chunks_exact(3) {
            let ids = [tri[0], tri[1], tri[2]].map(|i| i as usize);
            let v = &mesh.vertices[ids[0]];
            if v.pos[1] < 0.84 || !matches!(v.material & 31, 4 | 11) || remap[ids[0]] == u32::MAX { continue; }
            let [a, b, c] = ids.map(|i| Vec3::from(mesh.vertices[i].pos));
            let [x, y, z] = ids.map(|i| vertices[remap[i] as usize].position);
            let before = (b-a).cross(c-a);
            let after = (y-x).cross(z-x);
            for i in ids {
                let pair = normals.entry(key(&mesh.vertices[i])).or_default();
                pair[0] += before;
                pair[1] += after;
            }
        }
        for (v, &i) in mesh.vertices.iter().zip(&remap) {
            if i == u32::MAX || v.pos[1] < 0.84 || !matches!(v.material & 31, 4 | 11) { continue; }
            if let Some([a,b]) = normals.get(&key(v))
                && let (Some(a), Some(b)) = (a.try_normalize(), b.try_normalize()) {
                vertices[i as usize].normal = glam::Quat::from_rotation_arc(a,b) * Vec3::from(v.normal);
            }
        }
        let indices = mesh
            .indices
            .iter()
            .map(|&i| remap[i as usize])
            .filter(|&i| i != u32::MAX)
            .collect();
        (vertices, indices)
    }
}

fn anatomical_body() -> &'static Mesh {
    static BODY: std::sync::OnceLock<Mesh> = std::sync::OnceLock::new();
    BODY.get_or_init(Mesh::anatomical)
}

pub(super) fn stand() -> Mesh {
    let mut m = Mesh::default();
    m.part(primitives::cube(0), Vec3::ZERO, Vec3::ONE, 0, 0., 0);
    m
}

// The same part centres drive the silhouette, hand path and colour assignment at every level.
pub(super) fn person(bin: u32, far: Far) -> Mesh {
    let mut m = Mesh::default();
    let mut part = |center: [f32; 3], radius: [f32; 3], material, arm| {
        let mut scale = Vec3::from(radius);
        let (shape, mult) = match (bin, far) {
            (1, Far::Cells) => (primitives::cube(0), 2.),
            (1, Far::Impostor) => (primitives::quad(0), 2.),
            (1, Far::Mesh) => (primitives::sphere(0, 2, 5), 1.),
            _ if arm != 0. && radius[1] > 0.06 => {
                scale.y /= 2.5;
                (primitives::capsule(0, 3., 2, 8), 1.)
            }
            _ => (primitives::sphere(0, 4, 8), 1.),
        };
        m.part(
            shape,
            center.into(),
            scale * mult,
            material,
            arm,
            bin,
        );
    };
    // Shoes, trousers and pullover overlap slightly at their seams.
    for s in [-1., 1.] {
        part([s * 0.055, 0.035, 0.018], [0.037, 0.031, 0.073], 3, 0.);
    }
    part([0., 0.457, 0.], [0.099, 0.068, 0.064], 2, 0.);
    if bin == 1 {
        part([0., 0.639, 0.], [0.112, 0.192, 0.070], 1, 0.);
    }
    for s in [-1., 1.] {
        // Broad shoulders from afar, as wide as the body that takes over nearer by.
        if bin == 1 { part([s * 0.114, 0.742, 0.], [0.041, 0.112, 0.042], 1, s); }
        else { part([s * 0.111, 0.720, 0.], [0.034, 0.096, 0.039], 1, s); }
        part([s * 0.128, 0.576, 0.012], [0.028, 0.099, 0.032], 4, s);
        part([s * 0.132, 0.466, 0.019], [0.023, 0.041, 0.016], 4, s);
    }
    part([0., 0.832, 0.], [0.038, 0.047, 0.035], 4, 0.);
    part([0., 0.919, 0.012], [0.062, 0.082, 0.059], 4, 0.);
    part([0., 0.963, 0.], [0.064, 0.043, 0.060], 7, 0.);
    for side in [-1., 1.] {
        m.trouser_leg(bin, far, side);
    }
    if bin != 1 {
        m.pullover(bin);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the reduced bodies depend on. Another compiler may round the
    /// simplifier differently, so their own bytes are no test of freshness.
    fn reduced_source() -> [u8; SOURCE_BYTES] {
        use sha2::Digest;
        let mut hash = sha2::Sha256::new();
        hash.update(include_bytes!("../../../../assets/humans/person.bin"));
        for (bin, error) in REDUCED { hash.update(bin.to_le_bytes()); hash.update(error.to_le_bytes()); }
        hash.finalize().into()
    }

    /// person-reduced.bin: its source, three u32 counts, then u16 indices into
    /// person.bin's vertices.
    fn cook_reduced() -> Vec<u8> {
        let full = Mesh::anatomical();
        let positions: Vec<[f32; 3]> = full.vertices.iter().map(|v| v.pos).collect();
        let adapter = meshopt::VertexDataAdapter::new(bytemuck::cast_slice(&positions), 12, 0).unwrap();
        // The atlas coordinates carry the face, the hair strands and the iris.
        let uv: Vec<[f32; 2]> = full.vertices.iter().map(|v| [v.center[0], v.center[1]]).collect();
        // A face is recognized by its eyes and brows. They are small and
        // thin, so they stay whole, with the skin they rest on.
        let features: Vec<Vec3> = full.vertices.iter().filter(|v| matches!(v.material & 31, EYE | BROW)).map(|v| v.pos.into()).collect();
        let kept: Vec<bool> = positions.iter().map(|&p| features.iter().any(|e| e.distance_squared(p.into()) < 0.003f32.powi(2))).collect();
        let levels = REDUCED.map(|(bin, error)| {
            // Too small for a face there.
            let kept = if bin == 2 { &vec![false; kept.len()] } else { &kept };
            let indices = meshopt::simplify_with_attributes_and_locks(&full.indices, &adapter, bytemuck::cast_slice(&uv),
                &[0.1; 2], 8, kept, 0, error, meshopt::SimplifyOptions::ErrorAbsolute, None);
            println!("within {error}: {} of {} triangles", indices.len() / 3, full.indices.len() / 3);
            meshopt::optimize_vertex_cache(&indices, positions.len())
        });
        let mut bytes = reduced_source().to_vec();
        bytes.extend(levels.iter().flat_map(|l| (l.len() as u32).to_le_bytes()));
        bytes.extend(levels.iter().flatten().flat_map(|&i| (i as u16).to_le_bytes()));
        bytes
    }

    /// Run after cooking person.bin.
    #[test]
    #[ignore = "writes person-reduced.bin"]
    fn write_reduced_bodies() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/humans/person-reduced.bin"), cook_reduced()).unwrap();
    }

    #[test]
    fn reduced_bodies_match_the_cooked_person_and_cost_a_fraction() {
        assert_eq!(reduced_source(), include_bytes!("../../../../assets/humans/person-reduced.bin")[..SOURCE_BYTES],
            "person.bin or the reduction changed: run write_reduced_bodies");
        let [full, middle, near, far] = Mesh::anatomical_levels();
        assert!(far.indices.len() < 3 * 3200, "{}", far.indices.len() / 3);
        // As wide, deep and tall as the full body, whatever the height: belly, chest, hips.
        for y in [0.2f32, 0.45, 0.55, 0.62, 0.7, 0.78, 0.9] {
            let girth = |m: &Mesh| m.vertices.iter().filter(|v| (v.pos[1] - y).abs() < 0.03 && v.bones[0] < 20).fold([0.0f32; 2], |g, v| [g[0].max(v.pos[0].abs()), g[1].max(v.pos[2].abs())]);
            let (a, b) = (girth(&full), girth(&far));
            assert!((a[0] - b[0]).abs() < 0.012 && (a[1] - b[1]).abs() < 0.012, "at {y}: {a:?} and {b:?}");
        }
        assert!(middle.indices.len() * 6 < full.indices.len() && near.indices.len() * 5 < full.indices.len() * 2);
        let face = |m: &Mesh| m.indices.chunks_exact(3).filter(|t| matches!(m.vertices[t[0] as usize].material & 31, EYE | BROW)).count();
        for mesh in [&middle, &near] {
            assert_eq!(face(mesh), face(&full), "eyes and brows stay whole");
            assert!(mesh.vertices.len() < full.vertices.len() / 2);
            // Every surface survives: face, eyes, skin, clothes, shoes and hair.
            for material in full.vertices.iter().map(|v| v.material & 31).collect::<std::collections::BTreeSet<_>>() {
                assert!(mesh.vertices.iter().any(|v| v.material & 31 == material), "material {material}");
            }
        }
    }

    #[test]
    fn coarse_trousers_share_a_full_knee_and_clear_the_shirt() {
        for (bin, far) in [(1, Far::Cells), (1, Far::Mesh), (1, Far::Impostor), (2, Far::Mesh)] {
            let mesh = person(bin, far);
            let mut rows = [0; 2];
            for (index, v) in mesh.vertices.iter().enumerate() {
                if v.material == 1 && v.arm == 0. {
                    assert!(v.pos[0].abs() <= 0.112 && v.pos[2].abs() <= 0.073);
                }
                if v.material != 2 || v.center[0] == 0. { continue; }
                assert!(v.pos[1] < 0.465);
                if v.pos[1] != 0.269 { continue; }
                rows[usize::from(v.center[0] > 0.)] += 1;
                let radius = (Vec3::from(v.pos) - Vec3::from(v.center)).length();
                assert!((0.032..0.044).contains(&radius));
                // Both segments must reference this exact vertex, even when bent.
                let mut adjacent = [false; 2];
                for tri in mesh.indices.chunks_exact(3).filter(|t| t.contains(&(index as u32))) {
                    for &i in tri {
                        let y = mesh.vertices[i as usize].pos[1];
                        adjacent[0] |= y < v.pos[1];
                        adjacent[1] |= y > v.pos[1];
                    }
                }
                assert_eq!(adjacent, [true, true]);
            }
            assert!(rows.iter().all(|&n| n >= 2));
            if bin == 1 && far == Far::Impostor {
                assert_eq!(mesh.indices.len() / 3, 34);
            }
        }
    }

    #[test]
    fn dna_preserves_reference_head_and_pigment() {
        use super::super::{Dna, Instance};
        let base = Dna { height_m: 1.75, weight_kg: 75., muscle: 0.5, shape: 0., age_years: 35., androgen: 0.5, frame: 0.5, fat_distribution: 0.5, angularity: 0.5 };
        let build = |dna| Instance::from_dna(73, Vec3::ZERO, 0., dna, None);
        let reference = build(base);
        let section = |dna, y| {
            let p = build(dna);
            assert_eq!(p.head_weights(), reference.head_weights());
            assert_eq!(p.skin_color(), reference.skin_color());
            assert_eq!(p.age_years(), dna.age_years);
            assert!((p.muscle() - dna.muscle).abs() <= 0.004);
            let (x, z) = p.section(p.regional_breadths(), y);
            (x * p.body_scale().x, z * p.body_scale().z)
        };
        let broad = Dna { frame: 1., ..base };
        let central = Dna { fat_distribution: 1., ..base };
        let defined = Dna { androgen: 1., angularity: 0., ..base };
        assert_eq!(build(defined).facial_traits(), (1., -1.));
        assert!(section(defined, 0.78).0 > section(base, 0.78).0);
        assert!(section(defined, 0.46).0 < section(base, 0.46).0);
        assert!(section(broad, 0.78).0 > section(base, 0.78).0);
        assert!(section(central, 0.615).1 > section(base, 0.615).1);
        assert!(section(central, 0.46).0 < section(base, 0.46).0);
        let strong = Dna { muscle: 1., ..base };
        let hips = Dna { shape: -1., ..base };
        assert!(section(strong, 0.78).0 > section(base, 0.78).0);
        assert!(section(strong, 0.57).1 < section(base, 0.57).1);
        assert!(section(strong, 0.36).1 > section(base, 0.36).1);
        assert!(section(hips, 0.48).0 > section(base, 0.48).0);
        assert!(section(hips, 0.78).0 < section(base, 0.78).0);
        assert!(section(Dna { weight_kg: 95., ..base }, 0.57).1 > section(base, 0.57).1);
        assert!(section(Dna { age_years: 90., ..base }, 0.57).1 > section(base, 0.57).1);
    }

    #[test]
    fn heights_and_body_sections_cluster_and_vary_together() {
        use super::super::{Constraints, Instance, seeded_height};
        let samples = 16384;
        let mut central = 0;
        let mut short = 0;
        let mut tall = 0;
        let mut sum = [0.; 3];
        let mut squares = [0.; 3];
        let mut products = [0.; 3];
        let mut bodies = Vec::new();
        for seed in 0..samples {
            let height = seeded_height(seed, [1.60, 1.90]);
            assert!((1.60..=1.90).contains(&height));
            assert_eq!(seeded_height(seed, [1.77, 1.77]), 1.77);
            central += usize::from((height - 1.75).abs() <= 0.05);
            short += usize::from(height < 1.65);
            tall += usize::from(height > 1.85);
            let person = Instance::person(seed, Vec3::ZERO, 0., &Constraints {
                height_m: Some(1.75), shirt: None,
            });
            let factors = [0.78, 0.57, 0.48].map(|y| {
                (person.section(person.regional_breadths(), y).0 * person.body_scale().x / 1.75) as f64
            });
            for i in 0..3 {
                assert!((0.68..1.38).contains(&factors[i]));
                sum[i] += factors[i];
                squares[i] += factors[i] * factors[i];
                products[i] += factors[i] * factors[(i + 1) % 3];
            }
            bodies.push(factors);
        }
        let n = samples as f64;
        let mean = sum.map(|x| x / n);
        let std: [f64; 3] = std::array::from_fn(|i| (squares[i] / n - mean[i].powi(2)).sqrt());
        let correlation: [f64; 3] = std::array::from_fn(|i| {
            let j = (i + 1) % 3;
            (products[i] / n - mean[i] * mean[j]) / (std[i] * std[j])
        });
        assert!((0.65..0.70).contains(&(central as f64 / n)));
        for tail in [short, tall] {
            assert!((0.012..0.030).contains(&(tail as f64 / n)));
        }
        // The hem correction peaks at hip height and fades toward the chest.
        for (actual, expected) in mean.into_iter().zip([0.94, 0.897, 0.865]) {
            assert!((actual - expected).abs() < 0.01, "section means {mean:?}");
        }
        assert!(std.iter().all(|x| (0.035..0.10).contains(x)));
        assert!(correlation.iter().all(|x| (0.55..0.995).contains(x)));
        let beyond_two: [f64; 3] = std::array::from_fn(|i| {
            bodies.iter().filter(|b| (b[i] - mean[i]).abs() > 2. * std[i]).count() as f64 / n
        });
        assert!(beyond_two.iter().all(|x| (0.025..0.06).contains(x)));
        println!("Chest/waist/hip fractions outside ±2σ {beyond_two:.3?}");
        println!("{samples} seeds: middle ±1σ {central}, lower/upper >2σ {short}/{tall}, chest/waist/hip correlations {correlation:.3?}");
    }

    #[test]
    fn head_blend_is_bounded_and_independent_of_build() {
        let mut slim = super::super::Instance::person(23, Vec3::ZERO, 0., &Default::default());
        for identity in [[0.; 4], [1.; 4], [0., 1., 0., 0.], slim.identity] {
            slim.identity = identity;
            let weights = slim.head_weights();
            assert!(weights.iter().all(|&w| (0.0..=1.0).contains(&w)));
            assert!((weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
        }
        slim.size_phase = [1.8 * 0.84, 1.8, 0., 0.];
        let mut broad = slim;
        broad.size_phase = [1.8 * 1.15, 1.8, 1., 1.];
        let mut count = 0;
        let mut lower_face = 0;
        for (a, b) in slim.body_mesh().0.iter().zip(broad.body_mesh().0) {
            if a.material == 11 && a.position.x.abs() < 0.012 && a.position.z > 0.065
                && (0.856..0.905).contains(&a.position.y) {
                assert!(a.head_weight > 0.95, "lower face must turn with the skull");
                lower_face += 1;
            }
            if a.material == 11 && a.head_weight == 1. {
                assert!((a.position * slim.body_scale()).distance(b.position * broad.body_scale()) < 1e-5);
                count += 1;
            }
        }
        assert!(count > 1000 && lower_face > 100);
    }

    #[test]
    fn garment_edges_are_local_and_survive_packing() {
        let mesh = Mesh::anatomical();
        let waist = |tag| mesh.vertices.iter()
            .filter(|v| v.material == tag && (v.pos[1] - 0.519).abs() < 0.004)
            .map(|v| v.pos.map(f32::to_bits))
            .collect::<std::collections::HashSet<_>>();
        let shared = waist(PULLOVER).intersection(&waist(PULLOVER_PANTS)).count();
        assert!(shared >= 100, "only {shared} matching waistband positions");
        for mask in [1, 2, 4] {
            let top = mesh.vertices.iter().filter(|v| v.material == 12 + (mask << 5));
            let mut rim = 0;
            let mut panel = 0;
            for v in top {
                assert!(Vec3::from(v.pos).is_finite());
                assert!(Vec3::from(v.normal).is_normalized());
                let vertex = v.packed();
                let [room, drop] = super::super::Garment::weights(mask == 1, v.pos[1],
                    v.bones[0] as f32 / 255., v.bones[1] as f32 / 255.);
                assert!((vertex.position[3] as f32 / 32767. - room).abs() < 0.00002);
                assert!((vertex.normal[3] as f32 / 127. - drop).abs() < 0.004);
                let packed = vertex.center;
                assert_eq!(packed[2], -32767);
                assert!((packed[3] as f32 / 32767. - v.edge).abs() < 0.00002);
                rim += usize::from(v.edge == 0.);
                panel += usize::from(v.edge == 1.);
            }
            assert!(rim > 20 && panel > rim, "mask {mask}: {rim} rim, {panel} panel");
        }
    }

    #[test]
    fn outfits_share_a_body_and_fit_the_crowd_budget() {
        let mesh = Mesh::anatomical();
        assert_eq!(std::mem::size_of::<super::super::Instance>(), 64);
        assert_eq!(std::mem::size_of::<PackedVertex>(), 44);
        assert!(mesh.vertices.len() <= 65536);
        let mut tops = [0; 3];
        for tri in mesh.indices.chunks_exact(3) {
            let tag = mesh.vertices[tri[0] as usize].material;
            assert!(
                tri.iter()
                    .all(|&i| mesh.vertices[i as usize].material == tag)
            );
            if tag & 31 == 12 {
                let mask = tag >> 5;
                assert!(matches!(mask, 1 | 2 | 4));
                tops[mask.trailing_zeros() as usize] += 1;
            }
        }
        assert!(tops.iter().all(|&n| n > 100));
        assert!(mesh.vertices.iter().any(|v| v.material == 14 + (6 << 5)));
        assert!(mesh.vertices.iter().any(|v| v.material == 3));
    }

    #[test]
    fn cooked_body_retains_eyes_and_follows_the_limbs() {
        let mesh = Mesh::anatomical();
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len())
        );
        let eyes: Vec<_> = mesh.vertices.iter().filter(|v| v.material == 6).collect();
        for side in [-1., 1.] {
            assert!(eyes.iter().any(|v| v.pos[0] * side > 0.012));
            let sleeve: Vec<_> = mesh
                .vertices
                .iter()
                .filter(|v| (v.material & 31) == 12 && v.pos[0] * side > 0.24 && v.pos[1] > 0.55)
                .collect();
            assert!(!sleeve.is_empty());
            assert!(sleeve.iter().all(|v| v.bones[0] > 216 && v.bones[1] > 216));
        }
        assert!(
            mesh.vertices
                .iter()
                .any(|v| (v.material & 31) == 14 && v.pos[1] < 0.2 && v.bones[3] > 240)
        );
        for material in [13, 20, 21, 22] {
            assert!(mesh.vertices.iter().any(|v| v.material == material));
        }
    }
}
