//! Rotorwash in a headset on a PC (`rotorwash --vr`): OpenXR through
//! whatever runtime the PC has (Virtual Desktop, Quest Link, SteamVR).
//!
//! The room rides in the seat: the head looks round the cockpit, the right
//! controller points at switches (trigger presses, B moves back), the left
//! stick is power (up/down) and turning (left/right) and the right stick
//! tilts the aircraft once you have the controls. The computer crew takes the seat
//! you leave (left stick press swaps). Through the TADS the gunner sees the
//! sight's picture in a window ahead, as on the helmet's display, and slews it
//! with the right stick; the display between the handgrips shows it always.
//!
//! The scene uses the full renderer: both eyes side by side, copied into the
//! runtime's images ([`warp_xr::Present::Copy`]).
use super::*;
use warp_xr::{Eye, PlaySpace, Pose, Tracking, HUD_SIZE};

/// The TADS window's half size as tangents (about 40 by 30 degrees).
const WINDOW: [f32; 2] = [0.36, 0.27];
/// The head-locked HUD quad's half size as tangents at its distance.
fn hud_tan() -> [f32; 2] { [warp_xr::HUD_METRES[0] * 0.5 / warp_xr::HUD_DISTANCE, warp_xr::HUD_METRES[1] * 0.5 / warp_xr::HUD_DISTANCE] }

pub struct VrGame {
    game: Rotorwash,
    renderer: Option<render::Renderer>,
    /// What the renderer draws into: both eyes, then the TADS picture.
    scene: Option<wgpu::Texture>,
    /// Both eyes with the TADS window laid in, for the runtime to copy.
    output: Option<wgpu::Texture>,
    space: PlaySpace,
    accumulator: f32,
    pending: u32,
    /// The right hand in aircraft space, pointing along -Z: picks switches.
    hand: Option<Affine3A>,
    /// The head's look direction in aircraft space.
    gaze: Vec3,
    /// When the scene started building.
    loading: std::time::Instant,
}

impl VrGame {
    pub fn new(mut game: Rotorwash) -> Self {
        game.vr = true;
        game.help = Help::Keys;
        // Snap turn would turn you out of your seat: the right stick flies.
        let mut space = PlaySpace::new(0.0);
        space.snap_degrees = 0.0;
        Self { game, renderer: None, scene: None, output: None, space, accumulator: 0.0, pending: 0, hand: None, gaze: Vec3::NEG_Z, loading: std::time::Instant::now() }
    }

    /// The seat the room is carried by: the crew eye on the aircraft.
    fn seat(&self, alpha: f32) -> Affine3A {
        let h = rig::aircraft(&self.game.world, alpha);
        h * Affine3A::from_translation(self.game.world.eye(self.game.views[0].seat))
    }

    fn input(&mut self, c: &Controls) -> Option<SeatInput> {
        let g = &mut self.game;
        if c.pressed.has(Buttons::RIGHT_STICK) { g.help = g.help.next(); }
        if c.pressed.has(Buttons::START) && (g.world.crashed || g.world.progress.phase == Phase::Complete) { g.start_sortie(); return None; }
        if c.pressed.has(Buttons::LEFT_STICK) { g.swap_seat(0); }
        let seat = g.views[0].seat;
        let tads = seat == Seat::Gunner && g.world.sight == Sight::Tads;
        let flying = g.world.flying == Some(seat);
        let hover = self.hand.and_then(|h| g.world.cockpit.pick(seat, h.translation.into(), h.transform_vector3(Vec3::NEG_Z)));
        g.views[0].hover = hover;
        let mut input = SeatInput { look: self.gaze, ..Default::default() };
        if c.pressed.has(Buttons::RIGHT_TRIGGER) { input.press = hover; }
        if c.pressed.has(Buttons::EAST) { input.back = hover; }
        // A or Y: take the controls without reaching for the stick.
        input.take_controls = c.pressed.has(Buttons::SOUTH);
        if input.press.is_none() {
            let find = |id: &str| g.world.cockpit.find(seat, id);
            if c.pressed.has(Buttons::WEST) { input.press = find("sight"); }
            else if c.pressed.has(Buttons::LEFT_SHOULDER) { input.press = find("vision"); }
            else if c.pressed.has(Buttons::RIGHT_SHOULDER) { input.press = find("tads_zoom"); }
        }
        let stick = Vec2::new(c.aim[0], c.aim[1]);
        if flying {
            super::sticks_fly(&mut input, c.mv, c.aim);
        } else if tads {
            input.slew = stick;
            input.lock = c.pressed.has(Buttons::LEFT_TRIGGER);
        }
        // The gun fires on the trigger held while it points at no switch.
        input.fire = !flying && hover.is_none() && c.held.has(Buttons::RIGHT_TRIGGER);
        Some(input)
    }
}

