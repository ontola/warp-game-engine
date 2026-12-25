//! Rest source for the reference-backed windswept meadow profile.
//!
//! Technique/parameters: SimonDev Quick_Grass, commit
//! 6b56164272f213e353a4045d1439d071d5a968cd (MIT; see repository attribution).
//! The demo's dimensions are uniformly scaled by .4 for Sideways. The recipe
//! has six segments near and one beyond, and 40/60/120 blades. Only where a
//! blade is thinner than a pixel does a reduced, widened set stand in. Animation belongs to the shared GPU deformation path.

use crate::{foliage_assembly::{self, Limits, MeadowBladeBudget, Parameters},
    meadow_data::{BRANCHES, GpuMeadowVertex, LODS, MeadowGeometry, VARIANTS}};
use glam::{Quat, Vec3};

pub const WIDTH: f32 = 0.04;
pub const SEGMENTS: [usize; LODS] = [6, 1, 1];
/// The last cut keeps one blade in this many: far away the shader draws those
/// wide enough to cover for the rest (`meadow_blade_widening`).
pub const FAR_BLADES: usize = 4;
pub const QUANTIZATION: f32 = 1024.0;

/// Bounded, game-independent forms of the same windswept ribbon. Lean, blade
/// order, segment counts and wind response deliberately remain the reference
/// contract. Tint multiplies BOTH base and tip so shader tip reconstruction
/// stays exact; this is not an independently authored two-colour palette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindsweptRecipe {
    pub height_scale: f32,
    pub width_scale: f32,
    pub tint: [f32; 3],
}
impl Default for WindsweptRecipe {
    fn default() -> Self { Self { height_scale: 1.0, width_scale: 1.0, tint: [1.0; 3] } }
}
impl WindsweptRecipe {
    pub fn validate(self) -> Result<(), String> {
        if !self.height_scale.is_finite() || !(0.35..=1.25).contains(&self.height_scale)
            || !self.width_scale.is_finite() || !(0.75..=1.5).contains(&self.width_scale)
            || self.tint.iter().any(|v| !v.is_finite() || !(0.5..=1.5).contains(v))
        {
            return Err("windswept recipe requires height 0.35..1.25, width 0.75..1.5 and tint 0.5..1.5".into());
        }
        Ok(())
    }
}

