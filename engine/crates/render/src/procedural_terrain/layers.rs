use super::*;

/// A palette and its optional distant representations, applied in shader order.
#[derive(Default)]
pub struct TerrainLayers<'a> {
    pub palette: vegetation_style::VegetationStyle,
    pub regions: Option<(
        &'a crate::regions::Regions,
        Vec<vegetation_style::GroundStyle>,
    )>,
    pub forest: Option<ForestBand>,
    pub grass: Option<GrassProxy>,
}

pub struct ForestBand {
    pub centre: [f32; 2],
    pub start: f32,
    pub end: f32,
    pub density: f32,
}

pub struct GrassProxy {
    pub radius: f32,
    pub tint: [f32; 3],
}

impl TerrainLayers<'_> {
    /// Reserve once and derive the far forest from the same palette and slopes.
    pub fn build(
        self,
        scene: &mut Scene,
        capacity: u32,
        material: u32,
        seed: u32,
        style: terrain_field::Style,
    ) -> TerrainSpec {
        let spec = reserve(scene, capacity, material, seed, style);
        vegetation_style(scene, material, &self.palette);
        if let Some((regions, grounds)) = self.regions {
            region_ground(scene, material, regions, &grounds);
        }
        if let Some(f) = self.forest {
            far_forest_handover(
                scene,
                material,
                f.centre,
                f.start,
                f.end,
                f.density,
                &self.palette.forest,
            );
            far_forest_slopes(scene, material, style.forest_slopes);
        }
        if let Some(g) = self.grass {
            grass_proxy(scene, material, g.radius, g.tint);
        }
        spec
    }
}

#[test]
fn forest_and_grass_share_the_reserved_material() {
    let mut scene = Scene::default();
    let m = scene.add_material(Material {
        tint: [1.; 3],
        layer: -1,
        roughness: 1.,
        flags: 0,
        scale: 1.,
        metal: 0.,
    });
    let layers = TerrainLayers {
        forest: Some(ForestBand {
            centre: [2., 3.],
            start: 10.,
            end: 20.,
            density: 0.5,
        }),
        grass: Some(GrassProxy {
            radius: 5.,
            tint: [0.2, 0.3, 0.4],
        }),
        ..Default::default()
    };
    let spec = layers.build(&mut scene, 1, m, 42, Default::default());
    let first = style_block(&mut scene, m);
    assert_eq!(spec.seed, 42);
    assert_eq!(scene.materials[first + 2].scale, 20.);
    assert_eq!(scene.materials[first + 7].tint[1], 5.);
}
