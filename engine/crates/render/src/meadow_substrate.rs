//! Coarse material continuity beneath/farther than the directional meadow.
//!
//! The default path is an albedo approximation, not additional geometry.
//! Analytic basal contact can attenuate terrain diffuse skylight and, when
//! requested by the game, direct diffuse sun at occupied roots.
//! Fine source material and rest top-view geometric coverage are reduced once
//! per field. Coverage does not model runtime growth, wind or projected view.
//! Terrain still supplies its actual normal, roughness and lighting;
//! the unoccupied fraction retains its original moss/needle/soil material.

use crate::meadow_data::{MeadowField, MeadowGeometry, ROOT_CELL, VARIANTS};
use bytemuck::{Pod, Zeroable};
use glam::{Vec3, Vec4};

/// Explicit on/off permits a substrate-only material diagnostic. With no
/// recognized override the existing aggregate-dependent default is retained.
pub(crate) fn enabled(aggregate: bool, setting: Option<&str>) -> bool {
    match setting { Some("1") => true, Some("0") => false, _ => aggregate }
}

/// An explicit opt-in preserves the original strength for scenes with no preference.
pub(crate) fn contact_strength(scene: f32, setting: Option<&str>) -> f32 {
    if !scene.is_finite() { return 0.0; }
    match setting {
        Some("1") if scene == 0.0 => 0.35,
        None | Some("scene" | "1") => scene.clamp(0.0, 0.7),
        _ => 0.0,
    }
}

const ALBEDO: u32 = 1;
const CONTACT_SUN: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Uniform {
    /// Feature bits (0: albedo, 1: diffuse sun contact), seed, top-coverage bits, contact strength bits.
    pub control: [u32; 4],
    /// Fine source area-weighted linear RGB (including blade-height pigment),
    /// then roughness. No sun/sky/shadow, world tint or season applied twice.
    pub leaf_base: [f32; 4],
    /// Actual immutable meadow terrain footprint, minXZ/maxXZ.
    pub field_bounds: [f32; 4],
    /// Retained-root fraction, analytic basal radius, fixed anchor radius,
    /// maximum grown/wind blade reach used for a conservative road setback.
    pub contact: [f32; 4],
}

impl Uniform {
    /// Keep the existing rest top-view estimate, scaling its expected occupied
    /// mass for whole-patch removal. This is not an exact overlapping-patch
    /// union or a new growth-dependent optical bake. Actual source and far
    /// geometry share their deterministic retained root set independently.
    pub(crate) fn with_debug(mut self, options: crate::debug_settings::DebugRenderOptions) -> Self {
        if !self.needs_shading() { return self; }
        if !options.draws_meadow() { self.control[0] = 0; self.control[3] = 0; }
        self.control[2] = (f32::from_bits(self.control[2]) * options.meadow_density).to_bits();
        self.contact[0] = options.meadow_density;
        self.contact[1] = (self.contact[1] * (0.85 + 0.15 * options.meadow_size_scale))
            .min(ROOT_CELL * 0.96 - 0.0001);
        self.contact[3] *= options.meadow_size_scale;
        self.control[3] = (f32::from_bits(self.control[3])
            * (2.0 * options.meadow_size_scale / (1.0 + options.meadow_size_scale))).clamp(0.0, 0.7).to_bits();
        for (color, multiplier) in self.leaf_base[..3].iter_mut().zip(options.meadow_color_multiplier) {
            *color *= multiplier;
        }
        self
    }

    pub(crate) fn with_contact_sun(mut self, enabled: bool) -> Self {
        self.control[0] &= !CONTACT_SUN;
        if enabled && self.control[3] != 0 { self.control[0] |= CONTACT_SUN; }
        self
    }

    pub(crate) fn albedo_enabled(&self) -> bool { self.control[0] & ALBEDO != 0 }

    pub(crate) fn contact_sun_enabled(&self) -> bool { self.control[0] & CONTACT_SUN != 0 }

