//! Shared by the native and web stage builders, after adding all materials.
#[path = "skyline.rs"]
mod skyline;

use render::Scene;
use sideways::stage::Stage;

pub(super) fn finish(scene: &mut Scene, stage: &Stage, ground: &[u32]) {
    let seed = stage.noise_seed as u32;
    let season = stage.vegetation.season;
    scene.sky_backdrop = Some(Box::new(move |w, h, rgba, angle, horizon, sun| {
        skyline::paint(seed, season, w, h, rgba, angle, horizon, sun)
    }));
    if stage.vegetation.ground_snow() > 0.0 {
        // The weather shader defaults to snow on every material. Restrict
        // the winter layer to the terrain and stone, sparing the audience,
        // signage, road and modelled foliage. Retain the other weather maps.
        scene.material_layers.resize(scene.materials.len(), Default::default());
        for (i, layer) in scene.material_layers.iter_mut().enumerate() {
            if !ground.contains(&(i as u32)) {
                layer.snow = 0.0;
            }
        }
    }
}
