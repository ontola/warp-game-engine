use glam::Vec3;
use render::{
    cluster::{ClusterMesh, Vertex},
    primitives::{self, Primitive},
};

/// One primitive per paint, even on the chequered towers. The markings are
/// cut to shape in the mesh, so these signs need no texture layers.
#[derive(Default)]
pub(super) struct Model(pub(super) Vec<Primitive>);

impl Model {
    pub(super) fn mesh(&self) -> ClusterMesh {
        ClusterMesh::build(&self.0.iter().map(Primitive::part).collect::<Vec<_>>())
    }

    pub(super) fn paint(&mut self, material: u32) -> &mut Primitive {
        if let Some(i) = self.0.iter().position(|p| p.material == material) {
            return &mut self.0[i];
        }
        self.0.push(Primitive {
            material,
            ..Default::default()
        });
        self.0.last_mut().unwrap()
    }

    pub(super) fn block(&mut self, material: u32, at: [f32; 3], size: [f32; 3]) {
        let part = self.paint(material);
        let base = part.vertices.len() as u32;
        let cube = primitives::cube(material);
        part.vertices.extend(cube.vertices.into_iter().map(|mut v| {
            v.pos = (Vec3::from(v.pos) * Vec3::from(size) + Vec3::from(at)).to_array();
            v
        }));
        part.indices.extend(cube.indices.iter().map(|i| base + i));
    }

    pub(super) fn panel(&mut self, material: u32, z: f32, points: [[f32; 2]; 4]) {
        let part = self.paint(material);
        let base = part.vertices.len() as u32;
        let mut p = points.map(|[x, y]| Vec3::new(x, y, z));
        if (p[1] - p[0]).cross(p[2] - p[0]).z < 0.0 {
            p.reverse();
        }
        part.vertices.extend(p.map(|pos| Vertex {
            pos: pos.to_array(),
            normal: Vec3::Z.to_array(),
            uv: [0.0; 2],
        }));
        part.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}
