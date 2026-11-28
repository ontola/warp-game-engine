//! Preallocate private writable vertices for a small set of deformed mesh
//! instances. All slots and paints reuse the source triangle topology.
use crate::cluster::GpuCluster;
use crate::{
    cluster::Vertex,
    scene::{MeshRef, Scene},
};
use std::{
    collections::{BTreeMap, HashMap},
    mem::size_of,
    ops::Range,
};

pub struct DentModel {
    pub rest: Range<usize>,
    pub meshes: Vec<usize>,
    pub coarse: BTreeMap<u32, usize>,
    pub removable: u32,
}

/// An imported body's rest vertices and detachable part IDs.
pub struct DentSource<'a> {
    pub mesh: usize,
    pub rest: Range<usize>,
    pub parts: &'a [u8],
}

// Additional scene tables only. The caller budgets the writable vertex pool separately.
const TABLE_BYTES: usize = 64 << 20;

struct Plan {
    rest: Range<usize>,
    clusters: Range<usize>,
    indices: Range<usize>,
    sphere: [f32; 4],
    roots: Vec<(u32, GpuCluster)>,
    removable: u32,
}

impl Plan {
    fn new(scene: &Scene, source: &DentSource<'_>, slot_size: usize) -> Result<Self, String> {
        let rest = &source.rest;
        if rest.is_empty() || rest.end > scene.vertices.len() || slot_size < rest.len() {
            return Err("invalid mesh vertex reservation".into());
        }
        let mesh = &scene.meshes[source.mesh];
        let first = mesh.first_cluster as usize;
        let clusters = first..first + mesh.cluster_count as usize;
        let mut indices = usize::MAX..0;
        let mut roots = Vec::new();
        let mut removable = 0u32;
        for c in &scene.clusters[clusters.clone()] {
            let tris = &scene.tris[c.first_tri as usize..(c.first_tri + c.tri_count) as usize];
            let max = tris
                .iter()
                .flat_map(|t| [t & 255, (t >> 8) & 255, (t >> 16) & 255])
                .max()
                .unwrap_or(0);
            indices.start = indices.start.min(c.first_vert as usize);
            indices.end = indices.end.max(c.first_vert as usize + max as usize + 1);
            if c.parent_error <= 1e30 || tris.is_empty() {
                continue;
            }
            let i = scene.cluster_verts[(c.first_vert + (tris[0] & 255)) as usize] as usize;
            if !rest.contains(&i) {
                return Err("mesh indices outside rest vertex range".into());
            }
            let part = source.parts.get(i - rest.start).copied().unwrap_or(0);
            if part >= 32 {
                return Err("part ID must fit the 32-bit mask".into());
            }
            let bit = if part == 0 { 0 } else { 1u32 << part };
            removable |= bit;
            let mut c = *c;
            c.own_error = 0.;
            roots.push((bit, c));
        }
        if indices.is_empty() || indices.end > scene.cluster_verts.len() {
            return Err("invalid mesh vertex reservation".into());
        }
        if removable.count_ones() > 6 {
            return Err("up to six detachable mesh groups per model".into());
        }
        let mut sphere = mesh.sphere;
        sphere[3] += kern::crush::DENT_ENVELOPE;
        Ok(Self {
            rest: rest.clone(),
            clusters,
            indices,
            sphere,
            roots,
            removable,
        })
    }

    fn table_bytes(&self, slots: usize) -> u64 {
        let masks = 1u64 << self.removable.count_ones();
        // A fixed root occurs in every nonzero mask; a removable root occurs
        // in the masks excluding its bit, with the undamaged mesh already available.
        let fixed = self.roots.iter().filter(|(bit, _)| *bit == 0).count() as u64;
        let moving = self.roots.len() as u64 - fixed;
        let coarse = fixed * (masks - 1) + moving * (masks / 2).saturating_sub(1);
        let clusters = self.clusters.len() as u64 * slots as u64 + coarse;
        clusters * size_of::<GpuCluster>() as u64
            + (slots as u64 + masks - 1) * size_of::<MeshRef>() as u64
    }

