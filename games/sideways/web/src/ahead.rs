//! The stage's pictures, trees and cars, made in the page's background
//! workers (`render::precook`) while the race is laid out: each job runs the
//! code of the build itself and records its heavy steps, which the build
//! then takes. What fails here is left to the build.
use crate::{card_trees, scene};
use render::precook;
use render::scene::NormalEncoding;
use render::tree_impostor::Mode;
use sideways::vegetation::Season;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
enum Job {
    /// An albedo and the maps beside it.
    Texture { path: PathBuf, srgb_normal: bool },
    /// The page chose `mode`: a worker does not know the GPU.
    Trees { species: usize, season: Season, mode: Option<Mode>, dir: PathBuf },
    Sky(PathBuf),
    Car(PathBuf),
}

const TEXTURES: [&str; 9] = [
    "textures/forest_leaves_02_albedo.jpg",
    "textures/forrest_ground_03_albedo.jpg",
    "textures/grass_ground_albedo.jpg",
    "textures/forest_ground_04_albedo.jpg",
    "textures/rock_face_03_albedo.jpg",
    "textures/gravel_ground_01_albedo.jpg",
    "textures/stone_wall_04_albedo.jpg",
    "textures/mossy_rock_albedo.jpg",
    "grass/tuft.png",
];

/// With the cars of a race of `cars`, in grid order (`sideways::spec::GRID`).
fn jobs(root: &Path, cars: usize, season: Season, mode: Option<Mode>) -> Vec<Job> {
    let assets = root.join("assets");
    let mut jobs: Vec<Job> = (0..card_trees::TREE_IDS.len()).map(|species| Job::Trees { species, season, mode, dir: assets.join("trees/cards") }).collect();
    jobs.extend(["cars/asti_stradale.glb", "cars/mv6.glb", "cars/toyama_xr.glb"].into_iter().take(cars).map(|car| Job::Car(assets.join(car))));
    jobs.push(Job::Sky(assets.join("sky/sky_2k.hdr")));
    jobs.extend(TEXTURES.map(|path| Job::Texture { path: assets.join(path), srgb_normal: path.contains("gravel_ground") }));
    jobs
}

impl Job {
    fn files(&self) -> Vec<PathBuf> {
        match self {
            Job::Texture { path, .. } => render::scene::texture_files(path),
            Job::Trees { species, dir, .. } => card_trees::species_files(*species, dir).into(),
            Job::Sky(path) | Job::Car(path) => vec![path.clone()],
        }
    }

    fn run(&self) -> Vec<u8> {
        precook::record(|| {
            let _ = match self {
                Job::Texture { path, srgb_normal } => {
                    render::scene::decode_texture_ahead(path, if *srgb_normal { NormalEncoding::SrgbTransferred } else { NormalEncoding::LinearUnorm });
                    Ok(())
                }
                Job::Trees { species, season, mode, dir } => card_trees::species_ahead(*species, *season, *mode, dir),
                Job::Sky(path) => scene::sky(path).map(|_| ()),
                Job::Car(path) => scene::car_ahead(path),
            };
        })
    }
}

/// The worker's side: the job and the files it reads.
pub fn worker(input: &[u8]) -> Result<Vec<u8>, String> {
    let (job, files): (Job, Vec<(PathBuf, precook::Bytes)>) = postcard::from_bytes(input).map_err(|e| format!("job: {e}"))?;
    #[cfg(target_arch = "wasm32")]
    for (path, bytes) in files { vfs::insert(path, bytes.0); }
    #[cfg(not(target_arch = "wasm32"))]
    drop(files);
    Ok(job.run())
}

/// The jobs under way.
#[cfg(target_arch = "wasm32")]
pub struct Ahead { started: web_time::Instant, waiting: Vec<std::pin::Pin<Box<dyn Future<Output = Result<Vec<u8>, String>>>>> }

#[cfg(target_arch = "wasm32")]
impl Ahead {
    pub fn start(assets: &scene::SceneAssets, seats: usize, seed: u64) -> Self {
        // One player races one rival.
        let waiting = jobs(&assets.root, seats.max(2), sideways::race::first_season(seed), app::graphics::tree_impostors()).iter().map(|job| {
            let files: Vec<_> = job.files().into_iter().filter_map(|p| vfs::read(&p).ok().map(|b| (p, precook::Bytes(b)))).collect();
            Box::pin(app::web_jobs::job_later("sideways/ahead", postcard::to_allocvec(&(job, files)).expect("a job encodes"))) as _
        }).collect();
        Self { started: web_time::Instant::now(), waiting }
    }

