//! Minimal forward renderer for plain mesh scenes. CPU owner/frustum selection,
//! coarsest authored mesh LOD, indexed instancing, vertex lighting, no postprocess.
use crate::{Gpu,Scene,Lighting,ViewRect,FrameStats,scene::GpuInstance};
use glam::{Vec3,Vec4};
use crate::frame::ViewMatrices;
use bytemuck::{Pod,Zeroable};
use wgpu::util::DeviceExt;
use std::{collections::{HashMap,BTreeMap},ops::Range};
#[repr(C)] #[derive(Clone,Copy,Pod,Zeroable)]
struct Instance {rows:[[f32;4];3],material:u32,flags:u32,pad:[u32;2]}
#[repr(C)] #[derive(Clone,Copy,Pod,Zeroable)]
struct Spot {position:[f32;4],direction:[f32;4],intensity:[f32;4]}
#[repr(C)] #[derive(Clone,Copy,Pod,Zeroable)]
struct Uniform {vp:[[f32;4];4],camera:[f32;4],sun:[f32;4],sun_color:[f32;4],ambient:[f32;4],fog:[f32;4],spots:[Spot;4],
    /// The low tier's sky pass: view rays from screen positions.
    inv_vp:[[f32;4];4],
    /// The low tier's sun shadow map (`shadow_view`), read by forward_lit.wgsl only.
    shadow_vp:[[f32;4];4],shadow:[f32;4]}
/// Texels along a side of the low tier's sun shadow map.
const SHADOW_SIZE:u32=2048;
/// The sun map of one view: it holds the part of the view up to `reach`
/// metres away, whichever way the camera turns, in steps of whole texels so
/// that standing shadows stand still. World to map, and a texel in metres.
fn shadow_view(cam:&crate::Camera,aspect:f32,sun:Vec3,reach:f32)->(glam::Mat4,f32) {
    let forward=(cam.target-cam.pos).normalize_or(Vec3::NEG_Z);
    // The smallest sphere round the view's pyramid.
    let t=(cam.fov_y*0.5).tan();let corner2=t*t*(1.0+aspect*aspect);
    let along=(0.5*reach*(1.0+corner2)).min(reach);
    let radius=((reach-along).powi(2)+corner2*reach*reach).sqrt().max(along);
    let texel=2.0*radius/SHADOW_SIZE as f32;
    let up=if sun.y.abs()>0.99 {Vec3::X} else {Vec3::Y};
    let turn=glam::Mat4::look_to_rh(Vec3::ZERO,-sun,up);
    let c=turn.transform_point3(cam.pos+forward*along);
    let (x,y)=((c.x/texel).round()*texel,(c.y/texel).round()*texel);
    // What stands up to `reach` nearer the sun still casts into it.
    (glam::Mat4::orthographic_rh(x-radius,x+radius,y-radius,y+radius,-c.z-radius-reach,-c.z+radius)*turn,texel)
}
struct Part {indices:Range<u32>,material:u32,lava:bool,blend:bool,
    /// Opaque without cutout: drawn in the low tier's depth prepass.
    solid:bool}
struct RigidDraw {model:usize,rows:[[f32;4];3],base:u32,hidden_views:u8,centre:Vec3}
/// Joint rows the palette buffer holds: 16 characters of 64 joints.
const PALETTE_ROWS:usize=16*64*3;
/// A mesh's levels, finest first: (LOD error in metres, its parts). Each
/// owner draws the coarsest level whose error spans at most a pixel.
struct Mesh {lods:Vec<(f32,Vec<Part>)>}
/// Coarser cuts each mesh gets beside its finest one (metres of error).
const LOD_ERRORS:[f32;4]=[0.01,0.03,0.1,0.3];

/// A tree's final strip level has an authored handoff, which can fall
/// between the ordinary samples or beyond the last one. Stop there. Keep
/// a near cut even when the initial error already reaches the handoff.
/// Only the lit pipeline can draw the strips with their alpha mask.
fn lod_cuts(error: f32, terminal: Option<f32>, lit: bool) -> impl Iterator<Item = f32> {
    let first = if terminal.is_some_and(|end| end <= error) { 0.0 } else { error };
    std::iter::once(first)
        .chain(LOD_ERRORS.into_iter().filter(move |&e| e > first))
        .take_while(move |&e| terminal.is_none_or(|end| e < end))
        .chain(terminal.filter(|_| lit))
}

impl Mesh {
    fn lod(&self, scale: f32, px_m: f32, distance: f32) -> usize {
        self.lods.iter().rposition(|(e, _)| e * scale * px_m / distance <= 1.0).unwrap_or(0)
    }
}

struct Target {size:[u32;2],color:wgpu::Texture,depth:wgpu::Texture,instances:wgpu::Buffer,capacity:usize,uniform:wgpu::Buffer,bind:wgpu::BindGroup,
    /// The same with the sun map's matrix, for drawing that map.
    shadow_uniform:wgpu::Buffer,shadow_bind:wgpu::BindGroup}
/// What the low tier (`Lit`) reads from the main renderer.
pub(crate) struct LitInputs<'a> {pub albedo:&'a wgpu::TextureView,pub headlights:&'a wgpu::Buffer,pub scene_tables:&'a wgpu::Buffer,pub instances:&'a wgpu::Buffer,pub source:String,
    /// A depth prepass before shading (scenes with game surfaces).
    pub prepass:bool}
/// forward_surface.wgsl `View` and `Light`: what game surfaces read.
#[repr(C)] #[derive(Clone,Copy,Pod,Zeroable)]
struct SurfaceUniform {cam:[f32;4],sun_dir:[f32;4],sun_color:[f32;4],anim:[f32;4]}
#[repr(C)] #[derive(Clone,Copy,Pod,Zeroable)]
struct LitUniform {tone:[f32;4],sky:[f32;4],gi_origin:[f32;4],gi_dims:[f32;4],medium:[f32;4],tint:[f32;4],ambient:[f32;4],sh:[[f32;4];9],fog:[f32;4],air:[f32;4],beams:[crate::volumetric::GpuLight;MAX_BEAMS]}
/// Scattering lights the low tier draws as beams, nearest first.
const MAX_BEAMS:usize=16;
/// The low tier: per-pixel light (forward_lit.wgsl) instead of the vertex
/// light of the minimum profile. Opaque and blended pipelines per format.
struct Lit {
    /// Per output format: Rgba8Unorm (the renderer's own targets, every
    /// frame but direct XR eyes) and Rgba8UnormSrgb (direct XR eyes). The
    /// format the renderer draws into is made with it, the other only when
    /// first needed ([`Forward::prepare`]).
    unorm:Option<LitPipelines>,srgb:Option<LitPipelines>,shaders:LitShaders,
    layout:wgpu::BindGroupLayout,uniform:wgpu::Buffer,bind:wgpu::BindGroup,albedo:wgpu::TextureView,samp:wgpu::Sampler,headlights:wgpu::Buffer,
    probe_samp:wgpu::Sampler,probes:wgpu::TextureView,blends:wgpu::Buffer,grid:Option<crate::irradiance_volume::Grid>,
    bloom:Bloom,
    /// The sun's shadow map: a single texel until a frame wants shadows
    /// (`Lighting::low_tier_shadow_m`), so a game without them pays nothing.
    shadow_map:wgpu::TextureView,shadow_samp:wgpu::Sampler,has_shadow_map:bool,
    /// Group 1 while the map itself is drawn, when it cannot be read.
    map_bind:wgpu::BindGroup,
    /// Solid meshes and cutouts into the map.
    cast:wgpu::RenderPipeline,cast_masked:wgpu::RenderPipeline,
    /// Group 2: game surfaces' view, light, scene tables and instances.
    surface:wgpu::Buffer,surface_bind:wgpu::BindGroup,
    /// Glow strength (0 off) and display threshold, from the renderer's options each frame.
    pub(crate) glow:(f32,f32),
    /// The sky's irradiance as nine SH coefficients (the renderer's sky_sh).
    sky_sh:[[f32;4];9],
}
/// The minimum profile's shader and its pipeline per output format
/// (Rgba8Unorm, Rgba8UnormSrgb), each once prepared ([`Forward::prepare`]).
struct Minimal {module:wgpu::ShaderModule,pl:wgpu::PipelineLayout,
    /// LOD proxy layers in the scene (forward.wgsl `fs_proxy`).
    proxies:bool,unorm:Option<wgpu::RenderPipeline>,srgb:Option<wgpu::RenderPipeline>}
