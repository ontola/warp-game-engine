//! Coarser index lists for meshes without a LOD DAG (skinned people,
//! `ClusterMesh::build_fixed`) on the low tier ([`crate::forward`]). A Warp
//! Human takes about 0.15 s in a browser, so a page has them made in its
//! background workers ([`jobs`], [`work`], [`keep`]); natively threads make
//! them.

use crate::cluster::Vertex;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;

/// One material's triangles of a mesh, with vertices of their own.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct List { positions: Vec<[f32; 3]>, indices: Vec<u32>, #[serde(skip)] global: Vec<u32> }

type Cuts = Vec<(u32, Vec<u32>)>;
/// What was made ahead: by [`List::key`], per error (its bits) the triangles.
static KEPT: Mutex<BTreeMap<u64, Cuts>> = Mutex::new(BTreeMap::new());

impl List {
    /// `list` holds triangles into `vertices`.
    pub(crate) fn new(vertices: &[Vertex], list: &[u32]) -> Self {
        // A mesh's vertices lie close together in the scene: a table, not a map.
        let (low, high) = list.iter().fold((u32::MAX, 0), |(l, h), &g| (l.min(g), h.max(g)));
        let mut local = vec![u32::MAX; if list.is_empty() { 0 } else { (high - low) as usize + 1 }];
        let mut global = Vec::new();
        let indices = list.iter().map(|&g| {
            let at = &mut local[(g - low) as usize];
            if *at == u32::MAX { *at = global.len() as u32; global.push(g); }
            *at
        }).collect();
        Self { positions: global.iter().map(|&g| vertices[g as usize].pos).collect(), indices, global }
    }

    fn key(&self) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        bytemuck::cast_slice::<_, u8>(&self.positions).hash(&mut h);
        bytemuck::cast_slice::<_, u8>(&self.indices).hash(&mut h);
        h.finish()
    }

    /// Simplified to at most `error` metres, borders kept so parts of one
    /// mesh stay closed.
    fn simplify(&self, error: f32) -> Vec<u32> {
        let Ok(adapter) = meshopt::VertexDataAdapter::new(bytemuck::cast_slice(&self.positions), 12, 0) else { return self.indices.clone() };
        meshopt::simplify(&self.indices, &adapter, 0, error, meshopt::SimplifyOptions::LockBorder | meshopt::SimplifyOptions::ErrorAbsolute, None)
    }

    /// The triangles at each of `errors`, with the scene's own indices.
    pub(crate) fn cuts(&self, errors: &[f32]) -> Vec<Vec<u32>> {
        let kept = KEPT.lock().unwrap();
        let made = if kept.is_empty() { None } else { kept.get(&self.key()) };
        errors.iter().map(|&e| {
            let local = made.and_then(|cuts| cuts.iter().find(|(at, _)| *at == e.to_bits())).map(|(_, l)| l.clone());
            local.unwrap_or_else(|| self.simplify(e)).into_iter().map(|i| self.global[i as usize]).collect()
        }).collect()
    }
}

/// The work a low-tier renderer of `scene` would do itself: one job per
/// different list, the largest first. Give the answers of [`work`] to [`keep`].
pub fn jobs(scene: &crate::Scene) -> Vec<Vec<u8>> {
    let mut lists: BTreeMap<u64, (List, Vec<f32>)> = BTreeMap::new();
    for mesh in &scene.meshes {
        let Some((finest, errors)) = crate::forward::fixed_mesh(scene, mesh, true) else { continue };
        for list in finest.values() {
            let list = List::new(&scene.vertices, list);
            lists.entry(list.key()).or_insert_with(|| (list, errors.clone()));
        }
    }
    let mut lists: Vec<_> = lists.into_iter().collect();
    lists.sort_by_key(|(_, (list, _))| std::cmp::Reverse(list.indices.len()));
    lists.iter().map(|job| postcard::to_allocvec(job).expect("a list encodes")).collect()
}

pub fn work(job: &[u8]) -> Result<Vec<u8>, String> {
    let (key, (list, errors)): (u64, (List, Vec<f32>)) = postcard::from_bytes(job).map_err(|e| format!("cuts: {e}"))?;
    let cuts: Cuts = errors.iter().map(|&e| (e.to_bits(), list.simplify(e))).collect();
    postcard::to_allocvec(&(key, cuts)).map_err(|e| format!("cuts: {e}"))
}

pub fn keep(made: &[u8]) -> Result<(), String> {
    let (key, cuts): (u64, Cuts) = postcard::from_bytes(made).map_err(|e| format!("cuts: {e}"))?;
    KEPT.lock().unwrap().insert(key, cuts);
    Ok(())
}

/// Drop what [`keep`] was given.
pub fn forget() { KEPT.lock().unwrap().clear(); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_made_ahead_are_the_ones_made_here() {
        // A bumpy strip whose vertices start at 5 in the scene.
        let mut vertices = vec![<Vertex as bytemuck::Zeroable>::zeroed(); 5];
        for x in 0..40 { for z in 0..40 {
            vertices.push(Vertex { pos: [x as f32 * 0.02, (x as f32).sin() * 0.002, z as f32 * 0.02], ..bytemuck::Zeroable::zeroed() });
        } }
        let mut list = Vec::new();
        for x in 0..39 { for z in 0..39 {
            let a = 5 + x * 40 + z;
            list.extend([a, a + 1, a + 40, a + 1, a + 41, a + 40]);
        } }
        let errors = [0.01, 0.1];
        let list = List::new(&vertices, &list);
        let here = list.cuts(&errors);
        assert!(here[0].len() < list.indices.len() && here[0].iter().all(|&i| i >= 5));
        let job = postcard::to_allocvec(&(list.key(), (&list, errors.to_vec()))).unwrap();
        keep(&work(&job).unwrap()).unwrap();
        assert!(KEPT.lock().unwrap().contains_key(&list.key()));
        assert_eq!(list.cuts(&errors), here);
        KEPT.lock().unwrap().remove(&list.key());
    }
}