    /// A contact-only scene must retain terrain meadow shading during specialization.
    pub(crate) fn needs_shading(&self) -> bool {
        self.control[0] != 0 || self.control[3] != 0
    }

    pub(crate) fn from_field(field: Option<&MeadowField>, substrate: bool, strength: f32) -> Result<Self, String> {
        let Some(field) = field.filter(|_| substrate || strength > 0.0) else { return Ok(Self::zeroed()); };
        field.geometry.validate()?;
        let leaf_base = if substrate { source_material(&field.geometry)? } else { [0.0; 4] };
        let coverage = crate::meadow_aggregate::top_coverage(&field.geometry)?;
        if coverage.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
            return Err("invalid meadow substrate geometric coverage".into());
        }
        let mean = coverage.iter().sum::<f32>() / VARIANTS as f32;
        // Match the source generator's road clearance. Windswept rotations preserve
        // distance to the blade anchor. Classic branch deflection needs an allowance.
        let wind_reach = if crate::meadow::meadow_pool_profile(&field.geometry) > 0.5 {
            1.0
        } else {
            let max_angle = field.geometry.branch_pivots.iter().flatten()
                .map(|pivot| pivot[3].abs()).fold(0.0f32, f32::max);
            1.0 + max_angle * 1.5
        };
        let radius = field.geometry.max_anchor_radius.max(0.08).min(ROOT_CELL * 0.96 - 0.0001);
        let blade_reach = field.geometry.max_blade_radius * field.growth * 1.3 * wind_reach;
        Ok(Self { control: [u32::from(substrate), field.seed, mean.to_bits(), strength.to_bits()], leaf_base,
            field_bounds: [field.origin[0], field.origin[1],
                field.origin[0] + field.cell * field.width.saturating_sub(1) as f32,
                field.origin[1] + field.cell * field.height.saturating_sub(1) as f32],
            contact: [1.0, radius, field.geometry.max_anchor_radius, blade_reach] })
    }
}