impl Minimal {
    fn pipeline(gpu:&Gpu,module:&wgpu::ShaderModule,pl:&wgpu::PipelineLayout,proxies:bool,format:wgpu::TextureFormat)->wgpu::RenderPipeline {
        let entry=match (proxies,format.is_srgb()) {(true,true)=>"fs_proxy_srgb",(true,false)=>"fs_proxy",(false,true)=>"fs_srgb",(false,false)=>"fs"};
        gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("minimal forward"),layout:Some(pl),
            vertex:wgpu::VertexState{module,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[
                Some(wgpu::VertexBufferLayout{array_stride:32,step_mode:wgpu::VertexStepMode::Vertex,attributes:&wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2]}),
                Some(wgpu::VertexBufferLayout{array_stride:64,step_mode:wgpu::VertexStepMode::Instance,attributes:&wgpu::vertex_attr_array![3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Uint32,7=>Uint32,8=>Uint32]})]},
            primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:Some(true),depth_compare:Some(wgpu::CompareFunction::GreaterEqual),stencil:Default::default(),bias:Default::default()}),
            multisample:Default::default(),fragment:Some(wgpu::FragmentState{module,entry_point:Some(entry),compilation_options:Default::default(),targets:&[Some(wgpu::ColorTargetState{format,blend:None,write_mask:wgpu::ColorWrites::ALL})]}),multiview_mask:None,cache:gpu.pipeline_cache()})
    }
}
pub(crate) struct Forward {
    lit:Option<Lit>,
    /// The minimum profile's vertex light (forward.wgsl): only without `lit`.
    minimal:Option<Minimal>,layout:wgpu::BindGroupLayout,vertices:wgpu::Buffer,indices:wgpu::Buffer,materials:wgpu::Buffer,
    lava_view:wgpu::TextureView,lava_sampler:wgpu::Sampler,stone_view:wgpu::TextureView,stone_detail:bool,
    /// `Graphics::minimal_draw_distance` and `minimal_min_angle`.
    draw_distance:f32,min_angle:f32,
    /// Index ranges of `Scene::rigid_models`, this frame's characters and
    /// their joints: three rows per joint, one draw per character.
    rigid_models:Vec<Range<u32>>,rigid_actors:Vec<RigidDraw>,palette:wgpu::Buffer,
    pub(crate) profiler:crate::gpu_profile::Profiler, pub(crate) profiling:bool, query:Option<(wgpu::QuerySet,wgpu::Buffer)>, sequence:u64, pub(crate) profile_frame_id:Option<u64>,
    meshes:Vec<Mesh>,ranges:HashMap<(u32,u32),usize>,owners:Vec<GpuInstance>,targets:Vec<Target>,
}
/// Where on the finished image (0..1) the glow starts for an HDR threshold
/// (exposed light, 1 is white paper in full light): what AgX, forward_lit.wgsl
/// `agx`, makes of a grey of that brightness. A game that lets only fire glow
/// (threshold 3) then keeps its sunlit sand out of it on this tier, too.
pub(crate) fn glow_threshold(hdr:f32)->f32 {
    let x=((hdr.max(1e-3).log2()+12.47393)/16.5).clamp(0.0,1.0);let (x2,x4)=(x*x,x*x*x*x);
    (15.5*x4*x2-40.14*x4*x+31.96*x4-6.868*x2*x+0.4298*x2+0.1191*x-0.00232).clamp(0.0,0.95)
}
/// The low tier's default LOD error, metres (`KERN_FORWARD_ERROR_M`).
pub const COARSE_ERROR_M: f32 = 0.1;
/// The most that error may be, as a part of a mesh's radius. 0.1 m is nothing
/// on a rock and a whole handlebar on a bike.
const COARSE_ERROR_PART: f32 = 0.015;
/// The error of the finest cut of `mesh`.
fn mesh_error(scene:&Scene,mesh:&crate::scene::MeshRef)->f32 { base_error(scene).min(mesh.sphere[3]*COARSE_ERROR_PART) }
/// The error of the finest cut a scene is drawn with.
fn base_error(scene:&Scene)->f32 {
    if scene.graphics.forward_lit {0.0} else {crate::switches::FORWARD_ERROR_M.parse::<f32>().filter(|e|*e>=0.0).unwrap_or(COARSE_ERROR_M)}
}
fn mesh_clusters<'a>(scene:&'a Scene,mesh:&crate::scene::MeshRef)->&'a [crate::cluster::GpuCluster] {
    &scene.clusters[mesh.first_cluster as usize..(mesh.first_cluster+mesh.cluster_count)as usize]
}
fn terminal_cut(scene:&Scene,clusters:&[crate::cluster::GpuCluster])->Option<f32> {
    clusters.iter().find(|c| {
        c.parent_error == f32::MAX && c.own_error > 0.0
            && crate::tree_impostor::is_material(scene, c.material)
    }).map(|c| c.own_error)
}
/// The triangles of `clusters` at `level`, per material.
fn cluster_cut(scene:&Scene,clusters:&[crate::cluster::GpuCluster],level:f32)->BTreeMap<u32,Vec<u32>> {
    let mut by_material:BTreeMap<u32,Vec<u32>>=BTreeMap::new();
    for c in clusters {
        if !(c.own_error<=level && c.parent_error>level) {continue;}
        let out=by_material.entry(c.material).or_default();
        for &tri in &scene.tris[c.first_tri as usize..(c.first_tri+c.tri_count)as usize] {
            for t in 0..3 {out.push(scene.cluster_verts[c.first_vert as usize+((tri>>(t*8))&255)as usize]);}
        }
    }
    by_material
}
/// Fixed meshes (skinned characters, build_fixed) have no LOD DAG: their
/// finest triangles, and the errors of the coarser levels to simplify them
/// to (indices only, so the same vertices still skin). Dead Miles drew
/// nineteen 30k-triangle Warp Humans at full detail on a Tab S9+
/// (10 December 2026). None for a mesh with a DAG.
pub(crate) fn fixed_mesh(scene:&Scene,mesh:&crate::scene::MeshRef,lit:bool)->Option<(BTreeMap<u32,Vec<u32>>,Vec<f32>)> {
    let clusters=mesh_clusters(scene,mesh);
    if !clusters.iter().all(|c|c.parent_error==f32::MAX) {return None;}
    let mut levels=lod_cuts(mesh_error(scene,mesh),terminal_cut(scene,clusters),lit);
    let finest=cluster_cut(scene,clusters,levels.next()?);
    Some((finest,levels.collect()))
}
impl Forward {
    /// With pauses ([`crate::slowly`]).
    pub async fn slowly(gpu:&Gpu,scene:&Scene,materials:&wgpu::Buffer,lit:Option<LitInputs<'_>>)->Self {
        let mut indices=Vec::new();let mut meshes=Vec::new();let mut ranges=HashMap::new();
        // The coarsest clusters whose error stays within `error` metres, or a
        // small part of a small mesh (the minimum renderer, phones), or the
        // finest where a game asked for the low tier at full detail. Not the
        // DAG's roots: those drop thin detail (Spellstorm's fence bars) and
        // tore holes in Space Racer's road (Tab S9+, 10 December 2026).
        // Any error threshold is a crack-free cut (cluster.rs tests).
        let error=base_error(scene);
        // A stand-in that only asks for the pipelines never draws them.
        let one_level=crate::frame::pipelines_only();
        #[cfg(not(target_arch="wasm32"))]
        if !one_level && crate::par::workers()>1 {
            let jobs=crate::fixed_cuts::jobs(scene);
            for made in crate::par::map(jobs.len(),|i|crate::fixed_cuts::work(&jobs[i])).into_iter().flatten() {let _=crate::fixed_cuts::keep(&made);}
        }
        let mut triangles=0usize;let mut per_mesh=Vec::new();
        // Phones (Dead Miles on a Tab S9+, 10 December 2026): one finest cut
        // for every owner drew 36k-triangle bodies at any distance. Coarser
        // cuts per mesh, picked per owner by distance (`render`).
        for mesh in &scene.meshes {
            let before=triangles;
            let clusters=mesh_clusters(scene,mesh);
            let terminal=terminal_cut(scene,clusters);
            let mut lods:Vec<(f32,Vec<Part>)>=Vec::new();let mut last=usize::MAX;
            let fixed=if one_level {None} else {fixed_mesh(scene,mesh,lit.is_some())};
            let fixed:Option<Vec<(u32,Vec<Vec<u32>>)>>=fixed.map(|(finest,errors)|finest.iter()
                .map(|(&material,list)|(material,crate::fixed_cuts::List::new(&scene.vertices,list).cuts(&errors))).collect());
            for (k,level) in lod_cuts(mesh_error(scene, mesh), terminal, lit.is_some()).take(if one_level {1} else {usize::MAX}).enumerate() {
                let by_material:BTreeMap<u32,Vec<u32>>=match &fixed {
                    Some(cuts) if k>0 => cuts.iter().map(|(material,cuts)|(*material,cuts[k-1].clone())).collect(),
                    _ => cluster_cut(scene,clusters,level),
                };
                let count=by_material.values().map(|list|list.len()/3).sum::<usize>();
                if k==0 {triangles+=count;}
                // The authored strips reduce transparent area even when
                // the triangle count alone would disqualify the cut.
                if k>0 && terminal != Some(level) && count*10>=last*9 {continue;}
                last=count;
                let mut parts=Vec::new();
                for (material,list) in by_material {if list.is_empty(){continue;}let start=indices.len()as u32;indices.extend(list);let flags=scene.materials[material as usize].flags;parts.push(Part{indices:start..indices.len()as u32,material,lava:flags&crate::scene::LAVA!=0,blend:flags&crate::scene::BLEND!=0,solid:flags&(crate::scene::BLEND|crate::scene::ALPHA_TEST)==0});}
                lods.push((level,parts));
            }
            per_mesh.push((triangles-before,meshes.len()));
            ranges.insert((mesh.first_cluster,mesh.cluster_count),meshes.len());meshes.push(Mesh{lods});
            crate::slowly::pause().await;
        }
        #[cfg(not(target_arch="wasm32"))]
        crate::fixed_cuts::forget();
        eprintln!("low tier: {triangles} mesh triangles at a {error} m LOD cut, finer for small meshes");
        if crate::switches::FORWARD_ERROR_M.get().is_some() {per_mesh.sort();per_mesh.reverse();eprintln!("  largest meshes (triangles, mesh): {:?}",&per_mesh[..per_mesh.len().min(8)]);}
        // Characters go after the scene's vertices, outside the cluster data.
        let mut all_vertices=scene.vertices.clone();let mut rigid_models=Vec::new();
        for model in &scene.rigid_models {
            let (base,start)=(all_vertices.len()as u32,indices.len()as u32);
            all_vertices.extend_from_slice(&model.vertices);
            indices.extend(model.indices.iter().map(|i|i+base));
            rigid_models.push(start..indices.len()as u32);
        }
        let vertices=gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("minimal vertices"),contents:bytemuck::cast_slice(&all_vertices),usage:wgpu::BufferUsages::VERTEX|wgpu::BufferUsages::COPY_DST});
        crate::slowly::pause().await;
        let palette=gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("minimal joints"),size:(PALETTE_ROWS*16)as u64,usage:wgpu::BufferUsages::STORAGE|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        if indices.is_empty(){indices.push(0);}
        let indices=gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("minimal indices"),contents:bytemuck::cast_slice(&indices),usage:wgpu::BufferUsages::INDEX});
        let layout=gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("minimal lighting"),entries:&[
            wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},
            wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Storage{read_only:true},has_dynamic_offset:false,min_binding_size:None},count:None},
            wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:3,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),count:None},
            wgpu::BindGroupLayoutEntry{binding:4,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:5,visibility:wgpu::ShaderStages::VERTEX,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Storage{read_only:true},has_dynamic_offset:false,min_binding_size:None},count:None}]});
        // Blended materials' alpha and mode (Scene::set_material_blend), per material.
        let mut blend_table=vec![[1.0f32,0.0,0.0,0.0];scene.materials.len().max(1)];
        for (&m,b) in &scene.blended_materials {if let Some(row)=blend_table.get_mut(m as usize) {*row=[b.alpha,if b.additive {1.0} else {0.0},0.0,0.0];}}
        let lit=lit.map(|inputs|Lit::new(gpu,&layout,inputs,&blend_table));
        let minimal=lit.is_none().then(||{
            let module=crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor{label:Some("minimal forward"),source:wgpu::ShaderSource::Wgsl(concat!(include_str!("shaders/lod_coverage.wgsl"), "\n", include_str!("shaders/forward.wgsl")).into())});
            let pl=gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:&[Some(&layout)],immediate_size:0});
            let proxies=scene.materials.iter().any(|m|m.layer<crate::scene::LOD_PROXY_LAYER_BIAS);
            Minimal{module,pl,proxies,unorm:None,srgb:None}
        });
        let (lava_view,lava_sampler)=crate::minimum_lava::texture(gpu);
        let stone_view=crate::minimum_stone::texture(gpu);
        let supported=gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY|wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
        let query=supported.then(||(gpu.device.create_query_set(&wgpu::QuerySetDescriptor{label:Some("minimum timestamps"),ty:wgpu::QueryType::Timestamp,count:48}),gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("minimum timestamps resolve"),size:48*8,usage:wgpu::BufferUsages::QUERY_RESOLVE|wgpu::BufferUsages::COPY_SRC,mapped_at_creation:false})));
        let mut forward=Self{lit,profiler:crate::gpu_profile::Profiler::new(supported,48),profiling:false,query,sequence:0,profile_frame_id:None,minimal,layout,lava_view,lava_sampler,stone_view,stone_detail:scene.graphics.stone_detail,draw_distance:scene.graphics.minimal_draw_distance,min_angle:scene.graphics.minimal_min_angle,rigid_models,rigid_actors:Vec::new(),palette,vertices,indices,materials:materials.clone(),meshes,ranges,owners:scene.instances.clone(),targets:Vec::new()};
        // The format it will draw into: direct sRGB eyes after
        // `set_direct_eyes_srgb` (the OpenXR runner), else its own targets.
        forward.prepare(gpu,crate::frame::direct_eyes_srgb());
        forward
    }
    /// Make the pipelines for one output format (Rgba8UnormSrgb with
    /// `srgb`, else Rgba8Unorm) unless made. The renderer makes those of the
    /// format it draws into with itself (sRGB after
    /// [`crate::frame::set_direct_eyes_srgb`]); a frame into the other
    /// format (an sRGB eye nobody announced, an offscreen diagnostic on XR)
    /// makes its own when it comes, a compile in that frame.
    pub fn prepare(&mut self,gpu:&Gpu,srgb:bool) {
        let format=if srgb {wgpu::TextureFormat::Rgba8UnormSrgb} else {wgpu::TextureFormat::Rgba8Unorm};
        if let Some(m)=&mut self.minimal {let slot=if srgb {&mut m.srgb} else {&mut m.unorm};if slot.is_none() {*slot=Some(Minimal::pipeline(gpu,&m.module,&m.pl,m.proxies,format));}}
        if let Some(l)=&mut self.lit {let slot=if srgb {&mut l.srgb} else {&mut l.unorm};if slot.is_none() {*slot=Some(l.shaders.make(gpu,format));}}
    }
    /// The low tier's baked room light (`Renderer::set_irradiance_volume`).
    pub fn set_probes(&mut self,gpu:&Gpu,grid:crate::irradiance_volume::Grid,probes:&[crate::irradiance_volume::Probe]) {
        if let Some(lit)=&mut self.lit {lit.set_probes(gpu,grid,probes);}
    }
    pub fn lit(&self)->bool {self.lit.is_some()}
    /// The low tier's glow: strength (0 off) and the display value it starts at.
    pub fn set_sky_sh(&mut self,sh:[[f32;4];9]) {if let Some(l)=&mut self.lit {l.sky_sh=sh;}}
    pub fn set_glow(&mut self,strength:f32,threshold:f32) {if let Some(l)=&mut self.lit {l.glow=(strength,threshold);}}
    /// Posed weighted vertices (skinning.rs, written into the scene's vertex
    /// region at `offset`) into this renderer's copy: `[owner, first, count]` per actor.
    pub fn copy_skinned(&self,enc:&mut wgpu::CommandEncoder,source:&wgpu::Buffer,offset:u64,ranges:&[[u32;3]]) {
        let size=std::mem::size_of::<crate::cluster::Vertex>()as u64;
        for &[_,first,count] in ranges {if count>0 {enc.copy_buffer_to_buffer(source,offset+first as u64*size,&self.vertices,first as u64*size,count as u64*size);}}
    }
    pub fn update_vertices(&self,gpu:&Gpu,offset:u64,bytes:&[u8]) { if !bytes.is_empty() { gpu.queue.write_buffer(&self.vertices,offset,bytes); } }
    pub fn update(&mut self,first:usize,instances:&[GpuInstance])->Result<(),String>{
        if first.checked_add(instances.len()).is_none_or(|n|n>self.owners.len()){return Err("minimal owner update exceeds scene".into());}
        for i in instances {if i.cluster_count>0&&!self.ranges.contains_key(&(i.first_cluster,i.cluster_count)){return Err("minimal renderer requires a registered mesh".into());}}
        self.owners[first..first+instances.len()].copy_from_slice(instances);Ok(())
    }
    /// This frame's characters; their joints go up once for both eyes.
    pub fn set_rigid_actors(&mut self,gpu:&Gpu,actors:&[crate::scene::RigidActor]) {
        self.rigid_actors.clear();let mut rows:Vec<[f32;4]>=Vec::new();
        for actor in actors {
            if actor.model>=self.rigid_models.len()||rows.len()+actor.palette.len()*3>PALETTE_ROWS {continue;}
            let base=rows.len()as u32;
            for joint in &actor.palette {rows.extend([joint.row(0).to_array(),joint.row(1).to_array(),joint.row(2).to_array()]);}
            let m=glam::Mat4::from(actor.transform);
            self.rigid_actors.push(RigidDraw{model:actor.model,rows:[m.row(0).to_array(),m.row(1).to_array(),m.row(2).to_array()],base,hidden_views:actor.hidden_views,centre:Vec3::from(actor.transform.translation)});
        }
        if !rows.is_empty(){gpu.queue.write_buffer(&self.palette,0,bytemuck::cast_slice(&rows));}
    }
    fn view_bind(&self,gpu:&Gpu,uniform:&wgpu::Buffer)->wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&self.layout,entries:&[wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()},wgpu::BindGroupEntry{binding:1,resource:self.materials.as_entire_binding()},wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::TextureView(&self.lava_view)},wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::Sampler(&self.lava_sampler)},wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(&self.stone_view)},wgpu::BindGroupEntry{binding:5,resource:self.palette.as_entire_binding()}]})
    }
    fn target(&self,gpu:&Gpu,size:[u32;2])->Target {
        let texture=|label,format,usage|gpu.device.create_texture(&wgpu::TextureDescriptor{label:Some(label),size:wgpu::Extent3d{width:size[0],height:size[1],depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format,usage,view_formats:&[]});
        let color=texture("minimal eye",wgpu::TextureFormat::Rgba8Unorm,wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::COPY_SRC|wgpu::TextureUsages::TEXTURE_BINDING);
        let depth=texture("minimal depth",wgpu::TextureFormat::Depth32Float,wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING);
        let uniform=gpu.device.create_buffer(&wgpu::BufferDescriptor{label:None,size:std::mem::size_of::<Uniform>()as u64,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let bind=self.view_bind(gpu,&uniform);
        let instances=gpu.device.create_buffer(&wgpu::BufferDescriptor{label:None,size:64,usage:wgpu::BufferUsages::VERTEX|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let shadow_uniform=gpu.device.create_buffer(&wgpu::BufferDescriptor{label:None,size:std::mem::size_of::<Uniform>()as u64,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let shadow_bind=self.view_bind(gpu,&shadow_uniform);
        Target{size,color,depth,instances,capacity:1,uniform,bind,shadow_uniform,shadow_bind}
    }
    pub fn render(&mut self,gpu:&Gpu,views:&[ViewRect],matrices:&[ViewMatrices],sprites:&crate::sprites::SpriteSlot,fx:&crate::fx::FxSlot,light:&Lighting,spots:&[crate::headlights::SpotLight],beams:&[crate::volumetric::GpuLight],output:Option<&wgpu::Texture>,external:Option<&[&wgpu::Texture]>)->Result<FrameStats,String> {
        let ticket=if self.profiling {
        let names:Vec<_>=(0..views.len()).flat_map(|_|["minimum_geometry","minimum_fx","minimum_sprites"]).collect();
        let ranges:Vec<_>=(0..views.len()).map(|i|(i as u32,i*3..i*3+3)).collect();
        let specs=crate::gpu_profile::describe_passes(&names,&ranges,&[]).map_err(|_|"invalid minimum profiling layout")?;
        let context=crate::gpu_profile::Context{frame_id:self.profile_frame_id.take().unwrap_or(self.sequence),render_sequence:self.sequence,output_size:[views.iter().map(|v|v.w).sum(),views.iter().map(|v|v.h).max().unwrap_or(0)],views:views.len() as u32,stage:None};
        self.profiler.reserve(context,&specs,(views.len()*6) as u32,gpu.queue.get_timestamp_period() as f64)
        }else{None};
        self.sequence+=1;
        // A format nobody prepared for: its pipelines now (a compile in this
        // frame; the renderer made those of the format it draws into).
        if external.is_some_and(|targets|targets.iter().any(|t|t.format().is_srgb())) {self.prepare(gpu,true);}
        if external.is_none_or(|targets|targets.iter().any(|t|!t.format().is_srgb())) {self.prepare(gpu,false);}
        let query=ticket.as_ref().and(self.query.as_ref()).map(|q|&q.0);
        let mut stats=FrameStats::default();let mut enc=gpu.device.create_command_encoder(&Default::default());
        for (vi,view) in views.iter().enumerate(){
            let vp=matrices[vi].view_projection;let rows:[Vec4;4]=std::array::from_fn(|i|vp.row(i));
            let planes=[rows[3]+rows[0],rows[3]-rows[0],rows[3]+rows[1],rows[3]-rows[1],rows[3]-rows[2]];
            let mut groups:Vec<Vec<(usize,usize)>>=vec![Vec::new();self.meshes.len()];
            // Pixels one metre spans at distance 1 m in this view.
            let px_m=view.h as f32/(2.0*(view.cam.fov_y*0.5).tan()).max(1e-4);
            for (owner,i) in self.owners.iter().enumerate(){
                if i.cluster_count==0 || (i.flags>>(8+vi))&1!=0 {continue;}
                let c=Vec3::from_slice(&i.sphere[..3]);let r=i.sphere[3];
                if planes.iter().any(|p|p.dot(c.extend(1.0)) < -r*p.truncate().length()){continue;}
                if self.draw_distance>0.0||self.min_angle>0.0 {
                    let d=c.distance(view.cam.pos);
                    if self.draw_distance>0.0 && d-r>self.draw_distance {continue;}
                    if r<d*self.min_angle {continue;}
                }
                if let Some(&mesh)=self.ranges.get(&(i.first_cluster,i.cluster_count)){
                    let d=(c.distance(view.cam.pos)-r).max(0.1);let scale=i.scale.max(1e-3);
                    let lod=self.meshes[mesh].lod(scale,px_m,d);
                    groups[mesh].push((owner,lod));
                }
            }
            let mut packed=Vec::new();let mut draws=Vec::new();
            for (mesh,owners) in self.meshes.iter().zip(groups){if owners.is_empty(){continue;}
                for (lod,(_,parts)) in mesh.lods.iter().enumerate() {
                if !owners.iter().any(|o|o.1==lod) {continue;}
                for part in parts {let start=packed.len()as u32;
                    for &(owner,_) in owners.iter().filter(|o|o.1==lod) {let i=self.owners[owner];packed.push(Instance{rows:i.rows,material:part.material,flags:i.flags,pad:[0,owner as u32]});}
                    let end=packed.len()as u32;stats.triangles+=(part.indices.len()/3)as u32*(end-start);stats.submitted_vertices+=part.indices.len()as u64*(end-start)as u64;
                    draws.push((part.lava,part.blend,part.indices.clone(),start..end,part.solid));
                }
                }
            }
            for actor in &self.rigid_actors {
                if (actor.hidden_views>>vi)&1!=0 || planes.iter().any(|p|p.dot(actor.centre.extend(1.0)) < -3.0*p.truncate().length()) {continue;}
                let start=packed.len()as u32;
                packed.push(Instance{rows:actor.rows,material:0,flags:0,pad:[actor.base+1,0]});
                let indices=self.rigid_models[actor.model].clone();
                stats.triangles+=(indices.len()/3)as u32;
                draws.push((false,false,indices,start..start+1,false));
            }
            // The low tier's sun shadows: what stands in the map's light box,
            // also when the view itself does not see it.
            let reach=crate::switches::LOW_SHADOW_M.parse::<f32>().unwrap_or(light.low_tier_shadow_m);
            let wanted=reach>0.0 && light.sun_lux>0.0 && light.sun_dir.y>0.02 && light.shadow_strength>0.0 && self.lit.is_some();
            let (sun_vp,sun_shadow)=if wanted {
                let (vp,texel)=shadow_view(&view.cam,view.w as f32/view.h.max(1)as f32,light.sun_dir,reach);
                (vp,[light.shadow_strength.min(1.0),texel,1.0/SHADOW_SIZE as f32,0.0])
            } else {(glam::Mat4::IDENTITY,[0.0;4])};
            let mut casts=Vec::new();
            if wanted {
                let texel=sun_shadow[1];
                let rows:[Vec4;4]=std::array::from_fn(|i|sun_vp.row(i));
                let planes=[rows[3]+rows[0],rows[3]-rows[0],rows[3]+rows[1],rows[3]-rows[1],rows[2],rows[3]-rows[2]];
                let mut groups:Vec<Vec<(usize,usize)>>=vec![Vec::new();self.meshes.len()];
                for (owner,i) in self.owners.iter().enumerate() {
                    if i.cluster_count==0 || i.flags&crate::scene::NO_SHADOW!=0 {continue;}
                    let c=Vec3::from_slice(&i.sphere[..3]);let r=i.sphere[3];
                    // Less than two texels wide leaves no shadow to see.
                    if r<texel || planes.iter().any(|p|p.dot(c.extend(1.0)) < -r*p.truncate().length()) {continue;}
                    if let Some(&mesh)=self.ranges.get(&(i.first_cluster,i.cluster_count)) {groups[mesh].push((owner,self.meshes[mesh].lod(i.scale.max(1e-3),1.0/texel,1.0)));}
                }
                for (mesh,owners) in self.meshes.iter().zip(groups) {
                    for (lod,(_,parts)) in mesh.lods.iter().enumerate() {
                        if !owners.iter().any(|o|o.1==lod) {continue;}
                        for part in parts.iter().filter(|p|!p.blend && !p.lava) {
                            let start=packed.len()as u32;
                            for &(owner,_) in owners.iter().filter(|o|o.1==lod) {let i=self.owners[owner];packed.push(Instance{rows:i.rows,material:part.material,flags:i.flags,pad:[0,owner as u32]});}
                            casts.push((part.solid,part.indices.clone(),start..packed.len()as u32));
                        }
                    }
                }
                for actor in &self.rigid_actors {
                    if planes.iter().any(|p|p.dot(actor.centre.extend(1.0)) < -3.0*p.truncate().length()) {continue;}
                    let start=packed.len()as u32;
                    packed.push(Instance{rows:actor.rows,material:0,flags:0,pad:[actor.base+1,0]});
                    casts.push((true,self.rigid_models[actor.model].clone(),start..start+1));
                }
                casts.sort_by_key(|c|!c.0);
                stats.triangles+=casts.iter().map(|(_,indices,n)|(indices.len()/3)as u32*n.len()as u32).sum::<u32>();
                if let Some(l)=&mut self.lit {l.want_shadow_map(gpu);}
            }
            // Fill depth with solid blocks first; hidden lava needs no texture reads.
            draws.sort_by_key(|draw|(draw.1,draw.0));
            let size=[view.w,view.h];
            if self.targets.len()<=vi {self.targets.push(self.target(gpu,size));}
            if self.targets[vi].size!=size {self.targets[vi]=self.target(gpu,size);}
            let t=&mut self.targets[vi];
            if packed.len()>t.capacity {t.capacity=packed.len().next_power_of_two();t.instances=gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("minimal visible owners"),size:(t.capacity*64)as u64,usage:wgpu::BufferUsages::VERTEX|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});}
            if !packed.is_empty(){gpu.queue.write_buffer(&t.instances,0,bytemuck::cast_slice(&packed));}
            let exposure=1.0/(1.2*2f32.powf(light.ev100));
            let mut lamps=[Spot::zeroed();4];
            for (out,l) in lamps.iter_mut().zip(spots){*out=Spot{position:l.position.extend(l.range_m).to_array(),direction:l.direction.extend(l.outer_angle_radians.cos()).to_array(),intensity:(l.intensity_cd*exposure).extend(l.inner_angle_radians.cos()).to_array()};}
            let uniform=Uniform{vp:vp.to_cols_array_2d(),camera:view.cam.pos.extend(exposure).to_array(),sun:light.sun_dir.extend(light.sun_lux*exposure).to_array(),sun_color:light.sun_color.extend(light.emissive_scale()).to_array(),ambient:[light.sky_lux*exposure,spots.len().min(4)as f32,light.debug,light.time],fog:[light.fog_start,light.fog_end,0.,if self.stone_detail {1.} else {0.}],spots:lamps,inv_vp:vp.inverse().to_cols_array_2d(),shadow_vp:sun_vp.to_cols_array_2d(),shadow:sun_shadow};
            gpu.queue.write_buffer(&t.uniform,0,bytemuck::bytes_of(&uniform));
            if wanted {gpu.queue.write_buffer(&t.shadow_uniform,0,bytemuck::bytes_of(&Uniform{vp:sun_vp.to_cols_array_2d(),..uniform}));}
            if let Some(l)=&self.lit {l.write(gpu,light,exposure,beams,view.cam.pos);}
            let target=external.map_or(&t.color,|targets|targets[vi]);
            let color=target.create_view(&Default::default());let depth=t.depth.create_view(&Default::default());
            let sky=(light.sky_lux*exposure*0.25).max(0.0);let sky=(sky/(1.0+sky)).sqrt()as f64;
            let clear=|c:f64|if target.format().is_srgb(){if c<=0.04045{c/12.92}else{((c+0.055)/1.055).powf(2.4)}}else{c};
            if let Some(q)=query {enc.write_timestamp(q,vi as u32*6);}
            if wanted && let Some(l)=&self.lit {
                let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("low tier sun shadow"),color_attachments:&[],
                    depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:&l.shadow_map,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(1.0),store:wgpu::StoreOp::Store}),stencil_ops:None}),
                    timestamp_writes:None,occlusion_query_set:None,multiview_mask:None});
                pass.set_bind_group(0,&t.shadow_bind,&[]);pass.set_bind_group(1,&l.map_bind,&[]);pass.set_bind_group(2,&l.surface_bind,&[]);
                pass.set_vertex_buffer(0,self.vertices.slice(..));pass.set_vertex_buffer(1,t.instances.slice(..));pass.set_index_buffer(self.indices.slice(..),wgpu::IndexFormat::Uint32);
                let mut solid=None;
                for (is_solid,indices,instances) in casts {
                    if solid!=Some(is_solid) {solid=Some(is_solid);pass.set_pipeline(if is_solid {&l.cast} else {&l.cast_masked});}
                    pass.draw_indexed(indices,0,instances);
                }
            }
            {let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("minimal forward eye"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:&color,depth_slice:None,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color{r:clear(sky*0.75),g:clear(sky*0.85),b:clear(sky),a:1.}),store:wgpu::StoreOp::Store}})],depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:&depth,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(0.0),store:wgpu::StoreOp::Store}),stencil_ops:None}),timestamp_writes:None,occlusion_query_set:None,multiview_mask:None});
                let srgb=target.format().is_srgb();
                // This format's pipelines (prepared above).
                let lit=self.lit.as_ref().map(|l|(if srgb {&l.srgb} else {&l.unorm}).as_ref().expect("low tier pipelines prepared for this format"));
                pass.set_pipeline(match (lit,&self.minimal) {(Some(l),_)=>&l.opaque,(None,Some(m))=>(if srgb {&m.srgb} else {&m.unorm}).as_ref().expect("minimum pipeline prepared for this format"),(None,None)=>unreachable!("the minimum pipeline exists without lit")});
                pass.set_bind_group(0,&t.bind,&[]);pass.set_vertex_buffer(0,self.vertices.slice(..));pass.set_vertex_buffer(1,t.instances.slice(..));pass.set_index_buffer(self.indices.slice(..),wgpu::IndexFormat::Uint32);
                if let Some(l)=&self.lit {pass.set_bind_group(1,&l.bind,&[]);pass.set_bind_group(2,&l.surface_bind,&[]);}
                let mut blending=false;
                // The sky goes after the opaque meshes (only where they left the
                // far depth) and before the blended ones.
                let sky=|pass:&mut wgpu::RenderPass,l:&LitPipelines|{pass.set_pipeline(&l.sky);pass.draw(0..3,0..1);};
                // Depth first where shading is dear (game surfaces): each pixel
                // then runs its surface once, not once per layer drawn over it.
                if let Some(l)=lit && let Some(depth)=&l.prepass {
                    pass.set_pipeline(depth);
                    for (_,_,indices,instances,solid) in &draws {if *solid {pass.draw_indexed(indices.clone(),0,instances.clone());}}
                    pass.set_pipeline(&l.opaque);
                }
                // Solid draws after the prepass take `shaded` (no depth write).
                let mut current_solid=false;
                for (_,blend,indices,instances,solid) in draws {
                    if blend && !blending && let Some(l)=lit {blending=true;sky(&mut pass,l);pass.set_pipeline(&l.blend);}
                    if !blending && let Some(l)=lit && let Some(shaded)=&l.shaded && solid!=current_solid {
                        current_solid=solid;pass.set_pipeline(if solid {shaded} else {&l.opaque});
                    }
                    pass.draw_indexed(indices,0,instances);
                }
                if !blending && let Some(l)=lit {sky(&mut pass,l);}
            }
            if let Some(q)=query {enc.write_timestamp(q,vi as u32*6+1);enc.write_timestamp(q,vi as u32*6+2);}
            if let Some(fx)=fx.0.lock().unwrap().as_mut() {
                let white=((light.sun_lux*light.sun_dir.y.max(0.0)+light.sky_lux)/std::f32::consts::PI)
                    .max(light.fx_white_floor.max(0.0)/exposure);
                fx.render_output(gpu,&mut enc,vi,target,&depth,view.cam,matrices[vi].view,vp,vp,white,exposure,light,Vec3::splat(light.sky_lux/std::f32::consts::PI),Vec3::splat(light.sky_lux/std::f32::consts::PI),1.0,None,None)?;
            }
            if let Some(q)=query {enc.write_timestamp(q,vi as u32*6+3);enc.write_timestamp(q,vi as u32*6+4);}
            if let Some(sprites)=sprites.0.lock().unwrap().as_mut() {
                sprites.render_output(gpu,&mut enc,vi,target,&depth,view.cam,matrices[vi].view,vp,vp,exposure)?;
            }
            if let Some(q)=query {enc.write_timestamp(q,vi as u32*6+5);}
            if external.is_none() && let Some(l)=&mut self.lit && l.glow.0>0.0 {let (strength,threshold)=l.glow;l.bloom.apply(gpu,&mut enc,vi,&t.color,strength,threshold);}
            if let Some(output)=output {enc.copy_texture_to_texture(t.color.as_image_copy(),wgpu::TexelCopyTextureInfo{texture:output,mip_level:0,origin:wgpu::Origin3d{x:view.x,y:view.y,z:0},aspect:wgpu::TextureAspect::All},t.color.size());}
        }
        if let (Some(ticket),Some((query,resolve)))=(&ticket,&self.query) {enc.resolve_query_set(query,0..ticket.query_count,resolve,0);enc.copy_buffer_to_buffer(resolve,0,&ticket.read,0,ticket.query_count as u64*8);}
        gpu.submit([enc.finish()]);if let Some(ticket)=ticket {ticket.submitted();}Ok(stats)
    }
}

