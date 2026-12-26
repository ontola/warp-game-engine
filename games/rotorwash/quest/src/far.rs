//! Far shapes for buildings and parked cars. A house is a thousand triangles of windows,
//! beams and sills, which no simplifier may join; a few hundred metres off it
//! is a block with a roof, so here every building gets that as its last level.
use glam::Vec3;
use render::cluster::{ClusterMesh, GpuCluster, Part, Vertex};
use render::scene::{EMISSIVE, BLEND, Scene};

/// The cut of the low tier (`forward.rs`, LOD_ERRORS) the block belongs to:
/// it takes over where a metre is no more than the pixels a cut may be off.
const FROM: f32 = 1.0;
/// Smaller than this (bounding sphere, metres) or with fewer triangles left it
/// stays as it is.
const SMALLEST: f32 = 2.0;
const FEWEST: u32 = 60;

/// Give each building or car its block: `houses` says which meshes, and how
/// many wear each.
pub fn add_blocks(scene: &mut Scene, houses: &std::collections::BTreeMap<usize, usize>) {
    let (mut blocks, mut spared) = (0, 0u64);
    for (&k, &used) in houses {
        let mesh = &scene.meshes[k];
        let own = mesh.first_cluster as usize..(mesh.first_cluster + mesh.cluster_count) as usize;
        let clusters = &scene.clusters[own];
        if mesh.sphere[3] < SMALLEST { continue; }
        let left: u32 = clusters.iter().filter(|c| c.own_error <= FROM && c.parent_error > FROM).map(|c| c.tri_count).sum();
        if left < FEWEST { continue; }
        let Some(block) = block(scene, clusters) else { continue };
        let (was, now) = (mesh.first_cluster, mesh.cluster_count);
        // The clusters again, ending where the block begins.
        let mut whole = ClusterMesh { sphere: mesh.sphere, levels: 1, ..Default::default() };
        let mut levels: Vec<GpuCluster> = clusters.iter().filter(|c| c.own_error < FROM).map(|c| GpuCluster { parent_error: c.parent_error.min(FROM), ..*c }).collect();
        let tris: usize = block.iter().map(|p| p.2.len() / 3).sum();
        for (material, vertices, indices) in &block {
            let part = ClusterMesh::build_fixed(&[Part { vertices, indices, material: *material }], mesh.sphere);
            let (v, c, t) = (whole.vertices.len() as u32, whole.cluster_verts.len() as u32, whole.tris.len() as u32);
            whole.vertices.extend(part.vertices);
            whole.cluster_verts.extend(part.cluster_verts.iter().map(|i| i + v));
            whole.tris.extend(part.tris);
            whole.clusters.extend(part.clusters.into_iter().map(|p| GpuCluster { first_vert: p.first_vert + c, first_tri: p.first_tri + t, own_error: FROM, parent_error: f32::MAX, ..p }));
        }
        let added = scene.add_mesh(&whole);
        let (at, n) = (scene.meshes[added].first_cluster as usize, scene.meshes[added].cluster_count);
        // One run of clusters: the old levels beside the block's.
        scene.meshes.pop();
        levels.extend_from_slice(&scene.clusters[at..at + n as usize]);
        scene.clusters.truncate(at);
        let count = levels.len() as u32;
        scene.clusters.extend(levels);
        scene.meshes[k].first_cluster = at as u32;
        scene.meshes[k].cluster_count = count;
        for i in &mut scene.instances { if (i.first_cluster, i.cluster_count) == (was, now) { (i.first_cluster, i.cluster_count) = (at as u32, count); } }
        blocks += 1;
        spared += u64::from(left).saturating_sub(tris as u64) * used as u64;
    }
    eprintln!("far blocks: {blocks} shapes, {spared} triangles fewer with all of them far away");
}

/// Leave this mesh out where its blocks would begin: thinner than a pixel.
pub fn vanish(scene: &mut Scene, mesh: usize) {
    let own = scene.meshes[mesh].first_cluster as usize..(scene.meshes[mesh].first_cluster + scene.meshes[mesh].cluster_count) as usize;
    for c in &mut scene.clusters[own] { c.parent_error = c.parent_error.min(FROM); }
}

type Piece = (u32, Vec<Vertex>, Vec<u32>);

