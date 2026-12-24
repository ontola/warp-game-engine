//! Exposed slabs on the uphill side of the technical cuts. Embedded in
//! steep, undriveable faces and batched into one static mesh per stage.
use crate::roadside_crowds::Ground;
use gdcompat::{Pcg, math::v3};
use glam::{Affine3A, Vec2, Vec3};
use render::{
    Scene,
    cluster::{ClusterMesh, Vertex},
    primitives::Primitive,
    scene::GeometryCategory,
};
use sideways::stage::Stage;

fn point(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

/// Six unequal fracture planes, a broken bevel and an inclined bedding
/// plane. The lower ring is buried in the cut. The native terrain shader
/// reads macro up = 0 for exposed stone, even on the upper facets.
fn slab(mesh: &mut Primitive, center: Vec2, outward: Vec2, radii: Vec2, base: f32, top: f32, rng: &mut Pcg) {
    let rim = [(-1., -0.3), (-0.62, -1.), (0.54, -0.94), (1., -0.16), (0.72, 0.81), (-0.53, 1.)];
    let along = outward.perp();
    let lean = rng.randf_range_f32(-0.3, 0.3);
    let dip = rng.randf_range_f32(-0.35, 0.35);
    let cap = rng.randf_range_f32(0.52, 0.84);
    let lift = (top - base).min(radii.x * 2.0);
    let shift = along * (lean * radii.x) + outward * (0.56 * radii.y);
    let ring = rim.map(|(x, z)| {
        let delta = (along * (radii.x * x) + outward * (radii.y * z)) * rng.randf_range_f32(0.86, 1.);
        let high = top + (dip * x + 0.12 * z) * lift;
        [
            point(center + delta, base),
            point(center + shift * 0.7 + delta * 0.93, high - lift * rng.randf_range_f32(0.12, 0.34)),
            point(center + shift + delta * cap, high),
        ]
    });
    let mut face = |a: Vec3, b: Vec3, c: Vec3| {
        let normal = (b - a).cross(c - a).normalize().to_array();
        let first = mesh.vertices.len() as u32;
        mesh.vertices.extend([a, b, c].map(|p| Vertex { pos: p.to_array(), normal, uv: [6., 1.] }));
        mesh.indices.extend([first, first + 1, first + 2]);
    };
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        for layer in 0..2 {
            face(a[layer], b[layer], b[layer + 1]);
            face(a[layer], b[layer + 1], a[layer + 1]);
        }
        face(a[2], b[2], point(center + shift, top + 0.07 * lift));
    }
}

fn build(stage: &Stage, ground: &Ground<'_>, material: u32) -> Primitive {
    let mut mesh = Primitive { material, ..Default::default() };
    let mut rng = Pcg::new(stage.detail_seed as u32 as u64 ^ 0x7d16_10ab);
    let mut next = 0;
    for (i, &ledge) in stage.ledges.iter().enumerate() {
        if i < next || ledge.abs() < 0.45 {
            continue;
        }
        if mesh.indices.len() + 4 * 30 * 3 > 4800 * 3 {
            break;
        }
        next = i + 2 + rng.next_u32() as usize % 4;
        let d = stage.dirs[i];
        let out = Vec2::new(-d.z, d.x).normalize() * ledge.signum();
        let p = stage.points[i];
        let edge = Vec2::new(p.x, p.z) + out * stage.widths[i];
        let Some(toe) = ground.height(edge + out * 3.2) else { continue };
        let Some(crest) = ground.height(edge + out * 10.0) else { continue };
        if crest - toe < 5.0 {
            continue;
        }
        // A broad buttress, a shorter split-off rib, and loose wedges
        // below it. Their offsets and spacing vary along the same bed.
        let rise = rng.randf_range_f32(0.4, 4.2) * ledge.abs();
        for k in 0..4 {
            let across = rng.randf_range_f32(-2.8, 2.8);
            let (at, width, depth, extra) = match k {
                0 => (7.4, rng.randf_range_f32(2.5, 4.6), 2.1, rise),
                1 => (6.0, rng.randf_range_f32(1.0, 2.4), 1.35, rise * 0.52),
                _ => (rng.randf_range_f32(3.6, 4.8), rng.randf_range_f32(0.42, 1.3), 0.49, 0.27),
            };
            let center = edge + out * at + out.perp() * across;
            let Some(low) = ground.height(center - out * depth) else { continue };
            let Some(high) = ground.height(center + out * depth) else { continue };
            if high - low < depth || low < p.y + 0.34 {
                continue;
            }
            // Check the whole footprint against turns on either side of
            // the ridge and existing tree trunks. Leave the shoulder clear.
            if ![-1., 0., 1.].into_iter().all(|side| {
                let q = center + out.perp() * (side * width);
                let front = q - out * depth;
                let near = stage.locate(v3(front.x, 0., front.y), -1);
                near.offset.abs() > stage.width_at(near.along) + 2.85
                    && ground.clear(q)
                    && ground.clear(q + out * depth)
            }) {
                continue;
            }
            // Bury the whole foot below the road datum even if the
            // opposite end of the slab crosses a local dip in the face.
            let top = if k < 2 { high + extra } else { (high + extra).min(low + 1.4) };
            slab(&mut mesh, center, out, Vec2::new(width, depth), p.y - 1.6, top, &mut rng);
        }
    }
    mesh
}

pub(super) fn append(
    scene: &mut Scene,
    stage: &Stage,
    ground: &Ground<'_>,
    material: u32,
    names: &mut Vec<String>,
) {
    let mesh = build(stage, ground, material);
    if mesh.indices.is_empty() {
        return;
    }
    let id = scene.add_mesh(&ClusterMesh::build(&[mesh.part()]));
    scene.add_classified_instance(id, Affine3A::IDENTITY, GeometryCategory::Terrain);
    names.push("fractured rock outcrops".into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use sideways::{
        builder,
        stage::{CHUNK, RUNOUT},
    };

    #[test]
    fn cut_rocks_break_the_skyline_and_stay_clear_of_the_shoulder() {
        let stage = Stage::generate(&mut Pcg::new(1), 1000. + RUNOUT);
        let cells = builder::chunk_cells(&stage);
        let chunks: Vec<_> = cells
            .into_iter()
            .filter(|&(x, z)| {
                stage.points.iter().zip(&stage.ledges).any(|(p, ledge)| {
                    ledge.abs() > 0.4
                        && (p.x - (x as f32 + 0.5) * CHUNK as f32).abs() < 53.
                        && (p.z - (z as f32 + 0.5) * CHUNK as f32).abs() < 53.
                })
            })
            .map(|cell| builder::terrain_chunk(&stage, cell))
            .collect();
        let ground = Ground::new(&chunks, &[], &[]);
        let mesh = build(&stage, &ground, 0);
        assert!(mesh.indices.len() <= 4800 * 3);
        let mut exposed = 0.0f32;
        for slab in mesh.vertices.chunks_exact(30 * 3) {
            let mut buried = false;
            for v in slab {
                let [x, y, z] = v.pos;
                let near = stage.locate(v3(x, y, z), -1);
                assert!(near.offset.abs() > stage.width_at(near.along) + 2.);
                assert!(Vec3::from(v.normal).is_normalized());
                let soil = ground.height(Vec2::new(x, z)).unwrap();
                buried |= y < soil;
                exposed = exposed.max(y - soil);
            }
            assert!(buried);
        }
        assert!(exposed > 2.0);
    }
}
