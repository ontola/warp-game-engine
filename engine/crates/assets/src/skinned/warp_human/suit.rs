//! Tailoring on the smooth long-sleeve block in normalized hm08 space. Sew the
//! panels onto the actual garment before fitting it to the same skeleton.
use super::*;
use image::{Rgba, RgbaImage};
use render::humans::{Garment, Top};
use std::sync::Arc;

pub(super) const LAPEL: u32 = 30;
const SHIRT: u32 = 31;
const COLLAR: u32 = 32;
const SILK: u32 = 33;
const BRASS: u32 = 34;
const WELT: u32 = 35;

// Two threads over, two under, offset one thread per row. The same
// neutral tile takes every dye. Fine relief and fibre variation average
// out in the ordinary material mip chain as a player walks away.
fn twill() -> &'static (Arc<RgbaImage>, RgbaImage) {
    static MAPS: OnceLock<(Arc<RgbaImage>, RgbaImage)> = OnceLock::new();
    MAPS.get_or_init(|| {
        const SIDE: u32 = 64;
        let yarn = |i| (warp_skin::hash(i) >> 24) as f32 / 127.5 - 1.;
        let height = |x: u32, y: u32| {
            let x = x % SIDE;
            let y = y % SIDE;
            let warp = ((x / 2 + y / 2) % 4) < 2;
            let ridge = [0.6, 1., 0.6, 0., -0.6, -1., -0.6, 0.][((x + y) % 8) as usize];
            let fibre = if warp { yarn(x) } else { yarn(SIDE + y) };
            ridge + 0.48 * fibre + 0.36 * yarn(2 * SIDE + x + SIDE * y)
        };
        let albedo = RgbaImage::from_fn(SIDE, SIDE, |x, y| {
            let l = (231. + 19. * height(x, y)) as u8;
            Rgba([l, l, l, 255])
        });
        let normal = RgbaImage::from_fn(SIDE, SIDE, |x, y| {
            let dx = height(x + 1, y) - height(x + SIDE - 1, y);
            let dy = height(x, y + 1) - height(x, y + SIDE - 1);
            let n = Vec3::new(-dx * 0.075, dy * 0.075, 1.).normalize();
            let [r, g, b] = n.to_array().map(|v| ((v + 1.) * 127.5).round() as u8);
            Rgba([r, g, b, 255])
        });
        (Arc::new(albedo), normal)
    })
}

fn woven(tag: u32) -> bool {
    matches!(tag, 12 | 14 | LAPEL | SHIRT | COLLAR | SILK | WELT)
}

pub(super) fn cloth_uv(v: &BodyVertex) -> [f32; 2] {
    if matches!(v.material, 12 | 14) {
        // The tailored pullover unwrap uses ~0.8 UV units per stature.
        return v.uv.map(|x| x * 32.);
    }
    if !woven(v.material) {
        return v.uv;
    }
    // The front panels taper to a point. Use bind-space lengths rather
    // than stretching one repeat across each panel's changing width.
    let p = v.position;
    let scale = match v.material {
        COLLAR | SHIRT => 39.,
        SILK => 30.,
        _ => 26.,
    };
    [p.x * scale, (0.8 - p.y + p.z * 0.35) * scale]
}

pub(super) fn dress(person: &Instance) -> Instance {
    person.with_garment(Garment {
        // The casual jacket has thick quilting and an unfastened zip.
        // Use the closed, smooth sleeve and torso pattern below the lapels.
        top: Top::Pullover,
        ..person.garment()
    })
}

impl Tailoring {
    /// The three clothing channels shared by fitted and distant bodies.
    pub fn clothing_colors(&self, person: &Instance) -> [[f32; 3]; 3] {
        match self.suit {
            Some(cloth) => [cloth, cloth.map(|c| c * 0.94), [0.115, 0.095, 0.085]],
            None => [
                person.shirt_color(),
                person.trouser_color(),
                person.shoe_color(),
            ],
        }
    }
}

