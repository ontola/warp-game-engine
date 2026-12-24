//! A window on the PC's own screen that shows what the headset's left eye
//! sees, so that others can watch and the game has a place in the taskbar.
//! Closing it ends the game. The eye's picture is already drawn: showing it
//! is one copy, every other frame.
use crate::{Eye, Quad, HUD_SIZE};
use glam::{Mat2, Vec2, Vec3, Vec4};
use render::Gpu;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc};
use winit::{application::ApplicationHandler, event::WindowEvent, event_loop::{ActiveEventLoop, EventLoop}, window::{Window, WindowId}};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const SHADER: &str = "
struct Quad { corner: array<vec4f, 4>, uv: vec4f };
@group(0) @binding(0) var<uniform> quad: Quad;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smooth_: sampler;
struct Out { @builtin(position) at: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
    let k = vec2f(f32(i & 1u), f32(i >> 1u));
    return Out(quad.corner[i], mix(quad.uv.xy, quad.uv.zw, k));
}
@fragment fn fs(in: Out) -> @location(0) vec4f { return textureSample(picture, smooth_, in.uv); }
";

type Made = Result<(Arc<Window>, wgpu::Surface<'static>), String>;
/// The window lives on its own thread: dragging it stops that thread's
/// events, never the headset's frames.
/// The surface is made there too: Windows gives a window's handle to no other.
struct Host { title: String, instance: wgpu::Instance, ready: mpsc::Sender<Made>, window: Option<Arc<Window>>, closed: Arc<AtomicBool> }
impl ApplicationHandler for Host {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() { return; }
        // Not in front of what the player had open.
        let attributes = Window::default_attributes().with_title(&self.title).with_active(false).with_inner_size(winit::dpi::LogicalSize::new(960.0, 720.0));
        let made = events.create_window(attributes).map_err(|e| e.to_string()).and_then(|w| {
            let w = Arc::new(w);
            self.window = Some(w.clone());
            Ok((w.clone(), self.instance.create_surface(w).map_err(|e| e.to_string())?))
        });
        if made.is_err() { self.window = None; events.exit(); }
        let _ = self.ready.send(made);
    }
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) && !self.closed.swap(true, Ordering::AcqRel) {
            if let Some(w) = &self.window { w.set_visible(false); }
            // The session's loop leaves by itself; while the headset lies
            // idle the runtime may hold it.
            std::thread::spawn(|| { std::thread::sleep(std::time::Duration::from_secs(4)); std::process::exit(0); });
        }
    }
}

pub struct Mirror {
    window: Arc<Window>, closed: Arc<AtomicBool>,
    surface: wgpu::Surface<'static>, config: wgpu::SurfaceConfiguration,
    pipelines: [wgpu::RenderPipeline; 2], sampler: wgpu::Sampler, quads: [wgpu::Buffer; 2], hud: wgpu::Texture, turn: bool,
}

