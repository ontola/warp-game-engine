//! What a game's start builds, made beside the page: its people
//! (`[humans.*]` in game.toml) and the meshes and pictures of the models in
//! its folder. Each job runs the real code and records its heavy steps
//! (`render::precook`); the start then takes them. In a browser the jobs run
//! in the background workers while the room keeps drawing; natively on the
//! machine's threads, right before the start. The scene is the same either
//! way.
use crate::config::GameToml;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
enum Job {
    /// Person `k` of pool `name`: the game's settings as text (game.toml, or
    /// the one-file game's source).
    Person { settings: String, one_file: bool, name: String, k: usize },
    /// Models that share their geometry, the first one built in full.
    Models { files: Vec<PathBuf>, trees: Option<render::tree_impostor::Mode> },
    /// A person's coarser meshes on the low tier (`render::fixed_cuts`).
    Cuts(Vec<u8>),
}

/// The precook scope of a model file.
pub(crate) fn model_key(file: &Path, trees: Option<render::tree_impostor::Mode>) -> String { format!("model/{}/{trees:?}", file.display()) }

fn settings(text: &str, one_file: bool) -> Result<GameToml, String> { if one_file { GameToml::parse_header(text, "") } else { GameToml::parse(text) } }

/// One job per person, the longest first.
fn people(dir: &Path, single: Option<&str>) -> Vec<Job> {
    let Ok(text) = vfs::read_to_string(dir.join(single.unwrap_or("game.toml"))) else { return Vec::new() };
    let Ok(cfg) = settings(&text, single.is_some()) else { return Vec::new() };
    let mut pools: Vec<_> = cfg.humans.iter().collect();
    // A close-up face with hair takes many times a street body.
    pools.sort_by_key(|(_, c)| c.distant > 0);
    pools.into_iter().flat_map(|(name, c)| (0..crate::humans::fitted_variety(c)).map(move |k| (name.clone(), k)))
        .map(|(name, k)| Job::Person { settings: text.clone(), one_file: single.is_some(), name, k }).collect()
}

/// The models in `dir`, the largest first. One nobody uses costs a worker
/// its build and nothing else.
fn models(dir: &Path) -> Vec<Job> {
    let (mut found, mut dirs) = (Vec::new(), vec![dir.to_path_buf()]);
    while let Some(d) = dirs.pop() {
        for p in vfs::list(&d).unwrap_or_default() {
            if vfs::is_dir(&p) { dirs.push(p); }
            else if p.extension().is_some_and(|e| e == "glb" || e == "gltf") { found.push(p); }
        }
    }
    found.sort();
    let mut groups: BTreeMap<String, (u64, Vec<PathBuf>)> = BTreeMap::new();
    for p in found {
        let size = std::iter::once(p.clone()).chain(assets::gltf::beside(&p)).filter_map(|f| vfs::stamp(&f)).map(|s| s.1).sum::<u64>();
        let group = groups.entry(assets::gltf::geometry_key(&p).unwrap_or_else(|| p.display().to_string())).or_default();
        group.0 += size;
        group.1.push(p);
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    groups.sort_by_key(|(size, _)| std::cmp::Reverse(*size));
    let trees = app::graphics::tree_impostors();
    groups.into_iter().map(|(_, files)| Job::Models { files, trees }).collect()
}

/// Do one job; `render::precook::keep` takes the answer. A person or model
/// that fails is left to the start, which says why.
fn run(job: &Job) -> Vec<u8> {
    if let Job::Cuts(list) = job { return render::fixed_cuts::work(list).unwrap_or_default(); }
    render::precook::record(|| match job {
        Job::Person { settings: text, one_file, name, k } => {
            if let Ok(cfg) = settings(text, *one_file) && let Some(pool) = cfg.humans.get(name) { let _ = crate::humans::fit_ahead(pool, name, *k); }
        }
        Job::Models { files, trees } => {
            let mut scene = render::Scene::default();
            let mut base: Option<assets::gltf::Model> = None;
            for file in files {
                let made = render::precook::scope(&model_key(file, *trees), || match &base {
                    Some(base) => assets::gltf::load_variant(&mut scene, file, base),
                    None => assets::gltf::load_with_tree_lod(&mut scene, file, *trees),
                });
                if base.is_none() { base = made.ok(); }
            }
        }
        Job::Cuts(_) => {}
    })
}

/// Natively: the game's models now, on the machine's threads. (People are
/// fitted on threads when a renderer asks for them.)
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn models_here(dir: &Path) {
    if render::par::workers() < 2 { return; }
    let jobs = models(dir);
    for done in render::par::map(jobs.len(), |i| run(&jobs[i])) {
        if let Err(e) = render::precook::keep(&done) { eprintln!("{}: {e}", dir.display()); }
    }
}

/// What was made ahead for `dir` and not used.
pub(crate) fn forget_models(dir: &Path) { render::precook::forget(&format!("model/{}", dir.display())); }

/// In a browser: everything, in the background workers. A job that fails is
/// left to the start.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn in_workers(dir: &Path) {
    let start = web_time::Instant::now();
    let single = crate::config::one_file_in(dir).and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
    let (people, models) = (people(dir, single.as_deref()), models(dir));
    if people.is_empty() && models.is_empty() { return; }
    let counts = format!("{} people, {} models", people.len(), models.len());
    let waiting: Vec<_> = people.iter().chain(&models).map(|job| {
        let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
        if let Job::Models { files: list, .. } = job {
            for f in list.iter().flat_map(|f| std::iter::once(f.clone()).chain(assets::gltf::beside(f))) {
                if files.iter().any(|(p, _)| *p == f) { continue; }
                if let Ok(bytes) = vfs::read(&f) { files.push((f, bytes)); }
            }
        }
        let files: Vec<_> = files.into_iter().map(|(p, b)| (p, render::precook::Bytes(b))).collect();
        app::web_jobs::job_later("warp/ahead", postcard::to_allocvec(&(job, files)).expect("a job encodes"))
    }).collect();
    let mut failed = None;
    for done in waiting {
        if let Err(e) = done.await.and_then(|bytes| render::precook::keep(&bytes)) { failed = Some(e); }
    }
    app::web::log(&match failed {
        Some(e) => format!("{}: built on the page: {e}", dir.display()),
        None => format!("{}: {counts} made in the background in {:.0} ms", dir.display(), start.elapsed().as_secs_f32() * 1000.0),
    });
}

