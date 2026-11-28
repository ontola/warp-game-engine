//! Shared photographed Sideways grass geometry and physical dimensions.
use glam::Vec3;
use render::cluster::{ClusterMesh, Part, Vertex};
pub(crate) const HEIGHT: f32 = 0.50;
pub(crate) const WIDTH: f32 = 0.36 * (257.0 / 135.0);

/// Shared authored clump for near rendering and offline derived volumes.
/// Its UP vertex normals are legacy lighting proxies, not blade normals.
/// The current renderer applies its common statistical leaf BRDF instead.
pub(crate) fn source_geometry() -> (Vec<Vertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for card in 0..3 {
        // The live grass renderer uses this same fixed template for its
        // opaque/opacity handoff: the first card lies in local Z=0, and the
        // remaining two cards keep their authored angle and physical size.
        let angle = std::f32::consts::PI * card as f32 / 3.0;
        let side = Vec3::new(angle.cos(), 0.0, angle.sin()) * WIDTH * 0.5;
        let base = vertices.len() as u32;
        for (p, uv) in [
            (-side, [0.0, 1.0]),
            (side, [1.0, 1.0]),
            (-side + Vec3::Y * HEIGHT, [0.0, 0.0]),
            (side + Vec3::Y * HEIGHT, [1.0, 0.0]),
        ] {
            vertices.push(Vertex {
                pos: p.to_array(),
                normal: Vec3::Y.to_array(),
                uv,
            });
        }
        indices.extend([0, 2, 1, 1, 2, 3].map(|i| base + i));
    }
    (vertices, indices)
}

pub(crate) fn mesh(material: u32) -> ClusterMesh {
    let (vertices, indices) = source_geometry();
    ClusterMesh::build(&[Part {
        vertices: &vertices,
        indices: &indices,
        material,
    }])
}