/// Where an eye's straight-ahead lands in its image, and its pixels per
/// tangent, for an OpenXR field of view `[left, right, up, down]`.
fn eye_axes(fov: [f32; 4], size: [u32; 2]) -> ([f32; 2], [f32; 2]) {
    let [l, r, u, d] = fov.map(f32::tan);
    let scale = [size[0] as f32 / (r - l), size[1] as f32 / (u - d)];
    ([-l * scale[0], u * scale[1]], scale)
}

/// What the headset shows while the world builds: that it is alive, roughly
/// how far it is, and the controls to read meanwhile.
pub fn loading_screen(seconds: f32) -> HudDrawList {
    let mut list = HudDrawList::new(HUD_SIZE);
    let [w, h] = HUD_SIZE.map(|v| v as f32);
    let k = h / 720.0;
    let clip = [0.0, 0.0, w, h];
    let mut line = |s: &str, y: f32, size: f32, c: [u8; 4]| {
        let id = list.text.len() as u64 + 1;
        list.text.push(TextRun { id, text: s.into(), position: [0.0, y * k], bounds: [0.0, 0.0, w, h], font_size: size * k, color: c,
            font: FontFace::Body, align: TextAlign::Center, width: w });
    };
    line("ROTORWASH", 190.0, 54.0, [235, 240, 235, 255]);
    line(&format!("Building the mountains  {seconds:.0} s"), 268.0, 26.0, [120, 235, 150, 255]);
    let rows = ["Point with the right hand, trigger: press a switch    B: move it back", "A: take the controls    Left stick: power and turning    Right stick: tilt",
        "Press the left stick: change seats    The start-up checklist is on your right"];
    for (i, row) in rows.iter().enumerate() { line(row, 400.0 + i as f32 * 36.0, 21.0, [205, 210, 205, 235]); }
    // Builds take 15 to 60 s: the bar slows down as it fills and never lies
    // that it is done; the light running along it shows nothing hangs.
    let (x, y, bw, bh) = (w * 0.5 - 220.0 * k, 326.0 * k, 440.0 * k, 10.0 * k);
    let done = 1.0 - (-seconds / 16.0).exp();
    list.rect([x, y, bw, bh], [0.10, 0.18, 0.12, 1.0], clip);
    list.rect([x, y, bw * done, bh], [0.36, 0.90, 0.50, 1.0], clip);
    list.rect([x + (bw - 26.0 * k) * (0.5 - 0.5 * (seconds * 2.4).cos()), y + bh + 5.0 * k, 26.0 * k, 3.0 * k], [0.80, 1.0, 0.85, 1.0], clip);
    list
}