#[repr(C)] #[derive(Clone,Copy,Pod,Zeroable)]
struct BloomParams {texel:[f32;2],direction:[f32;2],strength:f32,threshold:f32,pad:[f32;2]}
/// Eighth-size images of one view: the bright pass and the two blur halves.
struct BloomTarget {size:[u32;2],a:wgpu::TextureView,b:wgpu::TextureView,binds:[wgpu::BindGroup;4]}
/// The low tier's glow (forward_bloom.wgsl): from the finished 8-bit
/// image at an eighth of its size, screened over it.
struct Bloom {bright:wgpu::RenderPipeline,blur:wgpu::RenderPipeline,add:wgpu::RenderPipeline,layout:wgpu::BindGroupLayout,samp:wgpu::Sampler,params:[wgpu::Buffer;4],targets:Vec<BloomTarget>}
impl Bloom {
    fn new(gpu:&Gpu)->Self {
        let layout=gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("forward bloom"),entries:&[
            wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),count:None},
            wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None}]});
        let module=crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor{label:Some("forward bloom"),source:wgpu::ShaderSource::Wgsl(include_str!("shaders/forward_bloom.wgsl").into())});
        let pl=gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:&[Some(&layout)],immediate_size:0});
        let pipeline=|entry,blend:Option<wgpu::BlendState>|gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("forward bloom"),layout:Some(&pl),
            vertex:wgpu::VertexState{module:&module,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[]},
            primitive:Default::default(),depth_stencil:None,multisample:Default::default(),
            fragment:Some(wgpu::FragmentState{module:&module,entry_point:Some(entry),compilation_options:Default::default(),targets:&[Some(wgpu::ColorTargetState{format:wgpu::TextureFormat::Rgba8Unorm,blend,write_mask:wgpu::ColorWrites::COLOR})]}),multiview_mask:None,cache:gpu.pipeline_cache()});
        let screen=wgpu::BlendState{color:wgpu::BlendComponent{src_factor:wgpu::BlendFactor::OneMinusDst,dst_factor:wgpu::BlendFactor::One,operation:wgpu::BlendOperation::Add},alpha:wgpu::BlendComponent::REPLACE};
        let samp=gpu.device.create_sampler(&wgpu::SamplerDescriptor{label:Some("forward bloom"),mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
        let params=std::array::from_fn(|_|gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("forward bloom"),size:std::mem::size_of::<BloomParams>()as u64,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false}));
        Self{bright:pipeline("bright",None),blur:pipeline("blur",None),add:pipeline("add",Some(screen)),layout,samp,params,targets:Vec::new()}
    }
    /// Glow `color` (one view's finished image) with `strength`, from what is brighter than `threshold` (display value).
    fn apply(&mut self,gpu:&Gpu,enc:&mut wgpu::CommandEncoder,vi:usize,color:&wgpu::Texture,strength:f32,threshold:f32) {
        let full=[color.width(),color.height()];let size=[full[0].div_ceil(8).max(1),full[1].div_ceil(8).max(1)];
        let source=color.create_view(&Default::default());
        let make=|gpu:&Gpu|{
            let tex=|label|gpu.device.create_texture(&wgpu::TextureDescriptor{label:Some(label),size:wgpu::Extent3d{width:size[0],height:size[1],depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,
                format:wgpu::TextureFormat::Rgba8Unorm,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]}).create_view(&Default::default());
            let (a,b)=(tex("forward bloom a"),tex("forward bloom b"));
            let bind=|view:&wgpu::TextureView,i:usize|gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&self.layout,entries:&[
                wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(view)},wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(&self.samp)},wgpu::BindGroupEntry{binding:2,resource:self.params[i].as_entire_binding()}]});
            let binds=[bind(&source,0),bind(&a,1),bind(&b,2),bind(&a,3)];
            BloomTarget{size:full,a,b,binds}
        };
        while self.targets.len()<=vi {let t=make(gpu);self.targets.push(t);}
        // The source view is part of the bind group: remake it when the image changes size.
        if self.targets[vi].size!=full {self.targets[vi]=make(gpu);}
        let t=&self.targets[vi];
        let quarter=[1.0/size[0]as f32,1.0/size[1]as f32];
        let p=|texel,direction|BloomParams{texel,direction,strength,threshold,pad:[0.0;2]};
        for (i,params) in [p([1.0/full[0]as f32,1.0/full[1]as f32],[0.0,0.0]),p(quarter,[1.0,0.0]),p(quarter,[0.0,1.0]),p(quarter,[0.0,0.0])].iter().enumerate() {
            gpu.queue.write_buffer(&self.params[i],0,bytemuck::bytes_of(params));
        }
        let passes:[(&wgpu::RenderPipeline,usize,&wgpu::TextureView,bool);4]=[(&self.bright,0,&t.a,false),(&self.blur,1,&t.b,false),(&self.blur,2,&t.a,false),(&self.add,3,&source,true)];
        for (pipeline,bind,out,load) in passes {
            let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("forward bloom"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:out,depth_slice:None,resolve_target:None,
                ops:wgpu::Operations{load:if load {wgpu::LoadOp::Load} else {wgpu::LoadOp::Clear(wgpu::Color::BLACK)},store:wgpu::StoreOp::Store}})],depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None,multiview_mask:None});
            pass.set_pipeline(pipeline);pass.set_bind_group(0,&t.binds[bind],&[]);pass.draw(0..3,0..1);
        }
    }
}