pub(super) fn finish(surface: &mut Surface, tag: u32, style: &Tailoring, person: &Instance) {
    let [cloth, trousers, shoes] = style.clothing_colors(person).map(Vec3::from);
    let shirt = Vec3::from(style.shirt.unwrap_or([0.98, 0.96, 0.91]));
    let (color, roughness) = match tag {
        12 => (cloth, 0.95),
        14 => (trousers, 0.94),
        3 => (shoes, 0.32),
        17 => (Vec3::splat(0.049), 0.78),
        LAPEL => (cloth * 1.10 + Vec3::splat(0.029), 0.90),
        SHIRT => (shirt * 0.88, 0.91),
        COLLAR => (shirt, 0.88),
        SILK => (Vec3::from(style.tie.unwrap_or([0.48, 0.075, 0.115])), 0.78),
        BRASS => (Vec3::new(0.94, 0.72, 0.36), 0.25),
        WELT => (cloth * 0.72, 0.92),
        _ => return,
    };
    let m = &mut surface.material;
    m.albedo = color.min(Vec3::ONE).extend(1.).into();
    m.roughness = roughness;
    if tag == BRASS {
        m.metallic = 0.72;
    }
    if woven(tag) {
        let (albedo, normal) = twill();
        surface.texture = Some(("warp-human-twill".into(), albedo.clone()));
        // Surfaces are registered in tag order. The jacket is always the
        // first user of this layer, so store its normal map only once.
        if tag == 12 {
            surface.normal = Some(normal.clone());
        }
    }
    if (LAPEL..=WELT).contains(&tag) {
        m.two_sided = true;
    }
}

// Keep the limb anchors, skull and shoulder line intact. Round out the
// waist, carrying the two sides of the trouser seam along with the coat.
fn round_waist(p: Vec3, amount: f32) -> Vec3 {
    let waist = (1. - ((p.y - 0.611) / 0.185).powi(2)).max(0.).powi(2);
    let hip = ramp(0.40, 0.54, p.y) * ramp(0.821, 0.69, p.y);
    let front = ramp(-0.078, 0.084, p.z);
    p + Vec3::new(
        p.x * (0.18 * hip + 0.16 * waist),
        0.,
        0.069 * waist * front + 0.012 * hip * (2. * front - 1.),
    ) * amount
}

pub(super) fn build(body: &mut Vec<BodyVertex>, indices: &mut Vec<u32>, style: &Tailoring) {
    if style.suit.is_some() {
        let front = Front::measure(body, indices);
        Panels {
            body,
            indices,
            front,
        }
        .sew();
    }
    if style.belly > 0. {
        // Inverse transpose of the local deformation keeps the highlights
        // travelling round the belly, including the original jacket folds.
        for v in body {
            let p = v.position;
            if !(0.40..0.821).contains(&p.y) || !matches!(v.material, 12 | 14 | LAPEL..=WELT) {
                continue;
            }
            let amount = style.belly.min(1.) * (1. - v.limb_weights[0]);
            let map = |p| round_waist(p, amount);
            let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| {
                let d = axis * 0.0005;
                (map(p + d) - map(p - d)) * 1000.
            });
            let n = v.normal;
            v.normal = (y.cross(z) * n.x + z.cross(x) * n.y + x.cross(y) * n.z).normalize_or(n);
            v.position = map(p);
        }
    }
}

// Measure a curved front panel every 0.006 of stature. Project horizontal
// cross-sections of the actual coat onto that panel so the tie bridges
// the open jacket seam even on unusually broad or slim chests.
struct Front([f32; 54]);

impl Front {
    fn curve(x: f32, y: f32) -> f32 {
        x * x * (3.4 - 1.9 * ramp(0.705, 0.82, y))
    }

    fn measure(body: &[BodyVertex], indices: &[u32]) -> Self {
        let mut depth = [0f32; 54];
        for tri in indices.chunks_exact(3) {
            if body[tri[0] as usize].material != 12 {
                continue;
            }
            for k in 0..3 {
                let a = body[tri[k] as usize].position;
                let b = body[tri[(k + 1) % 3] as usize].position;
                if b.y <= a.y || a.z.max(b.z) < 0.01 {
                    continue;
                }
                let lo = ((a.y - 0.52) / 0.006).ceil() as usize;
                let hi = ((b.y - 0.52) / 0.006).floor() as usize;
                if lo >= depth.len() || b.y < 0.52 {
                    continue;
                }
                for (i, d) in depth.iter_mut().enumerate().take(hi + 1).skip(lo) {
                    let y = 0.52 + i as f32 * 0.006;
                    let p = a.lerp(b, (y - a.y) / (b.y - a.y));
                    if p.x.abs() <= 0.081 {
                        *d = d.max(p.z + Self::curve(p.x, y));
                    }
                }
            }
        }
        Self(depth)
    }

    fn point(&self, x: f32, y: f32, rise: f32) -> Vec3 {
        let t = ((y - 0.52) / 0.006).clamp(0., 53.);
        let i = (t as usize).min(52);
        let z = self.0[i] + (self.0[i + 1] - self.0[i]) * (t - i as f32);
        Vec3::new(x, y, z - Self::curve(x, y) + rise)
    }
}

