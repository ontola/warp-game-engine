//! Shared native road shoulder, steel rail and stone wall geometry.
use glam::Vec3;
use render::cluster::{ClusterMesh, Part, Vertex};
use sideways::builder::{Chunk, N};
use sideways::{
    builder,
    stage::{GRID, Stage},
};

fn v(p: Vec3, n: Vec3, uv: [f32; 2]) -> Vertex {
    Vertex {
        pos: p.to_array(),
        normal: n.to_array(),
        uv,
    }
}

pub(crate) fn native_terrain_normal(s: &Stage, p: Vec3) -> Vec3 {
    let gx = p.x as f64 / GRID;
    let gz = p.z as f64 / GRID;
    let i = gx.floor();
    let j = gz.floor();
    let u = (gx - i) as f32;
    let w = (gz - j) as f32;
    let normal = |dx: f64, dz: f64| {
        let x = (i + dx) * GRID;
        let z = (j + dz) * GRID;
        Vec3::new(
            (s.height(x - GRID, z) as f32 - s.height(x + GRID, z) as f32) / (2.0 * GRID as f32),
            1.0,
            (s.height(x, z - GRID) as f32 - s.height(x, z + GRID) as f32) / (2.0 * GRID as f32),
        )
        .normalize()
    };
    if u + w <= 1.0 {
        (normal(0.0, 0.0) * (1.0 - u - w) + normal(1.0, 0.0) * u + normal(0.0, 1.0) * w).normalize()
    } else {
        (normal(1.0, 1.0) * (u + w - 1.0)
            + normal(0.0, 1.0) * (1.0 - u)
            + normal(1.0, 0.0) * (1.0 - w))
            .normalize()
    }
}

#[allow(dead_code)] // The browser build pauses between the two.
pub fn road_mesh(s: &Stage, material: u32) -> ClusterMesh {
    let (verts, idx) = road_surface(s);
    road_clusters(&verts, &idx, material)
}

/// The road's vertices and triangles.
pub fn road_surface(s: &Stage) -> (Vec<Vertex>, Vec<u32>) {
    let r = builder::road(s);
    let cols = r.cols;
    let rows = r.rows;
    let mut verts = Vec::with_capacity(r.verts.len());
    for i in 0..rows {
        for c in 0..cols {
            let k = i * cols + c;
            let at = |k: usize| Vec3::new(r.verts[k].x, r.verts[k].y, r.verts[k].z);
            let along =
                at(if i + 1 < rows { k + cols } else { k }) - at(if i > 0 { k - cols } else { k });
            let side = at(if c + 1 < cols { k + 1 } else { k }) - at(if c > 0 { k - 1 } else { k });
            let mut n = side.cross(along).normalize_or(Vec3::Y);
            if n.y < 0.0 {
                n = -n;
            }
            verts.push(v(at(k), n, r.uvs[k]));
        }
    }
    // The shoulder has extra vertices at every terrain-triangle crossing.
    // Keep its road-space UVs and smooth normals continuous with the original
    // ribbon; collision consumes these exact same positions and triangles.
    for k in rows * cols..r.verts.len() {
        let uv = r.uvs[k];
        let c = if uv[0] < -1.1 {
            0
        } else if uv[0] < 0.0 {
            1
        } else if uv[0] > 1.1 {
            cols - 1
        } else {
            cols - 2
        };
        let row = (uv[1] / sideways::stage::STEP as f32).clamp(0.0, (rows - 1) as f32);
        let i = row.floor() as usize;
        let a = Vec3::from_array(verts[i * cols + c].normal);
        let b = Vec3::from_array(verts[(i + 1).min(rows - 1) * cols + c].normal);
        let p = r.verts[k];
        verts.push(v(
            Vec3::new(p.x, p.y, p.z),
            a.lerp(b, row.fract()).normalize_or(Vec3::Y),
            uv,
        ));
    }
    for vertex in &mut verts {
        let t = ((vertex.uv[0].abs() - 1.0) / 0.25).clamp(0.0, 1.0);
        if t > 0.0 {
            let terrain = native_terrain_normal(s, Vec3::from(vertex.pos));
            vertex.normal = Vec3::from(vertex.normal)
                .lerp(terrain, t * t * (3.0 - 2.0 * t))
                .normalize()
                .to_array();
        }
    }
    let mut idx = Vec::new();
    for t in &r.tris {
        // Godot's winding faces down; Kern draws both sides of the ground
        // anyway, but keep it consistent with the terrain.
        idx.extend_from_slice(&[t[0], t[2], t[1]]);
    }
    (verts, idx)
}

pub fn road_clusters(verts: &[Vertex], idx: &[u32], material: u32) -> ClusterMesh {
    // Terrain already locks the native roadside corridor. Preserve the full
    // joining shoulder here too, in every camera and shadow cut. Position-only
    // simplification could otherwise bridge tens of metres between seam
    // vertices and cast a floating triangular shadow onto the finer road.
    // The road interior remains eligible for its existing CLOD simplification.
    ClusterMesh::build_with_constraints(
        &[Part {
            vertices: verts,
            indices: idx,
            material,
        }],
        |_| render::cluster::SimplificationPolicy::Geometry,
        |part, index| part.vertices[index].uv[0].abs() >= 1.0,
    )
}