/// What the low tier's pipelines are made from, kept to make those of
/// another output format later ([`Forward::prepare`]).
struct LitShaders {
    /// forward_lit.wgsl with the game's surface, and with the engine's own
    /// (the same module when the game has none).
    module:wgpu::ShaderModule,free:wgpu::ShaderModule,pl:wgpu::PipelineLayout,
    /// A depth prepass before shading (scenes with game surfaces).
    prepass:bool,
    /// The surface unpacks its uvs in the vertex stage (forward_corner.wgsl):
    /// the shading's vertex stage is then the game's module, too.
    corner:bool,
}
/// The low tier's pipelines for one output format.
struct LitPipelines {
    opaque:wgpu::RenderPipeline,blend:wgpu::RenderPipeline,
    /// Solid meshes after the depth prepass: depth already written, so no
    /// write here. The shader can `discard` (cutouts), and a GPU runs depth
    /// tests after shading for a pipeline that may discard AND writes depth:
    /// every hidden layer was shaded anyway (Dead Miles on a Tab S9+, 48-52
    /// ms whatever the triangle count, 10 December 2026).
    shaded:Option<wgpu::RenderPipeline>,
    /// The sky where nothing was drawn (forward_lit.wgsl `fs_sky`).
    sky:wgpu::RenderPipeline,
    /// Depth only, for scenes with game surfaces (forward_lit.wgsl `vs`, `fs_depth`).
    prepass:Option<wgpu::RenderPipeline>,
}
impl LitShaders {
    fn make(&self,gpu:&Gpu,format:wgpu::TextureFormat)->LitPipelines {
        let (module,free,pl)=(&self.module,&self.free,&self.pl);
        let srgb=format.is_srgb();
        // Every stage that reaches no game hook comes from `free`, the vertex
        // stage too: the depth prepass and the shading then run the same
        // vertex code, so their depths match exactly (the shading tests
        // GreaterEqual against the prepass's depth). With `corner` the shading
        // has its own; the position is `invariant` in both.
        let (vertex_module,vertex_entry)=if self.corner {(module,"vs_corner")} else {(free,"vs")};
        let pipeline=|format,entry,blend:bool,write:bool|gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("forward lit"),layout:Some(pl),
            vertex:wgpu::VertexState{module:vertex_module,entry_point:Some(vertex_entry),compilation_options:Default::default(),buffers:&[
                Some(wgpu::VertexBufferLayout{array_stride:32,step_mode:wgpu::VertexStepMode::Vertex,attributes:&wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2]}),
                Some(wgpu::VertexBufferLayout{array_stride:64,step_mode:wgpu::VertexStepMode::Instance,attributes:&wgpu::vertex_attr_array![3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Uint32,7=>Uint32,8=>Uint32,9=>Uint32]})]},
            primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:Some(write),depth_compare:Some(wgpu::CompareFunction::GreaterEqual),stencil:Default::default(),bias:Default::default()}),
            multisample:Default::default(),fragment:Some(wgpu::FragmentState{module,entry_point:Some(entry),compilation_options:Default::default(),
                targets:&[Some(wgpu::ColorTargetState{format,blend:blend.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),write_mask:wgpu::ColorWrites::ALL})]}),multiview_mask:None,cache:gpu.pipeline_cache()});
        let depth_only=|format|gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("forward lit depth"),layout:Some(pl),
            vertex:wgpu::VertexState{module:free,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[
                Some(wgpu::VertexBufferLayout{array_stride:32,step_mode:wgpu::VertexStepMode::Vertex,attributes:&wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2]}),
                Some(wgpu::VertexBufferLayout{array_stride:64,step_mode:wgpu::VertexStepMode::Instance,attributes:&wgpu::vertex_attr_array![3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Uint32,7=>Uint32,8=>Uint32,9=>Uint32]})]},
            primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:Some(true),depth_compare:Some(wgpu::CompareFunction::Greater),stencil:Default::default(),bias:Default::default()}),
            multisample:Default::default(),fragment:Some(wgpu::FragmentState{module:free,entry_point:Some("fs_depth"),compilation_options:Default::default(),
                targets:&[Some(wgpu::ColorTargetState{format,blend:None,write_mask:wgpu::ColorWrites::empty()})]}),multiview_mask:None,cache:gpu.pipeline_cache()});
        let sky_pipeline=|format,entry|gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("forward lit sky"),layout:Some(pl),
            vertex:wgpu::VertexState{module:free,entry_point:Some("vs_sky"),compilation_options:Default::default(),buffers:&[]},
            primitive:Default::default(),
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:Some(false),depth_compare:Some(wgpu::CompareFunction::GreaterEqual),stencil:Default::default(),bias:Default::default()}),
            multisample:Default::default(),fragment:Some(wgpu::FragmentState{module:free,entry_point:Some(entry),compilation_options:Default::default(),
                targets:&[Some(wgpu::ColorTargetState{format,blend:None,write_mask:wgpu::ColorWrites::ALL})]}),multiview_mask:None,cache:gpu.pipeline_cache()});
        let fs_sky=if srgb {"fs_sky_srgb"} else {"fs_sky"};
        let fs=match (self.corner,srgb) {(false,false)=>"fs",(false,true)=>"fs_srgb",(true,false)=>"fs_corner",(true,true)=>"fs_corner_srgb"};
        LitPipelines{opaque:pipeline(format,fs,false,true),blend:pipeline(format,fs,true,false),shaded:self.prepass.then(||pipeline(format,fs,false,false)),sky:sky_pipeline(format,fs_sky),prepass:self.prepass.then(||depth_only(format))}
    }
}