impl Mirror {
    /// Opens the window. `None`, with a line in the log, where there is no
    /// screen for it: the headset does not need it.
    pub fn open(title: &str, instance: &wgpu::Instance, adapter: &wgpu::Adapter, gpu: &Gpu) -> Option<Self> {
        if std::env::var("WARP_OPENXR_MIRROR").is_ok_and(|v| v == "0") { return None; }
        let (ready, windows) = mpsc::channel();
        let closed = Arc::new(AtomicBool::new(false));
        let mut host = Host { title: title.into(), instance: instance.clone(), ready, window: None, closed: closed.clone() };
        std::thread::Builder::new().name("headset window".into()).spawn(move || {
            let mut builder = EventLoop::builder();
            #[cfg(windows)] { use winit::platform::windows::EventLoopBuilderExtWindows; builder.with_any_thread(true); }
            #[cfg(target_os = "linux")] {
                winit::platform::x11::EventLoopBuilderExtX11::with_any_thread(&mut builder, true);
                winit::platform::wayland::EventLoopBuilderExtWayland::with_any_thread(&mut builder, true);
            }
            if let Err(e) = builder.build().and_then(|events| events.run_app(&mut host)) { log::warn!("no window beside the headset: {e}"); }
        }).ok()?;
        let made = windows.recv_timeout(std::time::Duration::from_secs(5)).ok()?;
        match made.and_then(|(window, surface)| Self::on(window, surface, closed, adapter, gpu)) { Ok(m) => Some(m), Err(e) => { log::warn!("no picture beside the headset: {e}"); None } }
    }

    fn on(window: Arc<Window>, surface: wgpu::Surface<'static>, closed: Arc<AtomicBool>, adapter: &wgpu::Adapter, gpu: &Gpu) -> Result<Self, String> {
        let device = &gpu.device;
        let caps = surface.get_capabilities(adapter);
        // The pictures hold display values already: no second encoding.
        let format = *caps.formats.iter().find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm)).ok_or("the screen takes no plain 8-bit picture")?;
        // Never wait for the screen: the headset sets the pace.
        let present_mode = [wgpu::PresentMode::Mailbox, wgpu::PresentMode::Immediate].into_iter().find(|m| caps.present_modes.contains(m)).ok_or("the screen shows pictures only at its own pace")?;
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration { present_mode, format, desired_maximum_frame_latency: 2,
            ..surface.get_default_config(adapter, size.width.max(1), size.height.max(1)).ok_or("the GPU cannot show pictures in this window")? };
        surface.configure(device, &config);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("headset window"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let pipelines = [None, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)].map(|blend| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("headset window"), layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None, multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None, cache: None }));
        let quads = [(); 2].map(|_| device.create_buffer(&wgpu::BufferDescriptor { label: Some("headset window quad"), size: 80, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let hud = device.create_texture(&wgpu::TextureDescriptor { label: Some("headset window HUD"), size: wgpu::Extent3d { width: HUD_SIZE[0], height: HUD_SIZE[1], depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: FORMAT, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[wgpu::TextureFormat::Rgba8Unorm] });
        Ok(Self { window, closed, surface, config, pipelines, sampler, quads, hud, turn: false })
    }

    /// The player closed the window.
    pub fn closed(&self) -> bool { self.closed.load(Ordering::Acquire) }

    /// `color` holds both eyes side by side, each `size`; `hud` was prepared
    /// for this frame and hangs at `quad`, in the room as `eye` is.
    pub fn show(&mut self, gpu: &Gpu, color: Option<&wgpu::Texture>, size: [u32; 2], eye: &Eye, hud: &render::hud::HudRenderer, quad: &Quad) -> Result<(), String> {
        self.turn = !self.turn;
        let window = self.window.inner_size();
        if !self.turn || self.closed() || window.width == 0 || window.height == 0 { return Ok(()); }
        if [self.config.width, self.config.height] != [window.width, window.height] {
            [self.config.width, self.config.height] = [window.width, window.height];
            // Rebuilding the swapchain waits for the queue the runtime shares.
            let _turn = gpu.queue_turn();
            self.surface.configure(&gpu.device, &self.config);
        }
        let target = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => { self.config.width = 0; return Ok(()); }
            _ => return Ok(()),
        };
        let cover = cover(size, [window.width, window.height]);
        let mut pictures = Vec::new();
        if let Some(color) = color {
            // The left half, less half a pixel of the right eye's edge.
            let across = (size[0] as f32 - 0.5) / color.width() as f32;
            let corners = [[-1.0, 1.0], [1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]].map(|c| (Vec2::from(c) * cover).extend(0.0).extend(1.0));
            pictures.push((0, corners, [0.0, 0.0, across, size[1] as f32 / color.height() as f32], color.create_view(&Default::default())));
        }
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let view = self.hud.create_view(&wgpu::TextureViewDescriptor { format: Some(FORMAT), ..Default::default() });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("headset window HUD"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })], ..Default::default() });
            hud.render(&mut pass)?;
        }
        pictures.push((1, corners(eye, quad).map(|c| Vec4::new(c.x * cover.x, c.y * cover.y, c.z, c.w)), [0.0, 0.0, 1.0, 1.0],
            self.hud.create_view(&wgpu::TextureViewDescriptor { format: Some(wgpu::TextureFormat::Rgba8Unorm), usage: Some(wgpu::TextureUsages::TEXTURE_BINDING), ..Default::default() })));
        let view = target.texture.create_view(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("headset window"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], ..Default::default() });
            for (k, corner, uv, picture) in &pictures {
                let mut data = [0u8; 80];
                for (to, v) in data.chunks_exact_mut(4).zip(corner.iter().flat_map(|c| c.to_array()).chain(*uv)) { to.copy_from_slice(&v.to_le_bytes()); }
                gpu.queue.write_buffer(&self.quads[*k], 0, &data);
                let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("headset window"), layout: &self.pipelines[*k].get_bind_group_layout(0), entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.quads[*k].as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(picture) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) }] });
                pass.set_pipeline(&self.pipelines[*k]);
                pass.set_bind_group(0, &bind, &[]);
                pass.draw(0..4, 0..1);
            }
        }
        gpu.submit([enc.finish()]);
        let _turn = gpu.queue_turn();
        gpu.queue.present(target);
        Ok(())
    }
}