    fn append(self, scene: &mut Scene, offsets: &[usize]) -> DentModel {
        let mut meshes = Vec::with_capacity(offsets.len());
        for &vertex_map in offsets {
            let start = scene.clusters.len();
            scene.clusters.extend_from_within(self.clusters.clone());
            for c in &mut scene.clusters[start..] {
                c.first_vert = (vertex_map + (c.first_vert as usize - self.indices.start)) as u32;
                // Every LOD samples the same field. Keep displaced surfaces in
                // the shadow/colour frusta and compensate its local stretch.
                c.cull[3] += kern::crush::DENT_ENVELOPE;
                c.own[3] += kern::crush::DENT_ENVELOPE;
                c.parent[3] += kern::crush::DENT_ENVELOPE;
                c.own_error *= 1.8;
                if c.parent_error < 1e30 {
                    c.parent_error *= 1.8;
                }
            }
            meshes.push(scene.meshes.len());
            scene.meshes.push(MeshRef {
                first_cluster: start as u32,
                cluster_count: self.clusters.len() as u32,
                sphere: self.sphere,
            });
        }
        // Each paint keeps its own root/material headers, sharing source topology.
        let mut coarse = BTreeMap::new();
        let mut mask = self.removable;
        while mask > 0 {
            let start = scene.clusters.len();
            scene.clusters.extend(
                self.roots
                    .iter()
                    .filter(|(bit, _)| bit & mask == 0)
                    .map(|(_, c)| *c),
            );
            coarse.insert(mask, scene.meshes.len());
            scene.meshes.push(MeshRef {
                first_cluster: start as u32,
                cluster_count: (scene.clusters.len() - start) as u32,
                sphere: self.sphere,
            });
            mask = (mask - 1) & self.removable;
        }
        DentModel {
            rest: self.rest,
            meshes,
            coarse,
            removable: self.removable,
        }
    }
}

impl DentModel {
    pub fn reserve(
        scene: &mut Scene,
        mesh: usize,
        rest: Range<usize>,
        slots: &[Range<usize>],
        parts: &[u8],
    ) -> Result<Self, String> {
        let source = DentSource { mesh, rest, parts };
        Ok(Self::reserve_all(scene, &[source], slots)?.remove(0))
    }

