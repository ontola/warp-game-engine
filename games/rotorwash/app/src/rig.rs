//! Everything of the aircraft and the objective that moves: built into each
//! terrain scene before its renderer exists ([`build`]), then posed every
//! frame from the simulation ([`Rig::pose`]) by rewriting one reserved block
//! of scene instances.
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::cluster::{ClusterMesh, Part, Vertex};
use render::primitives::{self, Primitive};
use render::scene::{GpuInstance, Material, MeshRef, Scene, EMISSIVE, TWO_SIDED};
use rotorwash::cockpit::{Cockpit, Kind, Seat};
use rotorwash::flight::MODEL_SCALE;
use rotorwash::mission::TargetKind;
use rotorwash::World;
use std::path::Path;

pub const ROUNDS: usize = 64;
pub const FLASHES: usize = 24;

/// Which simulation value a piece follows.
#[derive(Clone, Copy, Debug)]
enum Pose {
    /// Fixed in the body frame.
    Body,
    Rotor,
    Tail,
    Turret,
    Barrel,
    /// Moving part of switch `i` (lever, cap, guard).
    Switch(usize),
    Guard(usize),
    Cyclic(Seat),
    Collective(Seat),
    Pedal(Seat, f32),
    Target(usize),
    /// The same vehicle as the thermal sight sees it: hot, in thermal views only.
    HotTarget(usize),
    Round(usize),
    Flash(usize),
    Strobe(Vec3),
    /// Backlit legends: lit while the DC bus is up.
    Legends,
}

#[derive(Clone, Copy, Debug)]
struct Piece {
    mesh: usize,
    /// Mesh while lit or destroyed.
    alt: Option<usize>,
    pose: Pose,
    /// Placement in its parent's frame (scale included).
    local: Affine3A,
    /// Hidden from camera views (bit i: view i), still casts shadows.
    hide: u8,
    shadow: bool,
}

/// What the scene build hands back for posing.
pub struct Layout {
    first: usize,
    pieces: Vec<Piece>,
    meshes: Vec<MeshRef>,
    /// Screen texture layers of the four displays: [seat][side].
    pub screens: [[i32; 2]; 2],
    /// Materials of the displays, for brightness (index, material).
    /// Which pieces are the crew-view and outside-view airframes.
    crew_body: usize,
    outside_body: usize,
}

fn copy(m: &MeshRef) -> MeshRef { MeshRef { first_cluster: m.first_cluster, cluster_count: m.cluster_count, sphere: m.sphere } }

fn material(scene: &mut Scene, tint: [f32; 3], roughness: f32, metal: f32, flags: u32, scale: f32) -> u32 {
    scene.add_material(Material { tint, layer: -1, roughness, flags, scale, metal })
}

/// A unit cube baked to `xf` (for merged static meshes).
fn baked(p: Primitive, xf: Affine3A) -> Primitive {
    let normal = xf.matrix3.inverse().transpose();
    let vertices = p.vertices.iter().map(|v| Vertex {
        pos: xf.transform_point3(Vec3::from(v.pos)).to_array(),
        normal: (normal * Vec3::from(v.normal)).normalize().to_array(), uv: v.uv }).collect();
    Primitive { vertices, indices: p.indices, material: p.material }
}

fn block(material: u32, centre: Vec3, size: Vec3, rot: Quat) -> Primitive {
    baked(primitives::cube(material), Affine3A::from_scale_rotation_translation(size, rot, centre))
}

/// A bar of thickness `t` from `a` to `b`.
fn strut(material: u32, a: Vec3, b: Vec3, t: f32) -> Primitive {
    let d = b - a;
    let rot = Quat::from_rotation_arc(Vec3::Z, d.normalize());
    block(material, (a + b) * 0.5, Vec3::new(t, t, d.length()), rot)
}

fn merged(scene: &mut Scene, parts: &[Primitive]) -> usize {
    let parts: Vec<Part> = parts.iter().map(|p| p.part()).collect();
    scene.add_mesh(&ClusterMesh::build(&parts))
}

fn tilt(deg: f32) -> Quat { Quat::from_rotation_x(-deg.to_radians()) }