/// In a browser: the people's coarser meshes for a low-tier renderer of
/// `scene`, in the background workers.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn cuts_in_workers(name: &str, scene: &render::Scene) {
    let start = web_time::Instant::now();
    render::fixed_cuts::forget();
    let files: Vec<(PathBuf, render::precook::Bytes)> = Vec::new();
    let waiting: Vec<_> = render::fixed_cuts::jobs(scene).into_iter()
        .map(|list| app::web_jobs::job_later("warp/ahead", postcard::to_allocvec(&(Job::Cuts(list), &files)).expect("a job encodes"))).collect();
    if waiting.is_empty() { return; }
    let count = waiting.len();
    for done in waiting {
        if let Err(e) = done.await.and_then(|made| render::fixed_cuts::keep(&made)) { app::web::log(&format!("{name}: coarser meshes built on the page: {e}")); }
    }
    app::web::log(&format!("{name}: coarser cuts of {count} meshes made in the background in {:.0} ms", start.elapsed().as_secs_f32() * 1000.0));
}

/// The worker's side of [`in_workers`].
pub fn worker(input: &[u8]) -> Result<Vec<u8>, String> {
    let (job, files): (Job, Vec<(PathBuf, render::precook::Bytes)>) = postcard::from_bytes(input).map_err(|e| format!("job: {e}"))?;
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    for (path, data) in files { vfs::insert(path, data.0); }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    drop(files);
    Ok(run(&job))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LuaGame, Overrides};

    /// Everything a renderer reads of a scene, as bytes.
    fn bytes(scene: &render::Scene) -> Vec<(String, Vec<u8>)> {
        let mut all = vec![
            ("vertices".into(), bytemuck::cast_slice(&scene.vertices).to_vec()),
            ("cluster verts".into(), bytemuck::cast_slice(&scene.cluster_verts).to_vec()),
            ("tris".into(), bytemuck::cast_slice(&scene.tris).to_vec()),
            ("clusters".into(), bytemuck::cast_slice(&scene.clusters).to_vec()),
            ("materials".into(), bytemuck::cast_slice(&scene.materials).to_vec()),
        ];
        for t in &scene.textures {
            let picture = |p: Option<&[u8]>| p.map(<[u8]>::to_vec).unwrap_or_default();
            all.push((t.name.clone(), [t.rgba.to_vec(), picture(t.normal.as_ref().map(|i| &i.as_raw()[..])), picture(t.orm.as_ref().map(|i| &i.as_raw()[..]))].concat()));
        }
        for (i, a) in scene.skinning.actors.iter().enumerate() {
            all.push((format!("actor {i}"), format!("{:?}", a.influences).into_bytes()));
        }
        all
    }

    /// Warp Theft Auto has it all: people, crowds, cars in several paints,
    /// trees, models with detail levels.
    #[test]
    fn a_game_made_ahead_is_the_same_game() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
        let over = Overrides { players: Some(2), seed: Some(5), ..Default::default() };
        let open = || LuaGame::open(&dir, &over, None, crate::storage::Location::Memory, None).unwrap();
        let mut plain = open();
        plain.start_new();
        let plain = bytes(&plain.scene_for_renderer(1 << 30).unwrap().0);
        let jobs: Vec<Job> = people(&dir, None).into_iter().chain(models(&dir)).collect();
        assert!(jobs.len() > 60, "{}", jobs.len());
        // As a worker gets them.
        let sent: Vec<Vec<u8>> = jobs.iter().map(|j| postcard::to_allocvec(&(j, Vec::<(PathBuf, render::precook::Bytes)>::new())).unwrap()).collect();
        for done in render::par::map(sent.len(), |i| worker(&sent[i]).unwrap()) { render::precook::keep(&done).unwrap(); }
        let mut ahead = open();
        ahead.start_new();
        let mut pieces = 0;
        while ahead.next_scene_piece(1 << 30) { pieces += 1; }
        assert!(pieces > 60, "{pieces}");
        let ahead = bytes(&ahead.scene_for_renderer(1 << 30).unwrap().0);
        forget_models(&dir);
        assert_eq!(plain.len(), ahead.len());
        for (a, b) in plain.iter().zip(&ahead) { assert!(a == b, "{} differs: {} and {} bytes", a.0, a.1.len(), b.1.len()); }
    }
}
