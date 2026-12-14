//! Optional details on the fitted hm08 head, in the same normalized space
//! as the eyes and face. No new pose channels, images or per-frame updates.
use super::*;
use std::f32::consts::TAU;

const RIM: u32 = 40;
const GLASS: u32 = 41;
const TEMPLE: u32 = 42;
const WHISKERS: u32 = 43;
const STRAND: u32 = 44;

pub(super) fn finish(surface: &mut Surface, tag: u32, style: &Tailoring, hair: Vec3) {
    let (tint, roughness, metallic) = match tag {
        RIM => (Vec3::from(style.shades.unwrap_or_default()), 0.26, 0.76),
        GLASS => (Vec3::new(0.055, 0.095, 0.125), 0.13, 0.12),
        TEMPLE => (Vec3::new(0.081, 0.061, 0.052), 0.29, 0.),
        WHISKERS => (hair * 0.74, 0.79, 0.),
        STRAND => (hair * 0.86 + Vec3::splat(0.077), 0.64, 0.),
        _ => return,
    };
    let m = &mut surface.material;
    m.albedo = tint.extend(1.).into();
    m.roughness = roughness;
    m.metallic = metallic;
    m.two_sided = tag == GLASS;
    m.alpha_mode.clear();
}

pub(super) fn build(body: &mut Vec<BodyVertex>, indices: &mut Vec<u32>, style: &Tailoring) {
    let mut mesh = Detail { body, indices };
    if style.shades.is_some() {
        mesh.shades();
    }
    if style.moustache {
        mesh.moustache();
    }
}

struct Detail<'a> {
    body: &'a mut Vec<BodyVertex>,
    indices: &'a mut Vec<u32>,
}