/// How much larger than the window a picture is drawn so that it fills it
/// without being stretched.
fn cover(picture: [u32; 2], window: [u32; 2]) -> Vec2 {
    let ratio = (picture[0] as f32 / picture[1] as f32) / (window[0] as f32 / window[1] as f32);
    if ratio > 1.0 { Vec2::new(ratio, 1.0) } else { Vec2::new(1.0, 1.0 / ratio) }
}

/// The quad's corners (top left, top right, bottom left, bottom right) in the
/// eye's clip space, not divided by w.
fn corners(eye: &Eye, quad: &Quad) -> [Vec4; 4] {
    let [l, r, u, d] = eye.fov.map(f32::tan);
    let (middle, half) = (Vec2::new(l + r, u + d) * 0.5, Vec2::new(r - l, u - d) * 0.5);
    [[-0.5, 0.5], [0.5, 0.5], [-0.5, -0.5], [0.5, -0.5]].map(|[x, y]| {
        let at = quad.pose.position + quad.pose.orientation * Vec3::new(x * quad.metres[0], y * quad.metres[1], 0.0);
        let p = eye.pose.orientation.inverse() * (at - eye.pose.position);
        let xy = Mat2::from_diagonal(half.recip()) * (p.truncate() + middle * p.z);
        Vec4::new(xy.x, xy.y, 0.0, -p.z)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pose;
    use glam::Quat;

    #[test]
    fn the_hud_hangs_where_the_eye_sees_it() {
        let head = Pose { position: Vec3::new(0.3, 1.5, -0.2), orientation: Quat::from_rotation_y(0.6) };
        let eye = Eye { pose: head, fov: [-0.8, 0.6, 0.7, -0.9] };
        let quad = Quad::locked(head);
        for (c, [x, y]) in corners(&eye, &quad).into_iter().zip([[-0.5f32, 0.5f32], [0.5, 0.5], [-0.5, -0.5], [0.5, -0.5]]) {
            // Its tangents, by way of the image: -1 is the left edge, 1 the right.
            let tan = [x * quad.metres[0] / crate::HUD_DISTANCE, y * quad.metres[1] / crate::HUD_DISTANCE];
            let ndc = |t: f32, low: f32, high: f32| (t - low.tan()) / (high.tan() - low.tan()) * 2.0 - 1.0;
            assert!((c.x / c.w - ndc(tan[0], -0.8, 0.6)).abs() < 1e-4 && (c.y / c.w - ndc(tan[1], -0.9, 0.7)).abs() < 1e-4, "{c}");
        }
    }

    #[test]
    fn a_picture_fills_the_window_unstretched() {
        assert_eq!(cover([900, 900], [1600, 800]), Vec2::new(1.0, 2.0));
        assert_eq!(cover([900, 900], [400, 800]), Vec2::new(2.0, 1.0));
    }

    /// Needs a screen: `xvfb-run cargo test -p warp-xr --features desktop -- --ignored window`.
    #[test]
    #[ignore = "opens a window"]
    fn the_window_takes_the_pictures() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let gpu = Gpu::from_device(device, queue, adapter.get_info());
        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut mirror = Mirror::open("Warp headset window test", &instance, &adapter, &gpu).expect("a window");
        let color = render::Renderer::output_texture(&gpu, 256, 128);
        let mut hud = render::hud::HudRenderer::new(&gpu, FORMAT).unwrap();
        let mut list = render::hud::HudDrawList::new(HUD_SIZE);
        list.rect([400.0, 200.0, 480.0, 320.0], [1.0, 0.5, 0.0, 1.0], [0.0, 0.0, 1280.0, 720.0]);
        hud.prepare(&gpu, &list).unwrap();
        let head = Pose { position: Vec3::ZERO, orientation: Quat::IDENTITY };
        let eye = Eye { pose: head, fov: [-0.8, 0.8, 0.8, -0.8] };
        for _ in 0..40 {
            mirror.show(&gpu, Some(&color), [128, 128], &eye, &hud, &Quad::locked(head)).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(!mirror.closed());
        if let Some(e) = pollster::block_on(scope.pop()) { panic!("{e}"); }
    }
}