impl warp_xr::Game for VrGame {
    fn name(&self) -> &str { "Rotorwash" }
    fn refresh_rate(&self) -> Option<f32> { Some(90.0) }
    fn frame(&mut self, gpu: &render::Gpu, t: &Tracking, size: [u32; 2], dt: f32, _targets: Option<&[&wgpu::Texture]>) -> Result<warp_xr::FrameOutput, String> {
        self.space.update(t);
        let tick = 1.0 / TICK_HZ;
        // The world and its renderer build on their own thread with this GPU;
        // the sortie starts when they are there.
        if self.game.fly.patient && self.game.fly.gpu.is_none() {
            self.game.fly.gpu = Some(gpu.clone());
            self.game.fly.rebuild()?;
            self.loading = std::time::Instant::now();
        }
        if self.game.fly.patient && self.renderer.is_none() { self.accumulator = 0.0; self.pending = 0; }
        self.pending |= t.controls.pressed.0;
        if t.focused && !(self.game.fly.patient && self.renderer.is_none()) { self.accumulator = (self.accumulator + dt).min(tick * 8.0); } else { self.accumulator = 0.0; self.pending = 0; }
        // Head and hand in aircraft space, from the latest pose.
        let seat = self.seat(1.0);
        let to_local = rig::aircraft(&self.game.world, 1.0).inverse();
        let head = self.space.place_on(t.head, seat);
        self.gaze = to_local.transform_vector3(head.orientation * Vec3::NEG_Z).normalize_or(Vec3::NEG_Z);
        self.hand = t.aim.map(|aim| {
            let a = self.space.place_on(aim, seat);
            to_local * Affine3A::from_rotation_translation(a.orientation, a.position)
        });
        while self.accumulator >= tick {
            let mut c = t.controls;
            c.pressed.0 = std::mem::take(&mut self.pending);
            let input = self.input(&c);
            let seat = self.game.views[0].seat.index();
            let mut humans = [None; 2];
            humans[seat] = input;
            if input.is_some() { self.game.step(humans); }
            self.accumulator -= tick;
        }
        let alpha = self.accumulator / tick;

        let g = &self.game;
        let view = &g.views[0];
        let seat = self.seat(alpha);
        let eyes: [Eye; 2] = t.eyes.map(|eye| Eye { pose: self.space.place_on(eye.pose, seat), ..eye });
        let head = self.space.place_on(t.head, seat);
        let tads = view.seat == Seat::Gunner && g.world.sight == Sight::Tads;
        // The TADS window: the same angular size in both eyes, at infinity.
        let (_, px) = eye_axes(eyes[0].fov, size);
        let window = [(WINDOW[0] * 2.0 * px[0]) as u32 & !1, (WINDOW[1] * 2.0 * px[1]) as u32 & !1];
        let mut cams: Vec<(Camera, Vec3)> = eyes.iter().map(|e| (e.camera(), e.pose.orientation * Vec3::Y)).collect();
        // The gunner's sight is always on its display in the cockpit; through
        // the helmet it fills the window as well.
        let feed = view.seat == Seat::Gunner && g.world.systems.ac();
        if feed { cams.push(g.tads_camera(alpha)); }
        let vision = g.world.vision[view.seat.index()];
        let eye_vision = if tads { Vision::Day } else { vision.worn() };
        // The display shows what the camera sees, whatever the helmet does.
        let feed_vision = vision;
        let flir = if eye_vision.thermal() { 0b11 } else { 0 } | if feed && feed_vision.thermal() { 0b100 } else { 0 };
        let mut watch = rig::Watch { flir, sight: if feed { 0b100 } else { 0 }, live: feed, ..Default::default() };
        watch.seats[view.seat.index()] = 0b11;
        watch.hover[0] = view.hover;
        watch.hand = self.hand.map(|h| {
            // The beam ends on the switch it points at.
            let reach = view.hover.map_or(0.45, |i| (Vec3::from(g.world.cockpit.switches[i].at) - Vec3::from(h.translation)).dot(h.transform_vector3(Vec3::NEG_Z)).max(0.05));
            (h, reach)
        });
        let mut frame = app::Frame::new(gpu, &mut self.renderer, size, dt, alpha);
        let mut draw = self.game.draw_scene(&mut frame, &cams, watch)?;
        draw.light.view_looks = (0..cams.len()).map(|i| look(if i < 2 { eye_vision } else { feed_vision })).collect();

        if self.renderer.is_none() { return Ok(warp_xr::FrameOutput { color: None, hud: loading_screen(self.loading.elapsed().as_secs_f32()) }); }
        // The HUD quad: helmet symbology for the head, or the sight's.
        let mut hud = HudDrawList::new(HUD_SIZE);
        let ht = hud_tan();
        let head_cam = Camera { pos: head.position, target: head.position + head.orientation * Vec3::NEG_Z, fov_y: 2.0 * ht[1].atan(), near: 0.03 };
        let g = &self.game;
        let view = &g.views[0];
        if tads {
            let half = [WINDOW[0] / ht[0] * HUD_SIZE[0] as f32 * 0.5, WINDOW[1] / ht[1] * HUD_SIZE[1] as f32 * 0.5];
            let rect = ((HUD_SIZE[0] as f32 * 0.5 - half[0]) as u32, (HUD_SIZE[1] as f32 * 0.5 - half[1]) as u32, (half[0] * 2.0) as u32, (half[1] * 2.0) as u32);
            g.hud(&mut hud, rect, view, &cams[2].0, cams[2].1);
        } else {
            g.hud(&mut hud, (0, 0, HUD_SIZE[0], HUD_SIZE[1]), view, &head_cam, head.orientation * Vec3::Y);
        }
        hud.optics.clear();

        let renderer = self.renderer.as_ref().ok_or("no renderer")?;
        renderer.set_camera_up_axes(&cams.iter().map(|c| c.1).collect::<Vec<_>>());
        renderer.set_camera_projections(&eyes.map(Eye::projection));
        let mut rects: Vec<render::ViewRect> = eyes.iter().enumerate().map(|(i, e)| render::ViewRect { cam: e.camera(), x: i as u32 * size[0], y: 0, w: size[0], h: size[1] }).collect();
        // On the cockpit's display alone the picture needs no more than its feed keeps.
        let picture = if tads { [window[0], window[1].min(size[1])] } else { [512, 384.min(size[1])] };
        if feed { rects.push(render::ViewRect { cam: cams[2].0, x: size[0] * 2, y: 0, w: picture[0], h: picture[1] }); }
        // Shadows and sky light gathered round each view's own camera.
        // (on the ground below the aircraft, as terrain_fly does for one view).
        let foot = |p: Vec3| Vec3::new(p.x, self.game.fly.ground(p.x, p.z).min(p.y), p.z);
        let _ = renderer.set_lighting_focus(&rects.iter().map(|r| foot(r.cam.pos)).collect::<Vec<_>>());
        let scene_w = size[0] * 2 + if feed { picture[0] } else { 0 };
        if self.scene.as_ref().is_none_or(|s| s.width() != scene_w || s.height() != size[1]) {
            self.scene = Some(render::Renderer::output_texture(gpu, scene_w, size[1]));
        }
        let scene = self.scene.as_ref().unwrap();
        renderer.try_render_into(gpu, &rects, &draw.light, scene)?;
        if !feed { return Ok(warp_xr::FrameOutput { color: Some(scene.clone()), hud }); }
        // Lay the sight's picture into each eye, centred on where it looks ahead.
        if self.output.as_ref().is_none_or(|o| o.width() != size[0] * 2 || o.height() != size[1]) {
            self.output = Some(render::Renderer::output_texture(gpu, size[0] * 2, size[1]));
        }
        let output = self.output.as_ref().unwrap();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        let copy = |enc: &mut wgpu::CommandEncoder, from: [u32; 2], to: [u32; 2], extent: [u32; 2]| {
            enc.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo { texture: scene, mip_level: 0, origin: wgpu::Origin3d { x: from[0], y: from[1], z: 0 }, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyTextureInfo { texture: output, mip_level: 0, origin: wgpu::Origin3d { x: to[0], y: to[1], z: 0 }, aspect: wgpu::TextureAspect::All },
                wgpu::Extent3d { width: extent[0], height: extent[1], depth_or_array_layers: 1 });
        };
        copy(&mut enc, [0, 0], [0, 0], [size[0] * 2, size[1]]);
        let wh = [window[0].min(size[0]), window[1].min(size[1])];
        for (i, e) in eyes.iter().enumerate().filter(|_| tads) {
            let (centre, _) = eye_axes(e.fov, size);
            let x = (centre[0] - wh[0] as f32 * 0.5).clamp(0.0, (size[0] - wh[0]) as f32) as u32;
            let y = (centre[1] - wh[1] as f32 * 0.5).clamp(0.0, (size[1] - wh[1]) as f32) as u32;
            copy(&mut enc, [size[0] * 2, 0], [i as u32 * size[0] + x, y], wh);
        }
        gpu.submit([enc.finish()]);
        Ok(warp_xr::FrameOutput { color: Some(output.clone()), hud })
    }
}

