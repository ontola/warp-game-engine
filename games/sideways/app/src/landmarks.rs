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
    stage::{RIVER_STEP, River, Stage},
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

// Downstream is increasing station number. Use the local head loss on
// connected spans only. Flow continues through the level crossing shelf.
fn section(r: &River, i: usize) -> (Vec3, Vec3, f32) {
    let up = if i > 0 && r.wet[i - 1] != 0 { i - 1 } else { i };
    let down = if r.wet.get(i + 1) == Some(&1) { i + 1 } else { i };
    let d = r.pts[down] - r.pts[up];
    let side = Vec3::new(-d.y, 0., d.x).normalize_or(Vec3::X);
    let run = (down - up) as f32 * RIVER_STEP as f32;
    let grade = (r.levels[up] - r.levels[down]).max(0.) / run.max(0.01);
    let speed = (1.35 + 10.5 * grade.sqrt()).min(5.);
    (Vec3::new(r.pts[i].x, r.levels[i], r.pts[i].y), side, speed)
}

// Keep the full width of every row so the moving surface has no T-junctions.
// Only the crossing needs fine displacement for tyres and boulders.
const STREAM_CELLS: usize = 20;

fn stream(
    stage: &Stage,
    river: &River,
    ground: &crate::roadside_crowds::Ground<'_>,
    material: u32,
) -> Primitive {
    let mut p = Primitive {
        material,
        ..Default::default()
    };
    let last = river.pts.len() - 1;
    let mid = last / 2;
    for i in 0..last {
        if river.wet[i] == 0 || river.wet[i + 1] == 0 { continue; }
        let first = i == 0 || river.wet[i - 1] == 0;
        let end = i + 1 == last || river.wet[i + 2] == 0;
        let (a, sa, va) = section(river, i);
        let (b, sb, vb) = section(river, i + 1);
        let steps = match i.abs_diff(mid).min((i + 1).abs_diff(mid)) {
            0..=5 => 10, // 40 cm out to 24 m either side of the road
            6..=9 => 4,
            _ => 1,
        };
        for row in usize::from(!first)..=steps {
            let t = row as f32 / steps as f32;
            let centre = a.lerp(b, t);
            let side = sa.lerp(sb, t).normalize_or(sa);
            let speed = va + (vb - va) * t;
            let along = (if first { t } else { 1. }).min(if end { 1. - t } else { 1. });
            for col in 0..=STREAM_CELLS {
                let offset = col as f32 * 2. / STREAM_CELLS as f32 - 1.;
                let at = centre + side * ((river.half as f32 + 0.5) * offset);
                let mut bed = ground.height(glam::Vec2::new(at.x, at.z))
                    .unwrap_or_else(|| stage.height(at.x as f64, at.z as f64) as f32);
                // Bridges occlude the water. Submerged roads carry their
                // crown out to the 80 cm shoulder above the terrain bed.
                if river.ford && i.abs_diff(mid) <= 3 {
                    let road = stage.locate(gdcompat::math::v3(at.x, at.y, at.z), river.cross as i64);
                    let width = stage.width_at(road.along) as f32;
                    let off = road.offset.abs() as f32;
                    let crown = road.height as f32 - 0.06 * (off / width).min(1.);
                    bed += (crown - bed).max(0.) * ((width + 0.8 - off) / 0.8).clamp(0., 1.);
                }
                let cover = along * ((1. - offset.abs()) / 0.14).min(1.);
                let flow = speed * (1. - 0.68 * offset * offset);
                p.vertices.push(Vertex {
                    pos: at.to_array(),
                    normal: [side.z * flow, -1., -side.x * flow],
                    uv: [at.y - bed, cover],
                });
                if col > 0 && row > 0 {
                    let k = p.vertices.len() as u32 - 1;
                    let prev = k - STREAM_CELLS as u32 - 2;
                    p.indices.extend([prev, k, k - 1, prev, prev + 1, k]);
                }
            }
        }
    }
    p
}

#[test]
fn current_follows_grade_and_the_ribbon_stops_at_dry_spans() {
    let mut rng = gdcompat::Pcg::new(1);
    rng.next_u32();
    let stage = Stage::generate(&mut rng, 1000. + sideways::stage::RUNOUT);
    let mut r = stage.rivers.iter().find(|r| r.ford).unwrap().clone();
    let mid = r.pts.len() / 2;
    let ground = crate::roadside_crowds::Ground::new(&[], &[], &[]);
    let columns = STREAM_CELLS + 1;
    r.wet.fill(1);
    let all = stream(&stage, &r, &ground, 0);
    assert!(all.indices.len() / 3 <= 12_000);
    let centre = |row: &[Vertex]| Vec3::from(row[STREAM_CELLS / 2].pos);
    let rows: Vec<_> = all.vertices.chunks_exact(columns).collect();
    let row = rows.len() / 2;
    let step = centre(rows[row + 1]) - centre(rows[row]);
    assert!((step.length() - 0.4).abs() < 0.001);
    let v = rows[row][STREAM_CELLS / 2];
    let flow = Vec3::from(v.normal).with_y(0.);
    assert_eq!(v.normal[1], -1.);
    assert!(flow.dot(step.normalize()) > 1.);
    assert!(flow.length() > Vec3::from(rows[row][2].normal).with_y(0.).length());
    assert!(v.uv[0] > 0. && v.uv[1] == 1.);
    assert!(rows.iter().all(|row| row[0].uv[1] == 0. && row[STREAM_CELLS].uv[1] == 0.));
    r.levels[mid - 1] += 0.48;
    r.levels[mid + 1] -= 0.48;
    let speed = section(&r, mid).2;
    assert!(speed > flow.length() && speed <= 5.);

    r.wet.fill(0);
    r.wet[mid - 3..=mid + 3].fill(1);
    r.wet[mid] = 0;
    let split = stream(&stage, &r, &ground, 0);
    let seam = 21 * columns;
    assert_eq!(split.vertices.len(), seam * 2);
    assert!(split.vertices[seam - columns..seam + columns].iter().all(|v| v.uv[1] == 0.));
    assert!(split.indices.chunks_exact(3).all(|tri| {
        tri.iter().all(|&i| i < seam as u32) || tri.iter().all(|&i| i >= seam as u32)
    }));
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
            let surface = stream(stage, river, ground, water);
            if surface.indices.is_empty() {
                continue;
            }
            let mesh = scene.add_mesh(&surface.mesh());
            names.push("stream".into());
            scene.add_instance(mesh, Affine3A::IDENTITY);
        }
    }
}
