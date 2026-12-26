//! Changes of detail slide (`shaders/terrain_slide.wgsl`): every patch a swap
//! brings starts as the ground that was on screen, whatever patches drew it,
//! and moves into its own shape over [`Settings::morph_s`](super::Settings).
//! All of them move on one clock, so shared edges stay shut.
use super::{HashMap, Node, TerrainSpec, CELLS, VERTS};
use crate::Gpu;
use bytemuck::{Pod, Zeroable};
use std::sync::Mutex;

/// One patch slides out of this many: more change at once only when a world
/// or a view is new, and then nothing on screen has to stay.
const SHARE: u32 = 3;
/// The least time between two swaps, as a share of the slide.
const GATE: f64 = 0.25;
/// A patch that swaps kept from arriving is put in its place after this many
/// slides: a twentieth of its way is left.
const LONGEST: f64 = 2.5;
/// Old patches up to this many levels finer are looked up by square; under
/// that every point of the new patch names its own.
const DEEPEST: u32 = 3;
/// `Job::grid` for one source a point.
const BY_POINT: u32 = 8;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct Job { pub slot: u32, pub keep: u32, mask: u32, pub state: u32, pub first: u32, pub grid: u32, _pad: [u32; 2] }
pub(super) const STARTS: u32 = 0;
pub(super) const GOES_ON: u32 = 1;
pub(super) const DONE: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(super) struct Source { pub slot: u32, pub scale: f32, pub offset: [f32; 2] }

/// The old ground under a new patch: a `Job::grid`, and where its sources start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Under { grid: u32, first: u32 }

impl Batch {
    /// No later batch makes up for this one if no frame draws it.
    pub fn must_draw(&self) -> bool { self.begins || self.jobs.iter().any(|j| j.state == DONE) }
}

/// One frame's work.
#[derive(Clone, Debug, Default)]
pub struct Batch {
    pub(super) jobs: Vec<Job>,
    pub(super) sources: Vec<Source>,
    /// A swap: read the old ground and keep the new.
    pub(super) begins: bool,
    pub(super) before: f32,
    pub(super) now: f32,
}

#[derive(Clone, Copy, Debug)]
struct Sliding { keep: u32, mask: u32, born_s: f64 }

/// Which patches slide, and since when.
pub(super) struct Slides {
    moving: HashMap<u32, Sliding>,
    spare: Vec<u32>,
    /// Places whose last `DONE` job is being drawn this frame.
    leaving: Vec<u32>,
    swapped_s: f64,
    /// Where the clock stood in the last batch.
    shown: f32,
}

pub(super) fn room(capacity: u32) -> u32 { (capacity / SHARE).max(1) }

impl Slides {
    pub fn new(capacity: u32) -> Self {
        Slides { moving: HashMap::default(), spare: (0..room(capacity)).rev().collect(), leaving: Vec::new(), swapped_s: 0.0, shown: 1.0 }
    }

    /// Too soon after the last swap for another.
    pub fn holds(&self, now_s: f64, span_s: f32) -> bool {
        !self.moving.is_empty() && now_s - self.swapped_s < GATE * f64::from(span_s)
    }

    /// `gone`: slots no longer shown. `fresh`: what the swap shows, with the
    /// old ground under it (in `sources`). More than there is room for, or a `cut` to
    /// another place, puts everything where it belongs at once.
    pub fn swap(&mut self, gone: &[u32], fresh: Vec<(u32, u32, Under)>, sources: Vec<Source>, cut: bool, now_s: f64, span_s: f32) -> Batch {
        self.spare.append(&mut self.leaving);
        for slot in gone { if let Some(s) = self.moving.remove(slot) { self.spare.push(s.keep); } }
        let mut batch = Batch { before: self.shown, ..Default::default() };
        let all = cut || fresh.len() > self.spare.len();
        self.moving.retain(|&slot, s| {
            let done = all || now_s - s.born_s > LONGEST * f64::from(span_s);
            batch.jobs.push(Job { slot, keep: s.keep, mask: s.mask, state: if done { DONE } else { GOES_ON }, first: 0, grid: 0, _pad: [0; 2] });
            if done { self.leaving.push(s.keep); }
            !done
        });
        if !all {
            batch.sources = sources;
            for (slot, mask, Under { grid, first }) in fresh {
                let keep = self.spare.pop().unwrap();
                batch.jobs.push(Job { slot, keep, mask, state: STARTS, first, grid, _pad: [0; 2] });
                self.moving.insert(slot, Sliding { keep, mask, born_s: now_s });
            }
        }
        batch.begins = !batch.jobs.is_empty();
        self.swapped_s = now_s;
        self.shown = 0.0;
        batch
    }