fn side_of(line: &[Vec3], k: usize) -> Vec3 {
    let f = line[(k + 1).min(line.len() - 1)] - line[k.saturating_sub(1)];
    Vec3::new(-f.z, 0.0, f.x).normalize_or(Vec3::X)
}

/// A profile swept along a line (stage_builder.gd _sweep), with normals
/// from the profile's own edges.
fn sweep(line: &[Vec3], profile: &[[f32; 2]], verts: &mut Vec<Vertex>, idx: &mut Vec<u32>) {
    let mut along = 0.0f32;
    for k in 0..line.len() {
        if k > 0 {
            along += line[k].distance(line[k - 1]);
        }
        let right = side_of(line, k);
        for (q, pr) in profile.iter().enumerate() {
            let prev = profile[q.saturating_sub(1)];
            let next = profile[(q + 1).min(profile.len() - 1)];
            let (dx, dy) = (next[0] - prev[0], next[1] - prev[1]);
            let n = (right * dy - Vec3::Y * dx).normalize_or(Vec3::Y);
            verts.push(v(
                line[k] + right * pr[0] + Vec3::Y * pr[1],
                n,
                [along, pr[1]],
            ));
        }
    }
    let pn = profile.len() as u32;
    let base = verts.len() as u32 - pn * line.len() as u32;
    for k in 0..line.len() as u32 - 1 {
        for q in 0..pn - 1 {
            let a = base + k * pn + q;
            idx.extend_from_slice(&[a, a + pn, a + 1, a + 1, a + pn, a + pn + 1]);
        }
    }
}

pub(crate) fn wall_mesh(line: &[Vec3], material: u32) -> ClusterMesh {
    // sweep expects counterclockwise profiles. The previous reversed order
    // pointed both the side normals and triangle winding into the wall, and
    // its top normal down; the sunny side consequently received no direct sun.
    let profile = [
        [0.28, -0.5],
        [0.24, 0.62],
        [0.12, 0.74],
        [-0.12, 0.74],
        [-0.24, 0.62],
        [-0.28, -0.5],
    ];
    let (mut verts, mut idx) = (Vec::new(), Vec::new());
    sweep(line, &profile, &mut verts, &mut idx);
    ClusterMesh::build(&[Part {
        vertices: &verts,
        indices: &idx,
        material,
    }])
}

/// Armco: a W-beam at bumper height on posts every two metres.
pub(crate) fn rail_mesh(line: &[Vec3], material: u32) -> ClusterMesh {
    let beam = [
        [0.0, 0.42],
        [0.07, 0.48],
        [0.0, 0.55],
        [0.07, 0.62],
        [0.0, 0.68],
        [-0.03, 0.68],
        [-0.03, 0.42],
    ];
    let (mut verts, mut idx) = (Vec::new(), Vec::new());
    sweep(line, &beam, &mut verts, &mut idx);
    for k in 0..line.len() {
        let right = side_of(line, k);
        let f =
            (line[(k + 1).min(line.len() - 1)] - line[k.saturating_sub(1)]).normalize_or(Vec3::Z);
        let c = line[k] - right * 0.08 + Vec3::Y * 0.1;
        boxed(
            c,
            right * 0.05,
            Vec3::Y * 0.6,
            f * 0.04,
            &mut verts,
            &mut idx,
        );
    }
    ClusterMesh::build(&[Part {
        vertices: &verts,
        indices: &idx,
        material,
    }])
}

/// A box from its centre and three half-axes.
fn boxed(c: Vec3, x: Vec3, y: Vec3, z: Vec3, verts: &mut Vec<Vertex>, idx: &mut Vec<u32>) {
    for (axis, u, w) in [(x, y, z), (y, z, x), (z, x, y)] {
        for s in [-1.0f32, 1.0] {
            let n = (axis * s).normalize_or(Vec3::Y);
            let base = verts.len() as u32;
            for (a, b) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                verts.push(v(c + axis * s + u * a + w * b, n, [a, b]));
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}

/// All chunks' heights on one 2 m grid. Unloaded cells keep the renderer's empty sentinel.
pub(crate) fn heightfield(chunks: &[Chunk]) -> render::scene::Heightfield {
    let per = N - 1;
    let lo = chunks.iter().fold((i32::MAX, i32::MAX), |a, c| {
        (a.0.min(c.cell.0), a.1.min(c.cell.1))
    });
    let hi = chunks.iter().fold((i32::MIN, i32::MIN), |a, c| {
        (a.0.max(c.cell.0), a.1.max(c.cell.1))
    });
    let w = ((hi.0 - lo.0 + 1) as usize * per + 1) as u32;
    let h = ((hi.1 - lo.1 + 1) as usize * per + 1) as u32;
    let mut heights = vec![-1e9f32; (w * h) as usize];
    for c in chunks {
        let (ox, oz) = (
            (c.cell.0 - lo.0) as usize * per,
            (c.cell.1 - lo.1) as usize * per,
        );
        for j in 0..N {
            for i in 0..N {
                heights[(oz + j) * w as usize + ox + i] = c.heights[j * N + i];
            }
        }
    }
    render::scene::Heightfield {
        origin: [lo.0 as f32 * 64.0, lo.1 as f32 * 64.0],
        cell: GRID as f32,
        w,
        h,
        heights,
    }
}