struct Panels<'a> {
    body: &'a mut Vec<BodyVertex>,
    indices: &'a mut Vec<u32>,
    front: Front,
}

impl Panels<'_> {
    // Rows ascend from hem to neck. Coordinates are thousandths of stature.
    // Subdivide long edges to follow both the cloth and spine during a bend.
    fn panel(&mut self, tag: u32, side: f32, rise: f32, fold: f32, rows: &[[f32; 3]]) {
        let start = self.body.len() as u32;
        const COLS: u32 = 5;
        for (pair, ab) in rows.windows(2).enumerate() {
            let [a, b] = [Vec3::from(ab[0]), Vec3::from(ab[1])];
            let steps = ((b.x - a.x) / 6.).ceil() as u32;
            for i in u32::from(pair != 0)..=steps {
                let [y, left, right] = a.lerp(b, i as f32 / steps as f32).to_array();
                for j in 0..COLS {
                    let t = j as f32 / (COLS - 1) as f32;
                    let x = side * (left + (right - left) * t);
                    let offset = rise + fold * (4. * t * (1. - t));
                    let position = self.front.point(x * 0.001, y * 0.001, offset * 0.001);
                    let n = self.body.len() as u32;
                    self.body.push(BodyVertex {
                        position,
                        normal: Vec3::ZERO,
                        material: tag,
                        uv: [t, y * 0.001],
                        limb_weights: [0.; 4],
                        expression: [0.; 2],
                        head_weight: 0.,
                        lid_closure: Vec3::ZERO,
                    });
                    if j == 0 || n < start + COLS {
                        continue;
                    }
                    for [p, q, r] in [[n - COLS - 1, n - COLS, n], [n - COLS - 1, n, n - 1]] {
                        let (q, r) = if side < 0. { (r, q) } else { (q, r) };
                        self.indices.extend([p, q, r]);
                        let [a, b, c] = [p, q, r].map(|k| self.body[k as usize].position);
                        let normal = (b - a).cross(c - a);
                        for k in [p, q, r] {
                            self.body[k as usize].normal += normal;
                        }
                    }
                }
            }
        }
        for v in &mut self.body[start as usize..] {
            v.normal = v.normal.normalize_or(Vec3::Z);
        }
        // Return each free edge into the fabric. The back seam is buried
        // in the coat, so a moving side view never sees detached cards.
        let end = self.body.len() as u32;
        let border: Vec<_> = (start..start + COLS)
            .chain((start + 2 * COLS - 1..end).step_by(COLS as usize))
            .chain((end - COLS..end - 1).rev())
            .chain((start + COLS..end - COLS).step_by(COLS as usize).rev())
            .collect();
        let depth = match tag {
            SILK | BRASS => 0.006,
            WELT => 0.024,
            _ => 0.017,
        };
        let rim = self.body.len() as u32;
        for i in 0..border.len() {
            let at = |i: usize| self.body[border[i % border.len()] as usize];
            let mut v = at(i);
            let edge = at(i + 1).position - at(i + border.len() - 1).position;
            v.normal = (edge.cross(Vec3::Z) * side).normalize_or(Vec3::X);
            self.body.push(v);
            v.position.z -= depth;
            self.body.push(v);
            let a = rim + 2 * i as u32;
            let b = rim + 2 * ((i + 1) % border.len()) as u32;
            self.indices.extend(if side > 0. {
                [a, a + 1, b + 1, a, b + 1, b]
            } else {
                [a, b + 1, a + 1, a, b, b + 1]
            });
        }
    }

    fn sew(&mut self) {
        // Pressed shirt, tapered blade and the raised knot under the collar.
        self.panel(
            SHIRT,
            1.,
            1.7,
            0.6,
            &[
                [661., -4., 4.],
                [729., -26., 26.],
                [794., -39., 39.],
                [825., -28., 28.],
            ],
        );
        self.panel(
            SILK,
            1.,
            3.2,
            1.4,
            &[
                [661., -2., 2.],
                [709., -12., 12.],
                [775., -6., 6.],
                [791., -7., 7.],
            ],
        );
        self.panel(
            SILK,
            1.,
            5.,
            3.,
            &[[787., -6., 6.], [801., -11., 11.], [805., -8., 8.]],
        );
        self.panel(BRASS, 1., 5.5, 0.6, &[[734., -10., 10.], [737., -10., 10.]]);

        for side in [-1., 1.] {
            // Folded notched lapel, gorge and turned-down shirt collar.
            self.panel(
                LAPEL,
                side,
                5.8,
                2.2,
                &[
                    [644., 0., 3.],
                    [690., 7., 30.],
                    [743., 20., 55.],
                    [785., 31., 71.],
                    [791., 33., 72.],
                    [795., 34., 50.],
                    [800., 34., 63.],
                    [824., 26., 44.],
                    [831., 29., 36.],
                ],
            );
            self.panel(
                COLLAR,
                side,
                6.6,
                1.6,
                &[
                    [775., 22., 24.],
                    [794., 9., 31.],
                    [804., 7., 34.],
                    [827., 19., 27.],
                ],
            );
        }

        // Pocket square and facing. A narrow overlapping front closes the
        // lower opening above two brass buttons.
        self.panel(
            COLLAR,
            1.,
            2.2,
            0.8,
            &[[706., 46., 74.], [717., 48., 68.], [725., 59., 61.]],
        );
        self.panel(COLLAR, 1., 3.2, 0.5, &[[706., 61., 78.], [722., 72., 74.]]);
        self.panel(WELT, 1., 4.1, 0.6, &[[701., 43., 81.], [709., 43., 81.]]);
        self.panel(
            WELT,
            1.,
            1.7,
            0.8,
            &[[531., -1., 2.], [561., -6., 6.], [652., -5., 5.]],
        );
        for y in [578., 633.] {
            self.panel(
                BRASS,
                1.,
                3.5,
                1.6,
                &[
                    [y - 5., -2., 2.],
                    [y - 2., -5., 5.],
                    [y + 2., -5., 5.],
                    [y + 5., -2., 2.],
                ],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::humans::{Constraints, Fabric, Fit};

    #[test]
    fn ordinary_dyes_are_unchanged_and_suits_keep_the_personal_fit() {
        for (i, fit) in [Fit::Regular, Fit::Slim, Fit::Loose]
            .into_iter()
            .enumerate()
        {
            let garment = Garment {
                top: Top::TShirt,
                fit,
                fabric: Fabric::Knit,
            };
            let person = Instance::person(i as u64, Vec3::ZERO, 0., &Constraints::default())
                .with_garment(garment);
            let dyes = [
                person.shirt_color(),
                person.trouser_color(),
                person.shoe_color(),
            ];
            let mut style = Tailoring::default();
            assert_eq!(style.clothing_colors(&person), dyes);
            style.moustache = true;
            assert_eq!(style.clothing_colors(&person), dyes);
            style.suit = Some([0.16, 0.23, 0.35]);
            assert_eq!(
                dress(&person).garment(),
                Garment {
                    top: Top::Pullover,
                    ..garment
                }
            );
            assert_eq!(person.garment(), garment);
            assert_eq!(style.clothing_colors(&person)[0], style.suit.unwrap());
        }
    }

    fn rig() -> Character {
        Character::animation_rig_from_bytes(
            include_bytes!("../../../../../assets/humans/rig/player-rig.json"),
            include_bytes!("../../../../../assets/humans/rig/player.anim.bin"),
        )
        .unwrap()
    }

    fn fabric(model: &Character, tag: u32) -> &Surface {
        let name = format!("warp-human-{tag}");
        model
            .surfaces
            .iter()
            .find(|s| s.material.name == name)
            .unwrap()
    }

    #[test]
    fn woven_uniform_shares_a_single_matte_layer_and_keeps_metal_hardware() {
        let rig = rig();
        let mut scene = Scene::default();
        let style = Tailoring {
            suit: Some([0.13, 0.2, 0.35]),
            ..Default::default()
        };
        for seed in [42, 404] {
            let person = Instance::person(seed, Vec3::ZERO, 0., &Constraints::default());
            let fit = rig
                .warp_human_styled(&person, None, None, false, false, Some(&style))
                .unwrap();
            fit.surface_materials(&mut scene);
            let coat = &fabric(&fit, 12).texture.as_ref().unwrap().1;
            assert_eq!(coat.dimensions(), (64, 64));
            assert!(coat.pixels().any(|p| p[0] < 215));
            assert!(coat.pixels().any(|p| p[0] > 245));
            for tag in [12, 14, LAPEL, SHIRT, COLLAR, SILK, WELT] {
                let piece = fabric(&fit, tag);
                assert!(piece.material.roughness >= 0.78);
                assert!(Arc::ptr_eq(coat, &piece.texture.as_ref().unwrap().1));
            }
            assert!(fabric(&fit, BRASS).material.metallic > 0.7);
        }
        let mut layers = scene
            .textures
            .iter()
            .filter(|t| t.name.starts_with("warp-human-twill"));
        let map = layers.next().unwrap().normal.as_ref().unwrap();
        assert!(map.pixels().any(|p| p[0].abs_diff(128) > 8));
        assert!(layers.next().is_none());
    }

    #[test]
    fn two_suits_keep_their_own_dyes_and_move_on_the_same_anatomical_rig() {
        let rig = rig();
        let person = Instance::person(42, Vec3::ZERO, 0., &Constraints::default());
        let styles = [
            Tailoring {
                suit: Some([0.11, 0.12, 0.15]),
                shirt: Some([0.98, 0.93, 0.84]),
                tie: Some([0.56, 0.10, 0.16]),
                belly: 1.,
                shades: Some([0.87, 0.67, 0.25]),
                moustache: true,
                beard: None,
                makeup: false,
                haircut: None,
                helmet: false,
                riding: None,
                anatomy: None,
                look: None,
                features: None,
                caricature: 0,
            },
            Tailoring {
                suit: Some([0.14, 0.21, 0.38]),
                shirt: Some([0.74, 0.88, 0.95]),
                tie: Some([0.08, 0.30, 0.26]),
                ..Default::default()
            },
        ];
        for (i, style) in styles.iter().enumerate() {
            let close = i == 0;
            let fit = rig
                .warp_human_styled(&person, None, None, false, close, Some(style))
                .unwrap();
            let plain = rig
                .warp_human_anatomical(&person, None, None, false, close)
                .unwrap();
            assert_eq!(fit.joints, plain.joints);
            for (tag, dye) in [12, 14, 3].into_iter().zip(style.clothing_colors(&person)) {
                assert_eq!(fabric(&fit, tag).material.albedo[..3], dye);
            }
            assert_eq!(
                fabric(&fit, COLLAR).material.albedo[..3],
                style.shirt.unwrap()
            );
            assert_eq!(fabric(&fit, SILK).material.albedo[..3], style.tie.unwrap());
            assert_eq!(
                fit.surfaces
                    .iter()
                    .any(|s| s.material.name == "warp-human-40"),
                close
            );
            assert!(
                fit.surfaces.iter().all(|s| !matches!(
                    s.material.name.as_str(),
                    "warp-human-15" | "warp-human-16"
                ))
            );
            let mut pose = vec![Mat4::IDENTITY; fit.joint_count];
            let delta = Vec3::new(0.1, 0.04, -0.02);
            for (bone, (name, _)) in fit.joints.iter().enumerate() {
                if matches!(
                    name.as_str(),
                    "Hips" | "Spine" | "Spine1" | "Spine2" | "Neck"
                ) {
                    pose[bone] = Mat4::from_translation(delta);
                }
            }
            for tag in LAPEL..=WELT {
                let piece = fabric(&fit, tag);
                assert!(!piece.indices.is_empty());
                assert!(piece.material.alpha_mode.is_empty());
                for (v, w) in piece.vertices.iter().zip(&piece.influences) {
                    let p = Vec3::from(v.pos);
                    let moved = skinning::skin_position(p, w, &pose);
                    assert!(p.is_finite() && Vec3::from(v.normal).is_normalized());
                    assert!(moved.distance(p + delta) < 1e-5);
                }
            }
        }
    }

    #[test]
    fn waist_fullness_rounds_the_jacket_without_changing_the_limbs_or_head() {
        let person = Instance::person(11, Vec3::ZERO, 0., &Constraints::default());
        let (mut body, mut indices) = dress(&person).fitted_mesh(false);
        let base = body.clone();
        let style = Tailoring {
            belly: 1.,
            suit: Some([0.2; 3]),
            ..Default::default()
        };
        build(&mut body, &mut indices, &style);
        let mut forward = 0f32;
        for (a, b) in base.iter().zip(&body) {
            if a.material == 12 && (0.58..0.65).contains(&a.position.y) {
                forward = forward.max(b.position.z - a.position.z);
            }
            if !matches!(a.material, 12 | 14) || a.limb_weights[0] == 1. {
                assert_eq!(a.position, b.position);
            }
        }
        assert!(forward > 0.065 && forward < 0.082);
        let start = base.len();
        assert!(body[start..].iter().all(|v| v.position.z > 0.01));
    }
}
