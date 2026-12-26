//! What the app's modules know as `fly`: terrain_fly's world, planned and
//! asked exactly as on the PC ([`real::Fly`]), but shown as the plain meshes
//! of [`crate::land_mesh`], which the low tier can draw.
#[path = "../../../../engine/crates/app/examples/terrain_fly.rs"]
#[allow(dead_code, private_interfaces)]
mod real;
pub(crate) use real::{DEFAULT_STYLE, Extra, World};
use app::{Draw, Frame};
use glam::{Vec2, Vec3};
use render::{Lighting, Scene};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Height and crown radius of the swiss flora, in its order (spruce, pine,
/// broadleaf, juniper, shrub): what `Fly::measure_trees` finds, without
/// loading the plants themselves. Print them again with RW_TREE_SIZES=1.
const TREE_SIZES: [[f32; 2]; 5] = [[16.05, 3.57], [15.19, 3.61], [12.37, 4.78], [1.84, 1.40], [1.68, 1.24]];

type Ready = Result<(render::Renderer, Lighting, Option<Extra>), String>;

pub(crate) struct Fly { real: real::Fly, building: Option<Receiver<Ready>> }

impl std::ops::Deref for Fly { type Target = real::Fly; fn deref(&self) -> &real::Fly { &self.real } }
impl std::ops::DerefMut for Fly { fn deref_mut(&mut self) -> &mut real::Fly { &mut self.real } }

impl Fly {
    pub(crate) fn unbuilt(seed: u32, style: usize, world: World) -> Self { Self { real: real::Fly::unbuilt(seed, style, world), building: None } }

    pub(crate) fn measure_trees(&self, _wait: bool) {
        if std::env::var_os("RW_TREE_SIZES").is_some() {
            self.real.measure_trees(true);
            eprintln!("tree sizes: {:?}", self.real.tree_sizes.get());
        } else { let _ = self.real.tree_sizes.set(TREE_SIZES.to_vec()); }
    }

    /// The forest is one mesh a tile: a tree in it cannot fall.
    pub(crate) fn fell(&mut self, _foot: Vec3, _away: Vec3) -> bool { false }

    /// Build the land and its renderer off the frame, once the GPU is known.
    pub(crate) fn rebuild(&mut self) -> Result<(), String> {
        let gpu = self.gpu.clone().ok_or("the land needs the headset's GPU")?;
        self.bake_track();
        let (seed, style, lands) = (self.seed, self.style(), self.lands());
        let (sun, centre) = (real::sun_degrees(&real::environment(self.real.style)), Vec2::new(self.pos.x, self.pos.z));
        let world = self.current_track().cloned().ok_or("no land")?;
        let sizes = self.real.tree_sizes.clone();
        let extra = self.scene_extra.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || { let _ = tx.send((|| -> Ready {
            let started = web_time::Instant::now();
            let mut scene = Scene::default();
            scene.graphics.forward_lit = true;
            // The cockpit alone is 134,000 triangles as made: a Quest 2 has
            // room for some 250,000 an eye.
            let number = |name: &str, or: f32| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
            scene.graphics.forward_error_m = number("RW_QUEST_ERROR_M", 0.002);
            scene.graphics.forward_error_px = number("RW_QUEST_ERROR_PX", 2.0);
            // Under a pixel either side of the middle: gone.
            scene.graphics.minimal_min_angle = number("RW_QUEST_MIN_ANGLE", 0.0014);
            crate::land_mesh::Land { seed, style, world: &world, lands, sizes: sizes.get().map_or(&[], Vec::as_slice), centre }.build(&mut scene);
            let mut light = sky(&mut scene, sun)?;
            let mut extra = extra.map(|add| add(&mut scene));
            if let Some(Ok(layout)) = extra.as_mut().and_then(|e| e.downcast_mut::<Result<crate::rig::Layout, String>>()) {
                // Its people and its scattered debris are drawn by passes the
                // low tier has not.
                layout.people = None;
                crate::far::add_blocks(&mut scene, &layout.blocky());
                if let Some(lamps) = layout.lamps() { crate::far::vanish(&mut scene, lamps); }
                layout.remesh(&scene);
            }
            scene.crowd = None;
            scene.debris = None;
            light.taa = 0.0;
            let built = started.elapsed().as_secs_f32();
            let renderer = render::Renderer::new(&gpu, &scene, &light);
            if !renderer.low_tier() { return Err("this scene does not suit the low tier".into()); }
            renderer.prepare_explosions(&gpu)?;
            eprintln!("scene: {} vertices, {} instances, {} materials in {built:.1} s, renderer in {:.1} s", scene.vertices.len(), scene.instances.len(), scene.materials.len(), started.elapsed().as_secs_f32() - built);
            Ok((renderer, light, extra))
        })()); });
        self.building = Some(rx);
        Ok(())
    }

    pub(crate) fn draw(&mut self, frame: &mut Frame) -> Result<Draw, String> {
        match self.building.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(ready)) => {
                let (renderer, light, extra) = ready?;
                frame.set_renderer(renderer);
                (self.building, self.real.extra, self.real.light, self.real.warmed) = (None, extra, light, true);
            }
            Some(Err(TryRecvError::Disconnected)) => return Err("the land failed to build".into()),
            _ => {}
        }
        let mut light = self.light.clone();
        light.time = self.seconds.unwrap_or_default() as f32;
        Ok(Draw { cameras: self.views.first().copied().into_iter().collect(), light, hud: render::hud::HudDrawList::new(frame.size) })
    }
}

/// terrain_fly's sky and haze.
fn sky(scene: &mut Scene, sun: (f32, f32)) -> Result<Lighting, String> {
    use render::atmosphere::{Atmosphere, AtmosphereCache, BakeQuality, SolarState};
    let mut light = Lighting::default();
    let atmosphere = Atmosphere { ground_albedo: glam::DVec3::splat(0.25), ..Default::default() };
    AtmosphereCache::default().get_or_bake(&atmosphere, SolarState::from_degrees(sun.0 as f64, sun.1 as f64)?, BakeQuality::default())?.apply(scene, &mut light);
    light.fog_density = 0.00005;
    light.fog_end = 60000.0;
    Ok(light)
}