struct Mats { paint: u32, dark: u32, panel: u32, metal: u32, black: u32, red: u32, lamp_off: u32, lamp_amber: u32, lamp_green: u32,
    strobe: u32, truck: u32, wreck: u32, hot: u32, warm: u32, tracer: u32, enemy_tracer: u32, flash: u32 }

/// Add the aircraft, its two cockpits and the objective's vehicles to `scene`.
pub fn build(scene: &mut Scene, cockpit: &Cockpit, world: &World, assets: &Path) -> Result<Layout, String> {
    let m = Mats {
        paint: material(scene, [0.055, 0.062, 0.058], 0.75, 0.0, 0, 1.0),
        dark: material(scene, [0.028, 0.03, 0.03], 0.8, 0.0, 0, 1.0),
        panel: material(scene, [0.03, 0.034, 0.034], 0.65, 0.0, 0, 1.0),
        metal: material(scene, [0.55, 0.56, 0.58], 0.32, 1.0, 0, 1.0),
        black: material(scene, [0.012, 0.012, 0.012], 0.5, 0.0, 0, 1.0),
        red: material(scene, [0.5, 0.03, 0.02], 0.45, 0.0, 0, 1.0),
        lamp_off: material(scene, [0.09, 0.07, 0.03], 0.3, 0.0, 0, 1.0),
        lamp_amber: material(scene, [1.0, 0.55, 0.1], 0.4, 0.0, EMISSIVE, 60.0),
        lamp_green: material(scene, [0.3, 1.0, 0.35], 0.4, 0.0, EMISSIVE, 40.0),
        strobe: material(scene, [1.0, 0.15, 0.1], 0.4, 0.0, EMISSIVE, 3000.0),
        truck: material(scene, [0.33, 0.29, 0.2], 0.85, 0.0, 0, 1.0),
        wreck: material(scene, [0.03, 0.025, 0.02], 0.95, 0.0, 0, 1.0),
        hot: material(scene, [1.0, 0.98, 0.95], 0.9, 0.0, EMISSIVE, 900.0),
        warm: material(scene, [0.85, 0.82, 0.8], 0.9, 0.0, EMISSIVE, 300.0),
        tracer: material(scene, [1.0, 0.6, 0.25], 0.5, 0.0, EMISSIVE, 9000.0),
        enemy_tracer: material(scene, [1.0, 0.25, 0.15], 0.5, 0.0, EMISSIVE, 9000.0),
        flash: material(scene, [1.0, 0.55, 0.2], 0.5, 0.0, EMISSIVE, 4000.0),
    };
    let mut pieces = Vec::new();
    let s = Affine3A::from_scale(Vec3::splat(MODEL_SCALE));

    // Airframe: one copy with the canopy cut away for the crew's views, the
    // whole model for anyone else (the outside camera) and for shadows.
    let doc = assets::gltf::read(scene, &assets.join("apache/body.gltf"))?;
    let mut all = Vec::new();
    let mut cut = Vec::new();
    for prim in doc.nodes.iter().flat_map(|n| &n.primitives) {
        let mut kept = Vec::new();
        for t in prim.indices.chunks_exact(3) {
            let c = t.iter().map(|&k| Vec3::from(prim.vertices[k as usize].pos)).sum::<Vec3>() / 3.0 * MODEL_SCALE;
            // Cut every triangle with a corner in a cockpit (the model's
            // fuselage sides there are big flat panes) and its centre too.
            let corner = t.iter().any(|&k| cockpit.canopy.iter().any(|b| b.contains(Vec3::from(prim.vertices[k as usize].pos) * MODEL_SCALE)));
            if !corner && !cockpit.canopy.iter().any(|b| b.contains(c)) { kept.extend_from_slice(t); }
        }
        all.push(Primitive { vertices: prim.vertices.clone(), indices: prim.indices.clone(), material: prim.material });
        cut.push(Primitive { vertices: prim.vertices.clone(), indices: kept, material: prim.material });
    }
    let outside = merged(scene, &all);
    let crew = merged(scene, &cut);
    let crew_body = pieces.len();
    pieces.push(Piece { mesh: crew, alt: None, pose: Pose::Body, local: s, hide: 0, shadow: false });
    let outside_body = pieces.len();
    pieces.push(Piece { mesh: outside, alt: None, pose: Pose::Body, local: s, hide: 0, shadow: true });
    let rotor = assets::gltf::load(scene, &assets.join("apache/rotor.gltf"))?.mesh;
    pieces.push(Piece { mesh: rotor, alt: None, pose: Pose::Rotor, local: s, hide: 0, shadow: true });
    let tail = assets::gltf::load(scene, &assets.join("apache/tail-rotor.gltf"))?.mesh;
    pieces.push(Piece { mesh: tail, alt: None, pose: Pose::Tail, local: s, hide: 0, shadow: true });
    let sphere = scene.add_mesh(&primitives::sphere(m.dark, 10, 16).mesh());
    pieces.push(Piece { mesh: sphere, alt: None, pose: Pose::Turret, local: Affine3A::from_scale(Vec3::new(0.40, 0.36, 0.44)), hide: 0, shadow: true });
    let barrel = scene.add_mesh(&primitives::cylinder(m.black, 0.045, 0.06, 10).mesh());
    pieces.push(Piece { mesh: barrel, alt: None, pose: Pose::Barrel,
        local: Affine3A::from_scale_rotation_translation(Vec3::new(1.0, 1.6, 1.0), Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), Vec3::new(0.0, 0.0, -0.95)), hide: 0, shadow: true });
    // Anti-collision strobes: tail fin top and belly.
    let dot = scene.add_mesh(&primitives::sphere(m.strobe, 6, 8).mesh());
    for at in [Vec3::new(0.0, 0.62 * MODEL_SCALE, 4.6 * MODEL_SCALE), Vec3::new(0.0, -0.82 * MODEL_SCALE, 0.3)] {
        pieces.push(Piece { mesh: dot, alt: None, pose: Pose::Strobe(at), local: Affine3A::from_scale(Vec3::splat(0.09)), hide: 0, shadow: false });
    }

    // The cockpits' moulded parts (art.rs) and their backlit legends.
    let paints = crate::art::Paints {
        interior: material(scene, [0.075, 0.080, 0.080], 0.8, 0.0, 0, 1.0),
        panel: material(scene, [0.040, 0.043, 0.045], 0.6, 0.0, 0, 1.0),
        trim: material(scene, [0.095, 0.10, 0.098], 0.5, 0.1, 0, 1.0),
        seat: material(scene, [0.085, 0.09, 0.07], 0.7, 0.0, 0, 1.0),
        cushion: material(scene, [0.03, 0.03, 0.028], 0.95, 0.0, 0, 1.0),
        paint: m.paint,
        black: m.black,
        metal: m.metal,
        legend: material(scene, [0.85, 0.95, 0.8], 0.5, 0.0, EMISSIVE, 6.0),
        glass: m.dark,
    };
    let art = crate::art::cockpit(&paints, cockpit);
    let tub = merged(scene, &art.tub);
    pieces.push(Piece { mesh: tub, alt: None, pose: Pose::Body, local: Affine3A::IDENTITY, hide: 0, shadow: true });
    if !art.legends.is_empty() {
        let legends = merged(scene, &art.legends);
        pieces.push(Piece { mesh: legends, alt: None, pose: Pose::Legends, local: Affine3A::IDENTITY, hide: 0, shadow: false });
    }

    // Moving parts of each switch.
    let cube = |scene: &mut Scene, mat: u32| scene.add_mesh(&primitives::cube(mat).mesh());
    let lever_mesh = scene.add_mesh(&primitives::cylinder(m.metal, 0.004, 0.006, 8).mesh());
    let knob = cube(scene, m.black);
    let cap_off = cube(scene, m.lamp_off);
    let cap_amber = cube(scene, m.lamp_amber);
    let cap_green = cube(scene, m.lamp_green);
    let key = cube(scene, m.panel);
    let guard = cube(scene, m.red);
    for (i, sw) in cockpit.switches.iter().enumerate() {
        match sw.kind {
            Kind::Toggle | Kind::Guarded => {
                pieces.push(Piece { mesh: lever_mesh, alt: None, pose: Pose::Switch(i), local: Affine3A::from_scale_rotation_translation(Vec3::new(1.0, 0.03, 1.0), Quat::IDENTITY, Vec3::new(0.0, 0.015, 0.0)), hide: 0, shadow: false });
                if sw.kind == Kind::Guarded {
                    pieces.push(Piece { mesh: guard, alt: None, pose: Pose::Guard(i), local: Affine3A::from_scale_rotation_translation(Vec3::new(0.034, 0.03, 0.05), Quat::IDENTITY, Vec3::new(0.0, 0.015, -0.025)), hide: 0, shadow: false });
                }
            }
            Kind::Button => {
                let lit = if sw.id == "master_caution" { cap_amber } else { cap_green };
                pieces.push(Piece { mesh: cap_off, alt: Some(lit), pose: Pose::Switch(i), local: Affine3A::from_scale(Vec3::new(0.03, 0.012, 0.03)), hide: 0, shadow: false });
            }
            Kind::Lever => {
                pieces.push(Piece { mesh: knob, alt: None, pose: Pose::Switch(i), local: Affine3A::from_scale_rotation_translation(Vec3::new(0.022, 0.05, 0.03), Quat::IDENTITY, Vec3::new(0.0, 0.02, 0.0)), hide: 0, shadow: false });
            }
            Kind::Key => {
                pieces.push(Piece { mesh: key, alt: None, pose: Pose::Switch(i), local: Affine3A::from_scale(Vec3::new(0.026, 0.02, 0.01)), hide: 0, shadow: false });
            }
            Kind::Grip => {}
        }
    }
    // Cyclic, collective and pedals for each seat.
    let stick = scene.add_mesh(&primitives::cylinder(m.black, 0.016, 0.022, 10).mesh());
    let grip = scene.add_mesh(&primitives::capsule(m.dark, 1.0, 6, 10).mesh());
    let pedal = cube(scene, m.metal);
    for seat in [Seat::Pilot, Seat::Gunner] {
        let len = cyclic_length(cockpit, seat);
        pieces.push(Piece { mesh: stick, alt: None, pose: Pose::Cyclic(seat), local: Affine3A::from_scale_rotation_translation(Vec3::new(1.0, len - 0.03, 1.0), Quat::IDENTITY, Vec3::new(0.0, (len - 0.03) * 0.5, 0.0)), hide: 0, shadow: true });
        pieces.push(Piece { mesh: grip, alt: None, pose: Pose::Cyclic(seat), local: Affine3A::from_scale_rotation_translation(Vec3::new(0.026, 0.045, 0.03), Quat::from_rotation_x(-0.25), Vec3::new(0.0, len, 0.0)), hide: 0, shadow: true });
        pieces.push(Piece { mesh: knob, alt: None, pose: Pose::Cyclic(seat), local: Affine3A::from_scale_rotation_translation(Vec3::new(0.03, 0.012, 0.03), Quat::IDENTITY, Vec3::new(0.0, len + 0.045, -0.01)), hide: 0, shadow: false });
        pieces.push(Piece { mesh: stick, alt: None, pose: Pose::Collective(seat), local: Affine3A::from_scale_rotation_translation(Vec3::new(1.0, 0.5, 1.0), Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), Vec3::new(0.0, 0.0, -0.25)), hide: 0, shadow: true });
        for side in [-1.0f32, 1.0] {
            pieces.push(Piece { mesh: pedal, alt: None, pose: Pose::Pedal(seat, side), local: Affine3A::from_scale(Vec3::new(0.1, 0.16, 0.02)), hide: 0, shadow: false });
        }
    }

    // Displays: a glowing screen layer each.
    let quad_layers = |scene: &mut Scene, name: &str| {
        let layer = scene.add_screen_texture(name);
        let mat = Material { tint: [1.0; 3], layer, roughness: 0.25, flags: EMISSIVE | TWO_SIDED, scale: 40.0, metal: 0.0 };
        (layer, scene.add_material(mat))
    };
    let mut screens = [[0; 2]; 2];
    for d in &cockpit.displays {
        let (layer, index) = quad_layers(scene, &format!("mfd-{:?}-{}", d.seat, d.side));
        let quad = scene.add_mesh(&primitives::quad(index).mesh());
        screens[d.seat.index()][d.side] = layer;
        let local = Affine3A::from_scale_rotation_translation(Vec3::new(d.size, d.size, 1.0), tilt(d.tilt), Vec3::from(d.at) + Vec3::new(0.0, 0.0, 0.002));
        pieces.push(Piece { mesh: quad, alt: None, pose: Pose::Body, local, hide: 0, shadow: false });
    }

    // The objective's vehicles.
    let wheel = primitives::cylinder(m.black, 0.45, 0.45, 12);
    let truck = |mat: u32, scene: &mut Scene| {
        let mut parts = vec![
            block(mat, Vec3::new(0.0, 1.25, -1.6), Vec3::new(2.2, 1.5, 1.7), Quat::IDENTITY),
            block(mat, Vec3::new(0.0, 0.95, 0.9), Vec3::new(2.3, 0.9, 3.6), Quat::IDENTITY),
            block(mat, Vec3::new(0.0, 0.55, 0.0), Vec3::new(1.6, 0.25, 6.0), Quat::IDENTITY),
        ];
        for (x, z) in [(-1.0, -1.7), (1.0, -1.7), (-1.0, 1.4), (1.0, 1.4)] {
            parts.push(baked(wheel.clone(), Affine3A::from_scale_rotation_translation(Vec3::new(1.0, 0.35, 1.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(x, 0.45, z))));
        }
        merged(scene, &parts)
    };
    let gun = |mat: u32, scene: &mut Scene| {
        let mut parts = vec![block(mat, Vec3::new(0.0, 0.35, 0.0), Vec3::new(2.6, 0.7, 2.6), Quat::IDENTITY),
            block(mat, Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.1, 0.7, 1.1), Quat::IDENTITY)];
        for x in [-0.25, 0.25] { parts.push(strut(mat, Vec3::new(x, 1.2, 0.0), Vec3::new(x, 2.4, -1.9), 0.09)); }
        merged(scene, &parts)
    };
    let (truck_ok, truck_dead) = (truck(m.truck, scene), truck(m.wreck, scene));
    let (gun_ok, gun_dead) = (gun(m.truck, scene), gun(m.wreck, scene));
    let (truck_hot, truck_burning) = (truck(m.hot, scene), truck(m.warm, scene));
    let (gun_hot, gun_burning) = (gun(m.hot, scene), gun(m.warm, scene));
    for (k, t) in world.plan.targets.iter().enumerate() {
        let (ok, dead, hot, burning) = match t.kind { TargetKind::Truck => (truck_ok, truck_dead, truck_hot, truck_burning), TargetKind::Aa => (gun_ok, gun_dead, gun_hot, gun_burning) };
        pieces.push(Piece { mesh: ok, alt: Some(dead), pose: Pose::Target(k), local: Affine3A::IDENTITY, hide: 0, shadow: true });
        pieces.push(Piece { mesh: hot, alt: Some(burning), pose: Pose::HotTarget(k), local: Affine3A::IDENTITY, hide: 0, shadow: false });
    }
    // Tracers and impact flashes.
    let tracer = scene.add_mesh(&primitives::cube(m.tracer).mesh());
    let enemy = scene.add_mesh(&primitives::cube(m.enemy_tracer).mesh());
    for k in 0..ROUNDS { pieces.push(Piece { mesh: tracer, alt: Some(enemy), pose: Pose::Round(k), local: Affine3A::IDENTITY, hide: 0, shadow: false }); }
    let flash = scene.add_mesh(&primitives::sphere(m.flash, 8, 12).mesh());
    for k in 0..FLASHES { pieces.push(Piece { mesh: flash, alt: None, pose: Pose::Flash(k), local: Affine3A::IDENTITY, hide: 0, shadow: false }); }

    let first = render::slots::Slots::reserve(scene, pieces.len()).first;
    let meshes = scene.meshes.iter().map(copy).collect();
    Ok(Layout { first, pieces, meshes, screens, crew_body, outside_body })
}