/// Walls and roof lofted through the building's outline at a few heights, in
/// the materials that cover most of its walls and of its top.
fn block(scene: &Scene, clusters: &[GpuCluster]) -> Option<Vec<Piece>> {
    let mut points = Vec::new();
    // Per material: area of the walls, and of what faces up.
    let mut area = std::collections::BTreeMap::<u32, [f32; 2]>::new();
    // Level roof, and pitched.
    let (mut level, mut pitched) = (0.0, 0.0);
    for c in clusters.iter().filter(|c| c.own_error == 0.0) {
        let see = scene.materials[c.material as usize].flags & (BLEND | EMISSIVE) == 0;
        for t in &scene.tris[c.first_tri as usize..(c.first_tri + c.tri_count) as usize] {
            let p = [0, 8, 16].map(|s| Vec3::from(scene.vertices[scene.cluster_verts[(c.first_vert + (t >> s & 255)) as usize] as usize].pos));
            points.extend(p);
            let n = (p[1] - p[0]).cross(p[2] - p[0]) * 0.5;
            if see && n.y > 0.35 * n.length() { if n.y > 0.97 * n.length() { level += n.length() } else { pitched += n.length() } }
            if see { area.entry(c.material).or_default()[usize::from(n.y.abs() > 0.35 * n.length())] += n.length(); }
        }
    }
    let most = |side: usize| area.iter().max_by(|a, b| a.1[side].total_cmp(&b.1[side])).map(|(m, _)| *m);
    let (wall, roof) = (most(0)?, most(1)?);
    let (low, high) = points.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
    let outline = |from: f32, to: f32| {
        let band = points.iter().filter(|p| p.y >= from && p.y <= to);
        band.fold(None, |o: Option<[f32; 4]>, p| { let o = o.unwrap_or([p.x, p.z, p.x, p.z]); Some([o[0].min(p.x), o[1].min(p.z), o[2].max(p.x), o[3].max(p.z)]) })
    };
    // The outline at the ground, where the top begins to narrow, and the top.
    let tall = high - low;
    if tall < 1.0 { return None; }
    let foot = outline(low, low + tall * 0.5)?;
    let bands = 32;
    let size = |o: [f32; 4]| (o[2] - o[0]) * (o[3] - o[1]);
    let eaves = (bands / 2..bands).rev().map(|k| low + tall * k as f32 / bands as f32).find(|&y| outline(y, high).is_some_and(|o| size(o) > size(foot) * 0.8)).unwrap_or(low + tall * 0.5);
    // What stands on a flat roof is no part of the block.
    let (top, high) = if pitched > level * 0.5 { (outline(high - tall * 0.04, high)?, high) } else { (foot, eaves) };
    let ring = |o: [f32; 4], y: f32| [Vec3::new(o[0], y, o[1]), Vec3::new(o[2], y, o[1]), Vec3::new(o[2], y, o[3]), Vec3::new(o[0], y, o[3])];
    let mut pieces: Vec<Piece> = vec![(wall, Vec::new(), Vec::new()), (roof, Vec::new(), Vec::new())];
    let mut face = |piece: usize, q: [Vec3; 4], out: Vec3| {
        let n = (q[1] - q[0]).cross(q[2] - q[0]) + (q[2] - q[0]).cross(q[3] - q[0]);
        if n.length() < 1e-3 { return; }
        let n = n.normalize() * if n.dot(out) < 0.0 { -1.0 } else { 1.0 };
        let (_, v, i) = &mut pieces[piece];
        let b = v.len() as u32;
        v.extend(q.map(|p| Vertex { pos: p.into(), normal: n.into(), uv: [0.0; 2] }));
        i.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    };
    let (a, b, c) = (ring(foot, low), ring(foot, eaves), ring(top, high));
    for k in 0..4 {
        let (l, out) = ((k + 1) % 4, [Vec3::NEG_Z, Vec3::X, Vec3::Z, Vec3::NEG_X][k]);
        face(0, [a[k], a[l], b[l], b[k]], out);
        face(1, [b[k], b[l], c[l], c[k]], out + Vec3::Y);
    }
    face(1, c, Vec3::Y);
    pieces.retain(|p| !p.2.is_empty());
    Some(pieces)
}
