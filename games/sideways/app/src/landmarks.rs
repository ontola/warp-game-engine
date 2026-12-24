//! Roadside scenery shared by the browser and the native race. All three
//! props are instanced at the same poses as the stage's solid obstacles.
use super::roadside_model::Model;
use glam::{Affine3A, Quat, Vec3};
use render::{
    Scene,
    cluster::Vertex,
    primitives::{self, Primitive},
    scene::Material,
};
use sideways::{
    countryside::Kind,
    stage::{River, Stage},
};
use std::f32::consts::FRAC_PI_2;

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

    fn roll(&mut self, mat: u32, radius: f32, length: f32, rot: Quat, at: Vec3) {
        self.rotated(
            primitives::cylinder(mat, radius, radius, 16),
            Vec3::new(1., length, 1.),
            rot,
            at,
        );
    }
}

// Falun-red siding, white corner boards and a dark standing-seam roof.
// The foundation goes below the lowest permitted corner on sloping sites.
fn barn(scene: &mut Scene) -> Model {
    let siding = paint(scene, [0.37, 0.041, 0.021], 0.85);
    let red = paint(scene, [0.205, 0.020, 0.014], 0.86);
    let trim = paint(scene, [0.88, 0.83, 0.68], 0.73);
    let slate = paint(scene, [0.052, 0.064, 0.072], 0.47);
    let glass = paint(scene, [0.021, 0.046, 0.068], 0.18);
    let stone = paint(scene, [0.19, 0.17, 0.14], 0.95);
    let mut m = Model::default();
    let size = Kind::Barn.size();
    m.block(stone, [0., -0.58, 0.], [size.x + 0.08, 1.58, size.z + 0.08]);
    m.block(siding, [0., 2.2, 0.], [size.x, 4.0, size.z]);
    for i in -12..=12 {
        m.block(red, [i as f32 * 0.35, 2.2, 3.01], [0.043, 4.0, 0.04]);
    }
    // Both gables. The long wall with sliding doors looks onto the road.
    for sign in [-1.0, 1.0] {
        let gable = m.paint(siding);
        let start = gable.vertices.len() as u32;
        for (z, y) in [(-3. * sign, 4.2), (0., 6.15), (3. * sign, 4.2)] {
            gable.vertices.push(Vertex {
                pos: [sign * 4.5, y, z],
                normal: [sign, 0., 0.],
                uv: [0.; 2],
            });
        }
        gable.indices.extend([start, start + 1, start + 2]);
        m.block(trim, [4.51 * sign, 4.15, 0.], [0.12, 0.15, 6.12]);
        m.block(trim, [4.52 * sign, 4.94, 0.], [0.12, 0.9, 0.94]);
        m.block(glass, [4.59 * sign, 4.94, 0.], [0.04, 0.69, 0.70]);
        m.block(trim, [4.62 * sign, 4.94, 0.], [0.06, 0.73, 0.06]);
        for i in -7..=7 {
            m.block(red, [4.51 * sign, 2.2, i as f32 * 0.36], [0.04, 4.0, 0.043]);
        }
        for z in [-1.4, 1.4] {
            m.block(trim, [4.55 * sign, 2.42, z], [0.10, 1.40, 1.16]);
            m.block(glass, [4.61 * sign, 2.42, z], [0.045, 1.18, 0.96]);
            m.block(trim, [4.64 * sign, 2.42, z], [0.055, 1.20, 0.055]);
            m.block(trim, [4.64 * sign, 2.42, z], [0.055, 0.055, 1.0]);
        }
        for z in [-2.96, 2.96] {
            m.block(trim, [sign * 4.45, 2.2, z], [0.18, 4.08, 0.19]);
        }
        let pitch = Quat::from_rotation_x(sign * 0.65f32.atan());
        let roof = Vec3::new(0., 5.11, sign * 1.63);
        m.rotated(
            primitives::cube(slate),
            Vec3::new(9.82, 0.17, 4.03),
            pitch,
            roof,
        );
        for x in [-4.89, 4.89] {
            m.rotated(
                primitives::cube(trim),
                Vec3::new(0.14, 0.24, 4.08),
                pitch,
                roof + Vec3::X * x,
            );
        }
        m.block(trim, [0., 4.0, sign * 3.3], [9.84, 0.16, 0.13]);
        // White frames, window mullions and diagonal door bracing.
        let x = sign * 3.08;
        m.block(trim, [x, 2.33, 3.06], [1.38, 1.55, 0.12]);
        m.block(glass, [x, 2.33, 3.13], [1.14, 1.30, 0.05]);
        m.block(trim, [x, 2.33, 3.17], [0.055, 1.36, 0.05]);
        m.block(trim, [x, 2.33, 3.17], [1.19, 0.055, 0.05]);
        m.block(red, [sign * 0.85, 1.83, 3.06], [1.66, 3.26, 0.09]);
        m.rotated(
            primitives::cube(trim),
            Vec3::new(0.12, 3.52, 0.06),
            Quat::from_rotation_z(-sign * 0.47),
            Vec3::new(sign * 0.85, 1.83, 3.14),
        );
        m.block(trim, [sign * 1.68, 1.87, 3.16], [0.15, 3.35, 0.13]);
    }
    m.block(trim, [0., 1.83, 3.17], [0.1, 3.3, 0.1]);
    m.block(trim, [0., 3.55, 3.17], [3.58, 0.2, 0.16]);
    m.block(slate, [0., 6.17, 0.], [9.95, 0.14, 0.31]);
    m
}

fn bale(scene: &mut Scene) -> Model {
    let straw = paint(scene, [0.63, 0.39, 0.105], 0.97);
    let twine = paint(scene, [0.32, 0.18, 0.062], 1.0);
    let cut = paint(scene, [0.78, 0.55, 0.21], 0.97);
    let mut m = Model::default();
    let size = Kind::Hay.size();
    let rot = Quat::from_rotation_x(FRAC_PI_2);
    let at = Vec3::Y * 0.72;
    m.roll(straw, size.x * 0.5, size.z, rot, at);
    for z in [-0.56, 0.56] {
        m.roll(twine, 0.806, 0.043, rot, at + Vec3::Z * z);
    }
    for (r, depth, colour) in [
        (0.75, 1.81, cut),
        (0.54, 1.82, straw),
        (0.34, 1.83, cut),
        (0.12, 1.84, straw),
    ] {
        m.roll(colour, r, depth, rot, at);
    }
    m
}

fn timber(scene: &mut Scene) -> Model {
    let bark = scene.add_material(Material {
        tint: [0.18, 0.094, 0.043],
        layer: render::scene::BARK_LAYER,
        roughness: 0.9,
        flags: 0,
        scale: 0.18,
        metal: 0.0,
    });
    let cut = paint(scene, [0.72, 0.46, 0.21], 0.93);
    let mut m = Model::default();
    let rot = Quat::from_rotation_z(FRAC_PI_2);
    for level in 0..4 {
        for row in 0..5 - level {
            let at = Vec3::new(
                0.,
                0.14 + level as f32 * 0.39,
                (2.0 - row as f32 - 0.5 * level as f32) * 0.46,
            );
            let len = Kind::Timber.size().x - ((level + row * 3) % 5) as f32 * 0.081;
            m.roll(bark, 0.228, len, rot, at);
            m.roll(cut, 0.195, len + 0.018, rot, at);
        }
    }
    m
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