impl Detail<'_> {
    fn point(&mut self, material: u32, position: Vec3, normal: Vec3) -> u32 {
        let id = self.body.len() as u32;
        self.body.push(BodyVertex {
            position,
            normal,
            material,
            uv: [0.; 2],
            limb_weights: [0.; 4],
            expression: [0.; 2],
            lid_closure: Vec3::ZERO,
            head_weight: 1.,
        });
        id
    }

    fn tri(&mut self, a: u32, b: u32, c: u32) {
        let [p, q, r] = [a, b, c].map(|i| self.body[i as usize].position);
        let n = (q - p).cross(r - p);
        let front = n.dot(self.body[a as usize].normal) >= 0.;
        self.indices.extend(if front { [a, b, c] } else { [a, c, b] });
    }

    // Skin a sequence of elliptical rings. The axes also control the
    // normals, so the polished rim reads as round even with six sides.
    fn sweep(&mut self, tag: u32, closed: bool, sides: u32, rings: &[(Vec3, Vec3, Vec3)]) {
        let start = self.body.len() as u32;
        let last = rings.len() - 1;
        for (j, &(center, u, v)) in rings.iter().enumerate() {
            let tangent = rings[(j + 1).min(last)].0 - rings[j.saturating_sub(1)].0;
            for i in 0..sides {
                let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
                let mut n = u * (c / u.length_squared()) + v * (s / v.length_squared());
                if tag == WHISKERS {
                    // Sections run parallel to the upper lip. Turn the
                    // highlights towards the temples as the cheeks recede.
                    n.x = -n.dot(tangent) / tangent.x;
                }
                self.point(tag, center + u * c + v * s, n.normalize());
            }
        }
        let count = rings.len() as u32;
        for i in 0..if closed { count } else { count - 1 } {
            let a = start + i * sides;
            let b = start + ((i + 1) % count) * sides;
            for k in 0..sides {
                let next = (k + 1) % sides;
                self.tri(a + k, a + next, b + k);
                self.tri(a + next, b + next, b + k);
            }
        }
        if !closed {
            for (end, inner) in [(0, 1), (last, last - 1)] {
                let p = rings[end].0;
                let hub = self.point(tag, p, (p - rings[inner].0).normalize());
                let base = start + end as u32 * sides;
                for i in 0..sides {
                    self.tri(hub, base + i, base + (i + 1) % sides);
                }
            }
        }
    }

    fn tube(&mut self, tag: u32, path: &[Vec3], axis: Vec3, radius: f32, closed: bool) {
        let last = path.len() - 1;
        let rings: Vec<_> = path
            .iter()
            .enumerate()
            .map(|(i, &center)| {
                let before = if i == 0 && closed { last } else { i.saturating_sub(1) };
                let after = if i == last && closed { 0 } else { (i + 1).min(last) };
                let tangent = (path[after] - path[before]).normalize();
                let u = tangent.cross(axis).normalize() * radius;
                (center, u, tangent.cross(u))
            })
            .collect();
        self.sweep(tag, closed, 6, &rings);
    }

    fn shades(&mut self) {
        let eyes = eye_midpoint(self.body);
        let mut width = 0.;
        let mut temple = 0.;
        for v in self.body.iter() {
            let p = v.position;
            if v.material == 6 {
                width = f32::max(width, (p.x - eyes.x).abs());
            }
            if v.material == warp_skin::FACE && (p.y - eyes.y).abs() < 0.009 && (0.020..0.040).contains(&p.z) {
                temple = f32::max(temple, p.x.abs());
            }
        }
        let scale = (width / 0.0263).clamp(0.8, 1.2);
        let outer = 0.038 * scale;
        let wrap = 0.0115 * scale;
        // Slide the curved lens pair forward just enough to clear the
        // actual bridge, lids and cheekbones, including age adjustments.
        let curve = |x: f32| wrap * (x / outer).powi(2);
        let mut front = eyes.z + 0.016 * scale;
        for v in self
            .body
            .iter()
            .filter(|v| matches!(v.material, warp_skin::FACE | 6 | 13))
        {
            let p = v.position - eyes;
            if p.x.abs() < outer && (-0.016..0.007).contains(&p.y) && (p.y > -0.006 || p.x.abs() > 0.008 * scale) {
                front = front.max(v.position.z + curve(p.x) + 0.0021);
            }
        }
        let lens = |x: f32, y| Vec3::new(eyes.x + x, eyes.y + y, front - curve(x));
        let normal = |p: Vec3| Vec3::new(2. * wrap * (p.x - eyes.x) / outer.powi(2), 0., 1.).normalize();
        let mut bridge = [Vec3::ZERO; 2];
        for side in [-1., 1.] {
            // Aviator outline: shallow brow, full outer corner, swept nose.
            let edge: [Vec3; 24] = std::array::from_fn(|i| {
                let (s, c) = (TAU * i as f32 / 24.).sin_cos();
                let u = c.signum() * c.abs().powf(0.78);
                let v = s.signum() * s.abs().powf(0.80);
                let x = 0.0214 + 0.0166 * u + 0.0026 * v.min(0.).powi(2);
                lens(side * x * scale, -0.0045 + 0.0105 * v - 0.0015 * u * v.min(0.).abs())
            });
            let center = lens(side * 0.0214 * scale, -0.0045);
            let hub = self.point(GLASS, center, normal(center));
            let rim = edge.map(|p| self.point(GLASS, p, normal(p)));
            for i in 0..rim.len() {
                self.tri(hub, rim[i], rim[(i + 1) % rim.len()]);
            }
            self.tube(RIM, &edge, Vec3::Z, 0.00094, true);
            bridge = [edge[12], edge[9]];

            let hinge = edge[2];
            let x = side * (outer.max(temple) + 0.002);
            let arm = |y, z| Vec3::new(x, eyes.y + y, z);
            let join = arm(0.002, 0.043 * scale);
            self.tube(RIM, &[hinge, arm(0.002, hinge.z - 0.002), join], Vec3::Y, 0.0012, false);
            self.tube(
                TEMPLE,
                &[
                    join,
                    arm(0.004, 0.018 * scale),
                    arm(0.003, 0.005),
                    arm(0., -0.001),
                    arm(-0.006, -0.006),
                ],
                Vec3::Y,
                0.00145,
                false,
            );
        }
        // Paired fine bridges leave a sliver of skin between them.
        for (i, p) in bridge.into_iter().enumerate() {
            let q = lens(0., p.y - eyes.y + if i == 0 { 0.003 } else { 0.0007 });
            let opposite = Vec3::new(2. * eyes.x - p.x, p.y, p.z);
            self.tube(RIM, &[p, q, opposite], Vec3::Z, 0.00085, false);
        }
    }

    fn moustache(&mut self) {
        // Follow the fitted corners of the mouth. The mask is strongest
        // there and travels with the head morphs, unlike a fixed lip line.
        let mut lip = Vec3::ZERO;
        let mut weight = 0.;
        for v in self
            .body
            .iter()
            .filter(|v| v.material == warp_skin::FACE && v.expression[0] > 0.75)
        {
            lip += v.position.abs() * v.expression[0];
            weight += v.expression[0];
        }
        if weight == 0. {
            return;
        }
        lip /= weight;
        let skin: Vec<_> = self
            .body
            .iter()
            .filter(|v| v.material == warp_skin::FACE)
            .map(|v| v.position)
            .filter(|p| (p.y - lip.y).abs() < 0.017 && p.x.abs() < 0.032 && p.z > 0.034)
            .collect();
        for side in [-1., 1.] {
            let rings: [_; 13] = std::array::from_fn(|i| {
                let t = i as f32 / 12.;
                let x = side * (0.00028 + (lip.x + 0.0058) * t);
                let y = lip.y + 0.0078 - 0.0104 * t * t;
                // Front envelope of nearby skin samples, penalizing distant
                // vertices so the nose cannot lift the tips off the cheeks.
                let z = skin
                    .iter()
                    .map(|p| p.z - 240. * ((x - p.x).powi(2) + (y - p.y).powi(2)))
                    .fold(0., f32::max);
                let r = (0.0039 - 0.0035 * t.powi(4)) * (0.63 + 0.37 * ramp(0., 0.22, t));
                (Vec3::new(x, y, z), Vec3::Y * r, Vec3::Z * (r * 0.94))
            });
            self.sweep(WHISKERS, false, 10, &rings);
            // Narrow swept highlights follow the combed grain on each side.
            for phase in [0.35, 0., -0.35] {
                let streak: Vec<_> = rings[1..11]
                    .iter()
                    .enumerate()
                    .map(|(i, &(p, u, v))| {
                        let a = phase + 0.28 - 0.056 * i as f32;
                        p + u * a + v * (1. - a * a).sqrt()
                    })
                    .collect();
                self.tube(STRAND, &streak, Vec3::Y, 0.00015, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::humans::Constraints;

    fn find(model: &Character, tag: u32) -> Option<&Surface> {
        let name = format!("warp-human-{tag}");
        model.surfaces.iter().find(|s| s.material.name == name)
    }

    #[test]
    fn fitted_options_preserve_the_face_and_follow_its_head_during_speech() {
        let rig = Character::animation_rig_from_bytes(
            include_bytes!("../../../../../assets/humans/rig/player-rig.json"),
            include_bytes!("../../../../../assets/humans/rig/player.anim.bin"),
        )
        .unwrap();
        let gold = [0.83, 0.65, 0.31];
        for (seed, shades, moustache) in [
            (11, Some(gold), true),
            (42, None, true),
            (91, Some([0.24, 0.18, 0.15]), false),
        ] {
            let person = Instance::person(seed, Vec3::ZERO, 0., &Constraints::default());
            let profile = Tailoring {
                shades,
                moustache,
                ..Default::default()
            };
            let fit = |style| rig.warp_human_styled(&person, None, None, false, false, style).unwrap();
            let plain = fit(None);
            let styled = fit(Some(&profile));
            let original = find(&plain, warp_skin::FACE).unwrap();
            let fitted = find(&styled, warp_skin::FACE).unwrap();
            assert_eq!(styled.joint_count, plain.joint_count);
            assert_eq!(fitted.indices, original.indices);
            assert!(
                fitted
                    .vertices
                    .iter()
                    .zip(&original.vertices)
                    .all(|(a, b)| a.pos == b.pos)
            );

            let head = styled.street_face.as_ref().unwrap().head;
            let mut pose = vec![Mat4::IDENTITY; styled.joint_count];
            pose[head] = Mat4::from_rotation_translation(Quat::from_rotation_y(0.65), Vec3::Y * 0.17);
            styled.pose_face_mood(
                &mut pose,
                1.,
                FaceMood {
                    voice: 1.,
                    emphasis: 1.,
                    ..Default::default()
                },
            );
            for tag in [RIM, GLASS, TEMPLE, WHISKERS, STRAND] {
                assert!(find(&plain, tag).is_none());
                let accessory = find(&styled, tag);
                assert_eq!(
                    accessory.is_some(),
                    if tag >= WHISKERS { moustache } else { shades.is_some() }
                );
                let Some(surface) = accessory else { continue };
                assert!(surface.texture.is_none() && !surface.indices.is_empty());
                if tag == RIM {
                    assert_eq!(surface.material.albedo[..3], shades.unwrap());
                }
                for (vertex, influence) in surface.vertices.iter().zip(&surface.influences) {
                    let p = Vec3::from(vertex.pos);
                    assert!(p.is_finite() && Vec3::from(vertex.normal).is_normalized());
                    let actual = skinning::skin_position(p, influence, &pose);
                    assert!((actual - pose[head].transform_point3(p)).length() < 1e-5);
                }
            }
        }
    }
}