/// Shared Rust/WGSL contract. Source anchors are exact binary16-compatible
/// multiples of 1/1024; seed/variant differences are already in those anchors.
pub fn anchor_hash(anchor: [f32; 3], salt: u32) -> u32 {
    let qx = (anchor[0] * QUANTIZATION).round() as i32 as u32;
    let qz = (anchor[2] * QUANTIZATION).round() as i32 as u32;
    let mut x = qx.wrapping_mul(0x9e3779b1) ^ qz.wrapping_mul(0x85ebca77) ^ salt;
    x ^= x >> 16; x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15; x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
fn random(anchor: Vec3, salt: u32) -> f32 {
    (anchor_hash(anchor.to_array(), salt) >> 8) as f32 / 16_777_216.0
}
pub fn lean(anchor: [f32; 3]) -> f32 {
    0.1 + 0.3 * ((anchor_hash(anchor, 0x68bc21eb) >> 8) as f32 / 16_777_216.0)
}

/// Bound the animated fine/coarse surface correspondence using the same
/// normalized (t,s) coordinates, with s in [-.5,.5]. For F=C(t)+sD(t), Fss=0;
/// barycentric Taylor plus Var(t)<=h²/4 and |Cov(t,s)|<=h/4 gives
/// E(h)<=Mtt*h²/8+Mts*h/4 on either strip triangle. Summing fine/coarse E bounds
/// their two-way distance, including different diagonals. The omitted zero-area
/// tip triangle has its image on the retained edge and preserves this mapping.
fn animated_cut_error(height: f32, width: f32, radius: f32, segments: usize) -> f32 {
    let a = 1.875f64; // 1.25 source amplitude times supported 1.5 multiplier
    let l = 0.4f64;
    let width = f64::from(width);
    let mtt = f64::from(height) * (2.0 * (a + 2.0*l) + (a + 2.0*l).powi(2) + 2.0*l)
        + width * (1.0 + 2.0*a + 0.5*a*a);
    // |D'|<=W*(2t+A*(1-t²)); its maximum is A+1/A at t=1/A.
    let mts = width * (a + 1.0/a);
    let error = |h: f64| mtt*h*h/8.0 + mts*h/4.0;
    let bound = (error(1.0/6.0) + error(1.0/segments as f64)).min(2.0*f64::from(radius));
    // Outward conversion plus a small absolute arithmetic allowance.
    (bound + 0.00001) as f32
}

fn blade_palette(dry: f32, base_mix: f32, tip_mix: f32, exposure: f32) -> (Vec3, Vec3, f32) {
    let season = Vec3::ONE.lerp(Vec3::new(0.24 / 0.105, 0.19 / 0.18, 0.075 / 0.039), dry);
    let base = Vec3::new(0.02, 0.075, 0.01).lerp(Vec3::new(0.025, 0.1, 0.01), base_mix);
    let tip = Vec3::new(0.65, 0.8, 0.25).lerp(Vec3::new(0.8, 0.9, 0.4), tip_mix);
    (base * season, tip * season, 0.75 + 0.25 * exposure)
}

/// Mean of meadow_fragment_albedo over the triangular blade at the far
/// cut. The width at height t is proportional to 1-t, so E[AO] = 3/8
/// and E[t^4 AO] = 1/60 + 3/112. The shader applies the local patch tint.
pub(crate) fn mean_albedo(dry: f32) -> Vec3 {
    let (base, tip, shade) = blade_palette(dry, 0.5, 0.5, 0.5);
    (base * 0.375 + (tip - base) * (1. / 60. + 3. / 112.)) * shade
}

#[derive(Clone, Copy)]
struct Blade { anchor: Vec3, height: f32, width: f32, yaw: Quat, lean: f32, branch: usize, base: Vec3, tip: Vec3, shade: f32 }
impl Blade {
    fn new(anchor: Vec3, branch: usize, dry: f32) -> Self {
        let anchor = (anchor * QUANTIZATION).round() / QUANTIZATION;
        // Preserve the descriptor exactly through the atlas RGBA16F payload.
        let height = ((0.6 * (0.75 + 0.75 * random(anchor, 0xb5297a4d)) * QUANTIZATION).round()
            .clamp((0.45 * QUANTIZATION).ceil(), (0.9 * QUANTIZATION).floor())) / QUANTIZATION;
        let (base, tip, shade) = blade_palette(dry, random(anchor, 0x9e3779b9),
            random(anchor, 0x7f4a7c15), random(anchor, 0x94d049bb));
        Self { anchor, height, width: WIDTH, yaw: Quat::from_rotation_y(random(anchor, 0x1b56c4e9) * std::f32::consts::TAU),
            lean: lean(anchor.to_array()), branch, base, tip, shade }
    }
    fn with_recipe(mut self, recipe: WindsweptRecipe) -> Self {
        // Preserve binary16-compatible heights, including exact reference
        // bytes for the neutral recipe. Root positions never scale.
        self.height = (self.height * recipe.height_scale * QUANTIZATION).round() / QUANTIZATION;
        self.width *= recipe.width_scale;
        self.base *= Vec3::from_array(recipe.tint);
        self.tip *= Vec3::from_array(recipe.tint);
        self
    }
    fn vertex(self, t: f32, side: f32) -> GpuMeadowVertex {
        let angle = self.lean * t * t;
        let (sin, cos) = angle.sin_cos();
        let p = Vec3::new(side * self.width * (1.0 - t * t), self.height * t * cos, self.height * t * sin);
        // Analytic derivative of y=Ht*cos(lean*t²), z=Ht*sin(lean*t²).
        let tangent = Vec3::new(0.0, cos - 2.0 * angle * sin, sin + 2.0 * angle * cos).normalize();
        let centre_normal = Vec3::X.cross(tangent).normalize();
        let edge_angle = side * 2.0 * (std::f32::consts::PI * 0.3);
        let n = self.yaw * (centre_normal * edge_angle.cos() + Vec3::X * edge_angle.sin());
        let p = self.anchor + self.yaw * p;
        // The reference's density-one AO is baked once with its pigment.
        // The old small patch-height gradient must not be applied again.
        let rgb = (self.base.lerp(self.tip, t.powi(4)) * self.shade * (0.25 + 0.75 * t * t)).clamp(Vec3::ZERO, Vec3::ONE);
        GpuMeadowVertex { position: [p.x, p.y, p.z, self.branch as f32], normal: [n.x, n.y, n.z, t],
            color: [rgb.x, rgb.y, rgb.z, 0.9], anchor: [self.anchor.x, self.anchor.y, self.anchor.z, self.height] }
    }
}

/// Order blades so that every leading part of them is spread over the patch:
/// each next one is the farthest from all before it.
fn spread(mut blades: Vec<Blade>) -> Vec<Blade> {
    for next in 1..blades.len() {
        let (done, rest) = blades.split_at(next);
        let room = |b: &Blade| done.iter().map(|d| d.anchor.distance_squared(b.anchor)).fold(f32::INFINITY, f32::min);
        let mut best = 0;
        for i in 1..rest.len() { if room(&rest[i]) > room(&rest[best]) { best = i; } }
        blades.swap(next, next + best);
    }
    blades
}

pub(crate) fn cook(seed: u64, dry: f32, budget: MeadowBladeBudget) -> Result<MeadowGeometry, String> {
    cook_recipes(seed, dry, budget, [WindsweptRecipe::default(); VARIANTS], 0.0)
}

pub(crate) fn cook_recipes(seed: u64, dry: f32, budget: MeadowBladeBudget,
    recipes: [WindsweptRecipe; VARIANTS], variant_patch_metres: f32,
) -> Result<MeadowGeometry, String> {
    if !dry.is_finite() || !(0.0..=1.0).contains(&dry) { return Err("invalid windswept season".into()); }
    for recipe in recipes { recipe.validate()?; }
    if !variant_patch_metres.is_finite() || (variant_patch_metres != 0.0 && !(4.0..=64.0).contains(&variant_patch_metres)) {
        return Err("windswept variant patches must be 0 or 4..64 metres".into());
    }
    let mut result = MeadowGeometry { vertices: Vec::new(), mown_turf: false, variant_patch_metres, lod_ranges: [[[0; 2]; LODS]; VARIANTS],
        lod_errors: [[0.0; LODS]; VARIANTS], branch_pivots: [[[0.0; 4]; BRANCHES]; VARIANTS],
        max_tuft_radius: 0.0, max_tuft_height: 0.0, max_anchor_radius: 0.0, max_blade_radius: 0.0 };
    for (variant, salt) in [101u64, 303, 707].into_iter().enumerate() {
        let source = foliage_assembly::generate_meadow_patch_budget(Parameters::meadow_patch(seed ^ salt), budget, Limits::meadow_patch())?;
        let poses = source.branch_transforms()?;
        let mut group_indices = [0usize; BRANCHES];
        let blades: Vec<_> = source.instances.iter().filter_map(|placement| {
            let branch = placement.branch as usize - 1;
            let index = group_indices[branch]; group_indices[branch] += 1;
            if index % 3 != 0 { return None; }
            let anchor = (poses[placement.branch as usize] * placement.rest).transform_point3(Vec3::ZERO);
            Some(Blade::new(anchor, branch, dry).with_recipe(recipes[variant]))
        }).collect();
        if blades.len() != budget.blades() / 3 { return Err("windswept blade budget mismatch".into()); }
        let blades = spread(blades);
        let mut anchors = std::collections::BTreeSet::new();
        for blade in &blades {
            if !anchors.insert(blade.anchor.to_array().map(f32::to_bits)) { return Err("windswept anchor quantization collision".into()); }
            result.max_anchor_radius = result.max_anchor_radius.max(blade.anchor.length());
            // All rest and animated vertices are successive rotations of a
            // root-relative vector of at most this length, even with an angle
            // varying with height. The .001 guard covers cook-time f32 error.
            result.max_blade_radius = result.max_blade_radius.max((blade.height * blade.height + blade.width * blade.width * 0.25).sqrt() + 0.001);
        }
        for branch in 0..BRANCHES { result.branch_pivots[variant][branch] = [0.0, 0.0, 0.0, 1.25]; }
        for (lod, segments) in SEGMENTS.into_iter().enumerate() {
            let first = result.vertices.len() as u32;
            let kept = if lod + 1 == LODS { blades.len() / FAR_BLADES } else { blades.len() };
            for &blade in &blades[..kept] {
                for segment in 0..segments {
                    let a = segment as f32 / segments as f32;
                    let b = (segment + 1) as f32 / segments as f32;
                    let left = blade.vertex(a, -0.5); let right = blade.vertex(a, 0.5);
                    if segment + 1 == segments {
                        result.vertices.extend([left, right, blade.vertex(1.0, 0.0)]);
                    } else {
                        let next_left = blade.vertex(b, -0.5); let next_right = blade.vertex(b, 0.5);
                        result.vertices.extend([left, right, next_left, next_left, right, next_right]);
                    }
                }
            }
            result.lod_ranges[variant][lod] = [first, result.vertices.len() as u32 - first];
        }
    }
    for vertex in &result.vertices {
        result.max_tuft_radius = result.max_tuft_radius.max(vertex.position[0].hypot(vertex.position[2]));
        result.max_tuft_height = result.max_tuft_height.max(vertex.position[1].abs());
    }
    let height = result.vertices.iter().map(|v| v.anchor[3]).fold(0.0f32, f32::max);
    let width = recipes.iter().map(|recipe| WIDTH * recipe.width_scale).fold(0.0f32, f32::max);
    for errors in &mut result.lod_errors { *errors = [0.0,
        animated_cut_error(height, width, result.max_blade_radius, 1),
        animated_cut_error(height, width, result.max_blade_radius, 1)]; }
    result.validate()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn varied_recipes() -> [WindsweptRecipe; VARIANTS] {
        [WindsweptRecipe { height_scale:0.5, width_scale:0.9, tint:[0.98,1.04,0.96] },
            WindsweptRecipe { height_scale:0.7, width_scale:1.4, tint:[0.87,0.96,0.94] },
            WindsweptRecipe { height_scale:1.15, width_scale:1.0, tint:[1.06,1.02,0.94] }]
    }

    #[test]
    fn species_neutral_recipe_preserves_reference_vertices_bit_exactly() {
        // Blade::new is the unchanged pre-species reference constructor.
        // Check the new parameter step independently from the cook wrapper.
        for i in 0..64 {
            for dry in [0.0,0.5,0.8,1.0] {
                let reference = Blade::new(Vec3::new(i as f32*0.003-0.12,0.0,0.29-i as f32*0.007),i%4,dry);
                let neutral = reference.with_recipe(WindsweptRecipe::default());
                for t in (0..=6).map(|n|n as f32/6.0) { for side in [-0.5,0.0,0.5] {
                    assert_eq!(reference.vertex(t,side),neutral.vertex(t,side));
                }}
            }
        }
        let baseline = cook(73,0.8,MeadowBladeBudget::Blades120).unwrap();
        assert_eq!(baseline.variant_patch_metres,0.0);
    }

    #[test]
    fn species_recipes_reject_unsupported_dimensions_tints_and_patch_modes() {
        for value in [f32::NAN,f32::INFINITY,0.0,0.34,1.26] {
            assert!(WindsweptRecipe {height_scale:value,..Default::default()}.validate().is_err());
        }
        for value in [f32::NAN,-1.0,0.74,1.51] {
            assert!(WindsweptRecipe {width_scale:value,..Default::default()}.validate().is_err());
        }
        for value in [f32::NAN,f32::INFINITY,0.49,1.51] {
            assert!(WindsweptRecipe {tint:[1.0,value,1.0],..Default::default()}.validate().is_err());
        }
        for metres in [f32::NAN,f32::INFINITY,-1.0,0.1,3.9,64.1] {
            assert!(cook_recipes(73,0.0,MeadowBladeBudget::Blades120,varied_recipes(),metres).is_err());
        }
        let mut legacy = MeadowGeometry::cook_with_blade_budget(73,0.0,MeadowBladeBudget::Blades120).unwrap();
        legacy.variant_patch_metres=12.0;
        assert!(legacy.validate().unwrap_err().contains("windswept"));
    }

    #[test]
    fn species_keep_source_roots_lod_correspondence_material_contract_and_bounds() {
        let recipes=varied_recipes();
        for budget in [MeadowBladeBudget::Blades120,MeadowBladeBudget::Blades360] {
            let baseline=cook(73,0.8,budget).unwrap();
            let source=cook_recipes(73,0.8,budget,recipes,12.0).unwrap();
            assert_eq!(source.lod_ranges,baseline.lod_ranges);
            assert_eq!(source.branch_pivots,baseline.branch_pivots);
            assert_eq!(source.max_anchor_radius,baseline.max_anchor_radius);
            for (a,b) in source.vertices.iter().zip(&baseline.vertices) {
                assert_eq!(&a.anchor[..3],&b.anchor[..3],"authored variant anchors never scale");
                assert_eq!(a.position[3],b.position[3]);assert_eq!(a.normal,b.normal);
                assert!(a.anchor[3]>0.0 && (a.anchor[3]*QUANTIZATION).fract()==0.0);
            }
            for variant in 0..VARIANTS {
                let mut roots=std::collections::BTreeSet::new();
                for lod in 0..LODS {
                    let [first,count]=source.lod_ranges[variant][lod];
                    let stream=&source.vertices[first as usize..(first+count) as usize];
                    let stride=(SEGMENTS[lod]*2-1)*3;
                    assert_eq!(stream.len()/stride,budget.blades()/3/if lod==2 {FAR_BLADES} else {1});
                    let mut current=std::collections::BTreeSet::new();
                    for blade in stream.chunks_exact(stride) {
                        let root=blade[0];
                        current.insert(root.anchor.map(f32::to_bits));
                        assert!(blade.iter().all(|v|v.anchor==root.anchor));
                        let anchor=Vec3::from_slice(&root.anchor);
                        let original=Blade::new(anchor,root.position[3] as usize,0.0);
                        // Same ratio used by meadow_windswept_tip in WGSL.
                        let original_base=Vec3::new(0.02,0.075,0.01).lerp(Vec3::new(0.025,0.1,0.01),random(anchor,0x9e3779b9));
                        let original_tip=Vec3::new(0.65,0.8,0.25).lerp(Vec3::new(0.8,0.9,0.4),random(anchor,0x7f4a7c15));
                        let base=Vec3::from_slice(&root.color)*4.0;
                        let tip=base*(original_tip/original_base);
                        for vertex in blade {
                            let t=vertex.normal[3];
                            let expected=(base.lerp(tip,t.powi(4))*(0.25+0.75*t*t)).clamp(Vec3::ZERO,Vec3::ONE);
                            assert!((expected-Vec3::from_slice(&vertex.color)).abs().max_element()<5e-7);
                            let relative=Vec3::from_slice(&vertex.position)-anchor;
                            for angle in [-1.875f32,0.0,1.875] {
                                let posed=Quat::from_axis_angle(Vec3::new(0.6,0.0,0.8),angle*t)*relative;
                                assert!(posed.length()<=source.max_blade_radius);
                            }
                        }
                        let expected_height=(original.height*recipes[variant].height_scale*QUANTIZATION).round()/QUANTIZATION;
                        assert_eq!(root.anchor[3],expected_height);
                    }
                    if lod==0 {roots=current;} else if lod==1 {assert_eq!(current,roots);} else {assert!(current.is_subset(&roots));}
                }
            }
            source.validate().unwrap();
        }
    }

    fn species_selector_source() -> String {
        let generate=include_str!("shaders/meadow_generate.wgsl");
        let first=generate.find("fn meadow_source_variant(").unwrap();
        let end=generate[first..].find("fn meadow_generate_cell(").unwrap()+first;
        format!("{}\n{}\n{}",include_str!("shaders/meadow_field.wgsl"),&generate[first..end],r#"
@group(0) @binding(0) var<storage,read_write> output:array<vec4<u32>>;
@compute @workgroup_size(8,8) fn verify(@builtin(global_invocation_id) id:vec3<u32>) {
    if any(id.xy>=vec2<u32>(256u)) {return;}
    let cell=vec2<i32>(id.xy)-vec2<i32>(128);
    let xz=(vec2<f32>(cell)+meadow_root_fraction(cell,73u))*MEADOW_ROOT_CELL;
    output[id.y*256u+id.x]=vec4<u32>(
        meadow_source_variant(cell,xz,73u,3u,0.0),
        meadow_source_variant(cell,xz,73u,3u,12.0),
        meadow_source_variant(cell,xz,74u,3u,12.0),
        meadow_source_variant(cell,xz,73u,1u,12.0));
}
"#)
    }

    #[test]
    fn species_selector_production_shader_validates() {
        let source=species_selector_source();
        let module=naga::front::wgsl::parse_str(&source).unwrap_or_else(|e|panic!("{}",e.emit_to_string(&source)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(),naga::valid::Capabilities::all())
            .validate(&module).unwrap_or_else(|e|panic!("{}",e.emit_to_string(&source)));
    }

    #[test]
    #[ignore = "serial GPU fixture; requires an idle adapter"]
    fn species_selector_gpu_preserves_default_identity_and_coherent_groups() {
        let gpu=crate::Gpu::new().expect("headless GPU");
        let module=crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor {
            label:Some("production species selector"),source:wgpu::ShaderSource::Wgsl(species_selector_source().into()) });
        let pipeline=gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label:Some("species identity oracle"),layout:None,module:&module,entry_point:Some("verify"),
            compilation_options:Default::default(),cache:None });
        let result=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("species identities"),
            size:256*256*16,usage:wgpu::BufferUsages::STORAGE|wgpu::BufferUsages::COPY_SRC,mapped_at_creation:false});
        let read=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("species identity readback"),
            size:result.size(),usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false});
        let group=gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {label:Some("species oracle"),
            layout:&pipeline.get_bind_group_layout(0),entries:&[wgpu::BindGroupEntry {binding:0,resource:result.as_entire_binding()}]});
        let mut encoder=gpu.device.create_command_encoder(&Default::default());
        {let mut pass=encoder.begin_compute_pass(&Default::default());pass.set_pipeline(&pipeline);
            pass.set_bind_group(0,&group,&[]);pass.dispatch_workgroups(32,32,1);}
        encoder.copy_buffer_to_buffer(&result,0,&read,0,result.size());gpu.submit([encoder.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read,|r|r.expect("map species identities"));gpu.wait();
        let bytes=read.slice(..).get_mapped_range().unwrap();let actual:&[[u32;4]]=bytemuck::cast_slice(&bytes);
        let hash=|x:i32,z:i32| {let mut h=(x as u32).wrapping_mul(0x9e3779b1)^(z as u32).wrapping_mul(0x85ebca77)
                ^67u32.wrapping_mul(0xc2b2ae3d)^73u32;
            h^=h>>16;h=h.wrapping_mul(0x7feb352d);h^=h>>15;h=h.wrapping_mul(0x846ca68b);(h^(h>>16))%3};
        let mut counts=[0usize;3];let mut changed_seed=0;let mut mixed_edges=0;let mut hash_edges=0;let mut edges=0;
        for (i,&value) in actual.iter().enumerate() {
            let x=i%256;let z=i/256;
            assert_eq!(value[0],hash(x as i32-128,z as i32-128),"zero mode is exact original cell hash");
            assert!(value[..3].iter().all(|&v|v<3));assert_eq!(value[3],0);
            counts[value[1] as usize]+=1;changed_seed+=usize::from(value[1]!=value[2]);
            for next in [if x<255 {Some(i+1)} else {None},if z<255 {Some(i+256)} else {None}].into_iter().flatten() {
                mixed_edges+=usize::from(value[1]!=actual[next][1]);hash_edges+=usize::from(value[0]!=actual[next][0]);edges+=1;
            }
        }
        assert!(counts.iter().all(|&n|n>actual.len()/10),"all three species present: {counts:?}");
        assert!(changed_seed>actual.len()/4,"independent stage seed changes spatial identities");
        assert!(mixed_edges*8<hash_edges,"coherent patches must remove most cell-scale boundaries");
        eprintln!("species selector: {} cells, counts {counts:?}, mixed neighbour changes {mixed_edges}/{edges}, baseline {hash_edges}/{edges}",actual.len());
    }
    #[test]
    fn windswept_anchor_hash_contract_matches_unsigned_reference_vectors() {
        for (qx, qz, expected) in [(0, 0, 0x484f3259), (-135, 283, 0x564e5b62), (243, -177, 0xab429e71)] {
            assert_eq!(anchor_hash([qx as f32 / 1024.0, 0.0, qz as f32 / 1024.0], 0x68bc21eb), expected);
        }
    }
    #[test]
    fn windswept_reference_formula_endpoints_and_quantized_descriptor() {
        let blade = Blade::new(Vec3::new(-0.13213, 0.0, 0.27631), 2, 0.0);
        for value in [blade.anchor.x, blade.anchor.z, blade.height] { assert_eq!((value * 1024.0).fract(), 0.0); }
        assert!((0.45..=0.9).contains(&blade.height));
        assert!((0.1..=0.4).contains(&blade.lean));
        let root = blade.vertex(0.0, 0.0); let tip = blade.vertex(1.0, 0.0);
        assert_eq!(Vec3::from_slice(&root.position), blade.anchor);
        assert!((Vec3::from_slice(&tip.position).distance(blade.anchor) - blade.height).abs() < 1e-6);
        assert!((tip.position[1] / blade.height - blade.lean.cos()).abs() < 1e-6);
        assert_eq!(root.anchor, tip.anchor);
        assert!(tip.color[0] > root.color[0] * 50.0);
        assert!((blade.vertex(0.5, -0.5).position[1] / blade.height - 0.5 * (blade.lean * 0.25).cos()).abs() < 1e-6);
        let a = Vec3::from_slice(&blade.vertex(0.5, -0.5).position);
        let b = Vec3::from_slice(&blade.vertex(0.5, 0.5).position);
        assert!((a.distance(b) - WIDTH * 0.75).abs() < 1e-6);
    }

    #[test]
    fn windswept_cuts_keep_anchors_tip_metadata_and_conservative_sweep_bounds() {
        for budget in [MeadowBladeBudget::Blades120, MeadowBladeBudget::Blades180, MeadowBladeBudget::Blades360] {
            let field = cook(73, 0.0, budget).unwrap();
            assert_eq!(field.vertices, cook(73, 0.0, budget).unwrap().vertices);
            for variant in 0..VARIANTS {
                let mut reference = std::collections::BTreeSet::new();
                for lod in 0..LODS {
                    let [first, count] = field.lod_ranges[variant][lod];
                    let blades = budget.blades() / 3 / if lod == 2 { FAR_BLADES } else { 1 };
                    assert_eq!(count as usize / 3, blades * (SEGMENTS[lod] * 2 - 1));
                    let mut anchors = std::collections::BTreeSet::new();
                    for triangle in field.vertices[first as usize..][..count as usize].chunks_exact(3) {
                        assert!(triangle.iter().all(|v| v.anchor == triangle[0].anchor));
                        let p: [Vec3; 3] = std::array::from_fn(|i| Vec3::from_slice(&triangle[i].position));
                        assert!((p[1] - p[0]).cross(p[2] - p[0]).length_squared() > 1e-14);
                        for v in triangle {
                            anchors.insert(v.anchor.map(f32::to_bits));
                            assert!((0.0..=1.0).contains(&v.normal[3]));
                            let relative = Vec3::from_slice(&v.position) - Vec3::from_slice(&v.anchor);
                            for angle in [-1.875f32, 0.0, 1.875] {
                                let rotated = Quat::from_axis_angle(Vec3::new(0.6, 0.0, 0.8), angle * v.normal[3]) * relative;
                                assert!(rotated.length() <= field.max_blade_radius);
                            }
                        }
                    }
                    assert_eq!(anchors.len(), blades);
                    if lod == 0 { reference = anchors; } else { assert!(anchors.is_subset(&reference)); }
                }
            }
            assert!(field.lod_errors.iter().all(|e| e[0] == 0.0 && e[1] > 0.0 && e[2] >= e[1]
                && e[2] <= 2.0 * field.max_blade_radius + 0.00002));
        }
    }

    #[test]
    fn windswept_voxel_samples_keep_height_and_baked_reference_pigment_once() {
        use crate::meadow_voxel_samples::{MeadowVoxelSamples, SampleConfig};
        let geometry = cook(17, 0.0, MeadowBladeBudget::Blades120).unwrap();
        let samples = MeadowVoxelSamples::cook(&geometry, SampleConfig {
            spacing: 10.0, max_per_triangle: 1, ..SampleConfig::default()
        }).unwrap();
        for variant in 0..VARIANTS {
            let [start, count, _, _] = samples.ranges[variant];
            let [first, vertices] = geometry.lod_ranges[variant][0];
            assert_eq!(count * 3, vertices);
            for (sample, triangle) in samples.samples[start as usize..][..count as usize].iter()
                .zip(geometry.vertices[first as usize..][..vertices as usize].chunks_exact(3)) {
                assert_eq!(sample.shading_normal[3], triangle[0].anchor[3]);
                let expected = triangle.iter().map(|v| Vec3::from_slice(&v.color)).sum::<Vec3>() / 3.0;
                assert!(Vec3::from_slice(&sample.albedo).distance(expected) < 1e-7,
                    "reference pigment/AO is not multiplied by the legacy height gradient");
            }
        }
        let summer = geometry;
        let dry = cook(17, 1.0, MeadowBladeBudget::Blades120).unwrap();
        for (a, b) in summer.vertices.iter().zip(&dry.vertices) {
            assert_eq!(a.position, b.position); assert_eq!(a.normal, b.normal); assert_eq!(a.anchor, b.anchor);
        }
        assert!(summer.vertices.iter().zip(&dry.vertices).any(|(a,b)|a.color!=b.color));
        assert!(cook(17, f32::NAN, MeadowBladeBudget::Blades120).is_err());
    }

    #[test]
    fn windswept_animated_cut_bound_encloses_dense_triangle_correspondences() {
        let interpolate = |blade: Blade, segments: usize, t: f32, s: f32, axis: Vec3, amplitude: f32| {
            let row = ((t * segments as f32).floor() as usize).min(segments - 1);
            let fraction = t * segments as f32 - row as f32;
            let a = row as f32 / segments as f32; let b = (row + 1) as f32 / segments as f32;
            let vertex = |t: f32, s: f32| {
                let p = Vec3::from_slice(&blade.vertex(t, s).position) - blade.anchor;
                Quat::from_axis_angle(axis, amplitude * t) * p
            };
            let u = s + 0.5;
            if u + fraction <= 1.0 {
                vertex(a,-0.5)*(1.0-u-fraction)+vertex(a,0.5)*u+vertex(b,-0.5)*fraction
            } else {
                vertex(b,-0.5)*(1.0-u)+vertex(a,0.5)*(1.0-fraction)+vertex(b,0.5)*(u+fraction-1.0)
            }
        };
        for lean in [0.1, 0.25, 0.4] {
            let mut blade = Blade::new(Vec3::new(-0.125,0.0,0.25),0,0.0); blade.lean=lean; blade.height=0.9;
            let radius = (blade.height*blade.height+WIDTH*WIDTH*0.25).sqrt()+0.001;
            for axis in [Vec3::X,Vec3::Z,Vec3::new(0.6,0.0,0.8)] {
                for amplitude in [-1.875,0.0,1.875] {
                    for segments in [3,1] {
                        let bound = animated_cut_error(blade.height,blade.width,radius,segments);
                        for i in 0..=120 { for j in 0..=20 {
                            let t=i as f32/120.0;let s=j as f32/20.0-0.5;
                            let fine=interpolate(blade,6,t,s,axis,amplitude);
                            let coarse=interpolate(blade,segments,t,s,axis,amplitude);
                            assert!(fine.distance(coarse)<=bound,"animated {segments}-segment error escaped bound");
                        }}
                    }
                }
            }
        }
    }
}