    /// A frame without a swap.
    pub fn go_on(&mut self, now_s: f64, span_s: f32) -> Batch {
        self.spare.append(&mut self.leaving);
        let now = ((now_s - self.swapped_s) / f64::from(span_s.max(1e-3))).min(1.0) as f32;
        let state = if now >= 1.0 { DONE } else { GOES_ON };
        let jobs = self.moving.iter().map(|(&slot, s)| Job { slot, keep: s.keep, mask: s.mask, state, first: 0, grid: 0, _pad: [0; 2] }).collect();
        if now >= 1.0 { self.leaving.extend(self.moving.drain().map(|(_, s)| s.keep)); }
        let before = std::mem::replace(&mut self.shown, now);
        Batch { jobs, before, now, ..Default::default() }
    }
}

/// The old patches under `n`: one entry for each square of a grid of
/// `1 << grid` a side, or for each point, added to `out`. None where nothing was drawn.
pub(super) fn sources(shown: &HashMap<Node, u32>, n: Node, root: u32, out: &mut Vec<Source>) -> Option<Under> {
    let first = out.len();
    let cells = CELLS as f32;
    // Itself, or a coarser one.
    let mut a = n;
    loop {
        if let Some(&slot) = shown.get(&a) {
            let d = a.level - n.level;
            let scale = 1.0 / (1u32 << d) as f32;
            let offset = [(n.ix, a.ix), (n.iz, a.iz)].map(|(own, old)| (own - (old << d)) as f32 * cells * scale);
            out.push(Source { slot, scale, offset });
            return Some(Under { grid: 0, first: first as u32 });
        }
        if a.level >= root { break; }
        a = a.parent();
    }
    // The old patch `s`, seen from `n`.
    let from = |s: Node, slot: u32| {
        let e = n.level - s.level;
        let offset = [(s.ix, n.ix), (s.iz, n.iz)].map(|(old, own)| -((old - (own << e)) as f32) * cells);
        Source { slot, scale: (1u32 << e) as f32, offset }
    };
    let square = |grid: u32, x: i32, z: i32| Node { level: n.level - grid, ix: (n.ix << grid) + x, iz: (n.iz << grid) + z };
    let over = |mut s: Node| {
        while s.level < n.level {
            if let Some(&slot) = shown.get(&s) { return Some(from(s, slot)); }
            s = s.parent();
        }
        None
    };
    // All of them, or none.
    let mut add = |grid: u32, found: &mut dyn Iterator<Item = Option<Source>>| {
        for source in found {
            let Some(source) = source else { out.truncate(first); return None; };
            out.push(source);
        }
        Some(Under { grid, first: first as u32 })
    };
    let deepest = DEEPEST.min(n.level);
    for grid in 1..=deepest {
        let side = 1i32 << grid;
        let found = add(grid, &mut (0..side * side).map(|k| over(square(grid, k % side, k / side))));
        if found.is_some() { return found; }
    }
    if n.level <= DEEPEST { return None; }
    add(BY_POINT, &mut (0..=CELLS).flat_map(|z| (0..=CELLS).map(move |x| (x, z))).map(|(x, z)| {
        let last = CELLS - 1;
        let mut s = square(DEEPEST, x.min(last), z.min(last));
        over(s).or_else(|| {
            // The point is this square's corner, and that of the ones in it.
            while s.level > 0 {
                s = Node { level: s.level - 1, ix: s.ix * 2 + i32::from(x > last), iz: s.iz * 2 + i32::from(z > last) };
                if let Some(&slot) = shown.get(&s) { return Some(from(s, slot)); }
            }
            None
        })
    }))
}

