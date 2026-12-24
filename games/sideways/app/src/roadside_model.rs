use glam::Vec3;
use render::{
    cluster::{ClusterMesh, Vertex},
    primitives::{self, Primitive},
};

/// Plant groups arrive in route order. Sample across the whole population so
/// long stages keep their last kilometre and every camera sees the same roots.
pub(super) fn thin_plantings<T>(items: &mut Vec<T>, budget: usize) {
    let total = items.len();
    if total <= budget {
        return;
    }
    let mut counter = total / 2;
    items.retain(|_| {
        counter += budget;
        if counter < total {
            return false;
        }
        counter -= total;
        true
    });
}

#[test]
fn limited_plantings_reach_the_finish_without_overrunning_the_budget() {
    let mut items: Vec<_> = (0..2107).collect();
    thin_plantings(&mut items, 840);
    assert_eq!(items.len(), 840);
    assert!(items[0] <= 2 && items[839] >= 2104);
    assert!(items.windows(2).all(|p| (2..=3).contains(&(p[1] - p[0]))));
}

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