    /// Validate the entire fleet before extending scene buffers. Paint meshes
    /// with equal rest-relative index streams address exactly the same slot
    /// vertices, even when their materials, vertex positions or UVs differ.
    pub fn reserve_all(
        scene: &mut Scene,
        sources: &[DentSource<'_>],
        slots: &[Range<usize>],
    ) -> Result<Vec<Self>, String> {
        Self::reserve_budgeted(scene, sources, slots, TABLE_BYTES)
    }

    fn reserve_budgeted(
        scene: &mut Scene,
        sources: &[DentSource<'_>],
        slots: &[Range<usize>],
        limit: usize,
    ) -> Result<Vec<Self>, String> {
        let slot_size = slots.iter().map(|r| r.len()).min().ok_or("no dent slots")?;
        let mut plans = Vec::with_capacity(sources.len());
        let mut streams = HashMap::<Vec<u32>, usize>::new();
        let mut bytes = 0u64;
        for source in sources {
            let plan = Plan::new(scene, source, slot_size)?;
            bytes += plan.table_bytes(slots.len());
            let index_bytes =
                plan.indices.len() as u64 * slots.len() as u64 * size_of::<u32>() as u64;
            if bytes > limit as u64 || index_bytes > limit as u64 {
                return Err("dent cluster and index tables exceed memory budget".into());
            }
            let mut local = Vec::with_capacity(plan.indices.len());
            for &i in &scene.cluster_verts[plan.indices.clone()] {
                if !plan.rest.contains(&(i as usize)) {
                    return Err("mesh indices outside rest vertex range".into());
                }
                local.push(i - plan.rest.start as u32);
            }
            let next = streams.len();
            let index = *streams.entry(local).or_insert(next);
            if index == next {
                bytes += index_bytes;
                if bytes > limit as u64 {
                    return Err("dent cluster and index tables exceed memory budget".into());
                }
            }
            plans.push((plan, index));
        }

        // Write in declaration order so mesh and cluster offsets are deterministic.
        let mut ordered_streams = vec![Vec::new(); streams.len()];
        for (stream, index) in streams {
            ordered_streams[index] = stream;
        }
        let mut offsets = Vec::with_capacity(ordered_streams.len());
        for stream in ordered_streams {
            let mut starts = Vec::with_capacity(slots.len());
            for slot in slots {
                starts.push(scene.cluster_verts.len());
                scene
                    .cluster_verts
                    .extend(stream.iter().map(|i| slot.start as u32 + i));
            }
            offsets.push(starts);
        }
        Ok(plans
            .into_iter()
            .map(|(plan, stream)| plan.append(scene, &offsets[stream]))
            .collect())
    }

    pub fn write(
        &self,
        scene: &mut Scene,
        dest: usize,
        fields: &[kern::crush::Dent],
        parts: &[u8],
        mask: u32,
    ) {
        let (source, target) = scene.vertices.split_at_mut(dest);
        for (i, (v, out)) in source[self.rest.clone()]
            .iter()
            .zip(target.iter_mut())
            .enumerate()
        {
            let part = parts.get(i).copied().unwrap_or(0);
            let (pos, normal) = if part != 0
                && 1u32
                    .checked_shl(part.into())
                    .is_some_and(|bit| mask & bit != 0)
            {
                // Each part has its own triangle vertices, including borders.
                // Collapse removed triangles to a shared, zero-area point.
                (glam::Vec3::ZERO, glam::Vec3::Y)
            } else {
                kern::crush::dent_vertex(v.pos.into(), v.normal.into(), fields)
            };
            *out = Vertex {
                pos: pos.to_array(),
                normal: normal.to_array(),
                uv: v.uv,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_includes_coarse_masks_and_failure_preserves_the_scene() {
        let mut scene = Scene::default();
        let fixed = crate::primitives::cube(0);
        let mut door = crate::primitives::cube(1);
        for v in &mut door.vertices {
            v.pos[0] += 3.;
        }
        let mesh = scene.add_mesh(&crate::cluster::ClusterMesh::build(&[
            fixed.part(),
            door.part(),
        ]));
        let count = scene.vertices.len();
        let parts: Vec<_> = scene
            .vertices
            .iter()
            .map(|v| if v.pos[0] > 1. { 2 } else { 0 })
            .collect();
        let sources = [DentSource {
            mesh,
            rest: 0..count,
            parts: &parts,
        }];
        let slots = [count..2 * count];
        let bytes = |s: &Scene| {
            s.clusters.len() * size_of::<GpuCluster>()
                + s.meshes.len() * size_of::<MeshRef>()
                + s.cluster_verts.len() * size_of::<u32>()
        };
        let before = bytes(&scene);
        let model = DentModel::reserve_all(&mut scene, &sources, &slots)
            .unwrap()
            .remove(0);
        assert!(scene.meshes[model.coarse[&(1 << 2)]].cluster_count > 0);
        let cost = bytes(&scene) - before;
        let sizes = (
            scene.meshes.len(),
            scene.clusters.len(),
            scene.cluster_verts.len(),
        );
        assert!(DentModel::reserve_budgeted(&mut scene, &sources, &slots, cost - 1).is_err());
        assert_eq!(
            sizes,
            (
                scene.meshes.len(),
                scene.clusters.len(),
                scene.cluster_verts.len()
            )
        );
        assert!(DentModel::reserve_budgeted(&mut scene, &sources, &slots, cost).is_ok());
    }
}