impl Lit {
    fn new(gpu:&Gpu,layout0:&wgpu::BindGroupLayout,inputs:LitInputs,blend_table:&[[f32;4]])->Self {
        let entry=|binding,ty|wgpu::BindGroupLayoutEntry{binding,visibility:wgpu::ShaderStages::FRAGMENT,ty,count:None};
        let uniform_ty=wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None};
        let layout=gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("forward lit"),entries:&[
            entry(0,uniform_ty),entry(1,uniform_ty),
            entry(2,wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2Array,multisampled:false}),
            entry(3,wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            entry(4,wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D3,multisampled:false}),
            entry(5,wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            entry(6,wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Storage{read_only:true},has_dynamic_offset:false,min_binding_size:None}),
            entry(7,wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}),
            entry(8,wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison))]});
        let storage=|binding|wgpu::BindGroupLayoutEntry{binding,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Storage{read_only:true},has_dynamic_offset:false,min_binding_size:None},count:None};
        let blends=wgpu::util::DeviceExt::create_buffer_init(&gpu.device,&wgpu::util::BufferInitDescriptor{label:Some("forward lit blends"),contents:bytemuck::cast_slice(blend_table),usage:wgpu::BufferUsages::STORAGE});
        let surface_layout=gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("forward lit surfaces"),entries:&[entry(0,uniform_ty),entry(1,uniform_ty),storage(2),storage(3)]});
        let module=crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor{label:Some("forward lit"),source:wgpu::ShaderSource::Wgsl(inputs.source.as_str().into())});
        // The sky and the depth prepass reach no game hook: made from the
        // text with the engine's own surface, the same in every game.
        let free_text=crate::shaders::forward_lit_game_free();
        let free=(inputs.source!=free_text).then(||crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor{label:Some("forward lit game-free"),source:wgpu::ShaderSource::Wgsl(free_text.into())}));
        let pl=gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:&[Some(layout0),Some(&layout),Some(&surface_layout)],immediate_size:0});
        let shaders=LitShaders{free:free.unwrap_or_else(||module.clone()),module,pl,prepass:inputs.prepass,corner:crate::shaders::has_corner(&inputs.source)};
        // No anisotropy: on an Adreno 740 anisotropic taps cost the shade
        // pass 3.4x (2026-11-25).
        let samp=gpu.device.create_sampler(&wgpu::SamplerDescriptor{label:Some("forward lit albedo"),address_mode_u:wgpu::AddressMode::Repeat,address_mode_v:wgpu::AddressMode::Repeat,
            mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,mipmap_filter:wgpu::MipmapFilterMode::Linear,..Default::default()});
        let probe_samp=gpu.device.create_sampler(&wgpu::SamplerDescriptor{label:Some("forward lit probes"),mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
        let uniform=gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("forward lit"),size:std::mem::size_of::<LitUniform>()as u64,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let probes=Self::probe_texture(gpu,[1,1,1],&[0u16;4]);
        let shadow_map=Self::shadow_texture(gpu,1);
        let shadow_samp=gpu.device.create_sampler(&wgpu::SamplerDescriptor{label:Some("low tier sun shadow"),mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,compare:Some(wgpu::CompareFunction::LessEqual),..Default::default()});
        let bind=Self::bind(gpu,&layout,&uniform,inputs.headlights,inputs.albedo,&samp,&probes,&probe_samp,&blends,&shadow_map,&shadow_samp);
        let map_bind=bind.clone();
        // Made with the rest, not when the first frame wants shadows.
        let cast=|masked:bool|gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("low tier sun shadow"),layout:Some(&shaders.pl),
            vertex:wgpu::VertexState{module:&shaders.free,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[
                Some(wgpu::VertexBufferLayout{array_stride:32,step_mode:wgpu::VertexStepMode::Vertex,attributes:&wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2]}),
                Some(wgpu::VertexBufferLayout{array_stride:64,step_mode:wgpu::VertexStepMode::Instance,attributes:&wgpu::vertex_attr_array![3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Uint32,7=>Uint32,8=>Uint32,9=>Uint32]})]},
            primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:Some(true),depth_compare:Some(wgpu::CompareFunction::Less),stencil:Default::default(),bias:wgpu::DepthBiasState{constant:0,slope_scale:1.5,clamp:0.0}}),
            multisample:Default::default(),fragment:masked.then_some(wgpu::FragmentState{module:&shaders.free,entry_point:Some("fs_shadow"),compilation_options:Default::default(),targets:&[]}),multiview_mask:None,cache:gpu.pipeline_cache()});
        let (cast,cast_masked)=(cast(false),cast(true));
        let surface=gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("forward lit surfaces"),size:std::mem::size_of::<SurfaceUniform>()as u64,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let surface_bind=gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("forward lit surfaces"),layout:&surface_layout,entries:&[
            wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::Buffer(wgpu::BufferBinding{buffer:&surface,offset:0,size:wgpu::BufferSize::new(16)})},
            wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Buffer(wgpu::BufferBinding{buffer:&surface,offset:0,size:wgpu::BufferSize::new(64)})},
            wgpu::BindGroupEntry{binding:2,resource:inputs.scene_tables.as_entire_binding()},wgpu::BindGroupEntry{binding:3,resource:inputs.instances.as_entire_binding()}]});
        Self{unorm:None,srgb:None,shaders,
            layout,uniform,bind,albedo:inputs.albedo.clone(),samp,headlights:inputs.headlights.clone(),probe_samp,probes,blends,grid:None,bloom:Bloom::new(gpu),shadow_map,shadow_samp,has_shadow_map:false,map_bind,cast,cast_masked,glow:(0.0,0.75),sky_sh:[[0.0;4];9],surface,surface_bind}
    }
    #[allow(clippy::too_many_arguments)]
    fn bind(gpu:&Gpu,layout:&wgpu::BindGroupLayout,uniform:&wgpu::Buffer,headlights:&wgpu::Buffer,albedo:&wgpu::TextureView,samp:&wgpu::Sampler,probes:&wgpu::TextureView,probe_samp:&wgpu::Sampler,blends:&wgpu::Buffer,shadow_map:&wgpu::TextureView,shadow_samp:&wgpu::Sampler)->wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("forward lit"),layout,entries:&[
            wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()},wgpu::BindGroupEntry{binding:1,resource:headlights.as_entire_binding()},
            wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::TextureView(albedo)},wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::Sampler(samp)},
            wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(probes)},wgpu::BindGroupEntry{binding:5,resource:wgpu::BindingResource::Sampler(probe_samp)},
            wgpu::BindGroupEntry{binding:6,resource:blends.as_entire_binding()},
            wgpu::BindGroupEntry{binding:7,resource:wgpu::BindingResource::TextureView(shadow_map)},wgpu::BindGroupEntry{binding:8,resource:wgpu::BindingResource::Sampler(shadow_samp)}]})
    }
    fn shadow_texture(gpu:&Gpu,size:u32)->wgpu::TextureView {
        gpu.device.create_texture(&wgpu::TextureDescriptor{label:Some("low tier sun shadow"),size:wgpu::Extent3d{width:size,height:size,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,
            format:wgpu::TextureFormat::Depth32Float,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]}).create_view(&Default::default())
    }
    /// The real map, from the first frame that has shadows on.
    fn want_shadow_map(&mut self,gpu:&Gpu) {
        if self.has_shadow_map {return;}
        self.has_shadow_map=true;self.shadow_map=Self::shadow_texture(gpu,SHADOW_SIZE);self.rebind(gpu);
    }
    fn rebind(&mut self,gpu:&Gpu) {
        self.bind=Self::bind(gpu,&self.layout,&self.uniform,&self.headlights,&self.albedo,&self.samp,&self.probes,&self.probe_samp,&self.blends,&self.shadow_map,&self.shadow_samp);
    }
    /// The probes' six axes side by side along x (forward_lit.wgsl `probe_axis`), half floats.
    fn probe_texture(gpu:&Gpu,size:[u32;3],texels:&[u16])->wgpu::TextureView {
        let extent=wgpu::Extent3d{width:size[0],height:size[1],depth_or_array_layers:size[2]};
        let texture=gpu.device.create_texture(&wgpu::TextureDescriptor{label:Some("forward lit probes"),size:extent,mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D3,
            format:wgpu::TextureFormat::Rgba16Float,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
        gpu.queue.write_texture(texture.as_image_copy(),bytemuck::cast_slice(texels),wgpu::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(size[0]*8),rows_per_image:Some(size[1])},extent);
        texture.create_view(&Default::default())
    }
    fn set_probes(&mut self,gpu:&Gpu,grid:crate::irradiance_volume::Grid,probes:&[crate::irradiance_volume::Probe]) {
        let [dx,dy,dz]=grid.dims;
        let mut texels=vec![0u16;(dx*6*dy*dz*4)as usize];
        for z in 0..dz {for y in 0..dy {for x in 0..dx {
            let probe=&probes[(x+y*dx+z*dx*dy)as usize];
            for axis in 0..6u32 {
                let at=(((z*dy+y)*dx*6+axis*dx+x)*4)as usize;let c=probe.axes[axis as usize];
                for (k,v) in [c.x,c.y,c.z,1.0].into_iter().enumerate() {texels[at+k]=crate::noise_field::f16_bits(v.min(65000.0));}
            }
        }}}
        self.probes=Self::probe_texture(gpu,[dx*6,dy,dz],&texels);
        self.rebind(gpu);
        self.grid=Some(grid);
    }
    fn write(&self,gpu:&Gpu,light:&Lighting,exposure:f32,beams:&[crate::volumetric::GpuLight],camera:Vec3) {
        let (gi_origin,gi_dims,on)=match self.grid {
            Some(g)=>(g.origin.extend(g.cell).to_array(),[g.dims[0]as f32,g.dims[1]as f32,g.dims[2]as f32,0.0],1.0),
            None=>([0.0,0.0,0.0,1.0],[1.0;4],0.0),
        };
        // As frame.rs `LightUniform`: aerial perspective replaces the fog.
        let fog=if light.sky_volume.is_some_and(|s|s.aerial) {[light.fog_start,light.fog_end,0.0,light.fog_height_m.max(1.0)]}
            else {[light.fog_start,light.fog_end,light.fog_density,light.fog_height_m]};
        let fill=light.indirect_fill_lux.max(0.0);
        let mut sh=self.sky_sh;sh.iter_mut().for_each(|c|c[3]=0.0);
        let mut list=[crate::volumetric::GpuLight::zeroed();MAX_BEAMS];let mut count=0;
        let (mut medium,mut tint,mut ambient)=([0.0;4],[0.0;4],[0.0;4]);
        if let Some(v)=light.volumetric.filter(|v|v.density>0.0&&v.intensity>0.0) {
            let mut sorted:Vec<_>=beams.iter().filter(|b|Vec3::from_slice(&b.position_range[..3]).distance(camera)<b.position_range[3]+40.0).collect();
            sorted.sort_by(|a,b|Vec3::from_slice(&a.position_range[..3]).distance(camera).total_cmp(&Vec3::from_slice(&b.position_range[..3]).distance(camera)));
            for (out,b) in list.iter_mut().zip(sorted) {*out=*b;count+=1;}
            medium=[v.density,v.anisotropy,v.intensity,count as f32];tint=v.color.extend(v.extinction).to_array();ambient=v.ambient.extend(v.length).to_array();
        }
        gpu.queue.write_buffer(&self.surface,0,bytemuck::bytes_of(&SurfaceUniform{cam:camera.extend(0.0).to_array(),sun_dir:light.sun_dir.extend(light.sun_lux).to_array(),
            sun_color:light.sun_color.extend(1.0).to_array(),anim:[light.time,light.emissive_scale(),1.2*2f32.powf(light.ev100),0.0]}));
        gpu.queue.write_buffer(&self.uniform,0,bytemuck::bytes_of(&LitUniform{tone:[exposure,light.emissive_scale(),light.contrast,light.saturation],sky:[fill,fill*0.97,fill*0.92,on],gi_origin,gi_dims,medium,tint,ambient,sh,fog,air:light.fog_scattering_albedo.extend(light.fog_phase_g).to_array(),beams:list}));
    }
}