    pub async fn finish(self) {
        let count = self.waiting.len();
        for done in self.waiting {
            if let Err(e) = done.await.and_then(|made| precook::keep(&made)) { app::web::log(&format!("Sideways: built on the page: {e}")); }
            kern::slowly::pause().await;
        }
        app::web::log(&format!("Sideways: {count} parts of the stage made in the background in {:.0} ms", self.started.elapsed().as_secs_f32() * 1000.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trees are made before the race is: in the season it will draw.
    #[test]
    fn the_first_season_is_known_ahead() {
        for seed in [1, 2, 73] {
            assert_eq!(crate::Driving::new(1, seed).unwrap().race.stage.vegetation.season, sideways::race::first_season(seed));
        }
    }

    #[test]
    fn a_stage_made_ahead_is_the_same_stage() {
        let root = sideways::game_assets::root();
        // tuft.png is made with the browser bundle; not here.
        let textures: Vec<_> = TEXTURES.iter().map(|t| root.join("assets").join(t)).filter(|p| p.is_file()).collect();
        assert_eq!(textures.len(), TEXTURES.len() - 1);
        let build = || {
            let mut scene = render::Scene::default();
            // Other materials first, as in the build: a worker has none.
            scene.add_material(render::scene::Material { tint: [0.5; 3], layer: -1, roughness: 1.0, flags: 0, scale: 1.0, metal: 0.0 });
            for path in &textures {
                let encoding = if path.ends_with("gravel_ground_01_albedo.jpg") { NormalEncoding::SrgbTransferred } else { NormalEncoding::LinearUnorm };
                scene.add_texture_with_normal_encoding(path, encoding).unwrap();
            }
            card_trees::card_sources(&mut scene, Season::Autumn, Some(Mode::Strips), &mut Vec::new(), &root.join("assets/trees/cards")).unwrap();
            scene.sky = Some(scene::sky(&root.join("assets/sky/sky_2k.hdr")).unwrap());
            let looks = crate::car_look::Looks::bundled().unwrap();
            let (mut slots, mut pictures) = Default::default();
            for (i, car) in ["cars/mv6.glb", "cars/asti_stradale.glb", "cars/toyama_xr.glb", "cars/mv6.glb"].iter().enumerate() {
                scene::load_car(&mut scene, &root.join("assets").join(car), i, [0.2, 0.3, 0.1 * i as f32], &looks, &mut slots, &mut pictures).unwrap();
            }
            let mut all: Vec<(String, Vec<u8>)> = vec![
                ("vertices".into(), bytemuck::cast_slice(&scene.vertices).to_vec()),
                ("cluster verts".into(), bytemuck::cast_slice(&scene.cluster_verts).to_vec()),
                ("tris".into(), bytemuck::cast_slice(&scene.tris).to_vec()),
                ("clusters".into(), bytemuck::cast_slice(&scene.clusters).to_vec()),
                ("materials".into(), bytemuck::cast_slice(&scene.materials).to_vec()),
                ("sky".into(), bytemuck::cast_slice(&scene.sky.as_ref().unwrap().2).to_vec()),
            ];
            for t in &scene.textures {
                let maps = [Some(&t.rgba), t.normal.as_ref(), t.orm.as_ref()];
                all.push((t.name.clone(), maps.into_iter().flatten().flat_map(|i| i.as_raw().iter().copied()).collect()));
            }
            all
        };
        let plain = build();
        let jobs: Vec<Vec<u8>> = jobs(&root, 4, Season::Autumn, Some(Mode::Strips)).iter().map(|j| postcard::to_allocvec(&(j, Vec::<(PathBuf, precook::Bytes)>::new())).unwrap()).collect();
        for made in render::par::map(jobs.len(), |i| worker(&jobs[i]).unwrap()) { precook::keep(&made).unwrap(); }
        let ahead = build();
        assert_eq!(plain.len(), ahead.len());
        for (a, b) in plain.iter().zip(&ahead) { assert!(a == b, "{} differs: {} and {} bytes", a.0, a.1.len(), b.1.len()); }
        precook::forget("texture/"); // tuft.png's failure
        assert!(!precook::left("sideways/"), "something made ahead was not taken");
    }
}
