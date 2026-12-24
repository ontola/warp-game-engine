//! Riding kit over the ordinary fitted clothes: gloves, sleeves and knee pads
//! in their own colours. The garments stay the shared mesh; triangles that
//! cross a seam are cut along it, so the edge is clean up close.
use super::*;

const GLOVES: u32 = 60;
const SLEEVES: u32 = 61;
const PADS: u32 = 62;

/// Colours of the kit, sRGB. The jersey's body keeps the shirt colour, so a
/// `dye` pool still shows who is who.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Riding {
    pub gloves: [f32; 3],
    pub sleeves: [f32; 3],
    pub trousers: [f32; 3],
    pub pads: [f32; 3],
    pub shoes: [f32; 3],
}

/// Which piece may begin on this material, and how far inside it a vertex is.
fn piece(material: u32) -> Option<(u32, fn(&BodyVertex) -> f32)> {
    match material {
        // From just above the wrist to the fingertips.
        4 => Some((GLOVES, |v| {
            let p = Vec3::new(v.position.x.abs(), v.position.y, v.position.z);
            let [wrist, tip] = [ARM_POINTS[2], ARM_POINTS[3]].map(Vec3::from);
            (p - wrist).dot((tip - wrist).normalize()) + 0.012
        })),
        // From the elbow down, so the shoulders still show the shirt colour.
        12 => Some((SLEEVES, |v| v.limb_weights[1] - 0.5)),
        14 => Some((PADS, |v| {
            let p = Vec3::new(v.position.x.abs(), v.position.y, v.position.z);
            let knee = Vec3::from(LEG_POINTS[1]) + Vec3::new(0., -0.005, 0.045);
            1. - ((p - knee) / Vec3::new(0.045, 0.052, 0.042)).length()
        })),
        _ => None,
    }
}

fn between(a: &BodyVertex, b: &BodyVertex, t: f32) -> BodyVertex {
    BodyVertex {
        position: a.position.lerp(b.position, t),
        normal: a.normal.lerp(b.normal, t).normalize_or(a.normal),
        uv: std::array::from_fn(|i| a.uv[i] + (b.uv[i] - a.uv[i]) * t),
        limb_weights: std::array::from_fn(|i| a.limb_weights[i] + (b.limb_weights[i] - a.limb_weights[i]) * t),
        lid_closure: a.lid_closure.lerp(b.lid_closure, t),
        expression: std::array::from_fn(|i| a.expression[i] + (b.expression[i] - a.expression[i]) * t),
        head_weight: a.head_weight + (b.head_weight - a.head_weight) * t,
        material: a.material,
    }
}

/// The triangles with the kit's seams cut into them, and the material each
/// has now. New vertices go at the end of `body`.
pub(super) fn cut(body: &mut Vec<BodyVertex>, indices: &[u32]) -> (Vec<u32>, Vec<Option<u32>>) {
    let mut out = Vec::with_capacity(indices.len());
    let mut tags = Vec::with_capacity(indices.len() / 3);
    for tri in indices.chunks_exact(3) {
        let Some((tag, inside)) = piece(body[tri[0] as usize].material) else {
            out.extend(tri);
            tags.push(None);
            continue;
        };
        let f = [0, 1, 2].map(|i| inside(&body[tri[i] as usize]));
        let above = f.iter().filter(|f| **f > 0.).count();
        if above == 0 || above == 3 {
            out.extend(tri);
            tags.push((above == 3).then_some(tag));
            continue;
        }
        // Turn the lone corner to the front, then split off its tip.
        let lone = (0..3).find(|&i| (f[i] > 0.) == (above == 1)).unwrap_or(0);
        let [a, b, c] = [0, 1, 2].map(|k| tri[(lone + k) % 3]);
        let [fa, fb, fc] = [0, 1, 2].map(|k| f[(lone + k) % 3]);
        let first = body.len() as u32;
        for (end, fe) in [(b, fb), (c, fc)] {
            let v = between(&body[a as usize], &body[end as usize], (fa / (fa - fe)).clamp(0., 1.));
            body.push(v);
        }
        let (ab, ac) = (first, first + 1);
        out.extend([a, ab, ac, ab, b, c, ab, c, ac]);
        let [tip, rest] = [above == 1, above == 2].map(|on| on.then_some(tag));
        tags.extend([tip, rest, rest]);
    }
    (out, tags)
}

/// True for the pieces a change of clothes must leave alone.
pub(super) fn worn(names: impl Iterator<Item = u32>) -> bool {
    names.into_iter().any(|t| (GLOVES..=PADS).contains(&t))
}

pub(super) fn finish(surface: &mut Surface, tag: u32, kit: &Riding) {
    let (color, roughness) = match tag {
        GLOVES => (kit.gloves, 0.78),
        SLEEVES => (kit.sleeves, 0.86),
        PADS => (kit.pads, 0.6),
        14 => (kit.trousers, 0.88),
        3 => (kit.shoes, 0.7),
        17 => ([0.62, 0.5, 0.36], 0.8),
        _ => return,
    };
    surface.material.albedo = Vec3::from(color).extend(1.).into();
    surface.material.roughness = roughness;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(x: f32, y: f32, on_arm: f32, material: u32) -> BodyVertex {
        BodyVertex {
            position: Vec3::new(x, y, 0.), normal: Vec3::Z, uv: [x, y], limb_weights: [1., on_arm, 0., 0.],
            lid_closure: Vec3::ZERO, expression: [0.; 2], head_weight: 0., material,
        }
    }

    #[test]
    fn a_seam_cuts_the_triangle_and_keeps_its_area() {
        for weights in [[0., 1., 0.], [1., 0., 1.], [0., 0., 1.]] {
            let mut body = vec![vertex(0., 0., weights[0], 12), vertex(1., 0., weights[1], 12), vertex(0., 1., weights[2], 12)];
            let (triangles, tags) = cut(&mut body, &[0, 1, 2]);
            assert_eq!((triangles.len(), tags.len()), (9, 3));
            let area = |t: &[u32]| {
                let [a, b, c] = [0, 1, 2].map(|i| body[t[i] as usize].position);
                (b - a).cross(c - a).z / 2.
            };
            // All wound the way the whole was, and together as large.
            assert!(triangles.chunks_exact(3).all(|t| area(t) > 0.));
            assert!((triangles.chunks_exact(3).map(area).sum::<f32>() - 0.5).abs() < 1e-5);
            for (t, tag) in triangles.chunks_exact(3).zip(tags) {
                let middle = t.iter().map(|&i| body[i as usize].limb_weights[1]).sum::<f32>() / 3.;
                assert_eq!(tag, (middle > 0.5).then_some(SLEEVES));
            }
        }
    }

    #[test]
    fn other_materials_stay_whole() {
        let mut body = vec![vertex(0., 0., 0., 11), vertex(1., 0., 1., 11), vertex(0., 1., 0., 11)];
        assert_eq!(cut(&mut body, &[0, 1, 2]), (vec![0, 1, 2], vec![None]));
    }
}
