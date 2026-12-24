//! Roadside scenery shared by the browser and the native race. All three
//! props are instanced at the same poses as the stage's solid obstacles.
use super::roadside_model::Model;
use glam::{Affine3A, Quat, Vec3};
use render::{
    Scene,
    cluster::Vertex,
    primitives::Primitive,
    scene::Material,
};
use sideways::{
    countryside::Kind,
    stage::{River, Stage},
};
#[path = "farm.rs"]
mod farm;
use farm::{bale, barn, timber};

#[path = "riverbanks.rs"]
mod riverbanks;

/// Extend the lowland material ramp beyond horizontal soil into saturated
/// sediment. The channel query uses the same wet spans as wheel contacts.
/// Only change material coordinates, keeping the native bed and its normals.
pub(super) fn mark_riverbed(stage: &Stage, vertices: &mut [Vertex]) {
    if stage.rivers.is_empty() {
        return;
    }
    for v in vertices {
        if v.uv[1] < 1.74 {
            continue;
        }
        let [x, y, z] = v.pos;
        let level = stage.water_level(x as f64, z as f64) as f32;
        let moisture = ((level + 0.75 - y) / 0.92).clamp(0., 1.);
        v.uv[1] += moisture;
    }
}

#[test]
fn wet_sediment_follows_water_level_without_moving_the_bed() {
    let mut rng = gdcompat::Pcg::new(1);
    rng.next_u32();
    let stage = Stage::generate(&mut rng, 1000. + sideways::stage::RUNOUT);
    let r = stage.rivers.iter().find(|r| r.ford).unwrap();
    let p = r.pts[r.pts.len() / 2];
    let level = stage.water_level(p.x as f64, p.y as f64) as f32;
    assert!(level.is_finite());
    let mut bed = [-0.5, 0., 0.4, 1.0].map(|h| Vertex {
        pos: [p.x, level + h, p.y],
        normal: [0., 1., 0.],
        uv: [4., 2.],
    });
    let source = bed;
    mark_riverbed(&stage, &mut bed);
    assert_eq!(bed[0].uv[1], 3.);
    assert_eq!(bed[3].uv[1], 2.);
    assert!(bed.windows(2).all(|pair| pair[0].uv[1] > pair[1].uv[1]));
    for (a, b) in bed.iter().zip(source) {
        assert_eq!((a.pos, a.normal, a.uv[0]), (b.pos, b.normal, b.uv[0]));
    }
}

fn paint(scene: &mut Scene, tint: [f32; 3], roughness: f32) -> u32 {
    scene.add_material(Material {
        tint,
        layer: -1,
        roughness,
        flags: 0,
        scale: 1.0,
        metal: 0.0,
    })
}

impl Model {
    fn rotated(&mut self, shape: Primitive, size: Vec3, rot: Quat, at: Vec3) {
        let p = self.paint(shape.material);
        let base = p.vertices.len() as u32;
        p.vertices.extend(shape.vertices.into_iter().map(|mut v| {
            v.pos = (rot * (Vec3::from(v.pos) * size) + at).to_array();
            v.normal = (rot * (Vec3::from(v.normal) / size).normalize()).to_array();
            v
        }));
        p.indices
            .extend(shape.indices.into_iter().map(|i| i + base));
    }
}

// The water follows the channel's wet mask and level. The opaque road
// hides it beneath bridges, while the submerged crown shows through a ford.
fn stream(stage: &Stage, river: &River, material: u32) -> Primitive {
    let mut p = Primitive {
        material,
        ..Default::default()
    };
    let last = river.pts.len() - 1;
    // Sample the shoulders more closely than the centre. The renderer
    // interpolates depth across the bed and fades to zero at exposed ends.
    const ACROSS: [f32; 9] = [-1., -0.86, -0.68, -0.4, 0., 0.4, 0.68, 0.86, 1.];
    let columns = ACROSS.len() as u32;
    for (i, q) in river.pts.iter().enumerate() {
        if river.wet[i] == 0 { continue; }
        let d = river.pts[(i + 1).min(last)] - river.pts[i.saturating_sub(1)];
        let side = Vec3::new(-d.y, 0., d.x).normalize_or(Vec3::X);
        let centre = Vec3::new(q.x, river.levels[i], q.y);
        let connected = i > 0 && river.wet[i - 1] != 0;
        let interior = connected && i < last && river.wet[i + 1] != 0;
        for (col, offset) in ACROSS.into_iter().enumerate() {
            let at = centre + side * ((river.half as f32 + 0.5) * offset);
            let mut bed = stage.height(at.x as f64, at.z as f64) as f32;
            if river.ford && i.abs_diff(last / 2) <= 1 {
                let road = stage.locate(gdcompat::math::v3(at.x, at.y, at.z), river.cross as i64);
                bed = bed.max(road.height as f32 - 0.06 * (road.offset.abs() as f32 / stage.widths[river.cross]).min(1.));
            }
            let cover = if interior && offset.abs() < 1. { 1. } else { 0. };
            p.vertices.push(Vertex {
                pos: at.to_array(),
                // Water materials carry the local current in the XZ plane.
                normal: [side.z, 0., -side.x],
                uv: [at.y - bed, cover],
            });
            if col > 0 && connected {
                let k = p.vertices.len() as u32 - 1;
                let a = k - columns - 1;
                p.indices.extend([a, k, k - 1, a, a + 1, k]);
            }
        }
    }
    p
}

pub(super) fn append(
    scene: &mut Scene,
    stage: &Stage,
    ground: &crate::roadside_crowds::Ground<'_>,
    names: &mut Vec<String>,
) {
    for kind in [Kind::Barn, Kind::Hay, Kind::Timber] {
        let mut sites = stage.landmarks.iter().filter(|l| l.kind == kind).peekable();
        if sites.peek().is_none() {
            continue;
        }
        let model = match kind {
            Kind::Barn => barn(scene),
            Kind::Hay => bale(scene),
            Kind::Timber => timber(scene),
        };
        let mesh = scene.add_mesh(&model.mesh());
        names.push(format!("countryside {kind:?}"));
        for site in sites {
            let at = Vec3::new(site.base.x, site.base.y, site.base.z);
            let back = Vec3::new(site.back.x, 0., site.back.z);
            let rot = Quat::from_rotation_arc(Vec3::NEG_Z, back.normalize());
            scene.add_instance(mesh, Affine3A::from_rotation_translation(rot, at));
        }
    }
    if !stage.rivers.is_empty() {
        riverbanks::append(scene, stage, ground, names);
        let water = paint(scene, [0.027, 0.079, 0.074], 0.165);
        scene.set_material_water(water, 0.80);
        for river in &stage.rivers {
            let surface = stream(stage, river, water);
            if surface.indices.is_empty() {
                continue;
            }
            let mesh = scene.add_mesh(&surface.mesh());
            names.push("stream".into());
            scene.add_instance(mesh, Affine3A::IDENTITY);
        }
    }
}
