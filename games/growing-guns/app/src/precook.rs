//! The heavy parts of a match's visuals, made ahead in parts
//! (`render::precook`): one job per player (body, arms, gore) and one for
//! the arena, stadium and guns. Natively on threads just before the build;
//! in a browser in the page's background workers while the room keeps
//! drawing. The build itself is the same code and gives the same scene.
use crate::party::PlayerColors;
use crate::view;
use render::Scene;
use serde::{Deserialize, Serialize};

/// Everything a job depends on.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Job {
    /// None: what all players share.
    player: Option<usize>,
    /// Players drawn (guns).
    drawn: usize,
    seed: u64,
    shirt: Option<[f32; 3]>,
    skin: Option<[f32; 3]>,
    graphics: crate::graphics::Graphics,
}

/// The scope of one player's `part`.
pub(crate) fn player_key(part: &str, seed: u64, slot: usize, profile: PlayerColors) -> String {
    format!("growing-guns/{part}/{seed}/{slot}/{:?}/{:?}/{}", profile.shirt, profile.skin, quality())
}

/// The scope of a `part` all players share.
pub(crate) fn shared_key(part: &str) -> String { format!("growing-guns/{part}/{}", quality()) }

fn quality() -> String { format!("{:?}", crate::graphics::get()) }

/// The jobs for a match that draws `drawn` players, longest first.
pub(crate) fn jobs(drawn: usize, seed: u64, colors: &[PlayerColors]) -> Vec<Job> {
    let graphics = crate::graphics::get();
    let job = |player: Option<usize>| {
        let profile = player.and_then(|i| colors.get(i)).copied().unwrap_or_default();
        Job { player, drawn, seed, shirt: profile.shirt, skin: profile.skin, graphics }
    };
    // The coop wave's players past the seats wear the seats' models.
    let players = if graphics.characters || graphics.rigid_characters { drawn } else { 0 };
    std::iter::once(None).chain((0..players).map(Some)).map(job).collect()
}

/// Do one job; `render::precook::keep` takes the answer.
pub(crate) fn run(job: &Job) -> Vec<u8> {
    render::precook::record(|| {
        let mut scene = Scene::default();
        match job.player {
            None => view::cook_shared(&mut scene, job.drawn),
            Some(slot) => view::cook_player(&mut scene, job.seed, slot, PlayerColors { shirt: job.shirt, skin: job.skin }),
        }
    })
}

/// Natively: all jobs now, on the machine's threads.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn here(drawn: usize, seed: u64, colors: &[PlayerColors]) {
    if render::par::workers() < 2 { return; }
    let jobs = jobs(drawn, seed, colors);
    for done in render::par::map(jobs.len(), |i| run(&jobs[i])) {
        if let Err(e) = render::precook::keep(&done) { eprintln!("growing-guns: {e}"); }
    }
}

/// What a job reads from the game's files.
#[cfg(target_arch = "wasm32")]
const FILES: [&str; 2] = ["assets/characters/player-rig.json", "assets/characters/player.anim.bin"];

/// In a browser: the jobs in the background workers. A job that fails is
/// left to the build.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn in_workers(drawn: usize, seed: u64, colors: &[PlayerColors]) {
    let root = std::path::Path::new(crate::web::ROOT);
    let files: Vec<(String, Vec<u8>)> = FILES.iter().filter_map(|f| Some((f.to_string(), vfs::read(root.join(f)).ok()?.to_vec()))).collect();
    let waiting: Vec<_> = jobs(drawn, seed, colors).iter()
        .map(|job| app::web_jobs::job_later("growing-guns/visuals", postcard::to_allocvec(&(job, &files)).expect("a job encodes")))
        .collect();
    let mut failed = None;
    for done in waiting {
        if let Err(e) = done.await.and_then(|bytes| render::precook::keep(&bytes)) { failed = Some(e); }
    }
    if let Some(e) = failed { app::web::log(&format!("growing-guns: built on the page: {e}")); }
}

/// The worker's side of [`in_workers`].
#[cfg(target_arch = "wasm32")]
pub(crate) fn worker(input: &[u8]) -> Result<Vec<u8>, String> {
    let (job, files): (Job, Vec<(String, Vec<u8>)>) = postcard::from_bytes(input).map_err(|e| format!("visuals job: {e}"))?;
    for (name, data) in files { vfs::insert(std::path::Path::new(crate::web::ROOT).join(name), data); }
    crate::graphics::switch(job.graphics);
    Ok(run(&job))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(vertices: &[render::cluster::Vertex]) -> Vec<u32> { vertices.iter().flat_map(|v| v.pos.into_iter().chain(v.normal).chain(v.uv)).map(f32::to_bits).collect() }

    /// A build with everything made ahead is the build without.
    #[test]
    fn a_match_made_ahead_is_the_same_match() {
        let world = growing_guns::World::new(77, &[false, false, true, true]);
        let colors = [PlayerColors { shirt: Some([0.9, 0.1, 0.2]), skin: Some([0.5, 0.35, 0.25]) }];
        let plain = view::Visuals::build_here(&world, 77, &colors, None).scene;
        here(8, 77, &colors);
        let ahead = view::Visuals::build_here(&world, 77, &colors, None).scene;
        assert_eq!(plain.meshes.len(), ahead.meshes.len());
        assert_eq!(plain.materials.len(), ahead.materials.len());
        assert_eq!(plain.clusters.len(), ahead.clusters.len());
        assert!(plain.clusters.iter().zip(&ahead.clusters).all(|(a, b)| a.material == b.material && a.tri_count == b.tri_count));
        assert!(bytes(&plain.vertices) == bytes(&ahead.vertices) && plain.cluster_verts == ahead.cluster_verts && plain.tris == ahead.tris);
        assert_eq!(plain.skinning.actors.len(), ahead.skinning.actors.len());
        for (a, b) in plain.textures.iter().zip(&ahead.textures) { assert!(a.name == b.name && a.rgba == b.rgba && a.normal == b.normal, "{}", a.name); }
    }
}