/// `rotorwash --vr`: play in the PC's headset until its session ends.
/// `RW_XR_SCALE` (default 0.8) scales the runtime's recommended eye size;
/// `RW_XR_UPSCALE` draws fewer pixels and reconstructs them (`temporal-quality`).
pub fn run(mut game: Rotorwash) -> Result<(), String> {
    if let Ok(mode) = std::env::var("RW_XR_UPSCALE") { game.fly.upscale = mode.parse()?; }
    let scale = std::env::var("RW_XR_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(0.8);
    warp_xr::run_desktop(VrGame::new(game), scale)
}

/// What one `--vr-bench` run draws: eye size and reconstruction, written
/// `1728x1824` or `1728x1824:temporal-quality`.
struct BenchRun { eye: [u32; 2], mode: render::upscale::UpscaleMode }

impl std::str::FromStr for BenchRun {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let (size, mode) = s.split_once(':').unwrap_or((s, "native"));
        let (w, h) = size.split_once('x').ok_or_else(|| format!("{s}: WIDTHxHEIGHT[:MODE]"))?;
        let side = |v: &str| v.parse::<u32>().ok().filter(|v| *v >= 64).ok_or_else(|| format!("{s}: bad eye size"));
        Ok(Self { eye: [side(w)?, side(h)?], mode: mode.parse()? })
    }
}

