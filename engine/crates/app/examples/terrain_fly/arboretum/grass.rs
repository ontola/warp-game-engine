//! Stream just the ground below the GPU meadow. Keep the samples snapped to
//! the world grid so a new window does not reseed or move the blades.
use super::{Frame, Scene, Vec2, terrain_field};
use render::{
    foliage_assembly::MeadowBladeBudget,
    forest_field, procedural_terrain,
    meadow_data::{MeadowField, MeadowGeometry},
};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const SIDE: u32 = 128;
const HALF: f32 = SIDE as f32 * 0.5;
// Give the terrain time to take over even at shallow viewing angles.
// The same interval drives blade colour, contact and the ground material.
const FADE: [f32; 2] = [12., 36.];
const STEP: f32 = 13.;

struct Ground {
    centre: Vec2,
    // height and minimum cover in this patch
    points: Vec<[f32; 2]>,
}

impl Ground {
    fn sample(seed: u32, style: terrain_field::Style, centre: Vec2) -> Self {
        let centre = centre.round();
        let mut points = Vec::with_capacity((SIDE * SIDE) as usize);
        for j in 0..SIDE {
            for i in 0..SIDE {
                let p = centre - HALF + Vec2::new(i as f32, j as f32);
                let s = terrain_field::eval(p.x, p.y, forest_field::CUT, seed, &style);
                let threshold = if s.rock > 0.42
                    || s.water > 0.01
                    || s.scree > 0.5
                    || s.snow > 0.3
                    || s.up < 0.72
                {
                    2.
                } else {
                    procedural_terrain::meadow_threshold(p, seed)
                };
                points.push([s.pos.y, threshold]);
            }
        }
        Self { centre, points }
    }
    fn origin(&self) -> [f32; 2] {
        (self.centre - HALF).to_array()
    }
    fn samples(&self, cover: f32) -> Vec<[f32; 4]> {
        self.points
            .iter()
            .map(|&[height, threshold]| {
                if cover > threshold {
                    [height, 100., 1., 0.]
                } else {
                    [0.; 4]
                }
            })
            .collect()
    }
}

pub struct Grass {
    ground: Ground,
    cover: f32,
    pending: Option<Receiver<Ground>>,
}

impl Grass {
    pub fn load(
        scene: &mut Scene,
        seed: u32,
        style: terrain_field::Style,
        centre: Vec2,
        dry: f32,
    ) -> Result<Self, String> {
        let ground = Ground::sample(seed, style, centre);
        let field = MeadowField {
            origin: ground.origin(),
            cell: 1.,
            width: SIDE,
            height: SIDE,
            samples: ground.samples(0.),
            seed,
            growth: 0.56,
            dry_season: dry,
            radius: FADE[1],
            fade_start: FADE[0],
            geometry: MeadowGeometry::cook_windswept(
                seed as u64,
                dry,
                MeadowBladeBudget::Blades120,
            )?,
        };
        field.validate()?;
        scene.meadow = Some(field);
        scene.spatial_vegetation_aa = true;
        Ok(Self {
            ground,
            cover: 0.,
            pending: None,
        })
    }
    pub fn update(
        &mut self,
        frame: &mut Frame,
        scene: &mut Scene,
        material: u32,
        seed: u32,
        style: terrain_field::Style,
        centre: Vec2,
        cover: f32,
    ) -> Result<(), String> {
        if let Some(renderer) = frame.renderer()
            && let Some(at) = procedural_terrain::meadow_proxy(
                scene, material, FADE, cover, renderer.debug_options(),
            )
        {
            renderer.update_materials(frame.gpu, at, &scene.materials[at..=at])?;
        }
        let mut upload = cover != self.cover;
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(next) => {
                    self.ground = next;
                    self.pending = None;
                    upload |= cover > 0.;
                }
                Err(TryRecvError::Disconnected) => return Err("Grass sampling stopped".into()),
                Err(TryRecvError::Empty) => {}
            }
        }
        if upload {
            let gpu = frame.gpu;
            if let Some(renderer) = frame.renderer_mut() {
                renderer.update_meadow_ground(
                    gpu,
                    self.ground.origin(),
                    &self.ground.samples(cover),
                )?;
                self.cover = cover;
            }
        }
        if cover > 0.
            && self.pending.is_none()
            && centre.distance_squared(self.ground.centre) > STEP * STEP
        {
            let (tx, rx) = channel();
            super::super::background(move || {
                let _ = tx.send(Ground::sample(seed, style, centre));
            });
            self.pending = Some(rx);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coverage_reuses_world_samples_and_turns_off_for_inspection() {
        let sample = |x| Ground::sample(115, terrain_field::Style::swiss(), Vec2::new(x, 0.));
        let a = sample(0.);
        let b = sample(STEP);
        assert!(a.samples(0.).iter().all(|s| s[2] == 0.));
        assert!(a.samples(0.8).iter().any(|s| s[2] > 0.));
        let n = SIDE as usize;
        let shift = STEP as usize;
        for (u, v) in a.points.chunks_exact(n).zip(b.points.chunks_exact(n)) {
            assert_eq!(u[shift..], v[..n - shift]);
        }
    }
}