/// Average only the finest source triangles. Coarse representation choices
/// therefore cannot change the substrate palette. Keep the same per-vertex
/// height pigment as meadow_vs; linear barycentric interpolation integrates
/// exactly to the three corner values' mean on each triangle.
fn source_material(geometry: &MeadowGeometry) -> Result<[f32; 4], String> {
    let mut sum = [0.0f64; 4];
    let mut area = 0.0f64;
    for variant in 0..VARIANTS {
        let [first, count] = geometry.lod_ranges[variant][0];
        for triangle in geometry.vertices[first as usize..(first + count) as usize].chunks_exact(3) {
            let points: [Vec3; 3] = std::array::from_fn(|i| Vec3::from_slice(&triangle[i].position));
            let weight = f64::from((points[1] - points[0]).cross(points[2] - points[0]).length());
            if weight <= 1e-20 { continue; }
            let mut color = Vec4::ZERO;
            for vertex in triangle {
                let height = (vertex.position[1] / geometry.max_tuft_height.max(0.001)).clamp(0.0, 1.0);
                let tint = Vec3::new(0.91, 0.94, 0.86).lerp(Vec3::new(1.10, 1.04, 0.98), height);
                color += (Vec3::from_slice(&vertex.color) * tint).extend(vertex.color[3]) / 3.0;
            }
            for (total, value) in sum.iter_mut().zip(color.to_array()) { *total += f64::from(value) * weight; }
            area += weight;
        }
    }
    if area <= 1e-20 || !area.is_finite() || sum.iter().any(|v| !v.is_finite()) {
        return Err("meadow substrate needs finite nondegenerate source triangles".into());
    }
    Ok(sum.map(|value| (value / area) as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meadow_data::{GpuMeadowVertex, LODS};

    fn geometry() -> MeadowGeometry {
        let vertices = [[0.0, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.2]]
            .map(|p| GpuMeadowVertex {
                position: [p[0], p[1], p[2], 0.0], normal: [0.0, 1.0, 0.0, 0.0],
                color: [0.2, 0.4, 0.1, 0.9], anchor: [0.0; 4],
            }).to_vec();
        MeadowGeometry {
            vertices, mown_turf: false, variant_patch_metres: 0.0, lod_ranges: [[[0, 3]; LODS]; VARIANTS], lod_errors: [[0.0; LODS]; VARIANTS],
            branch_pivots: [[[0.0; 4]; 4]; VARIANTS], max_tuft_radius: 0.3, max_tuft_height: 1.0,
            max_anchor_radius: 0.3, max_blade_radius: 0.3,
        }
    }

    fn field() -> MeadowField {
        MeadowField {
            origin: [0.0; 2], cell: 2.0, width: 2, height: 2,
            samples: vec![[0.0, 10.0, 1.0, 0.0]; 4], seed: 123,
            growth: 1.0, dry_season: 0.0, radius: 100.0, fade_start: 80.0,
            geometry: geometry(),
        }
    }

    #[test]
    fn uniform_is_four_vec4_and_disabled_is_exact_zero() {
        assert_eq!(std::mem::size_of::<Uniform>(), 64);
        assert_eq!(std::mem::offset_of!(Uniform, leaf_base), 16);
        assert_eq!(std::mem::offset_of!(Uniform, field_bounds), 32);
        assert_eq!(std::mem::offset_of!(Uniform, contact), 48);
        assert_eq!(Uniform::from_field(None, true, 0.0).unwrap(), Uniform::zeroed());
        assert_eq!(Uniform::zeroed().with_debug(Default::default()), Uniform::zeroed());
        let mut disabled = field();
        disabled.geometry.vertices.clear();
        assert_eq!(Uniform::from_field(Some(&disabled), false, 0.0).unwrap(), Uniform::zeroed());
        assert!(Uniform::from_field(Some(&disabled), true, 0.0).is_err());
    }

    #[test]
    fn live_meadow_edits_preserve_default_bytes_and_share_tint_count_endpoints() {
        let base=Uniform::from_field(Some(&field()),true,0.0).unwrap();
        let defaults=crate::debug_settings::DebugRenderOptions::default();
        assert_eq!(bytemuck::bytes_of(&base),bytemuck::bytes_of(&base.with_debug(defaults)));
        let edited=base.with_debug(crate::debug_settings::DebugRenderOptions {
            meadow_density:0.25,meadow_color_multiplier:[0.0,0.5,2.0],..defaults
        });
        assert_eq!(&edited.control[..2],&base.control[..2]);
        assert_eq!(f32::from_bits(edited.control[2]),f32::from_bits(base.control[2])*0.25);
        assert_eq!(edited.leaf_base,[0.0,base.leaf_base[1]*0.5,base.leaf_base[2]*2.0,base.leaf_base[3]]);
        let empty=base.with_debug(crate::debug_settings::DebugRenderOptions {meadow_density:0.0,..defaults});
        assert_eq!(empty.control[0],0);
        assert_eq!(f32::from_bits(empty.control[2]),0.0);
        assert_eq!(base.with_debug(crate::debug_settings::DebugRenderOptions{meadow_enabled:false,..defaults}).control[0],0);
    }

    #[test]
    fn explicit_substrate_override_is_independent_and_default_tracks_aggregate() {
        for aggregate in [false, true] {
            assert!(enabled(aggregate, Some("1")));
            assert!(!enabled(aggregate, Some("0")));
            assert_eq!(enabled(aggregate, None), aggregate);
            assert_eq!(enabled(aggregate, Some("unrecognized")), aggregate);
        }
        // Enabling the switch does not invent material for a scene without
        // meadow data. Renderer stores the actual constructed uniform state.
        assert_eq!(Uniform::from_field(None, enabled(false, Some("1")), 0.0).unwrap().control[0], 0);
    }

    #[test]
    fn contact_strength_obeys_scene_preference_and_explicit_overrides() {
        let default = crate::scene::Scene::default().meadow_contact_ao;
        assert_eq!(contact_strength(default, None), 0.0);
        assert_eq!(contact_strength(default, Some("scene")), 0.0);
        assert_eq!(contact_strength(default, Some("1")), 0.35);
        for setting in [None, Some("scene"), Some("1")] {
            assert_eq!(contact_strength(0.45, setting), 0.45);
            assert_eq!(contact_strength(1.0, setting), 0.7);
            assert_eq!(contact_strength(-1.0, setting), 0.0);
            for invalid in [f32::NAN, f32::NEG_INFINITY, f32::INFINITY] {
                assert_eq!(contact_strength(invalid, setting), 0.0);
            }
        }
        assert_eq!(contact_strength(0.45, Some("0")), 0.0);
        assert_eq!(contact_strength(0.45, Some("invalid")), 0.0);
    }

    #[test]
    fn contact_ao_is_independent_of_substrate_and_respects_live_empty_size_and_density() {
        let base=Uniform::from_field(Some(&field()),true,0.0).unwrap();
        let defaults=crate::debug_settings::DebugRenderOptions::default();
        let field = field();
        for substrate in [false, true] {
            for strength in [0.0, 0.35, 0.60] {
                let configured = Uniform::from_field(Some(&field), substrate, strength).unwrap();
                assert_eq!(configured.control[0], u32::from(substrate));
                assert_eq!(f32::from_bits(configured.control[3]), strength);
                assert_eq!(configured.needs_shading(), substrate || strength > 0.0);
            }
        }
        let ao = Uniform::from_field(Some(&field), false, 0.35).unwrap();
        assert_eq!(ao.leaf_base, [0.0; 4]);
        assert_eq!(bytemuck::bytes_of(&ao),bytemuck::bytes_of(&ao.with_debug(defaults)));
        for options in [crate::debug_settings::DebugRenderOptions{meadow_enabled:false,..defaults},
            crate::debug_settings::DebugRenderOptions{meadow_density:0.0,..defaults}] {
            let empty=ao.with_debug(options);
            assert_eq!(empty.control[0],0);
            assert_eq!(f32::from_bits(empty.control[3]),0.0);
        }
        for density in [0.15,0.55,1.0] {for size in [0.5,1.0,2.0] {
            let edited=ao.with_debug(crate::debug_settings::DebugRenderOptions {
                meadow_density:density,meadow_size_scale:size,..defaults
            });
            assert_eq!(edited.control[0],0,"AO must not enable albedo replacement");
            assert_eq!(edited.contact[0],density);
            // The shader recovers the unscaled rest coverage before applying
            // the actual retained-cell hash, rather than thinning it twice.
            assert!((f32::from_bits(edited.control[2])/density-f32::from_bits(base.control[2])).abs()<1e-7);
            assert!((f32::from_bits(edited.control[3])-0.35*(2.0*size/(1.0+size))).abs()<1e-7);
            assert!(edited.contact[1]>0.0 && edited.contact[1]<=ROOT_CELL*0.96-0.0001);
            assert_eq!(edited.contact[3],ao.contact[3]*size);
        }}
        let strong = Uniform::from_field(Some(&field), false, 0.7).unwrap();
        let large = strong.with_debug(crate::debug_settings::DebugRenderOptions { meadow_size_scale: 2.0, ..defaults });
        assert_eq!(f32::from_bits(large.control[3]), 0.7);
        assert_eq!(Uniform::from_field(None,false,0.35).unwrap(),Uniform::zeroed());
    }

    #[test]
    fn direct_sun_requires_its_own_request_and_active_contact() {
        let field = field();
        assert!(!crate::scene::Scene::default().meadow_contact_sun);
        for substrate in [false, true] {
            for strength in [0.0, 0.55] {
                for sunlight in [false, true] {
                    let settings = Uniform::from_field(Some(&field), substrate, strength).unwrap().with_contact_sun(sunlight);
                    assert_eq!(settings.albedo_enabled(), substrate);
                    assert_eq!(settings.contact_sun_enabled(), sunlight && strength > 0.0);
                    assert!(!settings.with_debug(crate::debug_settings::DebugRenderOptions {
                        meadow_density: 0.0, ..Default::default()
                    }).contact_sun_enabled());
                }
            }
        }
        assert_eq!(Uniform::from_field(None, false, 0.55).unwrap().with_contact_sun(true), Uniform::zeroed());
    }

    #[test]
    fn road_clearance_uses_the_source_profile_wind_envelope() {
        let mut field = field();
        field.growth = 1.2;
        field.geometry.branch_pivots[0][0][3] = 0.8;
        let reach = field.geometry.max_blade_radius * field.growth * 1.3;
        let classic = Uniform::from_field(Some(&field), false, 0.35).unwrap();
        assert_eq!(classic.contact[3], reach * (1.0 + 0.8 * 1.5));
        for vertex in &mut field.geometry.vertices { vertex.anchor[3] = 1.0; }
        let windswept = Uniform::from_field(Some(&field), false, 0.35).unwrap();
        assert_eq!(windswept.contact[3], reach);
        assert_eq!(classic.contact[..3], windswept.contact[..3]);
    }

    #[test]
    fn uniform_keeps_field_seed_and_geometric_gaps_without_double_season_tint() {
        let mut field = field();
        let first = Uniform::from_field(Some(&field), true, 0.0).unwrap();
        assert_eq!(&first.control[..2], &[1, 123]);
        let coverage = f32::from_bits(first.control[2]);
        // A 0.2-by-0.2 triangle occupies only ~10% of one .45m patch.
        assert!((0.08..0.12).contains(&coverage), "actual geometric gaps: {coverage}");
        field.dry_season = 1.0; // Provenance cannot apply the season twice.
        assert_eq!(Uniform::from_field(Some(&field), true, 0.0).unwrap(), first);
        for vertex in &mut field.geometry.vertices { vertex.color[0] *= 0.5; }
        let changed = Uniform::from_field(Some(&field), true, 0.0).unwrap();
        assert_eq!(changed.control, first.control);
        assert!((changed.leaf_base[0] - first.leaf_base[0] * 0.5).abs() < 1e-7);
        assert_eq!(&changed.leaf_base[1..], &first.leaf_base[1..]);
    }

    #[test]
    fn contact_only_specializes_the_terrain_shader_in_both_class_modes() {
        let mut scene = crate::scene::Scene::default();
        scene.add_material(crate::scene::Material {
            tint: [1.0; 3], roughness: 1.0, flags: crate::scene::TERRAIN, layer: -1, scale: 1.0, metal: 0.0,
        });
        let field = field();
        let configured = Uniform::from_field(Some(&field), false, 0.45).unwrap();
        let features = crate::shade_features::ShadeFeatures::for_scene(&scene, false, false, configured.needs_shading());
        let source = crate::wind::shade_source();
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap();
        for class in [0, 1] {
            let mut constants: naga::back::PipelineConstants = features.constants(false, false).into_iter()
                .map(|(key, value)| (key.to_owned(), value)).collect();
            assert_eq!(constants.get("FEATURE_MEADOW"), Some(&1.0));
            constants.insert("SHADE_CLASS".into(), f64::from(class));
            let (specialized, validated) = naga::back::pipeline_constants::process_overrides(
                &module, &info, Some((naga::ShaderStage::Compute, "shade")), &constants,
            ).unwrap();
            let entry = specialized.entry_points.iter().position(|entry| entry.name == "shade").unwrap();
            let uniform = specialized.global_variables.iter().find(|(_, g)| g.name.as_deref() == Some("meadow_substrate")).unwrap().0;
            assert!(!validated.get_entry_point(entry)[uniform].is_empty());
        }
    }

    #[test]
    fn shared_field_has_no_camera_light_or_resource_dependencies() {
        let module = naga::front::wgsl::parse_str(include_str!("shaders/meadow_field.wgsl")).unwrap();
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap();
        assert!(module.global_variables.is_empty());
        for name in ["meadow_material_tint", "meadow_habitat_coverage", "meadow_patch_retained",
            "meadow_root_fraction", "meadow_contact_cover"] {
            assert!(module.functions.iter().any(|(_, function)| function.name.as_deref() == Some(name)));
        }
    }

    #[test]
    fn contact_ao_shared_consumers_validate_and_match_uniform_layout() {
        for source in [crate::meadow::generate_source(),crate::meadow::shader_source(),
            crate::meadow::aggregate_resolve_source(),crate::meadow_brick_field::shader_source(),
            crate::wind::shade_source(),crate::grass::shader_source(),crate::far_grass::shader_source(),
            crate::voxel_forest::shader_source()] {
            let module=naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|error|panic!("{}",error.emit_to_string(&source)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(),naga::valid::Capabilities::all())
                .validate(&module).unwrap_or_else(|error|panic!("{}",error.emit_to_string(&source)));
            if let Some((_,ty))=module.types.iter().find(|(_,ty)|ty.name.as_deref()==Some("MeadowSubstrate")) {
                let naga::TypeInner::Struct{members,span}=&ty.inner else {panic!("uniform struct")};
                assert_eq!(*span,std::mem::size_of::<Uniform>() as u32);
                assert_eq!(members.iter().map(|m|m.offset).collect::<Vec<_>>(),[0,16,32,48]);
            }
            let contact=module.functions.iter().find(|(_,f)|f.name.as_deref()==Some("meadow_contact_cover")).unwrap().1;
            for name in ["meadow_patch_retained","meadow_root_fraction"] {
                let handle=module.functions.iter().find(|(_,f)|f.name.as_deref()==Some(name)).unwrap().0;
                assert!(contact.expressions.iter().any(|(_,e)|matches!(e,naga::Expression::CallResult(h) if *h==handle)));
            }
        }
        let shade=include_str!("shaders/shade.wgsl");
        // Directional contact belongs only to diffuse sun. Sky and GI retain their
        // separate visibility factors in both ordinary and cached lighting.
        let direct = shade.lines().find(|line| line.trim_start().starts_with("direct=diffuse*sun_e")).unwrap();
        let (diffuse, remainder) = direct.split_once('+').unwrap();
        assert!(diffuse.contains("meadow_ground_sun"));
        assert!(!remainder.contains("meadow_ground_sun"));
        let full = naga::front::wgsl::parse_str(&crate::wind::shade_source()).unwrap();
        let (shade_function, sunlight) = full.functions.iter().find_map(|(_, function)| {
            function.local_variables.iter().find(|(_, local)| local.name.as_deref() == Some("meadow_ground_sun"))
                .map(|(handle, _)| (function, handle))
        }).expect("direct diffuse sun contact factor");
        let reads = shade_function.expressions.iter().filter(|(_, expression)| {
            matches!(expression, naga::Expression::Load { pointer }
                if matches!(shade_function.expressions[*pointer], naga::Expression::LocalVariable(handle) if handle == sunlight))
        }).count();
        assert_eq!(reads, 1, "sun contact must only feed direct diffuse sunlight");
        assert!(shade.contains("sky_irradiance(n)*sky_vis*meadow_ground_sky*meadow_edge.x+bounce*(1.0-sky_vis)"));
        assert!(shade.contains("sky_irradiance(n)*sky_vis*meadow_ground_sky*meadow_edge.x*access"));
        assert!(shade.contains("if FEATURE_MEADOW && (meadow_substrate.control.x & 1u) != 0u"));
        assert!(shade.contains("(meadow_substrate.control.x & 2u) != 0u && view.grass.w < 0.5"));
        assert!(shade.contains("meadow_analytic_sun_enabled() && ((mat_flags >> 16u) & 0x3fffu) == 0u"));
    }

    fn contact_random(cell:[i32;2],salt:u32,seed:u32)->f32 {
        let mut x=(cell[0] as u32).wrapping_mul(0x9e3779b1)
            ^(cell[1] as u32).wrapping_mul(0x85ebca77)^salt.wrapping_mul(0xc2b2ae3d)^seed;
        x^=x>>16;x=x.wrapping_mul(0x7feb352d);x^=x>>15;
        x=x.wrapping_mul(0x846ca68b);x^=x>>16;
        (x>>8) as f32/16777216.0
    }

    fn contact_root(cell:[i32;2],seed:u32)->[f32;2] {
        std::array::from_fn(|axis| (cell[axis] as f32+(0.5
            +(contact_random(cell,[157,163][axis],seed)*2.0-1.0)*0.04))*ROOT_CELL)
    }

    /// CPU support oracle, using a deliberately wider neighbourhood to prove
    /// the bounded shader scan omits only zero-valued kernels. No rendered
    /// image or geometric grass coverage is inferred from this approximation.
    fn contact_cover(receiver: [f32; 2], offset: [f32; 2], seed: u32, density: f32, radius: f32, padding: i32) -> [f32; 2] {
        use glam::Vec2;
        let receiver = Vec2::from_array(receiver);
        let offset = Vec2::from_array(offset);
        let midpoint = receiver + 0.5 * offset;
        let roundoff = 8.0 * f32::EPSILON * (midpoint.abs().max_element() + ROOT_CELL);
        let support_limit = ROOT_CELL * 0.96 - 0.0001 - roundoff - 0.5 * offset.abs().max_element();
        let r = radius.min(support_limit);
        if density <= 0.0 || r <= 0.0 { return [0.0; 2]; }
        let first = (midpoint / ROOT_CELL - 0.5).floor().as_ivec2();
        let mut gaps = [1.0; 2];
        for dz in -padding..2 + padding {
            for dx in -padding..2 + padding {
                let cell = [first.x + dx, first.y + dz];
                if density < 1.0 && contact_random(cell, 191, seed) >= density { continue; }
                let root = Vec2::from_array(contact_root(cell, seed));
                let delta = receiver - root;
                for (gap, sample_delta) in gaps.iter_mut().zip([delta, delta + offset]) {
                    let d2 = sample_delta.length_squared();
                    let t = ((d2 - 0.0625 * r * r) / (r * r - 0.0625 * r * r)).clamp(0.0, 1.0);
                    let footprint = 1.0 - t * t * (3.0 - 2.0 * t);
                    *gap *= 1.0 - 0.8 * footprint;
                }
            }
        }
        gaps.map(|gap| 1.0 - gap)
    }

    #[test]
    fn contact_four_root_support_matches_wide_oracle_and_is_continuous_at_cell_seams() {
        let radius = ROOT_CELL * 0.96 - 0.0001;
        for offset in [[0.0, 0.0], [-0.08, 0.0], [0.08, 0.0], [0.0, 0.08], [0.08, -0.08], [-0.08, 0.08]] {
            for seed in [0, 123, u32::MAX] {
                for cell in [-6000, -7, 0, 9, 6000] {
                    for z in 0..17 {
                        for x in 0..17 {
                            let p = [(cell as f32 + x as f32 / 16.0) * ROOT_CELL, (cell as f32 + z as f32 / 16.0) * ROOT_CELL];
                            for density in [0.15, 0.55, 1.0] {
                                let bounded = contact_cover(p, offset, seed, density, radius, 0);
                                assert_eq!(bounded, contact_cover(p, offset, seed, density, radius, 3),
                                    "missing root at {p:?}, offset={offset:?}, seed={seed}");
                                if offset == [0.0; 2] { assert_eq!(bounded[0], bounded[1]); }
                            }
                        }
                    }
                }
            }
            for cell in -12..12 {
                for z in [-0.1, 0.3, 1.7] {
                    let x = (cell as f32 + 0.5) * ROOT_CELL - 0.5 * offset[0];
                    let left = contact_cover([x - 1e-5, z], offset, 123, 0.55, radius, 0);
                    let right = contact_cover([x + 1e-5, z], offset, 123, 0.55, radius, 0);
                    for (l, r) in left.into_iter().zip(right) { assert!((l - r).abs() < 0.001, "lattice boundary jump"); }
                }
            }
        }
    }

    #[test]
    fn contact_retains_real_cell_gaps_and_density_is_monotone_without_camera_inputs() {
        let mut empty_centres=0;
        let mut occupied_centres=0;
        for z in -16..16 {for x in -16..16 {
            let cell=[x,z];let p=contact_root(cell,123);
            let values=[0.0,0.15,0.55,1.0].map(|d|contact_cover(p,[0.0; 2],123,d,0.38,0)[0]);
            assert_eq!(values[0],0.0);
            assert!(values.windows(2).all(|v|v[0]<=v[1]));
            // Radius .38 is below minimum neighbour-root separation .414:
            // a deleted centre is exactly undarkened, not uniformly tinted.
            if contact_random(cell,191,123)<0.55 {
                assert!((values[2]-0.8).abs()<1e-6);occupied_centres+=1;
            } else {assert_eq!(values[2],0.0);empty_centres+=1;}
        }}
        assert!(empty_centres>100 && occupied_centres>100);
    }

    #[test]
    fn material_preserves_linear_rgb_roughness_and_source_height_gradient() {
        let mut g = geometry();
        let ground = source_material(&g).unwrap();
        for (actual, expected) in ground.into_iter().zip([0.182, 0.376, 0.086, 0.9]) {
            assert!((actual - expected).abs() < 1e-6);
        }
        for vertex in &mut g.vertices { vertex.position[1] = 1.0; }
        let tip = source_material(&g).unwrap();
        for (actual, expected) in tip.into_iter().zip([0.22, 0.416, 0.098, 0.9]) {
            assert!((actual - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn coarse_material_does_not_change_source_palette_and_degenerate_is_rejected() {
        let mut g = geometry();
        let expected = source_material(&g).unwrap();
        let mut coarse = g.vertices.clone();
        for vertex in &mut coarse { vertex.color = [1.0; 4]; }
        g.vertices.extend(coarse);
        for variant in 0..VARIANTS { for lod in 1..LODS { g.lod_ranges[variant][lod] = [3, 3]; } }
        assert_eq!(source_material(&g).unwrap(), expected);
        for vertex in &mut g.vertices[..3] { vertex.position = [0.0; 4]; }
        assert!(source_material(&g).is_err());
    }

    #[test]
    fn material_is_weighted_by_actual_triangle_area() {
        let mut g = geometry();
        let mut large = g.vertices.clone();
        for vertex in &mut large {
            vertex.position[0] *= 2.0; vertex.position[2] *= 2.0;
            vertex.color = [0.8, 0.2, 0.5, 0.6];
        }
        g.vertices.extend(large);
        g.lod_ranges = [[[0, 6]; LODS]; VARIANTS];
        let actual = source_material(&g).unwrap();
        let expected = [(0.2 + 4.0 * 0.8) / 5.0 * 0.91,
            (0.4 + 4.0 * 0.2) / 5.0 * 0.94,
            (0.1 + 4.0 * 0.5) / 5.0 * 0.86, (0.9 + 4.0 * 0.6) / 5.0];
        for (a, b) in actual.into_iter().zip(expected) { assert!((a - b).abs() < 1e-6); }
    }
}