/// `--vr-bench RUNS --frames N`: the headset's frame without a headset, for
/// every run in the comma separated list, from the seat and place `--do` set
/// up. The head sweeps round the cockpit so culling and history see motion.
/// One JSON line per run: CPU wall time of the whole frame call and the GPU's
/// measured passes, apart. Leaves out the runtime's compositor and streaming.
pub fn bench(game: Rotorwash, runs: &str, frames: usize) -> Result<(), String> {
    use warp_xr::Game as _;
    let runs = runs.split(',').map(str::parse).collect::<Result<Vec<BenchRun>, _>>()?;
    let gpu = render::Gpu::new()?;
    let mut vr = VrGame::new(game);
    const WARMUP: usize = 120;
    let fov = [-0.85, 0.75, 0.80, -0.85];
    let tracking = |i: usize| {
        let t = i as f32 / 90.0;
        let orientation = Quat::from_rotation_y((t * 0.9).sin() * 0.6) * Quat::from_rotation_x((t * 0.6).sin() * 0.25 - 0.1);
        let head = Pose { position: Vec3::new((t * 1.3).sin() * 0.03, 1.2, 0.0), orientation };
        let eyes = [-0.032, 0.032].map(|x| Eye { pose: Pose { position: head.position + orientation * Vec3::X * x, ..head }, fov });
        Tracking { eyes, head, aim: None, controls: Default::default(), turn: 0.0, focused: true, recentered: false }
    };
    // Build the scene and let the forest and shadows stream in.
    let started = std::time::Instant::now();
    while vr.frame(&gpu, &tracking(0), runs[0].eye, 1.0 / 90.0, None)?.color.is_none() {
        if started.elapsed().as_secs() > 600 { return Err("the scene did not build in ten minutes".into()); }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    for run in &runs {
        // Every run flies the same stretch of the head's sweep.
        vr.game.fly.upscale = run.mode;
        let (mut cpu, mut whole, mut passes) = (Vec::new(), Vec::new(), std::collections::BTreeMap::<&'static str, Vec<f64>>::new());
        let (mut busy, mut late) = (Vec::new(), 0);
        for i in 0..WARMUP + frames {
            if let Some(r) = vr.renderer.as_ref() {
                r.set_gpu_profile_frame_id(i as u64);
                if i == 0 { r.set_async_gpu_profiling(&gpu, true)?; }
            }
            let start = std::time::Instant::now();
            vr.frame(&gpu, &tracking(i), run.eye, 1.0 / 90.0, None)?;
            let encoded = start.elapsed().as_secs_f64() * 1000.0;
            gpu.wait();
            let done = start.elapsed().as_secs_f64() * 1000.0;
            let drain = vr.renderer.as_ref().ok_or("the renderer went away")?.drain_gpu_profiles(&gpu);
            if i < WARMUP { continue; }
            cpu.push(encoded);
            whole.push(done);
            if encoded > 1000.0 / 90.0 { late += 1; }
            for sample in drain.samples.iter().filter(|s| s.frame_id >= WARMUP as u64) {
                busy.push(sample.covered_union_ms);
                for (name, ms) in &sample.gpu_ms { passes.entry(name).or_default().push(*ms); }
            }
        }
        let status = vr.renderer.as_ref().unwrap().upscale_status();
        let mut top: Vec<_> = passes.iter().map(|(n, v)| (*n, (v.iter().sum::<f64>() / v.len() as f64 * 100.0).round() / 100.0)).collect();
        top.sort_by(|a, b| b.1.total_cmp(&a.1));
        println!("{}", serde_json::json!({ "vr_bench": run.eye, "mode": status.mode.as_str(),
            "input": status.views.first().map(|v| [v.input[0], v.input[1]]),
            "seat": format!("{:?}", vr.game.views[0].seat), "frames": frames, "gpu": gpu.info.name,
            "cpu_ms": app::profile::distribution(&cpu), "cpu_frames_over_11_1_ms": late,
            "gpu_ms": app::profile::distribution(&busy), "serialized_ms": app::profile::distribution(&whole),
            "gpu_pass_mean_ms": top }));
    }
    Ok(())
}

/// Headless stereo check on the desktop GPU: two eyes from the pilot's or
/// gunner's seat (`--do` has set the scene up), side by side. Not a headset test.
pub fn shot(game: Rotorwash, path: &str, eye: u32, frames: usize) -> Result<(), String> {
    use warp_xr::Game as _;
    let gpu = render::Gpu::new()?;
    let mut vr = VrGame::new(game);
    let head = Pose { position: Vec3::new(0.0, 1.2, 0.0), orientation: Quat::IDENTITY };
    let fov = [-0.85, 0.75, 0.80, -0.85];
    let eyes = [-0.032, 0.032].map(|x| Eye { pose: Pose { position: head.position + Vec3::X * x, ..head }, fov });
    // The right hand forward and down, pointing at the panel.
    let aim = Pose { position: head.position + Vec3::new(0.18, -0.35, -0.25), orientation: Quat::from_rotation_x(-0.35) };
    let mut tracking = Tracking { eyes, head, aim: Some(aim), controls: Default::default(), turn: 0.0, focused: true, recentered: false };
    let mut out = None;
    let mut shown = 0;
    // A software GPU takes minutes to build the scene.
    let started = std::time::Instant::now();
    while started.elapsed().as_secs() < 600 {
        out = vr.frame(&gpu, &tracking, [eye, eye], 1.0 / 90.0, None)?.color;
        tracking.recentered = false;
        if out.is_some() { shown += 1; if shown >= frames.max(1) { break; } } else { std::thread::sleep(std::time::Duration::from_millis(50)); }
    }
    let tex = out.ok_or("no picture")?;
    render::write_png(std::path::Path::new(path), tex.width(), tex.height(), &gpu.read_rgba8(&tex))?;
    eprintln!("vr shot {path}: {}x{}, seat {:?}, hover {:?}", tex.width(), tex.height(), vr.game.views[0].seat, vr.game.views[0].hover.map(|i| vr.game.world.cockpit.switches[i].id.clone()));
    Ok(())
}