#[cfg(test)] mod tests {
    use super::*;

    #[test]
    fn a_small_mesh_keeps_its_thin_parts() {
        let scene=crate::Scene::default();
        let mesh=|radius|crate::scene::MeshRef{first_cluster:0,cluster_count:0,sphere:[0.,0.,0.,radius]};
        // A bike's handlebar is 24 mm thick; a boulder keeps the coarse cut.
        assert!(super::mesh_error(&scene,&mesh(0.5))<0.012);
        assert_eq!(super::mesh_error(&scene,&mesh(20.)),super::base_error(&scene));
    }

    #[test]
    fn tree_lod_cuts_include_the_exact_handoff_once() {
        let cuts = |first, end| lod_cuts(first, end, true).collect::<Vec<_>>();
        assert_eq!(cuts(0.0, None), [0.0, 0.01, 0.03, 0.1, 0.3]);
        assert_eq!(cuts(0.1, None), [0.1, 0.3]);
        assert_eq!(cuts(0.1, Some(0.2)), [0.1, 0.2]);
        assert_eq!(cuts(0.1, Some(0.3)), [0.1, 0.3]);
        assert_eq!(cuts(0.1, Some(0.5)), [0.1, 0.3, 0.5]);
        assert_eq!(cuts(0.1, Some(0.08)), [0.0, 0.01, 0.03, 0.08]);
    }

    #[test]
    fn untextured_minimum_stays_below_the_tree_handoff() {
        let cuts = |end| lod_cuts(0.1, end, false).collect::<Vec<_>>();
        assert_eq!(cuts(None), [0.1, 0.3]);
        assert_eq!(cuts(Some(0.5)), [0.1, 0.3]);
        assert_eq!(cuts(Some(0.2)), [0.1]);
        assert_eq!(cuts(Some(0.1)), [0.0, 0.01, 0.03]);
        assert_eq!(cuts(Some(0.005)), [0.0]);
    }

    #[test]
    fn tree_terminal_cut_uses_one_projected_pixel_per_view() {
        let mesh = Mesh { lods: lod_cuts(0.1, Some(0.5), true).map(|e| (e, vec![])).collect() };
        assert_eq!(mesh.lod(1.0, 500.0, 249.0), 1);
        assert_eq!(mesh.lod(1.0, 500.0, 250.0), 2);
        assert_eq!(mesh.lod(2.0, 500.0, 250.0), 0);
        assert_eq!(mesh.lod(2.0, 250.0, 250.0), 2);
    }

    #[test] fn minimum_preserves_per_eye_hiding_and_reactivated_owner_geometry() {
        let gpu=Gpu::new().unwrap();let mut scene=Scene::default();scene.graphics.minimal_forward=true;
        let m=scene.add_material(crate::scene::Material{tint:[1.,0.,0.],layer:-1,roughness:1.,flags:crate::scene::EMISSIVE,scale:30000.,metal:0.});
        let mesh=scene.add_mesh(&crate::primitives::quad(m).mesh());scene.add_instance(mesh,glam::Affine3A::IDENTITY);
        scene.instances[0].hide_in_views(1);
        let light=Lighting{sun_lux:0.,sky_lux:0.,..Default::default()};
        let renderer=crate::Renderer::new(&gpu,&scene,&light);
        let camera=crate::Camera{pos:Vec3::new(0.,0.,3.),target:Vec3::ZERO,fov_y:1.,near:0.05};
        let views=[ViewRect{cam:camera,x:0,y:0,w:64,h:64},ViewRect{cam:camera,x:64,y:0,w:64,h:64}];
        let draw=||renderer.try_render_views(&gpu,&views,&light,128,64,&[]).unwrap().0;
        let pixel=|image:&[u8],x:usize|image[(32*128+x)*4];
        let initial=draw();assert_eq!(pixel(&initial,32),0);assert!(pixel(&initial,96)>100);
        let eye=||gpu.device.create_texture(&wgpu::TextureDescriptor{label:Some("direct SRGB test eye"),size:wgpu::Extent3d{width:64,height:64,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::COPY_SRC,view_formats:&[]});
        let left=eye();let right=eye();
        renderer.try_render_eye_targets(&gpu,&views,&light,&[&left,&right]).unwrap();
        let direct=[gpu.read_rgba8(&left),gpu.read_rgba8(&right)];
        for (eye,image) in direct.iter().enumerate() {for y in 0..64 {for x in 0..64 {for c in 0..4 {
            assert!(image[(y*64+x)*4+c].abs_diff(initial[(y*128+x+eye*64)*4+c])<=1,"direct eye differs from offscreen output");
        }}}}
        scene.instances[0].cluster_count=0;renderer.update_instances(&gpu,0,&scene.instances).unwrap();
        let hidden=draw();assert_eq!(pixel(&hidden,32),0);assert_eq!(pixel(&hidden,96),0);
        scene.update_instance(0,mesh,glam::Affine3A::IDENTITY);scene.instances[0].hide_in_views(0);
        renderer.update_instances(&gpu,0,&scene.instances).unwrap();let shown=draw();assert!(pixel(&shown,32)>100&&pixel(&shown,96)>100);
    }
    #[test] fn glow_starts_where_the_hdr_threshold_ends_up_on_screen() {
        let at=[0.18,0.5,1.0,2.0,3.0].map(glow_threshold);
        assert!((at[0]-0.5).abs()<0.03 && (at[2]-0.79).abs()<0.01 && (at[4]-0.91).abs()<0.01,"{at:?}");
        assert!(at.windows(2).all(|w|w[0]<w[1]) && glow_threshold(0.0)>=0.0 && glow_threshold(16.0)<=0.95);
    }
    #[test] fn sun_map_holds_the_view_and_moves_by_whole_texels() {
        let sun=Vec3::new(0.4,0.8,0.3).normalize();
        let cam=|x:f32,yaw:f32|{let pos=Vec3::new(x,30.,0.);crate::Camera{pos,target:pos+Vec3::new(yaw.sin(),-0.8,-yaw.cos()),fov_y:0.8,near:0.1}};
        let (a,texel)=shadow_view(&cam(0.,0.),2.2,sun,70.);
        // Everything the camera sees up to 70 m away lies in the map.
        let c=cam(0.,0.);let forward=(c.target-c.pos).normalize();let right=forward.cross(Vec3::Y).normalize();let up=right.cross(forward);let t=(c.fov_y*0.5).tan();
        for d in [1.,35.,70.] {for (x,y) in [(0.,0.),(1.,1.),(-1.,1.),(1.,-1.),(-1.,-1.)] {
            let q=a.project_point3(c.pos+(forward+right*x*t*2.2+up*y*t)*d);
            assert!(q.x.abs()<=1.001 && q.y.abs()<=1.001 && (0.0..=1.0).contains(&q.z),"{d} {x} {y}: {q}");
        }}
        // Moved and turned, a point keeps its place within its texel.
        let place=|m:glam::Mat4|m.project_point3(Vec3::new(3.,1.,-20.)).truncate()*(SHADOW_SIZE as f32*0.5);
        for (x,yaw) in [(0.37,0.),(5.1,0.2),(-2.,1.)] {
            let (b,other)=shadow_view(&cam(x,yaw),2.2,sun,70.);assert!((other-texel).abs()<1e-5);
            let moved=place(b)-place(a);assert!((moved-moved.round()).abs().max_element()<0.02,"{moved}");
        }
    }
    #[test] fn low_tier_draws_sun_shadows_only_where_asked() {
        let gpu=Gpu::new().unwrap();let mut scene=Scene::default();scene.graphics.forward_lit=true;
        let m=scene.add_material(crate::scene::Material{tint:[0.8;3],layer:-1,roughness:1.0,flags:crate::scene::TWO_SIDED,scale:1.,metal:0.});
        let mesh=scene.add_mesh(&crate::primitives::quad(m).mesh());
        let flat=|s:f32,at:Vec3|glam::Affine3A::from_scale_rotation_translation(Vec3::splat(s),glam::Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),at);
        scene.add_instance(mesh,flat(20.,Vec3::ZERO));
        // A lid beside the picture: only its shadow falls into the middle.
        scene.add_instance(mesh,flat(1.,Vec3::new(6.,6.,0.)));
        let renderer=|light:&Lighting|crate::Renderer::new(&gpu,&scene,light);
        let light=Lighting{sun_dir:Vec3::new(1.,1.,0.).normalize(),sun_lux:50000.,sky_lux:2000.,ev100:14.,..Default::default()};
        let views=[ViewRect{cam:crate::Camera{pos:Vec3::new(0.,5.,0.01),target:Vec3::ZERO,fov_y:0.8,near:0.05},x:0,y:0,w:64,h:64}];
        let at=|pixels:&[u8],x:usize|pixels[(32*64+x)*4] as i32;
        let plain=renderer(&light).try_render_views(&gpu,&views,&light,64,64,&[]).unwrap().0;
        assert!((at(&plain,32)-at(&plain,4)).abs()<4,"no shadow unless asked for");
        let light=Lighting{low_tier_shadow_m:10.,..light};
        let shadowed=renderer(&light).try_render_views(&gpu,&views,&light,64,64,&[]).unwrap().0;
        assert!(at(&shadowed,32)+40<at(&shadowed,4),"shadow {} beside {}",at(&shadowed,32),at(&shadowed,4));
        assert!((at(&shadowed,4)-at(&plain,4)).abs()<4,"the open floor shades itself");
    }
    #[test] fn low_tier_direct_srgb_eyes_match_its_own_output() {
        // The low tier makes its sRGB pipelines at the first sRGB eye frame
        // (no OpenXR runner here): the same picture as its Rgba8Unorm output.
        let gpu=Gpu::new().unwrap();let mut scene=Scene::default();scene.graphics.forward_lit=true;
        let m=scene.add_material(crate::scene::Material{tint:[0.8,0.3,0.1],layer:-1,roughness:0.5,flags:0,scale:1.,metal:0.});
        let mesh=scene.add_mesh(&crate::primitives::quad(m).mesh());scene.add_instance(mesh,glam::Affine3A::IDENTITY);
        let light=Lighting{sun_lux:20000.,sky_lux:5000.,ev100:12.,..Default::default()};
        let renderer=crate::Renderer::new(&gpu,&scene,&light);
        let camera=crate::Camera{pos:Vec3::new(0.3,0.2,3.),target:Vec3::ZERO,fov_y:1.,near:0.05};
        let views=[ViewRect{cam:camera,x:0,y:0,w:64,h:64}];
        let offscreen=renderer.try_render_views(&gpu,&views,&light,64,64,&[]).unwrap().0;
        let eye=gpu.device.create_texture(&wgpu::TextureDescriptor{label:Some("direct sRGB low tier eye"),size:wgpu::Extent3d{width:64,height:64,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::COPY_SRC,view_formats:&[]});
        renderer.try_render_eye_targets(&gpu,&views,&light,&[&eye]).unwrap();
        let direct=gpu.read_rgba8(&eye);
        let worst=direct.iter().zip(&offscreen).map(|(a,b)|a.abs_diff(*b)).max().unwrap();
        // Hardware sRGB encoding of the eye against the shader's own
        // encoding (fs vs fs_srgb): a few levels apart, not a picture apart.
        assert!(worst<=8,"direct sRGB eye differs from the offscreen output by {worst}");
        assert!(offscreen.chunks_exact(4).any(|p|p[0]>p[2]+40),"the lit quad is missing");
        // The other order (an OpenXR renderer's offscreen diagnostic): eye
        // first, then the Rgba8Unorm pipelines at the first offscreen frame.
        // (Not compared: the eye path does not upload the sky SH and lights
        // the offscreen path does, so a first eye differs from a later one.)
        let renderer=crate::Renderer::new(&gpu,&scene,&light);
        renderer.try_render_eye_targets(&gpu,&views,&light,&[&eye]).unwrap();
        assert_eq!(renderer.try_render_views(&gpu,&views,&light,64,64,&[]).unwrap().0,offscreen,"offscreen after an eye draws the same picture");
    }
    #[test] fn minimum_skips_owners_beyond_the_draw_distance_or_too_small_to_see() {
        let gpu=Gpu::new().unwrap();
        let draw=|distance:f32,angle:f32,z:f32|{
            let mut scene=Scene::default();scene.graphics.minimal_forward=true;
            scene.graphics.minimal_draw_distance=distance;scene.graphics.minimal_min_angle=angle;
            let m=scene.add_material(crate::scene::Material{tint:[1.,0.,0.],layer:-1,roughness:1.,flags:crate::scene::EMISSIVE,scale:30000.,metal:0.});
            let mesh=scene.add_mesh(&crate::primitives::quad(m).mesh());scene.add_instance(mesh,glam::Affine3A::from_translation(Vec3::new(0.,0.,z)));
            let light=Lighting{sun_lux:0.,sky_lux:0.,..Default::default()};
            let renderer=crate::Renderer::new(&gpu,&scene,&light);
            let camera=crate::Camera{pos:Vec3::new(0.,0.,3.),target:Vec3::new(0.,0.,z),fov_y:1.,near:0.05};
            let image=renderer.try_render_views(&gpu,&[ViewRect{cam:camera,x:0,y:0,w:64,h:64}],&light,64,64,&[]).unwrap().0;
            image[(32*64+32)*4]
        };
        assert!(draw(0.,0.,0.)>100,"no limits: drawn");
        assert!(draw(50.,0.,0.)>100,"within the draw distance");
        assert_eq!(draw(50.,0.,-60.),0,"beyond the draw distance");
        assert!(draw(0.,0.01,0.)>100,"large enough");
        assert_eq!(draw(0.,0.5,0.),0,"smaller than the minimum angle");
    }
    #[test] fn minimum_keeps_explosion_and_ion_column_visible_until_their_expiry() {
        let gpu=Gpu::new().unwrap();let mut scene=Scene::default();scene.graphics.minimal_forward=true;
        let m=scene.add_material(crate::scene::Material{tint:[0.2;3],layer:-1,roughness:1.,flags:0,scale:1.,metal:0.});
        let mesh=scene.add_mesh(&crate::primitives::quad(m).mesh());scene.add_instance(mesh,glam::Affine3A::from_translation(Vec3::new(0.,0.,-100.)));
        let light=Lighting{sun_lux:0.,sky_lux:0.,fx_white_floor:1.,..Default::default()};
        let renderer=crate::Renderer::new(&gpu,&scene,&light);
        let camera=crate::Camera{pos:Vec3::new(0.,1.,8.),target:Vec3::new(0.,1.,0.),fov_y:1.,near:0.05};
        let views=[ViewRect{cam:camera,x:0,y:0,w:256,h:160}];
        let draw=||renderer.try_render_views(&gpu,&views,&light,256,160,&[]).unwrap().0;
        let baseline=draw();let mut fx=crate::fx::Effects::default();
        fx.explosion(0.,Vec3::new(-2.,0.7,0.),1.5,Vec3::new(1.,0.5,0.1));
        fx.column(crate::fx::AdditiveColumn{position:Vec3::new(2.,-2.,0.),height:8.,radius:[0.3;2],color:[Vec3::new(0.05,0.5,1.);2],opacity:[0.8;2],radiance:[50000.;2],..Default::default()}).unwrap();
        fx.flush(&gpu,&renderer,0.2).unwrap();let active=draw();
        let mut changed=[0usize;2];
        for (index,(a,b)) in active.chunks_exact(4).zip(baseline.chunks_exact(4)).enumerate() {
            if a[..3].iter().zip(b).any(|(x,y)|x.abs_diff(*y)>20) {changed[(index%256)/128]+=1;}
        }
        assert!(changed[0]>30,"explosion disappeared: {changed:?}");
        assert!(changed[1]>30,"ion column disappeared: {changed:?}");
        if let Ok(path)=std::env::var("WARP_FX_CAPTURE") {crate::write_png(std::path::Path::new(&path),256,160,&active).unwrap();}
        let eye=gpu.device.create_texture(&wgpu::TextureDescriptor{label:Some("direct FX eye"),size:wgpu::Extent3d{width:256,height:160,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::COPY_SRC,view_formats:&[]});
        renderer.try_render_eye_targets(&gpu,&views,&light,&[&eye]).unwrap();
        let direct=gpu.read_rgba8(&eye);let mut visible=[0;2];
        for (i,pixel) in direct.chunks_exact(4).enumerate() {if pixel[..3].iter().any(|v|*v>20){visible[(i%256)/128]+=1;}}
        assert!(visible.iter().all(|v|*v>30),"gameplay FX disappeared from direct sRGB attachment: {visible:?}");
        fx.flush(&gpu,&renderer,10.).unwrap();assert_eq!(draw(),baseline,"expired gameplay effects remain visible");
    }

}
