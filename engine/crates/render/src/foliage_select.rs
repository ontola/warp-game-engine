//! GPU forest selection, independent of the CPU near-tree pool.
//!
//! Immutable preorder recipe trees are shared by any number of instances.
//! Phase one uses historical depth only to defer work. Phase two retests that
//! work against CURRENT depth. No readback or CPU tree shortlist is required.
//! foliage_runtime connects a budgeted consumer union to actual source/voxel draws.
//! Consumers must discard records whose instance fallback flag is nonzero and
//! render that instance's resident root instead. This avoids holes AND duplicate
//! partial subtrees on overflow. Independent cuts need separate scratch; the
//! runtime shares residency while choosing separate camera and shadow cuts.
//! Cameras share a class cut; independent per-camera cuts remain future work.
use crate::Gpu;
use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use wgpu::util::DeviceExt;
pub const NONE:u32=u32::MAX;
/// The most storage buffers any GPU forest pipeline layout binds in one stage
/// (engine/docs/browser.md). The forest refuses devices below it; the
/// budgeted refine admission (KERN_FOLIAGE_CUT=budget) needs 10 and is left
/// out below that.
pub(crate) const STORAGE_BUFFERS:u32=8;
#[repr(C)]
#[derive(Clone,Copy,Debug,Pod,Zeroable)]
pub struct Node {
    /// Local-space conservative animated subtree sphere.
    pub sphere:[f32;4],
    /// Geometric error metres; optical filter footprint metres (zero = unfiltered);
    /// camera and shadow splat upper bounds (exact integer floats).
    pub error:[f32;4],
    /// First child (NONE for leaf), exclusive subtree end, representation ID, flags.
    /// Flag bit 0: resident overflow fallback only; always refine normally.
    /// Flag bit 1: whole-root voxel choice, emitted without a transient slot.
    /// Flag bit 2: source representation (consumer diagnostics; not an LOD override).
    /// Bits8..31: conservative source cluster work including repeated templates.
    pub links:[u32;4],
}
#[repr(C)]
#[derive(Clone,Copy,Debug,Pod,Zeroable)]
pub struct Instance {
    pub rows:[[f32;4];3],
    /// Conservative linear transform scale bound, world wind padding,
    /// resident proxy camera/shadow splat upper bounds (exact integer floats).
    pub scale:[f32;4],
    /// Root node, stable generation, reserved. Array position is the stable ID.
    pub info:[u32;4],
}
/// Visibility ownership is explicit: projection shape cannot distinguish a
/// perspective lamp from a camera, or an orthographic camera from the sun.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
#[repr(u32)]
pub enum ConsumerKind { Camera=0, Shadow=1 }
#[derive(Clone,Copy)]
pub struct ConsumerView {pub projection:crate::part_wind::AnimationView,pub kind:ConsumerKind}
impl ConsumerView {
    pub fn camera(projection:crate::part_wind::AnimationView)->Self {Self {projection,kind:ConsumerKind::Camera}}
    pub fn shadow(projection:crate::part_wind::AnimationView)->Self {Self {projection,kind:ConsumerKind::Shadow}}
    fn packed(self)->Result<Consumer,String> {
        let v=self.projection;
        if !v.view_projection.is_finite() || v.viewport.contains(&0) {return Err("invalid foliage consumer projection".into());}
        Ok(Consumer {vp:v.view_projection.to_cols_array(),pixels:[v.viewport[0]as f32,v.viewport[1]as f32,self.kind as u32 as f32,0.]})
    }
}
#[repr(C)]
#[derive(Clone,Copy,Pod,Zeroable)]
struct Consumer {vp:[f32;16],pixels:[f32;4]}
#[repr(C)]
#[derive(Clone,Copy,Pod,Zeroable)]
struct Uniform {consumers:[Consumer;32],consumer_count:[u32;4],vp:[f32;16],previous_vp:[f32;16],pixels:[f32;4],counts:[u32;4],
    /// x: first vec4 of the trees in the catalog buffer (Region::catalog).
    catalog:[u32;4],
    /// World XZ, start and end. Only the multi-consumer forest cut uses this.
    handover:[f32;4]}

fn validate(nodes:&[Node],instances:&[Instance],capacity:u32)->Result<(),String> {
    if nodes.is_empty() || instances.is_empty() || capacity==0 {return Err("empty foliage selection input/capacity".into());}
    if (nodes.len()as u64)*(instances.len()as u64)>u32::MAX as u64/2 {return Err("foliage traversal counter budget exceeded".into());}
    let mut ends=Vec::<usize>::new();
    for (i,n) in nodes.iter().enumerate() {
        while ends.last()==Some(&i) {ends.pop();}
        if !n.sphere.iter().chain(n.error.iter()).all(|x|x.is_finite()) || n.sphere[3]<0. || n.error[0]<0. || n.error[1]<0.
            || n.error[2..].iter().any(|v|*v<0. || *v>16777216. || v.fract()!=0.)
            || n.links[1]as usize<=i || n.links[1]as usize>nodes.len()
            || ends.last().is_some_and(|&end|n.links[1]as usize>end) {
            return Err("invalid foliage subtree bounds/escape".into());
        }
        if n.links[0]==NONE {
            if n.links[1]as usize!=i+1 {return Err("leaf must escape to next node".into());}
        }else {
            if n.links[0]as usize!=i+1 || n.links[1]as usize<=i+1 {return Err("children must be contiguous preorder".into());}
            // Every immediate child is inside the parent envelope. This is
            // required for safe subtree culling, not merely authoring advice.
            let mut child=i+1;
            while child<(n.links[1]as usize) {
                let c=&nodes[child];
                let d=glam::Vec3::from_slice(&c.sphere).distance(glam::Vec3::from_slice(&n.sphere));
                if !d.is_finite() || d+c.sphere[3]>n.sphere[3]+1e-5 {return Err("child outside foliage parent envelope".into());}
                if c.links[1]as usize<=child || c.links[1]>n.links[1] {return Err("invalid foliage child escape".into());}
                child=c.links[1]as usize;
            }
            ends.push(n.links[1]as usize);
        }
    }
    for t in instances {
        if t.info[0]as usize>=nodes.len() || !t.rows.iter().flatten().chain(t.scale.iter()).all(|v|v.is_finite())
            || t.scale[2..].iter().any(|v|*v<0. || *v>16777216. || v.fract()!=0.)
            || t.scale[0]<=0. || t.scale[1]<0. {return Err("invalid foliage instance".into());}
        // ||A||2 <= sqrt(||A||1 * ||A||infinity); permits nonuniform scales and
        // shear without unsafe culling. A supplied larger bound is fine.
        let row=(0..3).map(|r|(0..3).map(|c|t.rows[r][c].abs()).sum::<f32>()).fold(0.,f32::max);
        let col=(0..3).map(|c|(0..3).map(|r|t.rows[r][c].abs()).sum::<f32>()).fold(0.,f32::max);
        if t.scale[0]+1e-5<(row*col).sqrt() {return Err("foliage scale bound is not conservative".into());}
    }
    Ok(())
}

/// Safety ceiling until a lower source-work limit passes normal-scene visual acceptance.
pub const DEFAULT_SOURCE_CLUSTER_BUDGET:u32=1<<30;