/// Where a seat's cyclic stands on the floor (or the console, for a side-stick).
fn cyclic_base(cockpit: &Cockpit, seat: Seat) -> Vec3 {
    let grip = cockpit.find(seat, "cyclic").map_or(cockpit.eye(seat) + Vec3::new(0.0, -0.48, -0.37), |i| Vec3::from(cockpit.switches[i].at));
    grip - Vec3::Y * cyclic_length(cockpit, seat)
}

/// A centre stick reaches up from the floor; one off to the side is a
/// short side-stick on the console.
fn cyclic_length(cockpit: &Cockpit, seat: Seat) -> f32 {
    let grip = cockpit.find(seat, "cyclic").map_or(Vec3::ZERO, |i| Vec3::from(cockpit.switches[i].at));
    if (grip.x - cockpit.eye(seat).x).abs() > 0.15 { 0.12 } else { 0.40 }
}

/// A flash: where, how old (seconds), how big.
#[derive(Clone, Copy, Debug)]
pub struct Flash { pub pos: Vec3, pub age: f32, pub size: f32 }

/// The world transform of the aircraft drawn between its last two ticks.
pub fn aircraft(world: &World, alpha: f32) -> Affine3A {
    let (a, b) = (&world.prev, &world.body);
    Affine3A::from_rotation_translation(a.rot.slerp(b.rot, alpha), a.pos.lerp(b.pos, alpha))
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let d = (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    a + d * t
}

impl Layout {
    /// Instances for this frame. `views` says which camera views sit in the
    /// cockpit (bit i: view i is a crew member's helmet).
    /// `flir_views` see the thermal picture: vehicles are drawn hot there.
    /// `sight_views` look out of the nose sight, which the gun would block.
    pub fn pose(&self, world: &World, alpha: f32, crew_views: u8, flir_views: u8, sight_views: u8, flashes: &[Flash], time: f32) -> Vec<GpuInstance> {
        let h = aircraft(world, alpha);
        let rotor = lerp_angle(world.prev_rotor[0], world.rotor_azimuth, alpha);
        let tail = lerp_angle(world.prev_rotor[1], world.tail_azimuth, alpha);
        let turret = world.prev_turret.lerp(world.turret, alpha);
        let c = &world.controls;
        let empty = GpuInstance { rows: [[0.0; 4]; 3], sphere: [0.0; 4], first_cluster: 0, cluster_count: 0, scale: 0.0, flags: 0 };
        let mut out = Vec::with_capacity(self.pieces.len());
        for (k, p) in self.pieces.iter().enumerate() {
            let mut mesh = p.mesh;
            let mut hide = p.hide;
            if k == self.crew_body { hide = !crew_views; }
            // The nose sight looks out past the airframe, not through it.
            if k == self.outside_body { hide = crew_views | sight_views; }
            if matches!(p.pose, Pose::Turret | Pose::Barrel) { hide |= sight_views; }
            let xf = match p.pose {
                Pose::Body => Some(h * p.local),
                Pose::Legends => world.systems.dc().then(|| h * p.local),
                Pose::Rotor => Some(h * Affine3A::from_rotation_translation(Quat::from_rotation_y(-rotor), world.frame.hub) * p.local),
                Pose::Tail => Some(h * Affine3A::from_rotation_translation(Quat::from_rotation_x(tail), Vec3::new(-0.22, 1.21, 4.25) * MODEL_SCALE) * p.local),
                Pose::Turret => Some(h * Affine3A::from_rotation_translation(Quat::from_rotation_y(-turret.x), rotorwash::TURRET) * p.local),
                Pose::Barrel => Some(h * Affine3A::from_rotation_translation(Quat::from_rotation_y(-turret.x) * Quat::from_rotation_x(turret.y), rotorwash::TURRET) * p.local),
                Pose::Strobe(at) => {
                    let on = world.systems.anti_collision && world.systems.dc() && (world.tick % 120) < 8;
                    on.then(|| h * Affine3A::from_translation(at) * p.local)
                }
                Pose::Switch(i) => {
                    let sw = &world.cockpit.switches[i];
                    let look = world.look(i);
                    if look.lit { if let Some(alt) = p.alt { mesh = alt; } }
                    let face = Vec3::from(sw.face).normalize();
                    let base = Quat::from_rotation_arc(Vec3::Y, face);
                    let at = Vec3::from(sw.at);
                    let local = match sw.kind {
                        Kind::Toggle | Kind::Guarded => {
                            // Lever thrown forward (on) or back (off).
                            let a = if look.position > 0.5 { -0.45 } else { 0.45 };
                            Affine3A::from_rotation_translation(base * Quat::from_rotation_x(a), at)
                        }
                        Kind::Button | Kind::Key => {
                            let depth = if look.pressed < 0.15 { 0.004 } else { 0.0 };
                            Affine3A::from_translation(at - face * depth) * Affine3A::from_quat(base)
                        }
                        Kind::Lever => Affine3A::from_rotation_translation(base, at + Vec3::new(0.0, 0.0, 0.06 - look.position * 0.06)),
                        Kind::Grip => Affine3A::IDENTITY,
                    };
                    Some(h * local * p.local)
                }
                Pose::Guard(i) => {
                    let sw = &world.cockpit.switches[i];
                    let face = Vec3::from(sw.face).normalize();
                    let open = if world.look(i).guard_open { 1.9 } else { 0.0 };
                    let hinge = Vec3::from(sw.at) + Vec3::new(0.0, 0.0, 0.025);
                    Some(h * Affine3A::from_rotation_translation(Quat::from_rotation_arc(Vec3::Y, face) * Quat::from_rotation_x(open), hinge) * p.local)
                }
                Pose::Cyclic(seat) => {
                    let base = cyclic_base(&world.cockpit, seat);
                    let lean = Quat::from_rotation_x(-c.cyclic.y * 0.22) * Quat::from_rotation_z(-c.cyclic.x * 0.22);
                    Some(h * Affine3A::from_rotation_translation(lean, base) * p.local)
                }
                Pose::Collective(seat) => {
                    let pivot = world.cockpit.eye(seat) + Vec3::new(-0.215, -0.70, 0.10);
                    let raise = Quat::from_rotation_x(c.collective * 0.35);
                    Some(h * Affine3A::from_rotation_translation(raise, pivot) * p.local)
                }
                Pose::Pedal(seat, side) => {
                    let push = c.pedals * side * 0.04;
                    let at = world.cockpit.eye(seat) + Vec3::new(side * 0.16, -0.95, -0.85 + push);
                    Some(h * Affine3A::from_translation(at) * p.local)
                }
                Pose::Target(k) | Pose::HotTarget(k) => {
                    let t = &world.plan.targets[k];
                    hide |= if matches!(p.pose, Pose::HotTarget(_)) { !flir_views } else { flir_views };
                    if !t.alive() { if let Some(alt) = p.alt { mesh = alt; } }
                    Some(Affine3A::from_rotation_translation(Quat::from_rotation_y(-t.heading), t.pos) * p.local)
                }
                Pose::Round(k) => world.rounds.get(k).map(|r| {
                    if r.enemy { if let Some(alt) = p.alt { mesh = alt; } }
                    let dir = r.vel.normalize_or_zero();
                    let len = (r.vel.length() / 60.0).min(14.0);
                    Affine3A::from_scale_rotation_translation(Vec3::new(0.12, 0.12, len), Quat::from_rotation_arc(Vec3::Z, dir), r.pos - dir * len * 0.5)
                }),
                Pose::Flash(k) => flashes.get(k).map(|f| {
                    let t = (f.age / 0.35).clamp(0.0, 1.0);
                    let size = f.size * (0.4 + 1.2 * t) * (1.0 - t * t);
                    Affine3A::from_scale_rotation_translation(Vec3::splat(size.max(0.001)), Quat::from_rotation_y(time * 3.0 + k as f32), f.pos)
                }),
            };
            let Some(xf) = xf else { out.push(empty); continue; };
            let mut flags = if p.shadow { 0 } else { render::scene::NO_SHADOW };
            flags |= u32::from(hide) << render::scene::HIDE_IN_VIEW_SHIFT;
            out.push(Scene::instance(&self.meshes[mesh], xf, flags));
        }
        out
    }

    pub fn first(&self) -> usize { self.first }
}

/// Body-frame direction a helmet looks with `yaw` (left positive) and `pitch`.
pub fn head(yaw: f32, pitch: f32) -> Quat { Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch) }

pub fn head_dir(yaw: f32, pitch: f32) -> Vec3 { head(yaw, pitch) * Vec3::NEG_Z }

#[allow(dead_code)]
pub fn flat(v: Vec3) -> Vec2 { Vec2::new(v.x, v.z) }