/// The GPU half.
pub(super) struct Slider {
    capture: wgpu::ComputePipeline,
    keep: wgpu::ComputePipeline,
    slide: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    old: wgpu::Buffer,
    own: wgpu::Buffer,
    lists: Mutex<Option<(wgpu::Buffer, wgpu::Buffer, wgpu::BindGroup)>>,
}

pub(super) struct Buffers<'a> { pub vertices: wgpu::BindingResource<'a>, pub clusters: &'a wgpu::Buffer, pub rest: &'a wgpu::Buffer }

impl Slider {
    pub fn new(gpu: &Gpu, spec: &TerrainSpec) -> Self {
        let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some("terrain slide"), source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/terrain_slide.wgsl").into()) });
        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let st = |read_only| wgpu::BufferBindingType::Storage { read_only };
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("terrain slide"), entries: &[
            entry(0, wgpu::BufferBindingType::Uniform), entry(1, st(true)), entry(2, st(true)), entry(3, st(false)), entry(4, st(false)),
            entry(5, st(false)), entry(6, st(false)), entry(7, st(false))] });
        let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("terrain slide"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = |entry: &str| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("terrain slide"), layout: Some(&pipeline_layout),
            module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: gpu.pipeline_cache() });
        let points = |label| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: 32 * u64::from(VERTS * room(spec.capacity)),
            usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        Slider { capture: pipeline("capture"), keep: pipeline("keep"), slide: pipeline("slide"), layout,
            params: gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("terrain slide params"), size: 32,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            old: points("terrain slide: old ground"), own: points("terrain slide: own shape"), lists: Mutex::new(None) }
    }

    /// Upload a batch; the group its passes read.
    pub fn prepare(&self, gpu: &Gpu, spec: &TerrainSpec, batch: &Batch, buffers: Buffers) -> wgpu::BindGroup {
        let (jobs, sources): (&[u8], &[u8]) = (bytemuck::cast_slice(&batch.jobs), bytemuck::cast_slice(&batch.sources));
        let mut lists = self.lists.lock().unwrap();
        if !lists.as_ref().is_some_and(|l| l.0.size() >= jobs.len() as u64 && l.1.size() >= sources.len() as u64) {
            let list = |label, bytes: usize| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: bytes.next_power_of_two().max(1 << 15) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let (a, b) = (list("terrain slides", jobs.len()), list("terrain slide sources", sources.len()));
            let whole = |binding, buffer| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer, offset: 0, size: None }) };
            let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("terrain slide"), layout: &self.layout, entries: &[
                whole(0, &self.params), whole(1, &a), whole(2, &b), wgpu::BindGroupEntry { binding: 3, resource: buffers.vertices },
                whole(4, buffers.clusters), whole(5, buffers.rest), whole(6, &self.old), whole(7, &self.own)] });
            *lists = Some((a, b, bind));
        }
        let (a, b, bind) = lists.as_ref().unwrap();
        gpu.queue.write_buffer(a, 0, jobs);
        if !sources.is_empty() { gpu.queue.write_buffer(b, 0, sources); }
        gpu.queue.write_buffer(&self.params, 0, bytemuck::cast_slice(&[spec.first_vertex, spec.first_cluster, batch.jobs.len() as u32, 0, batch.before.to_bits(), batch.now.to_bits(), 0, 0]));
        bind.clone()
    }

    /// Before the builds overwrite the slots a swap frees.
    pub fn before_builds(&self, pass: &mut wgpu::ComputePass, bind: &wgpu::BindGroup, batch: &Batch) {
        if batch.begins { self.run(pass, bind, batch, &self.capture); }
    }
    pub fn after_builds(&self, pass: &mut wgpu::ComputePass, bind: &wgpu::BindGroup, batch: &Batch) {
        if batch.begins { self.run(pass, bind, batch, &self.keep); }
        self.run(pass, bind, batch, &self.slide);
    }
    fn run(&self, pass: &mut wgpu::ComputePass, bind: &wgpu::BindGroup, batch: &Batch, pipeline: &wgpu::ComputePipeline) {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind, &[]);
        pass.dispatch_workgroups(batch.jobs.len() as u32, 1, 1);
    }
}