/// A range of a shared storage buffer that one pass binds on its own.
#[derive(Clone,Debug)]
pub struct Region {pub buffer:wgpu::Buffer,pub offset:u64,size:u64}
impl Region {
    /// Selected records (vec4 per record), their consumer masks and the
    /// per-tree direct roots in one buffer, each range 256-byte aligned
    /// (foliage_refine.wgsl selected_consumers_at / selected_direct_at).
    /// Nodes (with their work tables) from 0 and trees from the next
    /// 256-byte boundary, read-only (foliage_refine.wgsl / foliage_select.wgsl
    /// node_* / tree_* accessors). The trees range stays writable from the CPU.
    fn catalog(gpu:&Gpu,nodes:&[u8],trees:&[u8])->(Region,Region) {
        let at=(nodes.len()as u64).div_ceil(256)*256;let mut bytes=vec![0u8;(at as usize)+trees.len()];
        bytes[..nodes.len()].copy_from_slice(nodes);bytes[at as usize..].copy_from_slice(trees);
        use wgpu::util::DeviceExt;
        let buffer=gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {label:Some("foliage hierarchy and trees"),contents:&bytes,
            usage:wgpu::BufferUsages::STORAGE|wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::COPY_SRC});
        (Region {buffer:buffer.clone(),offset:0,size:nodes.len()as u64},Region {buffer,offset:at,size:trees.len()as u64})
    }
    /// Camera and shadow demand first, followed by source history planes
    /// (one Demand per 32 source transitions). Materialize reads just the
    /// original publications and the separately aligned fallback words.
    fn per_tree(gpu:&Gpu,trees:u32,history_planes:u32)->(Region,Region) {
        let demand=trees as u64*16*(2+history_planes as u64);let at=demand.div_ceil(256)*256;
        let buffer=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("forest root demand and fallbacks"),size:at+trees as u64*4,
            usage:wgpu::BufferUsages::STORAGE|wgpu::BufferUsages::COPY_SRC|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        (Region {buffer:buffer.clone(),offset:0,size:demand},Region {buffer,offset:at,size:trees as u64*4})
    }
    fn selected(gpu:&Gpu,capacity:u32,trees:u32)->(Region,Region,Region) {
        let align=|n:u64|n.div_ceil(256)*256;
        let records=capacity as u64*16;let consumers=align(records);let direct=consumers+align(capacity as u64*4);
        let buffer=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("selected foliage records, consumers and direct roots"),size:direct+align(trees as u64*4),
            usage:wgpu::BufferUsages::STORAGE|wgpu::BufferUsages::COPY_SRC|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        (Region {buffer:buffer.clone(),offset:0,size:records},Region {buffer:buffer.clone(),offset:consumers,size:capacity as u64*4},Region {buffer,offset:direct,size:trees as u64*4})
    }
    pub(crate) fn new(buffer:wgpu::Buffer,offset:u64,size:u64)->Region {Region {buffer,offset,size}}
    pub fn binding(&self)->wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {buffer:&self.buffer,offset:self.offset,size:std::num::NonZeroU64::new(self.size)})
    }
    pub fn size(&self)->u64 {self.size}
    pub fn clear(&self,enc:&mut wgpu::CommandEncoder) {enc.clear_buffer(&self.buffer,self.offset,Some(self.size));}
    pub fn write(&self,gpu:&Gpu,offset:u64,data:&[u8]) {gpu.queue.write_buffer(&self.buffer,self.offset+offset,data);}
    /// Blocking readback of the range as words (tests and diagnostics).
    pub fn read(&self,gpu:&Gpu)->Vec<u32> {
        let out=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("region readback"),size:self.size.max(4),usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false});
        let mut enc=gpu.device.create_command_encoder(&Default::default());enc.copy_buffer_to_buffer(&self.buffer,self.offset,&out,0,self.size);gpu.queue.submit([enc.finish()]);
        out.slice(..).map_async(wgpu::MapMode::Read,|_|{});gpu.wait();
        let view=out.slice(..).get_mapped_range().expect("region readback");let words=bytemuck::cast_slice::<u8,u32>(&view).to_vec();drop(view);words
    }
}
pub struct Selector {
    source_cluster_budget:std::sync::atomic::AtomicU32,
    /// The hierarchy (nodes, then their source work tables) and the trees, in one
    /// read-only buffer that refine and select bind whole (Region::catalog).
    pub(crate) _nodes:Region,pub(crate) _instances:Region,pub(crate) uniform:wgpu::Buffer,
    /// vec4(instance ID, node ID, representation ID, generation).
    pub records:Region,
    /// Per-record camera256/shadow512 demand. Zero is the legacy union contract.
    pub record_consumers:Region,
    pub asset_requests:wgpu::Buffer,pub(crate) asset_pages:wgpu::Buffer,asset_state:std::sync::Mutex<Vec<[u32;4]>>,pinned_pages:Vec<bool>,compact_assets:wgpu::ComputePipeline,
    deferred:wgpu::Buffer,
    /// count, deferred count, deferred overflow, output overflow, tested,
    /// frustum rejected, current-depth rejected, direct roots; indirect args at 32/48.
    /// Tested nodes counts the emitting walk, not the budget-count prepass.
    /// Word 11: frontier overflow requests; word 15: peak requested frontier.
    pub counters:wgpu::Buffer,
    /// Separate indirect arguments: deferred dispatch at 0, consumer dispatch at 12.
    pub arguments:wgpu::Buffer,
    /// One u32 per instance, reset each frame. See module consumer contract.
    pub fallback:Region,
    /// Camera whole-tree representation + 1 (shadow when outside all cameras).
    /// Full independent publications are held in demand; this is a diagnostic compatibility map.
    pub direct:Region,
    children:wgpu::Buffer,pub(crate) levels:u32,
    pub(crate) demand:Region,
    /// compact_asset_requests' own layout (asset pages and requests), so the
    /// traversal layout stays within 8 storage buffers.
    assets_bind:wgpu::BindGroup,
    layout:wgpu::BindGroupLayout,first:wgpu::ComputePipeline,second:wgpu::ComputePipeline,finish:wgpu::ComputePipeline,
    pub(crate) count:u32,capacity:u32,deferred_capacity:u32,
    pub(crate) refiner:crate::foliage_refine::Refiner,
    pub(crate) seed_visibility:wgpu::Buffer,seed_classifier:crate::foliage_seed_visibility::Visibility,
    binds:std::sync::Mutex<crate::frame::resource_cache::BindGroups<4>>,
}
impl Selector {
    pub(crate) fn dimensions(&self)->(u32,u32) {(self.capacity,self.count)}
    pub fn new(gpu:&Gpu,nodes:&[Node],instances:&[Instance],capacity:u32,deferred_capacity:u32)->Result<Self,String> {
        Self::with_source_tables(gpu,nodes,&[],instances,capacity,deferred_capacity)
    }
    /// `source_tables[i]`: node i's source clusters per error bin
    /// (foliage_source_pages::source_work_table). Empty books every source
    /// node at its full count (links.w >> 8) in every bin.
    pub fn with_source_tables(gpu:&Gpu,nodes:&[Node],source_tables:&[crate::foliage_pages::source::PackedSourceTable],instances:&[Instance],capacity:u32,deferred_capacity:u32)->Result<Self,String> {
        let work_capacity=(instances.len()as u32).saturating_mul(8).max(capacity.saturating_mul(4)).max(4096).min(1<<20).max(instances.len()as u32);
        Self::with_capacity_and_tables(gpu,nodes,source_tables,instances,capacity,deferred_capacity,work_capacity)
    }
    pub fn with_work_capacity(gpu:&Gpu,nodes:&[Node],instances:&[Instance],capacity:u32,deferred_capacity:u32,work_capacity:u32)->Result<Self,String> {
        Self::with_capacity_and_tables(gpu,nodes,&[],instances,capacity,deferred_capacity,work_capacity)
    }
    /// Bounded frontier storage. Overflow publishes a complete resident root,
    /// never a partial cut. This is a memory budget, not a backend switch.
    fn with_capacity_and_tables(gpu:&Gpu,nodes:&[Node],source_tables:&[crate::foliage_pages::source::PackedSourceTable],instances:&[Instance],capacity:u32,deferred_capacity:u32,work_capacity:u32)->Result<Self,String> {
        validate(nodes,instances,capacity)?;
        if !source_tables.is_empty() && source_tables.len()!=nodes.len() {return Err("one source work table per foliage node".into());}
        // The hierarchy buffer holds the nodes, then one table per node in a
        // node-sized record (foliage_refine.wgsl source_work_at).
        let mut uploaded=nodes.to_vec();
        uploaded.extend((0..nodes.len()).map(|i|{
            let t=source_tables.get(i).copied().unwrap_or(crate::foliage_pages::source::FULL_SOURCE_TABLE);
            bytemuck::cast::<[u32;12],Node>(t)
        }));
        let limit=gpu.device.limits();
        let work_capacity=work_capacity.max((instances.len()as u32).checked_mul(2).ok_or("foliage consumer root capacity overflow")?);
        if work_capacity<(instances.len()as u32) || work_capacity.div_ceil(64)>limit.max_compute_workgroups_per_dimension
            || limit.max_storage_buffers_per_shader_stage<STORAGE_BUFFERS || limit.max_compute_workgroups_per_dimension<32768 {return Err("foliage work queue exceeds device limits".into());}
        let page_count=nodes.iter().map(|n|n.links[2]).max().unwrap_or(0).checked_add(1).ok_or("asset page ID overflow")?;
        if page_count>1<<20 {return Err("asset page catalog exceeds bounded request capacity".into());}
        let mut pinned_pages=vec![false;page_count as usize];
        // Only the complete root fallback is mandatory. Whole-root detail
        // candidates also use bit 1, but must remain evictable.
        let mut root=0usize;
        while root<nodes.len() {let n=&nodes[root];if n.links[3]&2!=0 {pinned_pages[n.links[2]as usize]=true;}root=n.links[1]as usize;}
        let mut asset_state=vec![[1u32,0,1,0];page_count as usize];asset_state[0][3]=1;
        let mut ends=Vec::new();let mut levels=0;
        for (i,node) in nodes.iter().enumerate() {
            while ends.last()==Some(&i){ends.pop();}
            levels=levels.max(ends.len()as u32+1);
            if node.links[0]!=NONE {ends.push(node.links[1]as usize);}
        }

        // Each split to source geometry gets its own hysteresis bit. A
        // voxel has no source work table, so its first unused word can
        // carry the one-based transition number within this recipe.
        let mut history_planes=0u32;
        let mut recipe_end=0;
        let mut transition=0u32;
        let mut children=vec![0u32;nodes.len()*2];
        for (i,node) in nodes.iter().enumerate() {
            if i==recipe_end {recipe_end=node.links[1]as usize;transition=0;}
            children[i*2]=children.len()as u32;
            if node.links[0]!=NONE {
                let mut child=node.links[0];
                let mut to_source=false;
                while child<node.links[1] {
                    to_source|=nodes[child as usize].links[3]&4!=0;
                    children.push(child);children[i*2+1]+=1;child=nodes[child as usize].links[1];
                }
                // A card has a work table; its id takes the shadow splat
                // word (error.w), which source geometry never books.
                let card=node.links[3]&12==12;
                if node.links[3]>>8==0 || card {
                    // Bound history to 64 bytes per root even for bespoke
                    // hierarchies. Excess splits still obey the error cut.
                    let bit=if to_source && transition<128 {
                        transition+=1;
                        history_planes=history_planes.max(transition.div_ceil(32));
                        transition
                    }else{0};
                    if card {uploaded[i].error[3]=bit as f32;} else {uploaded[nodes.len()+i].links[0]=bit;}
                }
            }
        }
        if deferred_capacity==0 || instances.len().div_ceil(64)>gpu.device.limits().max_compute_workgroups_per_dimension as usize
            || deferred_capacity.div_ceil(64)>gpu.device.limits().max_compute_workgroups_per_dimension {
            return Err("foliage dispatch capacity exceeds device".into());
        }
        for bytes in [instances.len()as u64*(36+16*history_planes as u64)+255,work_capacity as u64*96,children.len()as u64*4,16+work_capacity as u64*8,instances.len()as u64*16,(instances.len().div_ceil(256)as u64+1)*128,std::mem::size_of_val(nodes)as u64,std::mem::size_of_val(instances)as u64,capacity as u64*16,deferred_capacity as u64*8,instances.len()as u64*4] {
            if bytes>gpu.device.limits().max_storage_buffer_binding_size as u64 {return Err("foliage buffer exceeds device binding limit".into());}
        }
        crate::shaders::checked(gpu,|| {
            let upload=|label,data:&[u8]|gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label:Some(label),contents:data,usage:wgpu::BufferUsages::STORAGE|wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::COPY_SRC});
            let storage=|label,size|gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some(label),size,
                usage:wgpu::BufferUsages::STORAGE|wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::COPY_SRC|wgpu::BufferUsages::INDIRECT,mapped_at_creation:false});
            let uniform=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("foliage selector view"),size:std::mem::size_of::<Uniform>()as u64,
                usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
            let entries=[0,1,3,4,5,6,7,8,13,14].into_iter().map(|binding|wgpu::BindGroupLayoutEntry {binding,visibility:wgpu::ShaderStages::COMPUTE,count:None,
                ty:if binding==7 {wgpu::BindingType::Texture {sample_type:wgpu::TextureSampleType::Float {filterable:false},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}}
                else {wgpu::BindingType::Buffer {ty:if binding==0 {wgpu::BufferBindingType::Uniform} else {wgpu::BufferBindingType::Storage {read_only:binding<3 || binding==13}},has_dynamic_offset:false,min_binding_size:None}}}).collect::<Vec<_>>();
            let layout=gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {label:Some("foliage GPU selection"),entries:&entries});
            let pl=gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {label:Some("foliage GPU selection"),bind_group_layouts:&[Some(&layout)],immediate_size:0});
            let module=gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {label:Some("foliage GPU selection"),source:wgpu::ShaderSource::Wgsl(include_str!("shaders/foliage_select.wgsl").into())});
            let make=|entry|gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {label:Some(entry),layout:Some(&pl),module:&module,entry_point:Some(entry),compilation_options:Default::default(),cache:gpu.pipeline_cache()});
            let assets_layout=gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {label:Some("foliage asset requests"),entries:&[14,15].map(|binding|wgpu::BindGroupLayoutEntry {binding,visibility:wgpu::ShaderStages::COMPUTE,count:None,
                ty:wgpu::BindingType::Buffer {ty:wgpu::BufferBindingType::Storage {read_only:false},has_dynamic_offset:false,min_binding_size:None}})});
            let assets_pl=gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {label:Some("foliage asset requests"),bind_group_layouts:&[Some(&assets_layout)],immediate_size:0});
            let compact_assets=gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {label:Some("compact_asset_requests"),layout:Some(&assets_pl),module:&module,entry_point:Some("compact_asset_requests"),compilation_options:Default::default(),cache:gpu.pipeline_cache()});
            let (asset_pages,asset_requests)=(upload("foliage asset publication",bytemuck::cast_slice(&asset_state)),storage("foliage compact asset demand",16+page_count as u64*16));
            let assets_bind=gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {label:Some("foliage asset requests"),layout:&assets_layout,
                entries:&[wgpu::BindGroupEntry {binding:14,resource:asset_pages.as_entire_binding()},wgpu::BindGroupEntry {binding:15,resource:asset_requests.as_entire_binding()}]});
            // The selection counters are the first 64 bytes of the refiner's state buffer.
            // Records, their consumers and the direct roots share one buffer
            // (foliage_refine.wgsl binds it whole as `selected`); each other pass
            // binds its own 256-byte-aligned range.
            let (records,record_consumers,direct)=Region::selected(gpu,capacity,instances.len()as u32);
            let (demand,fallback)=Region::per_tree(gpu,instances.len()as u32,history_planes);
            let (_nodes,_instances)=Region::catalog(gpu,bytemuck::cast_slice(&uploaded),bytemuck::cast_slice(instances));
            let refiner=crate::foliage_refine::Refiner::new(gpu,work_capacity,[(record_consumers.offset/4)as u32,(direct.offset/4)as u32,(_instances.offset/16)as u32,nodes.len()as u32]);let counters=refiner.state.clone();
            Self {source_cluster_budget:std::sync::atomic::AtomicU32::new(DEFAULT_SOURCE_CLUSTER_BUDGET),seed_visibility:storage("foliage current seed visibility",instances.len()as u64*4),seed_classifier:crate::foliage_seed_visibility::Visibility::new(gpu),refiner,asset_pages,asset_requests,assets_bind,asset_state:std::sync::Mutex::new(asset_state),pinned_pages,compact_assets,children:upload("shared foliage child spans",bytemuck::cast_slice(&children)),levels,
                _nodes,_instances,uniform,
                records,record_consumers,deferred:storage("deferred foliage subtrees",deferred_capacity as u64*8),
                counters,arguments:storage("foliage indirect arguments",24),fallback,
                direct,
                demand,first:make("first"),second:make("second"),finish:make("finish"),layout,count:instances.len()as u32,capacity,deferred_capacity,binds:Default::default()}
        })
    }
    /// Publish at a frame boundary, after the associated data upload is ordered
    /// on this queue and before encoding consumers of the new publication.
    /// Invalid batches have no GPU effects. Resident roots cannot be evicted.
    /// This controls visibility safety; it does not itself allocate asset memory.
    pub fn publish_asset_pages(&self,gpu:&Gpu,updates:&[(u32,bool,u32)])->Result<(),String> {
        let mut state=self.asset_state.lock().unwrap();let mut seen=std::collections::HashSet::new();
        for &(id,resident,generation) in updates {
            let old=state.get(id as usize).ok_or("asset page outside catalog")?;
            if !seen.insert(id) || generation==0 || generation<old[2] {return Err("duplicate or stale asset page publication".into());}
            if !resident && self.pinned_pages[id as usize] {return Err("resident root pages are pinned".into());}
        }
        if updates.is_empty(){return Ok(());}
        let epoch=state[0][3].checked_add(1).ok_or("asset publication epoch exhausted")?;
        for &(id,resident,generation) in updates {
            state[id as usize] = [u32::from(resident), 0, generation, 0];
        }
        state[0][3] = epoch;
        // Initial publication covers the whole catalog. Adjacent dirty
        // records can share one queue write on subsequent frames too.
        for run in updates.chunk_by(|a, b| a.0 + 1 == b.0) {
            let at = run[0].0 as usize;
            gpu.queue.write_buffer(&self.asset_pages, at as u64 * 16,
                bytemuck::cast_slice(&state[at..at + run.len()]));
        }
        if !seen.contains(&0) {
            gpu.queue.write_buffer(&self.asset_pages, 12, bytemuck::bytes_of(&epoch));
        }
        Ok(())
    }
    fn bind(&self,gpu:&Gpu,hzb:&wgpu::TextureView)->wgpu::BindGroup {
        let buffers=[self.uniform.as_entire_binding(),self._nodes.buffer.as_entire_binding(),self.records.binding(),self.deferred.as_entire_binding(),self.counters.as_entire_binding(),self.fallback.binding()];
        let mut entries=buffers.into_iter().zip([0u32,1,3,4,5,6]).map(|(resource,binding)|wgpu::BindGroupEntry {binding,resource}).collect::<Vec<_>>();
        entries.push(wgpu::BindGroupEntry {binding:7,resource:wgpu::BindingResource::TextureView(hzb)});
        entries.push(wgpu::BindGroupEntry {binding:8,resource:self.direct.binding()});
        entries.push(wgpu::BindGroupEntry {binding:13,resource:self.children.as_entire_binding()});
        entries.push(wgpu::BindGroupEntry {binding:14,resource:self.asset_pages.as_entire_binding()});
        self.binds.lock().unwrap().entries(gpu,&self.layout,"foliage selector depth",&entries)
    }
    /// Call once per view/frame; current depth MUST be rebuilt after consuming
    /// first-phase records, before second(). Historical depth must describe the
    /// supplied previous matrix; invalidate it on camera cuts or moved occluders.
    pub fn first(&self,gpu:&Gpu,enc:&mut wgpu::CommandEncoder,vp:Mat4,previous_vp:Mat4,size:[u32;2],error:f32,history_valid:bool,hzb:&wgpu::TextureView)->Result<(),String> {
        if !vp.is_finite() || !previous_vp.is_finite() || size.contains(&0) || !error.is_finite() || error<0. {return Err("invalid foliage selection view".into());}
        gpu.queue.write_buffer(&self.uniform,0,bytemuck::bytes_of(&Uniform {consumers:[Consumer::zeroed();32],consumer_count:[0;4],vp:vp.to_cols_array(),previous_vp:previous_vp.to_cols_array(),
            pixels:[size[0]as f32,size[1]as f32,error,0.],counts:[self.count,self.capacity,self.deferred_capacity,u32::from(history_valid)],catalog:[(self._instances.offset/16)as u32,0,0,0],handover:[0.;4]}));
        enc.clear_buffer(&self.counters,0,Some(64));self.fallback.clear(enc);self.direct.clear(enc);self.record_consumers.clear(enc);
        let bind=self.bind(gpu,hzb);let mut pass=enc.begin_compute_pass(&Default::default());
        pass.set_bind_group(0,&bind,&[]);pass.set_pipeline(&self.first);pass.dispatch_workgroups(self.count.div_ceil(64),1,1);
        pass.set_pipeline(&self.finish);pass.dispatch_workgroups(1,1,1);drop(pass);
        enc.copy_buffer_to_buffer(&self.counters,32,&self.arguments,0,12);
        enc.copy_buffer_to_buffer(&self.counters,48,&self.arguments,12,12);Ok(())
    }
    /// Conservative union across camera AND shadow consumers. Independent class
    /// cuts share payload residency. Per-view source/cluster HZB still
    /// runs downstream; no camera depth can reject an off-camera caster here.
    pub fn union(&self,gpu:&Gpu,enc:&mut wgpu::CommandEncoder,views:&[crate::part_wind::AnimationView],error:f32,branch_budget:u32,empty_depth:&wgpu::TextureView)->Result<(),String> {
        let consumers=views.iter().copied().map(ConsumerView::camera).collect::<Vec<_>>();
        self.union_consumers(gpu,enc,&consumers,error,branch_budget,empty_depth)
    }
    /// Total conservative source-cluster visits across all camera/shadow consumers.
    pub fn set_source_cluster_budget(&self,budget:u32)->Result<(),String> {
        if budget>1<<30 || (budget as f32)as u32!=budget {return Err("source cluster budget exceeds exact uniform range".into());}
        self.source_cluster_budget.store(budget,std::sync::atomic::Ordering::Relaxed);Ok(())
    }
    /// Frame-wide residency union with independent camera/shadow cuts. Shadows retain demand even
    /// when cameras cannot see their casters; only cameras get budget priority.
    pub fn union_consumers(&self,gpu:&Gpu,enc:&mut wgpu::CommandEncoder,views:&[ConsumerView],error:f32,branch_budget:u32,empty_depth:&wgpu::TextureView)->Result<(),String> {
        self.union_consumers_budget(gpu,enc,views,error,branch_budget,[4<<20;2],empty_depth)
    }
    /// Physical per-view record capacities, not a visual-quality switch. The
    /// union reservation is conservative across all camera/shadow consumers.
    pub fn union_consumers_budget(&self,gpu:&Gpu,enc:&mut wgpu::CommandEncoder,views:&[ConsumerView],error:f32,branch_budget:u32,raster_budget:[u32;2],empty_depth:&wgpu::TextureView)->Result<(),String> {
        self.union_consumers_budget_depth(gpu,enc,views,error,branch_budget,raster_budget,empty_depth,None)
    }
    /// Current seed depth must use these camera projections and current scene geometry.
    /// All camera consumers must contribute; omitted cameras are not safely occluded.
    pub(crate) fn union_consumers_budget_depth(&self,gpu:&Gpu,enc:&mut wgpu::CommandEncoder,views:&[ConsumerView],error:f32,branch_budget:u32,raster_budget:[u32;2],empty_depth:&wgpu::TextureView,current:Option<&[crate::foliage_seed_visibility::CameraDepth<'_>]>)->Result<(),String> {
        self.union_consumers_marked(gpu,enc,views,error,branch_budget,raster_budget,empty_depth,current,None,[0.;4])
    }
    /// `marks`: six encoder timestamps from index i: seed classify, refine and
    /// compact/finish begin and end (diagnostic split of the selection cost).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn union_consumers_marked(&self,gpu:&Gpu,enc:&mut wgpu::CommandEncoder,views:&[ConsumerView],error:f32,branch_budget:u32,raster_budget:[u32;2],empty_depth:&wgpu::TextureView,current:Option<&[crate::foliage_seed_visibility::CameraDepth<'_>]>,marks:Option<(&wgpu::QuerySet,u32)>,handover:[f32;4])->Result<(),String> {
        let mark=|enc:&mut wgpu::CommandEncoder,k:u32|if let Some((q,i))=marks {enc.write_timestamp(q,i+k);};
        mark(enc,0);
        if let Some(cameras)=current {
            let expected=views.iter().filter(|v|v.kind==ConsumerKind::Camera).collect::<Vec<_>>();
            if cameras.len()!=expected.len() || cameras.iter().zip(expected).any(|(a,b)|a.projection!=b.projection.view_projection) {return Err("foliage seed depth must match every camera consumer".into());}
            self.seed_classifier.encode(gpu,enc,self,cameras)?;
        }
        mark(enc,1);
        if branch_budget==0 || branch_budget>self.capacity || views.is_empty() || views.len()>32 || !error.is_finite() || error<=0. {return Err("invalid foliage consumer union".into());}
        let mut consumers=[Consumer::zeroed();32];
        for (dst,v) in consumers.iter_mut().zip(views) {
            *dst=v.packed()?;
        }
        gpu.queue.write_buffer(&self.uniform,0,bytemuck::bytes_of(&Uniform {consumers,consumer_count:[views.len()as u32,branch_budget,raster_budget[0],raster_budget[1]],
            vp:views[0].projection.view_projection.to_cols_array(),previous_vp:views[0].projection.view_projection.to_cols_array(),pixels:[0.,0.,error,self.source_cluster_budget.load(std::sync::atomic::Ordering::Relaxed) as f32],counts:[self.count,self.capacity,self.deferred_capacity,u32::from(current.is_some())],catalog:[(self._instances.offset/16)as u32,0,0,0],handover}));
        enc.clear_buffer(&self.counters,0,Some(64));self.fallback.clear(enc);self.direct.clear(enc);self.record_consumers.clear(enc);
        let bind=self.bind(gpu,empty_depth);
        mark(enc,2);
        self.refiner.encode(gpu,enc,self);
        mark(enc,3);mark(enc,4);
        enc.clear_buffer(&self.asset_requests,0,Some(16));
        {let mut pass=enc.begin_compute_pass(&Default::default());pass.set_bind_group(0,&self.assets_bind,&[]);pass.set_pipeline(&self.compact_assets);pass.dispatch_workgroups((self.pinned_pages.len()as u32).div_ceil(64),1,1);}
        {let mut pass=enc.begin_compute_pass(&Default::default());pass.set_bind_group(0,&bind,&[]);
         pass.set_pipeline(&self.finish);pass.dispatch_workgroups(1,1,1);}
        mark(enc,5);
        enc.copy_buffer_to_buffer(&self.counters,48,&self.arguments,12,12);Ok(())
    }
    /// Appends recovered records. This prototype requires final consumption after
    /// both phases: phase-one depth may seed HZB, but final color selection must
    /// honor fallback flags that phase two can set (discard partial subtrees).
    pub fn second(&self,gpu:&Gpu,enc:&mut wgpu::CommandEncoder,current_hzb:&wgpu::TextureView) {
        let bind=self.bind(gpu,current_hzb);let mut pass=enc.begin_compute_pass(&Default::default());
        pass.set_bind_group(0,&bind,&[]);pass.set_pipeline(&self.second);pass.dispatch_workgroups_indirect(&self.arguments,0);
        pass.set_pipeline(&self.finish);pass.dispatch_workgroups(1,1,1);drop(pass);
        enc.copy_buffer_to_buffer(&self.counters,48,&self.arguments,12,12);
        enc.clear_buffer(&self.asset_requests,0,Some(16));
        let mut pass=enc.begin_compute_pass(&Default::default());pass.set_bind_group(0,&self.assets_bind,&[]);pass.set_pipeline(&self.compact_assets);pass.dispatch_workgroups((self.pinned_pages.len()as u32).div_ceil(64),1,1);
    }
}

