//! Pictures of the aircraft without the terrain, for working on the cockpit:
//! `--studio "pilot YAW PITCH out.png; hot; gunner 0 -30 b.png; target 0 c.png"`.
//! `cold` (the start) and `hot` set the aircraft's state, `hold` puts both hands
//! on the flight controls, `touch SWITCH` a finger on one of the pilot's
//! switches, `grab LEVER` a hand round a power lever; `outside YAW PATH`
//! looks at it from outside, `press SEAT SWITCH` works one, `run SECONDS`
//! lets the time pass and holds it for the pictures after it, `target K PATH` at one of the vehicles.
use crate::displays;
use crate::game::Options;
use crate::rig::{self, Watch};
use crate::wake::Wake;
use glam::{Vec2, Vec3};
use render::hud::HudDrawList;
use render::scene::Material;
use render::{Camera, Lighting, Renderer, Scene};
use rotorwash::cockpit::{Cockpit, Seat};
use rotorwash::mission::{Definition, Plan};
use rotorwash::World;

pub fn run(opts: &Options, shots: &str, size: Option<&str>) -> Result<(), String> {
    let [w, h] = size.and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1280u32, 720]);
    let read = |name: &str| std::fs::read_to_string(opts.data.join(name)).map_err(|e| format!("{name}: {e}"));
    let cockpit = Cockpit::read(&read("cockpit.luau")?)?;
    let def = Definition::read(&read("mission.luau")?)?;
    let frame = rotorwash::flight::Airframe::default();
    let base = Vec3::Y * (0.02 - frame.wheels[0].y);
    // With the escort lined up on a straight road beside the pad.
    let mut plan = Plan::place(&def, base, 0.6, |_, _| 0.0);
    if let Some(e) = &def.escort {
        let first = plan.targets.len();
        let road = rotorwash::escort::Road::new(vec![Vec3::new(-300.0, 0.0, 0.0), Vec3::new(-300.0, 0.0, -400.0)]);
        plan = plan.with_escort(e, road.clone(), false, |_, _| 0.0);
        if let Some(c) = &def.column { plan = plan.with_column(c, road, false, |_, _| 0.0); }
        for (k, t) in plan.targets.iter_mut().enumerate().skip(first) { t.present = true; t.put(Vec3::new(-300.0 + (k - first) as f32 * 4.0, 0.0, -60.0), 0.5, 0.0); t.still(); }
    }
    // Here all of them are there at once.
    plan.sorties.clear();
    // One of every house.
    use rotorwash::village::{House, HouseKind};
    plan.houses = [HouseKind::Chalet, HouseKind::Stone, HouseKind::Barn, HouseKind::Chapel, HouseKind::Hotel, HouseKind::Flats, HouseKind::Tower, HouseKind::Terrace, HouseKind::Office].into_iter().enumerate()
        .map(|(k, kind)| House { kind, at: Vec3::new(400.0 + k as f32 * 45.0, 0.0, 0.0), heading: 0.0, paint: (k % 3) as u8 }).collect::<Vec<_>>().into();
    let mut world = World::new(cockpit.clone(), plan);
    let mut scene = Scene::default();
    let ground = scene.add_material(Material { tint: [0.16, 0.19, 0.10], layer: -1, roughness: 0.95, flags: 0, scale: 1.0, metal: 0.0 });
    let floor = scene.add_mesh(&render::primitives::quad(ground).mesh());
    scene.add_instance(floor, glam::Affine3A::from_scale_rotation_translation(Vec3::splat(9000.0), glam::Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), Vec3::ZERO));
    let layout = rig::build(&mut scene, &cockpit, &world, None, &opts.assets)?;
    eprintln!("{} triangles with their coarser levels, {} vertices, {} texture layers", scene.tris.len(), scene.vertices.len(), scene.textures.len());
    scene.sky = Some(render::primitives::gradient_sky([3800.0, 5000.0, 7200.0], [10500.0, 10800.0, 11000.0], [1500.0, 1700.0, 1100.0]));
    let light = Lighting { sun_dir: Vec3::new(0.45, 0.62, -0.35).normalize(), sun_lux: 80_000.0, sky_lux: 14_000.0, ev100: 14.0, ..Default::default() };
    let gpu = render::Gpu::new()?;
    let renderer = Renderer::new(&gpu, &scene, &light);
    let mut screen = render::screen::Screen::new(&gpu)?;
    let relief = displays::Relief::build(Vec2::ZERO, 7000.0, 128, |x, z| ((x * 0.0021).sin() * 140.0 + (z * 0.0017).cos() * 160.0, 0.0, 0.2, 0.0, 0.0));
    let mut tick = 0.0;
    let mut holds = [false; 2];
    let mut wake = Wake::default();
    let mut held = false;
    let mut tip = None;
    let mut hands = [None; 2];
    let parts_of = |kind| rig::vehicle_parts(kind);
    let mut wrecks = crate::wrecks::Wrecks::new(&world.plan.targets, parts_of);
    for shot in shots.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let parts: Vec<&str> = shot.split_whitespace().collect();
        let number = |k: usize| parts.get(k).and_then(|s| s.parse::<f32>().ok()).ok_or(format!("{shot}: a number is missing"));
        match parts[0] {
            "hot" => { world = world.hot(); continue; }
            // Both hands on the flight controls from here on.
            "hold" => { holds = [true; 2]; continue; }
            // `tip SEAT SWITCH`: its card up, `explain` with how it works.
            "tip" | "explain" => {
                let seat = if parts.get(1) == Some(&"gunner") { Seat::Gunner } else { Seat::Pilot };
                tip = Some((seat, world.cockpit.find(seat, parts.get(2).ok_or("which switch?")?).ok_or(format!("{shot}: no such switch"))?, parts[0] == "explain"));
                continue;
            }
            "touch" | "grab" => { hands[usize::from(parts[0] == "touch")] = Some(world.cockpit.find(Seat::Pilot, parts.get(1).ok_or("which switch?")?).ok_or(format!("{shot}: no such switch"))?); continue; }
            // The headset's loading screen after a number of seconds.
            "loading" => {
                let mut list = crate::game::xr::loading_screen(number(1)?);
                let [lw, lh] = list.size;
                let target = gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("loading"), size: wgpu::Extent3d { width: lw, height: lh, depth_or_array_layers: 1 },
                    mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
                list.optics.clear();
                warp_xr::draw_hud(&gpu, &mut render::hud::HudRenderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb)?, &list, &target)?;
                render::write_png(std::path::Path::new(parts.get(2).ok_or("loading SECONDS PATH")?), lw, lh, &gpu.read_rgba8(&target))?;
                continue;
            }
            // Shoot at target K, N rounds; `wreck K` blows it up.
            "shoot" => { let t = world.plan.targets[number(1)? as usize].clone(); for n in 0..number(2)? as usize { wrecks.hit(&world.plan.targets, t.pos + Vec3::new((n % 3) as f32 - 1.0, 1.0, (n % 5) as f32 - 2.0)); for _ in 0..200 { wrecks.tick(|_, _| 0.0); } } continue; }
            "wreck" => {
                let k = number(1)? as usize;
                world.plan.targets[k].health = 0.0;
                wrecks.blow_up(k, &world.plan.targets[k].clone());
                for _ in 0..1200 { wrecks.tick(|_, _| 0.0); }
                continue;
            }
            // `watch X Y Z`: an aircraft there, they have followed it for a while.
            "watch" => { for _ in 0..600 { wrecks.bodies.watch(&world.plan.targets, |_| None, Vec3::new(number(1)?, number(2)?, number(3)?), false, std::iter::empty()); } continue; }
            // `fell K FORCE SECONDS`: a shell bursts beside man K, and he lies
            // there that long.
            "fell" => {
                let k = number(1)? as usize;
                let t = world.plan.targets[k].clone();
                let floor = t.pos.y;
                world.plan.targets[k].health = 0.0;
                wrecks.bodies.fell(k, &t, t.pos + Vec3::new(-0.9, 0.15, 0.7), number(2)?, |_, _| floor);
                for _ in 0..(number(3)? * rotorwash::TICK_HZ) as usize { wrecks.bodies.tick(&|_, _| floor); }
                continue;
            }
            // `idle SECONDS [near]`: the men live on, the helicopter far off or near.
            "idle" => {
                let eye = world.plan.targets.last().unwrap().pos + if parts.get(2) == Some(&"near") { Vec3::new(120.0, 60.0, -160.0) } else { Vec3::X * 5_000.0 };
                for _ in 0..(number(1)? * rotorwash::TICK_HZ) as usize { wrecks.bodies.watch(&world.plan.targets, |_| None, eye, true, std::iter::empty()); }
                continue;
            }
            "cold" => { wake = Wake::default(); world = World::new(cockpit.clone(), world.plan.clone()); wake.tick(&world); continue; }
            "press" => {
                let seat = if parts[1] == "gunner" { Seat::Gunner } else { Seat::Pilot };
                let mut input = [rotorwash::SeatInput::default(); 2];
                input[seat.index()].press = world.cockpit.find(seat, parts[2]);
                world.tick(input, &Flat);
                wake.tick(&world);
                continue;
            }
            // `run SECONDS`: from here on the pictures show the moment itself.
            "run" => { held = true; for _ in 0..(number(1)? * rotorwash::TICK_HZ) as usize { world.tick(Default::default(), &Flat); wake.tick(&world); } continue; }
            _ => {}
        }
        for _ in 0..if held { 0 } else { 400 } { world.tick(Default::default(), &Flat); wake.tick(&world); }
        let h_xf = rig::aircraft(&world, 1.0);
        let mut watch = Watch { gaze: [Vec3::NEG_Z; 2], ..Default::default() };
        let (cam, up) = match parts[0] {
            "pilot" | "gunner" => {
                let seat = if parts[0] == "pilot" { Seat::Pilot } else { Seat::Gunner };
                watch.seats[seat.index()] = 1;
                watch.holds = holds;
                watch.fists[0] = hands[0].map(|i| crate::hands::round_lever(&world, i));
                watch.hands[1] = hands[1].map(|i| {
                    let at = Vec3::from(world.cockpit.switches[i].at);
                    glam::Affine3A::from_rotation_translation(glam::Quat::from_rotation_y(0.35) * glam::Quat::from_rotation_x(0.45), at + crate::hands::rest(&world, Seat::Pilot, at))
                });
                let look = rig::head(number(1)?.to_radians(), number(2)?.to_radians());
                let look = glam::Quat::from_mat3a(&h_xf.matrix3) * look;
                let pos = h_xf.transform_point3(world.eye(seat));
                // An optional field of view after the path, degrees.
                let fov = number(4).unwrap_or(70.0);
                (Camera { pos, target: pos + look * Vec3::NEG_Z * 100.0, fov_y: fov.to_radians(), near: 0.03 }, look * Vec3::Y)
            }
            // `hands GRIP TRIGGER PATH [controllers]`: a headset player's hands
            // before the pilot's eyes, closed and bent so far, 0 to 1.
            "hands" => {
                watch.seats[0] = 1;
                watch.curl = [[number(1)?, number(2)?]; 2];
                let eye = world.eye(Seat::Pilot);
                for side in 0..2 {
                    let s = side as f32 * 2.0 - 1.0;
                    let at = glam::Affine3A::from_rotation_translation(glam::Quat::from_euler(glam::EulerRot::YXZ, s * 0.35, 0.35, s * -0.5), eye + Vec3::new(s * 0.075, -0.05, -0.40));
                    if parts.get(4).is_some() { watch.controllers[side] = Some(at); } else { watch.hands[side] = Some(at); }
                }
                (Camera { pos: h_xf.transform_point3(eye), target: h_xf.transform_point3(eye + Vec3::new(0.0, -0.18, -1.0)), fov_y: 0.72, near: 0.03 }, h_xf.transform_vector3(Vec3::Y))
            }
            "outside" => {
                let far = number(3).unwrap_or(13.0);
                let target = h_xf.transform_point3(Vec3::new(0.0, 0.5, -1.0));
                (Camera { pos: target + rig::head(number(1)?.to_radians(), -0.12) * Vec3::Z * far, target, fov_y: 0.7, near: 0.1 }, Vec3::Y)
            }
            "target" => {
                let t = &world.plan.targets[number(1)? as usize];
                watch.flir = u8::from(parts.get(3) == Some(&"hot"));
                (Camera { pos: t.pos + Vec3::new(7.0, 3.2, -8.0), target: t.pos + Vec3::Y * 1.3, fov_y: 0.8, near: 0.1 }, Vec3::Y)
            }
            // `man K YAW PATH`: a man on foot from close by, YAW round him.
            "man" => {
                let t = &world.plan.targets[number(1)? as usize];
                watch.flir = u8::from(parts.get(4) == Some(&"hot"));
                let out = Vec3::from(glam::Affine3A::from_rotation_y(-t.heading + number(2)?.to_radians()).transform_vector3(Vec3::new(0.0, 0.16, -1.0)));
                let far = number(5).unwrap_or(3.2);
                (Camera { pos: t.pos + Vec3::Y * if far < 2.0 { 1.5 } else { 0.95 } + out * far, target: t.pos + Vec3::Y * if far < 2.0 { 1.5 } else { 0.95 }, fov_y: 0.62, near: 0.05 }, Vec3::Y)
            }
            // `house K PATH`: one of the village's houses, from its front.
            "house" => {
                let house = world.plan.houses.get(number(1)? as usize).ok_or(format!("{shot}: no such house"))?;
                // The tall ones from further off.
                let (at, far) = (house.at, (house.kind.size().2 / 8.0).max(1.0).powf(0.75));
                (Camera { pos: at + Vec3::new(12.0, 7.0, -21.0) * far, target: at + Vec3::Y * 4.2 * far * 1.15, fov_y: 0.8, near: 0.1 }, Vec3::Y)
            }
            // `camp K PATH`: one of the things standing round them.
            "camp" => {
                let at = world.plan.scenery.get(number(1)? as usize).ok_or(format!("{shot}: no such scenery"))?.1;
                (Camera { pos: at + Vec3::new(10.0, 6.0, -12.0), target: at + Vec3::Y * 1.3, fov_y: 0.8, near: 0.1 }, Vec3::Y)
            }
            other => return Err(format!("--studio: {other}?")),
        };
        watch.tip = tip;
        let path = if matches!(parts[0], "pilot" | "gunner" | "man" | "hands") { parts.get(3) } else { parts.get(2) }.ok_or(format!("{shot}: no path"))?;
        tick += 0.35;
        renderer.update_instances(&gpu, layout.first(), &layout.pose(&world, 1.0, &watch, &wake, &wrecks, tick))?;
        layout.bend(&gpu, &renderer, &world, &wrecks, 1.0)?;
        renderer.set_camera_up_axes(&[up]);
        renderer.set_local_lights(&rig::strobe_lights(&world))?;
        for k in 0..8 {
            let mut list = HudDrawList::new([render::screen::SIZE; 2]);
            let (layer, back) = match k {
                4 => { displays::aux(&mut list, &world, &wake); (layout.aux, [0.004, 0.004, 0.004, 1.0]) }
                5 => { displays::tedac(&mut list, &world); (layout.tedac, [0.0, 0.012, 0.004, 1.0]) }
                6 => { displays::paper(&mut list, &world, &wake); (layout.paper, displays::PAPER) }
                7 => { if let Some((_, i, more)) = tip { displays::tip(&mut list, &world, i, more); } (layout.tip, [0.0, 0.0, 0.0, 1.0]) }
                _ => { displays::draw(&mut list, &world, Seat::from_index(k / 2), k % 2, Some(&relief), None); (layout.screens[k / 2][k % 2], [0.0, 0.012, 0.006, 1.0]) }
            };
            screen.draw(&gpu, &renderer, layer, back, &list)?;
        }
        let mut pixels = Vec::new();
        for _ in 0..6 { pixels = renderer.render(&gpu, &cam, &light, w, h).0; }
        render::write_png(std::path::Path::new(path), w, h, &pixels)?;
        eprintln!("{shot}");
    }
    Ok(())
}

struct Flat;
impl rotorwash::flight::Ground for Flat { fn height(&self, _: f32, _: f32) -> f32 { 0.0 } }