#[cfg(test)]
mod tests {
 use super::*;
 fn fixture(count:usize)->(Vec<Node>,Vec<Instance>) {
  let nodes=vec![
   Node {sphere:[0.,0.,0.5,0.3],error:[0.1,0.,0.,0.],links:[1,3,90,0]},
   Node {sphere:[-0.12,0.,0.5,0.1],error:[0.;4],links:[NONE,2,91,0]},
   Node {sphere:[0.12,0.,0.5,0.1],error:[0.;4],links:[NONE,3,92,0]}];
  let tree=Instance {rows:[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.]],scale:[1.,0.,0.,0.],info:[0,17,0,0]};
  (nodes,vec![tree;count])
 }
 #[test]
 #[ignore="exclusive GPU independent consumer cut oracle"]
 fn gpu_camera_and_shadow_choose_independent_complete_cuts() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(1);trees[0].scale[2]=1.;trees[0].scale[3]=1.;
  let nodes=[Node {sphere:[0.,0.,0.5,0.2],error:[1.,0.,1.,1.],links:[1,3,0,2]},
   Node {sphere:[0.,0.,0.5,0.1],error:[0.;4],links:[NONE,2,1,4]},
   Node {sphere:[0.,0.,0.5,0.1],error:[0.;4],links:[NONE,3,2,4]}];
  let selector=Selector::new(&gpu,&nodes,&trees,8,8).unwrap();let empty=depth(&gpu,0.);
  let view=|size|crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[size;2]};
  for (camera,shadow) in [(128,1),(1,128),(128,128),(1,1),(128,1)] {
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut enc,&[ConsumerView::camera(view(camera)),ConsumerView::shadow(view(shadow))],1.,8,[100;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   let count=read(&gpu,&selector.counters)[0]as usize;let records=selector.records.read(&gpu);let roles=selector.record_consumers.read(&gpu);let roots=selector.demand.read(&gpu);
   for (consumer,size) in [camera,shadow].into_iter().enumerate() {
    let mut cut=records.chunks_exact(4).take(count).zip(&roles).filter(|(_,role)|**role&(256<<consumer)!=0).map(|(r,_)|r[1]).collect::<Vec<_>>();
    if roots[consumer*4+2]!=0 {cut.push(0);}
    cut.sort();assert_eq!(cut,if size==1 {vec![0]}else{vec![1,2]},"consumer {consumer} at {size} pixels must not inherit the other consumer's detail");
   }
   assert_eq!(selector.fallback.read(&gpu),[0]);
  }
  selector.publish_asset_pages(&gpu,&[(1,false,2)]).unwrap();
  let mut enc=gpu.device.create_command_encoder(&Default::default());selector.union_consumers(&gpu,&mut enc,&[ConsumerView::camera(view(128)),ConsumerView::shadow(view(1))],1.,8,&empty).unwrap();gpu.queue.submit([enc.finish()]);
  let roots=selector.demand.read(&gpu);assert_eq!((roots[2],roots[6]),(1,1),"missing child preserves a complete resident ancestor for each consumer");assert_eq!(read(&gpu,&selector.counters)[0],0);
 }
 #[test]
 #[ignore="exclusive GPU camera-angle cut fixture"]
 fn gpu_camera_turn_preserves_visible_branch_detail_at_the_same_distance() {
  let gpu=Gpu::new().unwrap();
  let (_,trees)=fixture(1);
  let nodes=[
   Node {sphere:[0.,0.,-12.,0.6],error:[0.37,0.,0.,0.],links:[1,3,0,2]},
   Node {sphere:[-0.2,0.,-12.,0.2],error:[0.;4],links:[NONE,2,1,0]},
   Node {sphere:[0.2,0.,-12.,0.2],error:[0.;4],links:[NONE,3,2,0]},
  ];
  let selector=Selector::new(&gpu,&nodes,&trees,8,8).unwrap();
  selector.refiner.set_error_cut(true);
  let depth=depth(&gpu,0.);
  let projection=Mat4::perspective_infinite_reverse_rh(std::f32::consts::FRAC_PI_2,1.,0.05);
  // Both branches stay in the frustum. Turning puts them near the edge;
  // walking six metres toward them should still select their finer cut.
  for (camera_z,deg,expected_parts) in [(0.,0_f32,0),(0.,35.,0),(-6.,35.,2),(-6.,0.,2)] {
   let yaw=deg.to_radians();
   let direction=glam::Vec3::new(yaw.sin(),0.,-yaw.cos());
   let view=Mat4::look_to_rh(glam::Vec3::Z*camera_z,direction,glam::Vec3::Y);
   let consumer=ConsumerView::camera(crate::part_wind::AnimationView {view_projection:projection*view,viewport:[128;2]});
   let mut encoder=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut encoder,&[consumer],1.,8,[32;2],&depth).unwrap();
   gpu.queue.submit([encoder.finish()]);
   assert_eq!(read(&gpu,&selector.counters)[0],expected_parts,"camera z={camera_z}, yaw={deg}");
   assert_eq!(selector.fallback.read(&gpu),[0]);
  }
 }
 #[test]
 #[ignore="exclusive GPU source cut inside a branch bound"]
 fn gpu_source_cut_inside_crown_respects_error_and_budget() {
  let gpu=Gpu::new().unwrap();
  let (_,trees)=fixture(1);
  let node=|x,radius,first,end,rep,flags|Node {
   sphere:[x,0.,-0.6,radius],error:[if first==NONE {0.}else{1.},0.,0.,0.],
   links:[first,end,rep,flags],
  };
  // Two branch bounds cross the camera plane. Each has a pair of source leaves.
  let nodes=[node(0.,2.,1,7,0,2),
   node(-0.2,1.,2,4,1,0),node(-0.2,0.05,NONE,3,2,4|(1<<8)),node(-0.2,0.05,NONE,4,3,4|(1<<8)),
   node(0.2,1.,5,7,4,0),node(0.2,0.05,NONE,6,5,4|(1<<8)),node(0.2,0.05,NONE,7,6,4|(1<<8))];
  let selector=Selector::new(&gpu,&nodes,&trees,8,8).unwrap();
  selector.refiner.set_error_cut(true);
  let empty=depth(&gpu,0.);
  let view=ConsumerView::camera(crate::part_wind::AnimationView {
   view_projection:Mat4::perspective_infinite_reverse_rh(1.,1.,0.05),viewport:[128;2],
  });
  let state=crate::foliage_refine::STATE_OFFSET;
  for (source_scale,slots,sources,slot_refusals) in [(4_f32,8,4,0),(100_000.,8,0,0),(4.,3,2,1),(4.,8,4,0)] {
   gpu.queue.write_buffer(&selector.refiner.state,state+85*4,bytemuck::bytes_of(&source_scale));
   let mut encoder=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut encoder,&[view],1.,slots,[100;2],&empty).unwrap();
   gpu.queue.submit([encoder.finish()]);
   let words=read(&gpu,&selector.refiner.state);
   let cut=&words[(state/4) as usize..];
   assert_eq!(cut[69],sources,"source clusters at scale {source_scale}, slots {slots}");
   assert_eq!((cut[76],cut[86]),(slot_refusals,0),"charge the limit that held the complete branch");
   assert_eq!(selector.fallback.read(&gpu),[0]);
  }
 }
 #[test]
 #[ignore="exclusive GPU camera source hysteresis"]
 fn gpu_source_hysteresis_tracks_each_split_and_root_generation() {
  let gpu=Gpu::new().unwrap();
  let (_,mut trees)=fixture(1);
  // Two visible branches, always two records. With a 128px orthographic
  // view their source errors are 45.25 and 38.01 px respectively.
  let node=|first,end,id,error,flags|Node {
   sphere:[0.,0.,0.5,0.2],error:[error,0.,0.,0.],links:[first,end,id,flags],
  };
  let nodes=[node(1,5,0,1.,2),
   node(2,3,1,0.5,0),node(NONE,3,2,0.,4|(1<<8)),
   node(4,5,3,0.42,0),node(NONE,5,4,0.,4|(1<<8))];
  let selector=Selector::new(&gpu,&nodes,&trees,8,8).unwrap();
  selector.refiner.set_error_cut(true);
  let empty=depth(&gpu,0.);
  let view=ConsumerView::camera(crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]});
  let draw_at=|scale:f32,band| {
   gpu.queue.write_buffer(&selector.refiner.state,crate::foliage_refine::STATE_OFFSET+85*4,bytemuck::bytes_of(&scale));
   let mut encoder=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_marked(&gpu,&mut encoder,&[view],1.,8,[100;2],&empty,None,None,band).unwrap();
   gpu.queue.submit([encoder.finish()]);
   assert_eq!(read(&gpu,&selector.counters)[0],2);
   let records=selector.records.read(&gpu);
   let mut ids=[records[1],records[5]];ids.sort();ids
  };
  let draw=|scale| draw_at(scale,[0.;4]);
  assert_eq!(draw(50.),[1,3]);
  assert_eq!(draw(44.),[2,3],"the second branch is still a voxel");
  for scale in [46.,44.,46.] {assert_eq!(draw(scale),[2,3]);}
  assert_eq!(draw(58.),[1,3],"release detail outside the band");
  assert_eq!(draw(36.),[2,4]);
  trees[0].info[1]+=1;
  selector._instances.write(&gpu,0,bytemuck::cast_slice(&trees));
  assert_eq!(draw(46.),[1,3],"another tree in the same slot starts fresh");
  if !crate::switches::SOURCE_PER_TREE.off() {
   // At 36 both groups normally refine. The streamed tree spreads the
   // switch across the crown, then still resolves every group up close.
   let band=[0.,0.,600.,1000.];
   assert_eq!(draw_at(36.,band),[2,3]);
   assert_eq!(draw_at(30.,band),[2,4]);
  }
 }
 #[test]
 #[ignore="exclusive GPU unary fallback regression"]
 fn gpu_unary_cut_retains_fine_voxel_when_source_is_refused() {
  let gpu=Gpu::new().unwrap();
  let (_,trees)=fixture(1);
  // Whole tree, single branch, finer voxel of the branch, then source.
  // Source cannot fit. A direct jump from the branch to the source used
  // to reject the whole refinement and strand the branch on a coarse mip.
  let nodes=[
   Node {sphere:[0.,0.,0.5,0.2],error:[1.,0.,1.,1.],links:[1,4,0,2]},
   Node {sphere:[0.,0.,0.5,0.1],error:[0.6,0.,2.,2.],links:[2,4,1,0]},
   Node {sphere:[0.,0.,0.5,0.1],error:[0.3,0.,4.,4.],links:[3,4,2,0]},
   Node {sphere:[0.,0.,0.5,0.1],error:[0.;4],links:[NONE,4,3,4|(32<<8)]},
  ];
  let selector=Selector::new(&gpu,&nodes,&trees,8,8).unwrap();
  selector.refiner.set_error_cut(true);
  selector.set_source_cluster_budget(1).unwrap();
  let empty=depth(&gpu,0.);
  let view=ConsumerView::camera(crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]});
  let mut enc=gpu.device.create_command_encoder(&Default::default());
  selector.union_consumers_budget(&gpu,&mut enc,&[view],1.,8,[100;2],&empty).unwrap();
  gpu.queue.submit([enc.finish()]);
  assert_eq!(read(&gpu,&selector.counters)[0],1);
  assert_eq!(selector.records.read(&gpu)[1],2);
  assert_eq!(selector.fallback.read(&gpu),[0]);
 }
 #[test]
 #[ignore="exclusive GPU error-driven cut oracle"]
 fn gpu_error_cut_refines_by_error_and_coarsens_when_a_cap_binds() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(1);trees[0].scale[2]=1.;trees[0].scale[3]=1.;
  let nodes=[Node {sphere:[0.,0.,0.5,0.2],error:[1.,0.,1.,1.],links:[1,3,0,2]},
   Node {sphere:[0.,0.,0.5,0.1],error:[0.;4],links:[NONE,2,1,4]},
   Node {sphere:[0.,0.,0.5,0.1],error:[0.;4],links:[NONE,3,2,4]}];
  let selector=Selector::new(&gpu,&nodes,&trees,8,8).unwrap();selector.refiner.set_error_cut(true);let empty=depth(&gpu,0.);
  let view=|size|crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[size;2]};
  let cut=|slots:u32|{
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut enc,&[ConsumerView::camera(view(128)),ConsumerView::shadow(view(1))],1.,slots,[100;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   let count=read(&gpu,&selector.counters)[0]as usize;let records=selector.records.read(&gpu);let roles=selector.record_consumers.read(&gpu);let roots=selector.demand.read(&gpu);
   let mut camera=records.chunks_exact(4).take(count).zip(&roles).filter(|(_,role)|**role&256!=0).map(|(r,_)|r[1]).collect::<Vec<_>>();
   if roots[2]!=0 {camera.push(0);}camera.sort();
   let shadow_root=roots[6]!=0;let state=read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec();
   assert_eq!(selector.fallback.read(&gpu),[0]);assert_eq!(state[15],0,"no faults");
   (camera,shadow_root,f32::from_bits(state[79]))
  };
  let (camera,shadow,scale)=cut(8);
  assert_eq!(camera,vec![1,2],"camera over its error target refines to the leaves");
  assert!(shadow,"the one-pixel shadow consumer keeps the root");assert!(scale<=crate::foliage_refine::CAMERA_CUT_FLOOR,"slack caps leave the target at the camera floor: {scale}");
  // One slot cannot hold both leaves: keep the complete parent, never half a cut,
  // and loosen the target for the next frames instead of auctioning.
  let (camera,_,scale)=cut(1);
  assert_eq!(camera,vec![0]);assert!(scale>1.,"a binding cap coarsens the error target: {scale}");
  let mut last=scale;for _ in 0..4 {let (_,_,s)=cut(1);assert!(s>=last);last=s;}
  // Back under the cap the target relaxes toward exact again.
  for _ in 0..4 {let (_,_,s)=cut(8);assert!(s<=last);last=s;}
 }
 /// A voxel root turns to cards, cards to the parts' cards or source, never
 /// back to a part's voxels; shadows step over every card and stay voxel.
 #[test]
 #[ignore="exclusive GPU card tier cut"]
 fn gpu_cards_stand_between_voxels_and_source_for_the_camera_only() {
  let gpu=Gpu::new().unwrap();let (_,trees)=fixture(1);
  let node=|first,end,id,error,flags|Node {sphere:[0.,0.,0.5,0.2],error:[error,0.,0.,0.],links:[first,end,id,flags]};
  let nodes=[node(1,7,0,2.,2),node(2,7,1,0.1,12|(1<<8)),
   node(3,5,2,0.5,0),node(4,5,3,0.02,12|(1<<8)),node(NONE,5,4,0.,4|(1<<8)),
   node(6,7,5,0.5,0),node(NONE,7,6,0.,4|(1<<8))];
  let empty=depth(&gpu,0.);
  // Ortho: 0.71 px of error per metre and viewport pixel.
  for (size,camera,shadow) in [(2,vec![0],vec![2,5]),(4,vec![1],vec![2,5]),(128,vec![3,6],vec![2,5]),(512,vec![4,6],vec![2,5])] {
   let selector=Selector::new(&gpu,&nodes,&trees,8,8).unwrap();selector.refiner.set_error_cut(true);
   let view=crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[size;2]};
   for consumer in [ConsumerView::camera(view),ConsumerView::shadow(view)] {
    let role=if consumer.packed().unwrap().pixels[2]==0. {256}else{512};
    // The second frame has history: the cut must hold.
    for _ in 0..2 {
     let mut enc=gpu.device.create_command_encoder(&Default::default());
     selector.union_consumers_budget(&gpu,&mut enc,&[consumer],1.,8,[100;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
     let count=read(&gpu,&selector.counters)[0]as usize;
     let mut cut=selector.records.read(&gpu).chunks_exact(4).take(count).map(|r|r[1]).collect::<Vec<_>>();
     if selector.demand.read(&gpu)[if role==256 {2}else{6}]!=0 {cut.push(0);}
     cut.sort();
     assert_eq!(&cut,if role==256 {&camera}else{&shadow},"viewport {size}, role {role}");
     assert_eq!(selector.fallback.read(&gpu),[0]);
    }
   }
  }
 }
 #[test]
 #[ignore="exclusive GPU camera and retained-shadow refinement queue"]
 fn gpu_error_cut_partitions_shadow_priority_and_drains_complete_families() {
  use crate::part_wind::AnimationView;
  let gpu=Gpu::new().unwrap();
  let roots=65usize;
  let (_,trees)=fixture(roots);
  let node=|child,end,flags|Node {sphere:[0.,0.,0.5,0.1],error:[16.,0.,0.,0.],links:[child,end,0,flags]};
  let nodes=[node(1,7,2),node(2,4,0),node(NONE,3,0),node(NONE,4,0),
             node(5,7,0),node(NONE,6,0),node(NONE,7,0)];
  let view=AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]};
  let empty=depth(&gpu,0.);
  for work_capacity in [roots as u32*4,roots as u32*2] {
   let selector=Selector::with_work_capacity(&gpu,&nodes,&trees,2048,2048,work_capacity).unwrap();
   selector.refiner.set_error_cut(true);
   selector.refiner.test_hint(2); // Drain the two children, before their leaves.
   let retained=|i:usize|[0u32,2,3][i%3];
   let history=(0..roots).map(|i|[0u32,0,0,retained(i)]).collect::<Vec<_>>();
   let camera=(0..roots).map(|i|[0u32,0,0,retained(i+1)]).collect::<Vec<_>>();
   selector.demand.write(&gpu,0,bytemuck::cast_slice(&camera));
   selector.demand.write(&gpu,roots as u64*16,bytemuck::cast_slice(&history));
   let state_offset=crate::foliage_refine::STATE_OFFSET;
   gpu.queue.write_buffer(&selector.refiner.state,state_offset+88*4,bytemuck::bytes_of(&512u32));
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut enc,&[ConsumerView::camera(view),ConsumerView::shadow(view)],1.,2048,[1024;2],&empty).unwrap();
   gpu.queue.submit([enc.finish()]);
   let state=read(&gpu,&selector.refiner.state);
   let count=state[0]as usize;
   let state=&state[(state_offset/4) as usize..];
   let full=work_capacity==roots as u32*4;
   assert_eq!(state[15],if full {0} else {8},"only the short queue overflows");
   assert_eq!(state[92]+state[93],work_capacity);
   assert_eq!(count,work_capacity as usize);
   let records=selector.records.read(&gpu);
   let roles=selector.record_consumers.read(&gpu);
   let demand=selector.demand.read(&gpu);
   let mut cuts=vec![Vec::new();2*roots];
   for (rec,&role) in records.chunks_exact(4).take(count).zip(&roles) {
    assert!(role==256 || role==512);
    cuts[rec[0] as usize+if role==512 {roots} else {0}].push(rec[1]);
   }
   let mut late_count=0;
   for (i,children) in cuts.iter_mut().enumerate() {
    children.sort();
    if demand[4*i+2]!=0 {
     assert!(!full && children.is_empty(),"overflow retained a complete parent");
    } else {
     assert_eq!(children.as_slice(),[1,4],"drain must publish every admitted sibling");
     let depth=if i<roots {retained(i+1)} else {retained(i-roots)};
     if depth<=2 {late_count+=2;}
     if !full && i>=roots {assert_ne!(retained(i-roots),0,"new shadow overtook priority work");}
    }
   }
   assert_eq!(state[93],late_count,"children use the next round's retained depth");
   assert_eq!(selector.fallback.read(&gpu),vec![0;roots]);
  }
 }
 #[test] fn validates_shared_subtrees_and_conservative_bounds() {
  let (nodes,trees)=fixture(2049);assert!(validate(&nodes,&trees,1).is_ok());
  let mut bad=nodes.clone();bad[0].links[0]=0;assert!(validate(&bad,&trees,1).is_err());
  let mut bad=nodes.clone();bad[1].sphere[0]=2.;assert!(validate(&bad,&trees,1).is_err());
  let mut bad=nodes.clone();bad[2].links[1]=2;assert!(validate(&bad,&trees,1).is_err());
  let mut bad=trees.clone();bad[0].rows[0][0]=2.;assert!(validate(&nodes,&bad,1).is_err());
  assert_eq!(std::mem::size_of::<Node>(),48);assert_eq!(std::mem::size_of::<Instance>(),80);
 }
 #[test] fn consumer_roles_are_independent_of_projection_shape() {
  use crate::part_wind::AnimationView;
  for matrix in [Mat4::IDENTITY,Mat4::perspective_infinite_reverse_rh(1.,1.,0.1)] {
   let view=AnimationView {view_projection:matrix,viewport:[1920,1080]};
   let camera=ConsumerView::camera(view).packed().unwrap();
   let shadow=ConsumerView::shadow(view).packed().unwrap();
   assert_eq!(camera.vp,shadow.vp);assert_eq!(camera.pixels[..2],shadow.pixels[..2]);
   assert_eq!(camera.pixels[2],0.);assert_eq!(shadow.pixels[2],1.);
  }
  assert!(ConsumerView::camera(AnimationView {view_projection:Mat4::IDENTITY,viewport:[0,1080]}).packed().is_err());
  assert_eq!(std::mem::size_of::<Consumer>(),80,"keep uniform ABI stable");
 }
 #[test] fn shader_validates() {
  let module=naga::front::wgsl::parse_str(include_str!("shaders/foliage_select.wgsl")).unwrap();
  naga::valid::Validator::new(naga::valid::ValidationFlags::all(),naga::valid::Capabilities::all()).validate(&module).unwrap();
 }
 fn read(gpu:&Gpu,b:&wgpu::Buffer)->Vec<u32> {
  let out=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("selector test readback"),size:b.size(),usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false});
  let mut enc=gpu.device.create_command_encoder(&Default::default());enc.copy_buffer_to_buffer(b,0,&out,0,b.size());
  let submission=gpu.queue.submit([enc.finish()]);let(tx,rx)=std::sync::mpsc::sync_channel(1);
  out.slice(..).map_async(wgpu::MapMode::Read,move|r|{let _=tx.send(r);});
  gpu.device.poll(wgpu::PollType::Wait {submission_index:Some(submission),timeout:Some(std::time::Duration::from_secs(30))}).unwrap();rx.recv().unwrap().unwrap();
  let bytes=out.slice(..).get_mapped_range().unwrap();bytes.chunks_exact(4).map(bytemuck::pod_read_unaligned).collect()
 }
 fn depth(gpu:&Gpu,value:f32)->wgpu::TextureView {
  let tex=gpu.device.create_texture(&wgpu::TextureDescriptor {label:Some("selector test depth"),size:wgpu::Extent3d {width:8,height:8,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,
   format:wgpu::TextureFormat::R32Float,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
  gpu.queue.write_texture(wgpu::TexelCopyTextureInfo {texture:&tex,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},bytemuck::cast_slice(&[value;64]),
   wgpu::TexelCopyBufferLayout {offset:0,bytes_per_row:Some(32),rows_per_image:Some(8)},wgpu::Extent3d {width:8,height:8,depth_or_array_layers:1});
  tex.create_view(&Default::default())
 }


 #[test]
 #[ignore="exclusive GPU upstream current-depth consumer visibility"]
 fn gpu_current_seed_visibility_preserves_shadow_and_all_cameras() {
  use crate::foliage_seed_visibility::CameraDepth;
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(1);trees[0].rows[0][3]=0.;
  let node=Node {sphere:[0.,0.,0.5,0.1],error:[0.,0.,1.,1.],links:[NONE,1,0,2]};
  let selector=Selector::new(&gpu,&[node],&trees,4,4).unwrap();
  let clear=depth(&gpu,0.);let blocked=depth(&gpu,0.95);
  let view=crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]};
  let views=[ConsumerView::camera(view),ConsumerView::shadow(view)];
  for visible in [false,true,false,true] {
   let camera=CameraDepth {projection:Mat4::IDENTITY,pyramid:if visible {&clear}else{&blocked}};
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget_depth(&gpu,&mut enc,&views,1.,4,[100;2],&clear,Some(&[camera])).unwrap();gpu.queue.submit([enc.finish()]);
   assert_eq!(read(&gpu,&selector.seed_visibility),[u32::from(visible)]);
   let demand=selector.demand.read(&gpu);assert_eq!(demand[1],512|if visible{256}else{0});
   assert_eq!(selector.fallback.read(&gpu),[0]);
  }
  // The second camera sees the root. The first one's depth cannot suppress it.
  let cameras=[CameraDepth {projection:Mat4::IDENTITY,pyramid:&blocked},CameraDepth {projection:Mat4::IDENTITY,pyramid:&clear}];
  let views=[ConsumerView::camera(view),ConsumerView::camera(view),ConsumerView::shadow(view)];
  let mut enc=gpu.device.create_command_encoder(&Default::default());
  selector.union_consumers_budget_depth(&gpu,&mut enc,&views,1.,4,[100;2],&clear,Some(&cameras)).unwrap();gpu.queue.submit([enc.finish()]);
  assert_eq!(selector.demand.read(&gpu)[1],768);
  let mut enc=gpu.device.create_command_encoder(&Default::default());
  assert!(selector.union_consumers_budget_depth(&gpu,&mut enc,&views,1.,4,[100;2],&clear,Some(&cameras[..1])).is_err());
  // An unrelated camera looking away must not resurrect a hidden root.
  let away=Mat4::from_translation(glam::Vec3::new(100.,0.,0.));
  let views_away=[ConsumerView::camera(view),ConsumerView::camera(crate::part_wind::AnimationView {view_projection:away,viewport:[128;2]}),ConsumerView::shadow(view)];
  let cameras_away=[CameraDepth {projection:Mat4::IDENTITY,pyramid:&blocked},CameraDepth {projection:away,pyramid:&clear}];
  let mut enc=gpu.device.create_command_encoder(&Default::default());
  selector.union_consumers_budget_depth(&gpu,&mut enc,&views_away,1.,4,[100;2],&clear,Some(&cameras_away)).unwrap();gpu.queue.submit([enc.finish()]);
  assert_eq!(selector.demand.read(&gpu)[1],512);
  let views_four=[ConsumerView::camera(view),ConsumerView::camera(view),views_away[1],ConsumerView::camera(view),ConsumerView::shadow(view)];
  for visible in [true,false] {
   let cameras_four=[CameraDepth {projection:Mat4::IDENTITY,pyramid:&blocked},CameraDepth {projection:Mat4::IDENTITY,pyramid:&blocked},CameraDepth {projection:away,pyramid:&clear},CameraDepth {projection:Mat4::IDENTITY,pyramid:if visible {&clear}else{&blocked}}];
   let mut enc=gpu.device.create_command_encoder(&Default::default());selector.union_consumers_budget_depth(&gpu,&mut enc,&views_four,1.,4,[100;2],&clear,Some(&cameras_four)).unwrap();gpu.queue.submit([enc.finish()]);
   assert_eq!(selector.demand.read(&gpu)[1],512|if visible {256}else{0});
  }
  // Wind envelope crossing the near plane must fail open, even with full depth.
  trees[0].scale[1]=1.;selector._instances.write(&gpu,0,bytemuck::cast_slice(&trees));
  let mut enc=gpu.device.create_command_encoder(&Default::default());
  let views=[ConsumerView::camera(view),ConsumerView::shadow(view)];
  selector.union_consumers_budget_depth(&gpu,&mut enc,&views,1.,4,[100;2],&clear,Some(&[CameraDepth {projection:Mat4::IDENTITY,pyramid:&blocked}])).unwrap();gpu.queue.submit([enc.finish()]);
  assert_eq!(selector.demand.read(&gpu)[1],768);
 }
 #[test]
 #[ignore="exclusive GPU forced-root priority fixture"]
 fn gpu_zero_error_fallback_refinement_prioritizes_near_root() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(2);
  trees[0].rows[2][3]=-50.;trees[1].rows[2][3]=-2.;
  for t in &mut trees {t.scale[2]=1.;t.scale[3]=1.;}
  let nodes=[Node {sphere:[0.,0.,0.5,0.3],error:[0.,0.,1.,1.],links:[1,2,0,3]},
   Node {sphere:[0.,0.,0.5,0.2],error:[0.,0.,200.,200.],links:[NONE,2,1,2]}];
  let selector=Selector::new(&gpu,&nodes,&trees,2,2).unwrap();let empty=depth(&gpu,0.);
  let views=[ConsumerView::camera(crate::part_wind::AnimationView {view_projection:Mat4::perspective_infinite_reverse_rh(1.,1.,0.05),viewport:[128;2]})];
  for _ in 0..3 {
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut enc,&views,0.01,2,[201;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   assert_eq!(selector.direct.read(&gpu),[1,2]);assert_eq!(selector.fallback.read(&gpu),[0,0]);
   assert_eq!(read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec()[1],201);
  }
 }
 #[test]
 #[ignore="exclusive GPU unaffordable priority starvation fixture"]
 fn gpu_impossible_proposal_does_not_block_cheaper_root() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(2);
  trees[0].info[0]=0;trees[1].info[0]=2;
  for t in &mut trees {t.rows[0][3]=0.;t.scale[2]=1.;t.scale[3]=1.;}
  let n=|child,end,rep,cost,error|Node {sphere:[0.,0.,0.5,0.2],error:[error,0.,cost,cost],links:[child,end,rep,2]};
  let nodes=[n(1,2,0,1.,1000.),n(NONE,2,1,1000.,0.),n(3,4,2,1.,1.),n(NONE,4,3,5.,0.)];
  let selector=Selector::new(&gpu,&nodes,&trees,4,4).unwrap();let empty=depth(&gpu,0.);
  let views=[ConsumerView::camera(crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]})];
  for _ in 0..3 {
   let mut enc=gpu.device.create_command_encoder(&Default::default());selector.union_consumers_budget(&gpu,&mut enc,&views,0.01,4,[6;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   assert_eq!(selector.direct.read(&gpu),[1,4]);assert_eq!(selector.fallback.read(&gpu),[0,0]);
   let state=read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec();assert_eq!(state[1],6);assert_eq!(state[15],0);
  }
 }
 #[test]
 #[ignore="exclusive GPU capacity refund retry fixture"]
 fn gpu_refinement_retries_after_other_cut_refunds_capacity() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(2);
  trees[0].info[0]=0;trees[1].info[0]=2;
  for t in &mut trees {t.rows[0][3]=0.;}
  trees[0].scale[2]=1.;trees[0].scale[3]=1.;
  trees[1].scale[2]=9.;trees[1].scale[3]=9.;
  let n=|child,end,rep,flags,cost,error|Node {sphere:[0.,0.,0.5,0.2],error:[error,0.,cost,cost],links:[child,end,rep,flags]};
  let nodes=[n(1,2,0,2,1.,1.),n(NONE,2,1,2,5.,0.),
   n(3,5,2,2,9.,1.),n(NONE,4,3,0,1.,0.),n(NONE,5,4,0,1.,0.)];
  let selector=Selector::new(&gpu,&nodes,&trees,4,4).unwrap();let empty=depth(&gpu,0.);
  let projection=crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]};
  let views=[ConsumerView::camera(projection),ConsumerView::shadow(projection)];
  for _ in 0..3 {
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut enc,&views,0.01,4,[10;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   assert_eq!(selector.direct.read(&gpu),[2,0],"camera refinement must retry after sibling cut refunds seven splats");
   assert_eq!(selector.fallback.read(&gpu),[0,0]);
   let state=read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec();assert_eq!(&state[..3],&[4,7,7]);assert_eq!(state[15],0);
   assert!(state[28]>0,"retry must reuse immutable proposal work");
   let count=read(&gpu,&selector.counters)[0]as usize;
   let mut cut=selector.records.read(&gpu).chunks_exact(4).take(count).map(|r|r[1]).collect::<Vec<_>>();cut.sort();
   assert_eq!(cut,[3,3,4,4],"each consumer has a complete sibling cut; residency deduplicates shared nodes");
  }
 }
 #[test]
 #[ignore="exclusive GPU bounded dormant queue fixture"]
 fn gpu_consumer_split_retains_complete_cut_with_small_frontier() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(1);trees[0].scale[2]=1.;trees[0].scale[3]=1.;
  let camera=|child,end,rep,flags|Node {sphere:[0.,0.,0.5,3.],error:[1.,0.,1.,1.],links:[child,end,rep,flags]};
  let shadow=|child,end,rep,cost,error|Node {sphere:[2.,0.,0.5,0.2],error:[error,0.,cost,cost],links:[child,end,rep,0]};
  let mut nodes=Vec::new();
  for level in 0..4u32 {
   let base=level*3;nodes.push(camera(base+1,13,base,if level==0 {2}else{0}));
   nodes.push(shadow(base+2,base+3,base+1,1.,1.));nodes.push(shadow(NONE,base+3,base+2,2.,0.));
  }
  nodes.push(Node {sphere:[0.,0.,0.5,0.1],error:[0.,0.,1.,1.],links:[NONE,13,12,0]});
  let selector=Selector::with_work_capacity(&gpu,&nodes,&trees,16,16,2).unwrap();let empty=depth(&gpu,0.);
  let camera=crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]};
  let shadow=crate::part_wind::AnimationView {view_projection:Mat4::from_scale(glam::Vec3::new(0.1,1.,1.)),viewport:[128;2]};
  for _ in 0..3 {
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut enc,&[ConsumerView::camera(camera),ConsumerView::shadow(shadow)],0.01,16,[100;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   let state=read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec();assert_eq!(state[15],0,"active queue must fit");assert!(state[29]<=2,"bounded dormant storage");
   let count=read(&gpu,&selector.counters)[0]as usize;
   let mut cut=selector.records.read(&gpu).chunks_exact(4).take(count).map(|r|r[1]).collect::<Vec<_>>();cut.sort();
   let roles=selector.record_consumers.read(&gpu);let records=selector.records.read(&gpu);let demand=selector.demand.read(&gpu);
   for (consumer,leaves) in [(256u32,vec![12u32]),(512u32,vec![2,5,8,11,12])] {
    let mut coverage=vec![0;leaves.len()];
    let mut cover=|node:u32|{for (j,&leaf) in leaves.iter().enumerate(){if node<=leaf && leaf<nodes[node as usize].links[1]{coverage[j]+=1;}}};
    for (r,&role) in records.chunks_exact(4).take(count).zip(&roles){if role&consumer!=0{cover(r[1]);}}
    if demand[if consumer==256 {2}else{6}]!=0 {cover(0);}
    assert!(coverage.iter().all(|&n|n==1),"complete nonoverlapping consumer {consumer}: {coverage:?}, cut {cut:?}");
   }
   assert_eq!(selector.fallback.read(&gpu),[0]);assert_eq!(selector.direct.read(&gpu),[0]);
  }
 }
 #[test]
 #[ignore="exclusive GPU incremental raster and branch reservation fixture"]
 fn gpu_incremental_refinement_retains_mixed_complete_cuts() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(1);trees[0].scale[2]=1.;trees[0].scale[3]=1.;
  let n=|radius,error,first,end,rep,flags,cost|Node {sphere:[0.,0.,0.5,radius],error:[error,0.,cost,cost],links:[first,end,rep,flags]};
  let nodes=vec![n(0.3,1.,1,7,0,2,5.),n(0.2,1.,2,4,1,0,10.),n(0.1,0.,NONE,3,2,0,15.),n(0.1,0.,NONE,4,3,0,15.),
   n(0.2,1.,5,7,4,0,10.),n(0.1,0.,NONE,6,5,0,15.),n(0.1,0.,NONE,7,6,0,15.)];
  let selector=Selector::new(&gpu,&nodes,&trees,16,16).unwrap();let empty=depth(&gpu,0.);
  let projection=crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]};
  let consumers=[ConsumerView::camera(projection),ConsumerView::shadow(projection)];
  let draw=|slots,cap| {
   let mut enc=gpu.device.create_command_encoder(&Default::default());selector.union_consumers_budget(&gpu,&mut enc,&consumers,0.01,slots,[cap;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   let counters=read(&gpu,&selector.counters);let count=counters[0]as usize;
   let mut cut=selector.records.read(&gpu).chunks_exact(4).take(count).map(|r|r[1]).collect::<Vec<_>>();cut.sort();
   let mut audit=gpu.device.create_command_encoder(&Default::default());selector.refiner.audit(&gpu,&mut audit,&selector);gpu.queue.submit([audit.finish()]);
   let state=read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec();
   let roles=selector.record_consumers.read(&gpu);let records=selector.records.read(&gpu);let demand=selector.demand.read(&gpu);
   let mut consumer_cuts=[Vec::new(),Vec::new()];
   for (consumer,part) in consumer_cuts.iter_mut().enumerate() {
    for (r,&role) in records.chunks_exact(4).take(count).zip(&roles){if role&(256<<consumer)!=0{part.push(r[1]);}}
    if demand[consumer*4+2]!=0 {part.push(0);}
    part.sort();
    for leaf in [2,3,5,6] {assert_eq!(part.iter().filter(|&&n|n<=leaf && leaf<nodes[n as usize].links[1]).count(),1,"consumer {consumer} must cover leaf {leaf} once: {part:?}");}
   }
   let parents=|part:&Vec<u32>|part.iter().filter(|&&n|nodes[n as usize].error[0]>0.).count()as u32;
   assert_eq!(state[23],parents(&consumer_cuts[0])+parents(&consumer_cuts[1]));assert_eq!(state[24],parents(&consumer_cuts[0]));
   assert_eq!(state[48],parents(&consumer_cuts[0]));assert_eq!(state[53],0);assert_eq!(&state[25..28],&[0,0,0]);
   let mut cut=consumer_cuts[0].clone();if cut==[0]{cut.clear();}
   assert!(state[0]<=slots && state[1]<=cap && state[2]<=cap,"reservation {state:?}");assert_eq!(state[15],0);
   assert_eq!(counters[3],0);assert_eq!(selector.fallback.read(&gpu),[0]);
   // Replaying a selected parent's proposal must preserve all live cut state.
   let before_pages=read(&gpu,&selector.asset_pages);
   let trace=selector.refiner.trace_proposals(&gpu,&selector,&[[0,1,256,0]]).unwrap();
   assert_eq!(trace[0][0],[1,10,0,0]);
   assert_eq!(trace[0][1],[2,30,0,0]);
   assert_eq!(trace[0][3][1],if before_pages[8]==0 {0}else if slots-state[0]>=1 && cap-state[1]>=20 {1}else{2});
   assert_eq!(read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec(),state);
   assert_eq!(read(&gpu,&selector.asset_pages),before_pages);
   assert_eq!(read(&gpu,&selector.counters)[..16],counters[..16]);
   assert_eq!(selector.records.read(&gpu),records);
   assert_eq!(selector.demand.read(&gpu),demand);
   cut
  };
  for _ in 0..4 {
   assert_eq!(draw(4,60),[2,3,5,6]);
   assert_eq!(draw(3,40),[2,3,4]);
   assert_eq!(draw(2,60),[1,4]);
   assert!(draw(4,10).is_empty());assert_eq!(selector.direct.read(&gpu),[1]);
  }
  selector.publish_asset_pages(&gpu,&[(2,false,2)]).unwrap();
  assert_eq!(draw(4,60),[1,5,6]);
 }
 #[test]
 #[ignore="exclusive GPU resident ancestor publication fixture"]
 fn gpu_missing_detail_keeps_nearest_complete_ancestor() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(1);trees[0].info[0]=0;
  let n=|radius,error,first,end,rep,flags|Node {sphere:[0.,0.,0.5,radius],error:[error,0.,0.,0.],links:[first,end,rep,flags]};
  let nodes=vec![n(0.3,1.,1,7,0,2),n(0.2,1.,2,4,1,0),n(0.1,0.,NONE,3,2,0),n(0.1,0.,NONE,4,3,0),
   n(0.2,1.,5,7,4,0),n(0.1,0.,NONE,6,5,0),n(0.1,0.,NONE,7,6,0)];
  let selector=Selector::new(&gpu,&nodes,&trees,16,16).unwrap();let empty=depth(&gpu,0.);
  let views=[crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]};4];
  let draw=|budget| {
   let mut enc=gpu.device.create_command_encoder(&Default::default());selector.union(&gpu,&mut enc,&views,0.01,budget,&empty).unwrap();gpu.queue.submit([enc.finish()]);
   let count=read(&gpu,&selector.counters)[0]as usize;
   let mut cut=selector.records.read(&gpu).chunks_exact(4).take(count).map(|r|r[1]).collect::<Vec<_>>();cut.sort();cut
  };
  selector.publish_asset_pages(&gpu,&[(2,false,1)]).unwrap();
  assert_eq!(draw(16),[1,5,6],"only the missing subtree coarsens; its sibling keeps detail");
  assert_eq!(selector.fallback.read(&gpu),[0]);assert_eq!(selector.direct.read(&gpu),[0]);
  let requests=read(&gpu,&selector.asset_requests);assert!(requests[4..4+requests[0]as usize*4].chunks_exact(4).any(|r|r[0]==2 && r[1]==0));
  selector.publish_asset_pages(&gpu,&[(2,true,2)]).unwrap();assert_eq!(draw(16),[2,3,5,6]);
  selector.publish_asset_pages(&gpu,&[(1,false,1)]).unwrap();assert!(draw(16).is_empty());
  assert_eq!(selector.direct.read(&gpu),[1],"missing immediate child retains whole resident root");
  selector.publish_asset_pages(&gpu,&[(1,true,2),(3,false,1)]).unwrap();assert_eq!(draw(16),[1,5,6]);
  assert_eq!(draw(2),[1,4]);assert_eq!(selector.fallback.read(&gpu),[0],"budget retains both complete intermediate parents");
  selector.publish_asset_pages(&gpu,&[(3,true,2)]).unwrap();assert_eq!(draw(16),[2,3,5,6]);
 }
 #[test]
 #[ignore="exclusive GPU source refund and cached retry"]
 fn gpu_source_work_refunds_wake_complete_endpoints() {
  let gpu=Gpu::new().unwrap();let (_,trees)=fixture(2);
  let n=|first,end,rep,flags|Node {sphere:[0.,0.,0.5,0.2],error:[if first==NONE {0.}else{1.},0.,0.,0.],links:[first,end,rep,flags]};
  let nodes=[n(1,4,0,2),n(2,4,1,4|(10<<8)),n(NONE,3,2,4|(3<<8)),n(NONE,4,3,4|(3<<8))];
  let selector=Selector::new(&gpu,&nodes,&trees,4,4).unwrap();selector.set_source_cluster_budget(12).unwrap();
  let empty=depth(&gpu,0.);let projection=crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]};
  let mut enc=gpu.device.create_command_encoder(&Default::default());
  selector.union_consumers_budget(&gpu,&mut enc,&[ConsumerView::camera(projection)],0.1,4,[1;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
  let state=read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec();assert_eq!(state[15],0);assert_eq!(state[69],12,"10-work intermediate must refund to6; cached other root may use complete6-work endpoint");
  let count=read(&gpu,&selector.counters)[0]as usize;assert_eq!(count,4);
  let mut cut=selector.records.read(&gpu).chunks_exact(4).take(count).map(|r|(r[0],r[1])).collect::<Vec<_>>();cut.sort();
  assert_eq!(cut,[(0,2),(0,3),(1,2),(1,3)]);assert_eq!(selector.fallback.read(&gpu),[0,0]);
 }
 #[test]
 #[ignore="exclusive GPU source work budget and consumer multiplicity"]
 fn gpu_source_work_budget_bounds_collective_admission_and_bypass() {
  let gpu=Gpu::new().unwrap();let (_,trees)=fixture(2);
  let n=|first,end,rep,flags,cost|Node {sphere:[0.,0.,0.5,0.2],error:[if first==NONE {0.}else{1.},0.,cost,cost],links:[first,end,rep,flags]};
  // An expensive intermediate voxel must not make the source endpoint free.
  let nodes=[n(1,4,0,2,1.),n(2,4,1,0,100.),n(NONE,3,2,4|(6<<8),0.),n(NONE,4,3,4|(6<<8),0.)];
  let selector=Selector::new(&gpu,&nodes,&trees,8,8).unwrap();let empty=depth(&gpu,0.);
  let projection=crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]};
  for (budget,views,expected) in [(0,1,0),(11,1,0),(12,1,2),(24,1,4),(24,2,2),(48,2,4),(12,1,2)] {
   selector.set_source_cluster_budget(budget).unwrap();
   let consumers=vec![ConsumerView::camera(projection);views];
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut enc,&consumers,0.1,8,[5;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   let count=read(&gpu,&selector.counters)[0]as usize;
   let records=selector.records.read(&gpu);let mut cost=0;
   for r in records.chunks_exact(4).take(count) {cost+=(nodes[r[1]as usize].links[3]>>8)*views as u32;}
   let state=read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec();assert_eq!(state[15],0);assert_eq!(state[69],cost);assert!(cost<=budget);
   assert_eq!(count,expected,"source cost must apply collectively and to every view, budget={budget} views={views}");
   assert_eq!(selector.fallback.read(&gpu),[0,0],"retain complete root for unaffordable source detail");
  }
 }
 #[test]
 #[ignore="exclusive GPU complete mixed endpoint admission"]
 fn gpu_complete_endpoint_keeps_pixel_acceptable_voxels() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(1);trees[0].scale[2]=1.;trees[0].scale[3]=1.;
  let n=|first,end,rep,flags,cost,error|Node {sphere:[0.,0.,0.5,0.2],error:[error,0.,cost,cost],links:[first,end,rep,flags]};
  let nodes=[n(1,8,0,2,1.,1.),n(2,8,1,0,100.,1.),
   n(3,5,2,0,1.,0.005),n(NONE,4,3,4,0.,0.),n(NONE,5,4,4,0.,0.),
   n(6,8,5,0,1.,0.005),n(NONE,7,6,4,0.,0.),n(NONE,8,7,4,0.,0.)];
  let selector=Selector::new(&gpu,&nodes,&trees,4,4).unwrap();let empty=depth(&gpu,0.);
  let projection=crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]};
  let draw=|pixel_error,slots| {
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut enc,&[ConsumerView::camera(projection)],pixel_error,slots,[5;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   let count=read(&gpu,&selector.counters)[0]as usize;let state=read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec();assert_eq!(state[15],0);assert!(state[0]<=slots && state[1]<=5);
   let mut cut=selector.records.read(&gpu).chunks_exact(4).take(count).map(|r|r[1]).collect::<Vec<_>>();cut.sort();cut
  };
  assert_eq!(draw(1.,2),[2,5],"two pixel-acceptable voxel groups fit; four source leaves do not");
  assert_eq!(draw(0.01,4),[3,4,6,7],"closer/error-stricter consumers still require exact sources");
  selector.publish_asset_pages(&gpu,&[(2,false,2)]).unwrap();
  assert!(draw(1.,2).is_empty(),"missing mixed endpoint must retain complete ancestor");
  assert_eq!(selector.direct.read(&gpu),[1]);
  selector.publish_asset_pages(&gpu,&[(2,true,3),(1,false,2)]).unwrap();
  assert_eq!(draw(1.,2),[2,5],"unused expensive intermediate page is unnecessary");
 }
 #[test]
 #[ignore="exclusive GPU collective admission retries source frontier"]
 fn gpu_parked_branching_proposals_reconsider_complete_source_frontier() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(128);
  for t in &mut trees {t.scale[2]=1.;t.scale[3]=1.;}
  let n=|first,end,rep,flags,cost,error|Node {sphere:[0.,0.,0.5,0.2],error:[error,0.,cost,cost],links:[first,end,rep,flags]};
  let nodes=[n(1,7,0,2,1.,1.),n(2,4,1,0,2.,1.),n(NONE,3,2,4,0.,0.),n(NONE,4,3,4,0.,0.),
   n(5,7,4,0,2.,1.),n(NONE,6,5,4,0.,0.),n(NONE,7,6,4,0.,0.)];
  let selector=Selector::new(&gpu,&nodes,&trees,512,512).unwrap();let empty=depth(&gpu,0.);
  let consumers=[ConsumerView::camera(crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]})];
  let mut enc=gpu.device.create_command_encoder(&Default::default());
  // Each intermediate proposal fits alone; only one fits collectively. A
  // retry must reconsider its source cut, not serialize128 expensive bridges.
  selector.union_consumers_budget(&gpu,&mut enc,&consumers,0.01,512,[131;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
  let state=read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec();assert_eq!(state[15],0);assert!(state[1]<=131);
  let count=read(&gpu,&selector.counters)[0]as usize;
  let mut per_root=vec![Vec::new();128];
  for r in selector.records.read(&gpu).chunks_exact(4).take(count) {per_root[r[0]as usize].push(r[1]);}
  for cut in &mut per_root {cut.sort();assert_eq!(cut,&[2,3,5,6],"complete source endpoint must not wait128 budget-release waves");}
  assert!(selector.fallback.read(&gpu).iter().all(|&x|x==0));
 }
 #[test]
 #[ignore="exclusive GPU branching splat-cost barrier fixture"]
 fn gpu_branching_refinement_crosses_temporary_splat_cost_barrier() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(1);trees[0].scale[2]=1.;trees[0].scale[3]=1.;
  let n=|first,end,rep,flags,cost,error|Node {sphere:[0.,0.,0.5,0.2],error:[error,0.,cost,cost],links:[first,end,rep,flags]};
  // Complete source cut costs four slots and zero camera splats. Reaching it
  // through the immediate voxel cut would temporarily cost 200 splats.
  let nodes=[n(1,7,0,2,1.,1.),n(2,4,1,0,100.,1.),n(NONE,3,2,4,0.,0.),n(NONE,4,3,4,0.,0.),
   n(5,7,4,0,100.,1.),n(NONE,6,5,4,0.,0.),n(NONE,7,6,4,0.,0.)];
  let selector=Selector::new(&gpu,&nodes,&trees,8,8).unwrap();let empty=depth(&gpu,0.);
  let consumers=[ConsumerView::camera(crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]})];
  let draw=|slots| {
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut enc,&consumers,0.01,slots,[5;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   let count=read(&gpu,&selector.counters)[0]as usize;let state=read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec();
   assert_eq!(state[15],0);assert!(state[0]<=slots && state[1]<=5);
   assert_eq!(selector.fallback.read(&gpu),[0]);
   let mut cut=selector.records.read(&gpu).chunks_exact(4).take(count).map(|r|r[1]).collect::<Vec<_>>();cut.sort();cut
  };
  for _ in 0..3 {assert_eq!(draw(4),[2,3,5,6],"affordable complete source cut must bypass temporary splat barrier");}
  assert!(draw(3).is_empty(),"never publish an incomplete source cut");assert_eq!(selector.direct.read(&gpu),[1]);
  selector.publish_asset_pages(&gpu,&[(5,false,2)]).unwrap();assert!(draw(4).is_empty());assert_eq!(selector.direct.read(&gpu),[1]);
  selector.publish_asset_pages(&gpu,&[(5,true,3),(1,false,2),(4,false,2)]).unwrap();
  assert_eq!(draw(4),[2,3,5,6],"unused intermediate voxel pages are not required");
 }
 #[test]
 #[ignore="exclusive GPU non-monotonic unary admission fixture"]
 fn gpu_unary_refinement_skips_expensive_intermediate_mips() {
  let gpu=Gpu::new().unwrap();let (_,mut trees)=fixture(1);trees[0].scale[2]=1.;trees[0].scale[3]=1.;
  let n=|child,rep,flags,cost,error|Node {sphere:[0.,0.,0.5,0.2],error:[error,0.,cost,cost],links:[child,4,rep,flags]};
  let nodes=[n(1,0,2,1.,1.),n(2,1,0,10.,1.),n(3,2,0,100.,1.),n(NONE,3,0,2.,0.)];
  let selector=Selector::new(&gpu,&nodes,&trees,4,4).unwrap();let empty=depth(&gpu,0.);
  let consumers=[ConsumerView::camera(crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]})];
  let draw=|| {
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers_budget(&gpu,&mut enc,&consumers,0.01,4,[5;2],&empty).unwrap();gpu.queue.submit([enc.finish()]);
   let count=read(&gpu,&selector.counters)[0]as usize;
   selector.records.read(&gpu).chunks_exact(4).take(count).map(|r|r[1]).collect::<Vec<_>>()
  };
  assert_eq!(draw(),[3]);
  selector.publish_asset_pages(&gpu,&[(2,false,2)]).unwrap();assert_eq!(draw(),[3],"unused intermediate page need not be resident");
  selector.publish_asset_pages(&gpu,&[(3,false,2)]).unwrap();assert!(draw().is_empty());assert_eq!(selector.direct.read(&gpu),[1],"missing endpoint retains affordable complete ancestor");
  selector.publish_asset_pages(&gpu,&[(3,true,3)]).unwrap();assert_eq!(draw(),[3]);
 }
 #[test]
 #[ignore="exclusive GPU unary LOD chain fixture"]
 fn gpu_unary_lod_chains_do_not_fill_global_frontier() {
  let gpu=Gpu::new().unwrap();let (_,trees)=fixture(193);let empty=depth(&gpu,0.);
  let mut nodes=vec![Node {sphere:[0.,0.,0.5,0.3],error:[0.3,0.,0.,0.],links:[1,17,0,2]}];
  for _ in 0..4 {let start=nodes.len()as u32;let end=start+4;
   for i in start..end {nodes.push(Node {sphere:[0.,0.,0.5,0.2],error:[0.1,0.,0.,0.],links:[if i+1==end {NONE}else{i+1},end,i,0]});}
  }
  let serial=Selector::new(&gpu,&nodes,&trees,1024,1024).unwrap();
  let queued=Selector::with_work_capacity(&gpu,&nodes,&trees,1024,1,193).unwrap();
  let mut enc=gpu.device.create_command_encoder(&Default::default());
  serial.first(&gpu,&mut enc,Mat4::IDENTITY,Mat4::IDENTITY,[128;2],0.01,false,&empty).unwrap();gpu.queue.submit([enc.finish()]);
  let views=[crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]}];
  let mut enc=gpu.device.create_command_encoder(&Default::default());queued.union(&gpu,&mut enc,&views,0.01,1024,&empty).unwrap();gpu.queue.submit([enc.finish()]);
  let counts=read(&gpu,&queued.counters);assert_eq!(counts[0],193*4);assert_eq!(counts[11],0);
  assert!(queued.fallback.read(&gpu).iter().all(|&f|f==0));
  let cut=|s:&Selector|{let mut r=s.records.read(&gpu).chunks_exact(4).take(772).map(|r|r.to_vec()).collect::<Vec<_>>();r.sort();r};
  assert_eq!(cut(&serial),cut(&queued));
 }
 #[test]
 #[ignore="exclusive GPU optical footprint gate fixture"]
 fn gpu_filtered_optics_require_subpixel_footprint_in_every_consumer() {
  use crate::part_wind::AnimationView;
  let gpu=Gpu::new().unwrap();let (mut nodes,trees)=fixture(1);nodes[0].error[1]=0.1;
  let selector=Selector::new(&gpu,&nodes,&trees,4,4).unwrap();let empty=depth(&gpu,0.);
  let view=|size|AnimationView {view_projection:Mat4::IDENTITY,viewport:[size;2]};
  for (views,expected) in [(vec![ConsumerView::camera(view(1))],1),
      (vec![ConsumerView::camera(view(128))],2),
      (vec![ConsumerView::camera(view(1)),ConsumerView::shadow(view(128))],3)] {
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers(&gpu,&mut enc,&views,100.,4,&empty).unwrap();gpu.queue.submit([enc.finish()]);
   assert_eq!(read(&gpu,&selector.counters)[0],expected);
   assert_eq!(selector.fallback.read(&gpu),[0]);
  }
 }
 #[test]
 #[ignore="exclusive GPU consumer ownership and budget fixture"]
 fn gpu_consumer_demand_distinguishes_camera_and_shadow_only_roots() {
  use crate::part_wind::AnimationView;
  let gpu=Gpu::new().unwrap();let (mut nodes,mut trees)=fixture(3);nodes[0].links[3]=2;
  trees[1].rows[0][3]=4.;trees[2].rows[0][3]=8.;
  let selector=Selector::new(&gpu,&nodes,&trees,6,6).unwrap();let empty=depth(&gpu,0.);
  let at=|x:f32|AnimationView {view_projection:Mat4::from_translation(glam::Vec3::new(-x,0.,0.)),viewport:[128;2]};
  let mut consumers=[ConsumerView::camera(at(0.)),ConsumerView::shadow(at(0.)),ConsumerView::shadow(at(4.))];
  for _ in 0..2 {
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union_consumers(&gpu,&mut enc,&consumers,0.01,2,&empty).unwrap();gpu.queue.submit([enc.finish()]);
   let demand=selector.demand.read(&gpu);assert_eq!(demand[1]&768,768);assert_eq!(demand[5]&768,512);assert_eq!(demand[9]&768,0);
   assert_eq!(demand[0],2);assert_eq!(demand[4],0);assert_eq!(demand[8],0);
   assert_eq!(selector.fallback.read(&gpu),[0,0,0]);
   assert_eq!(selector.direct.read(&gpu),[0,91,0],"shadow-only root retains its complete coarse representation");
   assert_eq!(read(&gpu,&selector.counters)[0],2);
   assert_eq!(read(&gpu,&selector.refiner.state)[(crate::foliage_refine::STATE_OFFSET/4) as usize..].to_vec()[15],0,"free ancestor publication does not require a dormant wake");
   consumers.reverse();
  }
 }
 #[test]
 #[ignore="exclusive GPU two-dimensional frontier fixture"]
 fn gpu_wavefront_dispatches_second_row() {
  let gpu=Gpu::new().unwrap();let (nodes,trees)=fixture(32769);let empty=depth(&gpu,0.);
  let selector=Selector::with_work_capacity(&gpu,&nodes,&trees,65538,1,32769).unwrap();
  let views=[crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]}];
  let mut enc=gpu.device.create_command_encoder(&Default::default());
  selector.union(&gpu,&mut enc,&views,0.01,65538,&empty).unwrap();gpu.queue.submit([enc.finish()]);
  let counts=read(&gpu,&selector.counters);assert_eq!(counts[0],65538);assert_eq!(counts[11],0);
  assert!(selector.fallback.read(&gpu).iter().all(|&f|f==0));
  let mut hits=vec![0;32769];
  for r in selector.records.read(&gpu).chunks_exact(4) {hits[r[0]as usize]+=1;}
  assert!(hits.iter().all(|&n|n==2));
 }
 #[test]
 #[ignore="exclusive GPU wavefront fixture"]
 fn gpu_wavefront_matches_serial_cut_and_recovers_queue_overflow() {
  let gpu=Gpu::new().unwrap();let (_,trees)=fixture(193);let empty=depth(&gpu,0.);
  let mut nodes=vec![Node {sphere:[0.,0.,0.5,0.3],error:[0.3,0.,0.,0.],links:[1,21,0,2]}];
  for _ in 0..4 {
   let i=nodes.len()as u32;
   nodes.push(Node {sphere:[0.,0.,0.5,0.2],error:[0.1,0.,0.,0.],links:[i+1,i+5,i,0]});
   for j in i+1..i+5 {nodes.push(Node {sphere:[0.,0.,0.5,0.1],error:[0.;4],links:[NONE,j+1,j,0]});}
  }
  let views=[crate::part_wind::AnimationView {view_projection:Mat4::IDENTITY,viewport:[128;2]}];
  let serial=Selector::new(&gpu,&nodes,&trees,4096,4096).unwrap();
  let mut enc=gpu.device.create_command_encoder(&Default::default());
  serial.first(&gpu,&mut enc,Mat4::IDENTITY,Mat4::IDENTITY,[128;2],0.01,false,&empty).unwrap();
  gpu.queue.submit([enc.finish()]);
  let expected=read(&gpu,&serial.counters)[0]as usize;assert_eq!(expected,193*16);
  let mut reference=serial.records.read(&gpu).chunks_exact(4).take(expected).map(|r|r.to_vec()).collect::<Vec<_>>();reference.sort();
  for work_capacity in [4096,193] {
   let selector=Selector::with_work_capacity(&gpu,&nodes,&trees,4096,4096,work_capacity).unwrap();
   assert_eq!(selector.levels,3);
   for iteration in 0..3 {
    let coarse=iteration==1;
    let mut enc=gpu.device.create_command_encoder(&Default::default());
    selector.union(&gpu,&mut enc,&views,if coarse{10000.}else{0.01},4096,&empty).unwrap();
    gpu.queue.submit([enc.finish()]);
    let counts=read(&gpu,&selector.counters);let fallback=selector.fallback.read(&gpu);let direct=selector.direct.read(&gpu);
    let mut actual=selector.records.read(&gpu).chunks_exact(4).take(counts[0]as usize).filter(|r|fallback[r[0]as usize]==0).map(|r|r.to_vec()).collect::<Vec<_>>();actual.sort();
    if coarse {
     assert_eq!(counts[0],0);assert_eq!(counts[7],193);assert_eq!(counts[11],0);
     assert!(fallback.iter().all(|&f|f==0));assert!(direct.iter().all(|&d|d==1));
    } else {
     assert!(fallback.iter().all(|&f|f==0));
     if work_capacity==4096 {assert_eq!(actual,reference);assert!(direct.iter().all(|&d|d==0));assert_eq!(counts[11],0);assert_eq!(counts[15],772);}
     else {assert!(counts[11]>0);assert!(actual.is_empty());assert!(direct.iter().all(|&d|d==1),"frontier exhaustion retains the complete parent for every root");}
    }
   }
  }
 }
 #[test]
 #[ignore="exclusive GPU budget fixture"]
 fn gpu_union_budget_prioritizes_complete_near_cuts() {
  let gpu=Gpu::new().unwrap();let (mut nodes,mut trees)=fixture(1025);nodes[0].links[3]=2;
  // Put far trees first in storage. A queue racing to fill would favor them.
  for t in &mut trees {t.rows[2][3]=-50.;}
  trees[1024].rows[2][3]=-2.;
  let vp=Mat4::perspective_infinite_reverse_rh(1.,1.,0.05);
  let views=[crate::part_wind::AnimationView {view_projection:vp,viewport:[128;2]}];
  let selector=Selector::new(&gpu,&nodes,&trees,512,512).unwrap();let hzb=depth(&gpu,0.);
  let residency=crate::foliage_residency::Residency::new(&gpu,&selector,2).unwrap();
  for _ in 0..3 {
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.union(&gpu,&mut enc,&views,0.0001,2,&hzb).unwrap();
   residency.encode(&mut enc);gpu.queue.submit([enc.finish()]);
   let counts=read(&gpu,&selector.counters);let f=selector.fallback.read(&gpu);
   assert_eq!(counts[0],2);assert!(f.iter().all(|&v|v==0));
   let direct=selector.direct.read(&gpu);assert!(direct[..1024].iter().all(|&v|v==91));assert_eq!(direct[1024],0);
   let records=selector.records.read(&gpu);assert_eq!(records[0],1024);assert_eq!(records[4],1024);
   let stats=read(&gpu,&residency.counters);assert_eq!(stats[4],0);assert_eq!(stats[6],2);
  }
 }
 #[test]
 #[ignore="exclusive GPU fixture"]
 fn gpu_shared_selection_recovers_disocclusion_and_overflow() {
  let gpu=Gpu::new().unwrap();let(n,t)=fixture(1025);let empty=depth(&gpu,0.);let blocked=depth(&gpu,0.95);
  for (capacity,deferred_capacity,history,current_blocked,error,expected) in [
   (4096,4096,false,false,1.,2050),(4096,4096,true,false,1.,2050),
   (4096,4096,true,true,1.,0),(4096,1,true,false,1.,2050),
   (4096,4096,false,false,1000.,1025),(5,4096,true,false,1.,2050)] {
   let selector=Selector::new(&gpu,&n,&t,capacity,deferred_capacity).unwrap();
   let mut enc=gpu.device.create_command_encoder(&Default::default());
   selector.first(&gpu,&mut enc,Mat4::IDENTITY,Mat4::IDENTITY,[128;2],error,history,&blocked).unwrap();
   selector.second(&gpu,&mut enc,if current_blocked {&blocked}else{&empty});
   let residency=crate::foliage_residency::Residency::new(&gpu,&selector,4096).unwrap();
   residency.encode(&mut enc);gpu.queue.submit([enc.finish()]);
   let c=read(&gpu,&selector.counters);let f=selector.fallback.read(&gpu);let records=selector.records.read(&gpu);
   let slots=read(&gpu,&residency.slots);let mappings=read(&gpu,&residency.request_slots);
   for (r,&slot) in records.chunks_exact(4).take(c[0].min(capacity)as usize).zip(&mappings) {
    if f[r[0]as usize]!=0 {assert_eq!(slot,NONE);}
    else {assert!(slot<4096);assert_eq!(&slots[slot as usize*8..][..4],r);assert_eq!(slots[slot as usize*8+6],1);}
   }
   assert_eq!(c[0],expected);assert_eq!(c[12],expected.min(capacity).div_ceil(64));
   if history && deferred_capacity>1 {assert_eq!(c[1],1025);}
   if deferred_capacity==1 {assert!(c[2]>0);}
   let mut selected=vec![Vec::new();t.len()];
   for r in records.chunks_exact(4).take(c[0].min(capacity)as usize) {
    assert_eq!(r[3],17);assert_eq!(r[2],n[r[1]as usize].links[2]);selected[r[0]as usize].push(r[1]);
   }
   for (id,cut) in selected.iter_mut().enumerate() {
    cut.sort();
    if f[id]!=0 {assert!(capacity<expected);continue;}
    if current_blocked {assert!(cut.is_empty());}
    else if error>100. {assert_eq!(*cut,vec![0]);}else{assert_eq!(*cut,vec![1,2]);}
   }
   eprintln!("selection capacity={capacity} deferred={deferred_capacity} history={history} blocked={current_blocked}: records={} nodes={} fallback_instances={}",c[0],c[4],f.iter().filter(|&&v|v!=0).count());
  }
 }
}
