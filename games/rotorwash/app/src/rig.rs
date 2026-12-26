//! Everything of the aircraft and the objective that moves: built into each
//! terrain scene before its renderer exists ([`build`]), then posed every
//! frame from the simulation ([`Rig::pose`]) by rewriting one reserved block
//! of scene instances.
use glam::{Affine3A, Quat, Vec2, Vec3};
use crate::art::{self, Paints};
use crate::{camp, city, village, kit, models, ruins};
use render::headlights::LocalLight;
use render::cluster::{ClusterMesh, Part};
use render::primitives::{self, Primitive};
use render::scene::{GpuInstance, Material, MeshRef, Scene, BLEND, EMISSIVE, LIVE_SCREEN, TWO_SIDED};
use crate::wake::Wake;
use crate::wrecks::Wrecks;
use render::debris::{Debris, Occupancy};
use rotorwash::cockpit::{Cockpit, Kind, Seat};
use rotorwash::flight::MODEL_SCALE;
use rotorwash::mission::TargetKind;
use rotorwash::village::HouseKind;
use rotorwash::World;
use std::path::Path;

pub const ROUNDS: usize = 64;
/// How wide a switch's card is, metres, seen from 0.55 m: 12 degrees, the
/// least that reads well on a Quest 2.
const TIP_WIDE: f32 = 0.115;
/// The anti-collision strobes: tail fin top and belly, body frame.
const STROBES: [Vec3; 2] = [Vec3::new(0.0, 0.62 * MODEL_SCALE, 4.6 * MODEL_SCALE), Vec3::new(0.0, -0.82 * MODEL_SCALE, 0.3)];
/// Ticks between two flashes, how long the lamp burns, and how long its
/// glow lingers on what it lights.
const STROBE: [u64; 3] = [120, 8, 26];
/// How bright they are a metre away: enough to see in full sun.
const STROBE_LUX: f32 = 30_000.0;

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
    Target(usize, usize),
    /// Where it was built, in world space.
    World,
    /// The same vehicle as the thermal sight sees it: hot, in thermal views only.
    HotTarget(usize, usize),
    /// Skin `n` of the living enemy, on foot or on the bed of a truck; piece `i`
    /// of target `k` once he is down; his blood. Each as an eye and as a
    /// thermal sight (`hot`) sees it.
    Man { n: usize, hot: bool },
    Limb { k: usize, i: usize, hot: bool },
    Blood { k: usize, hot: bool },
    /// A sign or banner of the march.
    Sign { n: Option<usize>, k: usize },
    /// What one of our team wears, and the light on their helmet.
    Mate(usize),
    /// The burnt ground round it once it is gone.
    Scorch(usize),
    /// A crater, if there are that many.
    Crater { n: usize, hot: bool },
    /// A splash of blood where a crowd was hit.
    Mess { n: usize, hot: bool },
    /// A hole in a building, and the rubble under one.
    Breach { n: usize, hot: bool },
    /// Building `k`, for as long as it is whole.
    House(usize),
    /// The `n`th piece of those that are not.
    Cell(usize),
    Heap(usize),
    /// A car of the town's traffic, if there are that many.
    Traffic { k: usize, hot: bool },
    Round(usize),
    /// A Hellfire in flight, and the flame behind it.
    Missile(usize),
    /// A rocket of the pods in flight, and its flame.
    Hydra { k: usize, flame: bool },
    Flame(usize),
    Strobe(Vec3),
    /// The blades blurred into a disc, main and tail, once they turn fast.
    RotorBlur,
    TailBlur,
    /// A crew member's body and their turning head, for everyone else.
    Crew(Seat),
    Head(Seat),
    /// The gunner's sight display: the live picture or its page.
    Tedac { live: bool },
    /// The live picture on the pilot's display `side`, on its camera page.
    Feed(usize),
    /// The headset player's left (0) or right (1) hand with its finger out,
    /// or closed.
    /// Of side 0 or 1: all but its forefinger, and that (1).
    Hand(usize, usize),
    /// The controller itself, looked at up close.
    Controller(usize),
    /// The card with a switch's name, and with how it works below it.
    Tip { more: bool },
    /// A seat's paper checklist, on its board or in a hand.
    Paper(Seat),
    /// Their left (0) or right (1) hand round the power lever or the stick.
    Holding(Seat, usize, usize),
    /// Rings round the switch pointed at and the next one on the checklist.
    Hover,
    Next,
    /// Where a hand points on a display.
    Dot,
}

impl Pose {
    /// Part of the aircraft or of who is in it.
    fn aboard(self) -> bool {
        matches!(self, Pose::Body | Pose::Rotor | Pose::Tail | Pose::Turret | Pose::Barrel | Pose::Switch(_) | Pose::Guard(_) | Pose::Cyclic(_) | Pose::Collective(_) | Pose::Pedal(..)
            | Pose::Strobe(_) | Pose::RotorBlur | Pose::TailBlur | Pose::Crew(_) | Pose::Head(_) | Pose::Tedac { .. } | Pose::Feed(_) | Pose::Hand(..) | Pose::Controller(_)
            | Pose::Tip { .. } | Pose::Paper(_) | Pose::Hover | Pose::Next | Pose::Dot | Pose::Holding(..))
    }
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
    /// What never moves is placed once.
    placed: Option<GpuInstance>,
}

/// The skins of the living enemy, in the order of the scene's skinned actors.
struct Soldiers {
    /// The targets who may wear each of them, never two at once.
    of: Vec<Vec<usize>>,
    /// Which man each of them is.
    men: Vec<usize>,
}

impl Soldiers {
    /// Who wears skin `n` now.
    fn wears(&self, n: usize, world: &World, wrecks: &Wrecks) -> Option<usize> { self.of[n].iter().copied().find(|&k| world.plan.targets[k].standing() && !wrecks.bodies.down(k)) }
}

/// What the scene build hands back for posing.
pub struct Layout {
    first: usize,
    pieces: Vec<Piece>,
    /// Every mesh of the scene, and nothing else of it.
    pub meshes: Scene,
    /// Shards of blown up vehicles, and the meshes to pick from.
    pub debris: Debris,
    pub shards: Vec<usize>,
    /// Screen texture layers of the four displays: [seat][side].
    pub screens: [[i32; 2]; 2],
    /// The up-front display and standby gauges, and the sight's page.
    pub aux: i32,
    pub tedac: i32,
    /// The paper checklist.
    pub paper: i32,
    /// The card beside a switch.
    pub tip: i32,
    /// Which pieces are the crew-view and outside-view airframes.
    /// The men's meshes for each step they cool by.
    men: Vec<crate::soldiers::Meshes>,
    soldiers: Soldiers,
    blood: Vec<crate::soldiers::Stain>,
    /// The pieces of each kind of building in each paint, and what always stays.
    cells: std::collections::HashMap<(HouseKind, u8), (Vec<usize>, usize)>,
    /// Holes in buildings by shape.
    breaches: Vec<usize>,
    /// The same and the craters in a thermal view, by shape and how far cooled.
    hot_breaches: Vec<Vec<usize>>,
    hot_craters: Vec<Vec<usize>>,
    /// By ground and shape.
    craters: [[usize; crate::craters::SHAPES]; crate::craters::GROUNDS],
    /// Each hand without its forefinger, and that, by how far closed ([`crate::fingers::step`]).
    fingers: [[Vec<usize>; 2]; 2],
    /// The town's cars by paint, burnt out, and as the thermal sight sees them.
    traffic: Option<([usize; rotorwash::traffic::PAINTS], usize, usize)>,
    /// What stands about in the town, by mesh.
    things: std::collections::HashMap<city::Thing, usize>,
    /// The town's people.
    pub people: Option<render::crowd::Crowd>,
    crew_body: usize,
    outside_body: usize,
    /// The cockpits' own parts: only for views from a seat.
    inside: std::ops::Range<usize>,
}

impl Layout {
    /// The meshes a plain block may stand for far off: buildings that stand
    /// whole, and the town's cars. Each once, with how many wear it.
    #[allow(dead_code)]
    pub fn blocky(&self) -> std::collections::BTreeMap<usize, usize> {
        let mut worn = std::collections::BTreeMap::new();
        let parked: Vec<usize> = self.things.iter().filter(|t| matches!(t.0, city::Thing::Car(_))).map(|t| *t.1).collect();
        for p in self.pieces.iter().filter(|p| matches!(p.pose, Pose::House(_)) || parked.contains(&p.mesh)) { *worn.entry(p.mesh).or_default() += 1; }
        for &mesh in self.traffic.iter().flat_map(|t| &t.0) { *worn.entry(mesh).or_default() += 20; }
        worn
    }

    /// The street lamps' mesh: a pole nobody can see from far off.
    #[allow(dead_code)]
    pub fn lamps(&self) -> Option<usize> { self.things.get(&city::Thing::Lamp).copied() }

    /// Take the scene's meshes over again, after a build that changed them
    /// (the Quest app gives buildings another level).
    #[allow(dead_code)]
    pub fn remesh(&mut self, scene: &Scene) {
        self.meshes.meshes = scene.meshes.iter().map(copy).collect();
        for p in &mut self.pieces {
            if let Some(at) = &mut p.placed { (at.first_cluster, at.cluster_count) = (scene.meshes[p.mesh].first_cluster, scene.meshes[p.mesh].cluster_count); }
        }
    }
}

fn copy(m: &MeshRef) -> MeshRef { MeshRef { first_cluster: m.first_cluster, cluster_count: m.cluster_count, sphere: m.sphere } }

fn material(scene: &mut Scene, tint: [f32; 3], roughness: f32, metal: f32, flags: u32, scale: f32) -> u32 {
    scene.add_material(Material { tint, layer: -1, roughness, flags, scale, metal })
}

fn merged(scene: &mut Scene, parts: &[Primitive]) -> usize {
    if std::env::var_os("RW_COUNT").is_some() { eprintln!("mesh: {} parts, {} triangles, {} vertices", parts.len(), parts.iter().map(|p| p.indices.len() / 3).sum::<usize>(), parts.iter().map(|p| p.vertices.len()).sum::<usize>()); }
    let parts: Vec<Part> = parts.iter().map(|p| p.part()).collect();
    scene.add_mesh(&ClusterMesh::build(&parts))
}

fn piece(mesh: usize, pose: Pose) -> Piece { Piece { mesh, alt: None, pose, local: Affine3A::IDENTITY, hide: 0, shadow: false, placed: None } }

/// Rotor speed (of 100 %) above which the eye sees a disc, not blades.
const BLUR: f32 = 0.45;

/// Add the aircraft, its two cockpits and the objective's vehicles to `scene`.
pub fn build(scene: &mut Scene, cockpit: &Cockpit, world: &World, town: Option<(rotorwash::city::Site, usize)>, assets: &Path) -> Result<Layout, String> {
    let paints = Paints::new(scene);
    let m = &paints;
    let glow = |scene: &mut Scene, tint: [f32; 3], nits: f32| material(scene, tint, 0.5, 0.0, EMISSIVE, nits);
    let strobe = glow(scene, [1.0, 0.15, 0.1], 60_000.0);
    let tracer = glow(scene, [1.0, 0.6, 0.25], 60_000.0);
    let enemy_tracer = glow(scene, [1.0, 0.25, 0.15], 60_000.0);
    let flame = glow(scene, [1.0, 0.62, 0.28], 90_000.0);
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
    pieces.push(Piece { mesh: crew, alt: None, pose: Pose::Body, local: s, hide: 0, shadow: false, placed: None });
    let outside_body = pieces.len();
    pieces.push(Piece { mesh: outside, alt: None, pose: Pose::Body, local: s, hide: 0, shadow: true, placed: None });
    let rotor = assets::gltf::load(scene, &assets.join("apache/rotor.gltf"))?.mesh;
    pieces.push(Piece { mesh: rotor, alt: None, pose: Pose::Rotor, local: s, hide: 0, shadow: true, placed: None });
    let tail = assets::gltf::load(scene, &assets.join("apache/tail-rotor.gltf"))?.mesh;
    pieces.push(Piece { mesh: tail, alt: None, pose: Pose::Tail, local: s, hide: 0, shadow: true, placed: None });
    let sphere = scene.add_mesh(&primitives::sphere(m.panel, 14, 22).mesh());
    pieces.push(Piece { mesh: sphere, alt: None, pose: Pose::Turret, local: Affine3A::from_scale(Vec3::new(0.40, 0.36, 0.44)), hide: 0, shadow: true, placed: None });
    // The chain gun's barrel: receiver, tube and a slotted muzzle.
    let barrel = scene.add_mesh(&kit::lathe(m.metal, &[(0.0, 0.0), (0.09, 0.0), (0.09, 0.55), (0.055, 0.62), (0.040, 0.70), (0.036, 1.60), (0.062, 1.62), (0.062, 1.80), (0.030, 1.80), (0.026, 1.60)], 18,
        kit::turned(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), Vec3::Z * -0.10)).mesh());
    pieces.push(Piece { shadow: true, ..piece(barrel, Pose::Barrel) });
    let dot = scene.add_mesh(&primitives::sphere(strobe, 6, 8).mesh());
    for at in STROBES {
        pieces.push(Piece { mesh: dot, alt: None, pose: Pose::Strobe(at), local: Affine3A::from_scale(Vec3::splat(0.09)), hide: 0, shadow: false, placed: None });
    }

    // The turning rotors as thin veils, darker where the blades are thick.
    let veil = material(scene, [0.03, 0.032, 0.03], 0.9, 0.0, BLEND | TWO_SIDED, 1.0);
    scene.set_material_blend(veil, 0.09, true);
    let radius = world.frame.rotor_radius;
    let disc = scene.add_mesh(&ring_disc(veil, radius * 0.10, radius).mesh());
    pieces.push(piece(disc, Pose::RotorBlur));
    let disc = scene.add_mesh(&ring_disc(veil, 0.12, 1.30).mesh());
    pieces.push(piece(disc, Pose::TailBlur));

    let inside = pieces.len();
    // Displays: a glowing texture layer each, and one for the small gauges.
    let screen = |scene: &mut Scene, name: &str| {
        let layer = scene.add_screen_texture(name);
        let mat = Material { tint: [1.0; 3], layer, roughness: 0.22, flags: EMISSIVE, scale: SCREEN_NITS, metal: 0.0 };
        (layer, scene.add_material(mat))
    };
    let mut screens = [[0; 2]; 2];
    for d in &cockpit.displays {
        let (layer, index) = screen(scene, &format!("mfd-{:?}-{}", d.seat, d.side));
        screens[d.seat.index()][d.side] = layer;
        let t = d.tilt.to_radians();
        let f = kit::face(Vec3::from(d.at), Vec3::new(0.0, t.sin(), t.cos()));
        let quad = scene.add_mesh(&kit::plate(index, f, d.size, d.size, [0.0, 0.0, 1.0, 1.0]).mesh());
        pieces.push(piece(quad, Pose::Body));
    }
    let (aux, aux_material) = screen(scene, "cockpit-aux");
    let (tedac, tedac_material) = screen(scene, "tedac");
    let live = scene.add_live_screen_texture("tedac-live", 2, art::TEDAC_GLASS[0] / art::TEDAC_GLASS[1])?;
    let live = scene.add_material(Material { tint: [1.0; 3], layer: live, roughness: 0.22, flags: EMISSIVE | LIVE_SCREEN, scale: SCREEN_NITS, metal: 0.0 });
    if let Some(p) = cockpit.panels.iter().find(|p| p.style == "tedac") {
        let f = art::panel_front(p) * kit::at(Vec3::new(0.0, 0.0008, -0.018));
        let [w, h] = art::TEDAC_GLASS;
        for (index, uv, on) in [(tedac_material, art::TEDAC_UV, false), (live, [0.0, 0.0, 1.0, 1.0], true)] {
            let quad = scene.add_mesh(&kit::plate(index, f, w, h, uv).mesh());
            pieces.push(piece(quad, Pose::Tedac { live: on }));
        }
    }
    // The same picture on the pilot's displays, between the page's top and
    // bottom lines, with a cross where the gunner aims.
    let cross = glow(scene, [0.30, 1.0, 0.42], SCREEN_NITS);
    for d in cockpit.displays.iter().filter(|d| d.seat == Seat::Pilot) {
        let t = d.tilt.to_radians();
        let f = kit::face(Vec3::from(d.at), Vec3::new(0.0, t.sin(), t.cos()));
        let h = d.size * art::TEDAC_GLASS[1] / art::TEDAC_GLASS[0];
        let mut parts = vec![kit::plate(live, f * kit::at(Vec3::Y * 0.0008), d.size, h, [0.0, 0.0, 1.0, 1.0])];
        for (x, z) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let size = Vec2::new(x.abs(), z.abs()) * d.size * 0.07 + Vec2::splat(d.size * 0.006);
            parts.push(kit::plate(cross, f * kit::at(Vec3::new(x, 0.0, z) * d.size * 0.065 + Vec3::Y * 0.0016), size.x, size.y, [0.0, 0.0, 1.0, 1.0]));
        }
        let mesh = merged(scene, &parts);
        pieces.push(piece(mesh, Pose::Feed(d.side)));
    }

    // The start-up checklist: paper, lit like everything else, whose pen
    // strokes are drawn into its layer.
    let paper = scene.add_screen_texture("checklist");
    let sheet = scene.add_material(Material { tint: [0.80, 0.78, 0.70], layer: paper, roughness: 0.92, flags: TWO_SIDED, scale: 1.0, metal: 0.0 });
    for p in cockpit.panels.iter().filter(|p| p.style == "notes") {
        let (at, w, h, uv) = art::sheet(p);
        let quad = scene.add_mesh(&kit::plate(sheet, at, w, h, uv).mesh());
        pieces.push(piece(quad, Pose::Paper(p.seat)));
    }

    // The cockpits' fixed parts, then what moves on them.
    let made = art::cockpit(scene, m, &art::Glass { aux: aux_material }, cockpit);
    let tub = merged(scene, &made.tub);
    pieces.push(Piece { shadow: true, ..piece(tub, Pose::Body) });
    let guard = merged(scene, &art::guard(m));
    for (i, (cap, lit)) in made.caps.iter().enumerate() {
        if cap.is_empty() { continue; }
        let mesh = merged(scene, cap);
        let alt = lit.as_ref().map(|l| merged(scene, l));
        pieces.push(Piece { alt, ..piece(mesh, Pose::Switch(i)) });
        if cockpit.switches[i].kind == Kind::Guarded { pieces.push(piece(guard, Pose::Guard(i))); }
    }
    let lever = merged(scene, &art::collective(m));
    let pedal = merged(scene, &art::pedal(m));
    for seat in [Seat::Pilot, Seat::Gunner] {
        let stick = merged(scene, &art::cyclic(m, cyclic_length(cockpit, seat)));
        pieces.push(Piece { shadow: true, ..piece(stick, Pose::Cyclic(seat)) });
        pieces.push(Piece { shadow: true, ..piece(lever, Pose::Collective(seat)) });
        for side in [-1.0f32, 1.0] { pieces.push(piece(pedal, Pose::Pedal(seat, side))); }
    }
    // Guides: a ring round the switch under the pointer and the next step's.
    for (pose, colour) in [(Pose::Hover, [0.55, 1.0, 0.65]), (Pose::Next, [1.0, 0.62, 0.10])] {
        let mat = glow(scene, colour, SCREEN_NITS * 0.8);
        let ring: Vec<Vec3> = (0..=40).map(|k| { let (s, c) = (k as f32 / 40.0 * std::f32::consts::TAU).sin_cos(); Vec3::new(c, 0.0, s) }).collect();
        let mesh = scene.add_mesh(&kit::tube(mat, &ring, 0.045, 6).mesh());
        pieces.push(piece(mesh, pose));
    }

    let mat = glow(scene, [1.0, 1.0, 1.0], SCREEN_NITS);
    let dot: Vec<_> = (0..4).map(|k| kit::plate(mat, Affine3A::from_rotation_y(k as f32 * std::f32::consts::FRAC_PI_8), 1.5, 1.5, [0.0, 0.0, 1.0, 1.0])).collect();
    let mesh = merged(scene, &dot);
    pieces.push(piece(mesh, Pose::Dot));

    // The crew, and the hand of a player in a headset.
    let kit_of = |scene: &mut Scene, m: &Paints| {
        let cloth = scene.materials[m.strap as usize].layer;
        let coat = scene.materials[m.shell as usize].layer;
        let mut add = |layer: i32, tint: [f32; 3], roughness: f32| scene.add_material(Material { tint, layer, roughness, flags: 0, scale: 1.0, metal: 0.0 });
        models::Kit { suit: add(cloth, [0.150, 0.190, 0.115], 0.95), vest: add(cloth, [0.085, 0.095, 0.060], 0.95), glove: add(cloth, [0.105, 0.110, 0.088], 0.90),
            helmet: add(coat, [0.250, 0.225, 0.110], 0.45), visor: add(-1, [0.012, 0.011, 0.014], 0.07), rubber: m.rubber, skin: add(-1, [0.52, 0.33, 0.24], 0.6), tape: add(-1, [0.42, 0.43, 0.40], 0.32) }
    };
    let gear = kit_of(scene, m);
    let head = merged(scene, &models::crew_head(&gear));
    for seat in [Seat::Pilot, Seat::Gunner] {
        let e = cockpit.eye(seat);
        let right = cockpit.find(seat, "cyclic").map_or(Vec3::new(0.15, -0.5, -0.35), |i| Vec3::from(cockpit.switches[i].at) - e);
        let left = COLLECTIVE + Vec3::new(0.0, 0.08, -0.34);
        let body = merged(scene, &models::crew_body(&gear, left, right));
        pieces.push(Piece { shadow: true, ..piece(body, Pose::Crew(seat)) });
        pieces.push(Piece { shadow: true, ..piece(head, Pose::Head(seat)) });
    }
    let fingers = crate::fingers::hands(&gear)?.map(|h| h.map(|part| part.iter().map(|p| merged(scene, p)).collect::<Vec<_>>()));
    for (side, h) in fingers.iter().enumerate() { for part in 0..2 { pieces.push(piece(h[part][0], Pose::Hand(side, part))); } }
    let (tip, card) = screen(scene, "switch-tip");
    for more in [false, true] {
        let part = crate::displays::TIP_ROWS[usize::from(more)] / 512.0;
        // It stands on its lower edge, facing +Z.
        let up = Affine3A::from_rotation_translation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), Vec3::Y * TIP_WIDE * part * 0.5);
        let quad = scene.add_mesh(&kit::plate(card, up, TIP_WIDE, TIP_WIDE * part, [0.0, 0.0, 1.0, part]).mesh());
        pieces.push(piece(quad, Pose::Tip { more }));
    }
    for (side, name) in ["left", "right"].into_iter().enumerate() {
        // Whole: it is only ever seen from close by, and its small parts go first.
        let doc = assets::gltf::read(scene, &assets.join(format!("controllers/{name}.glb")))?;
        let parts: Vec<_> = doc.nodes.iter().flat_map(|n| &n.primitives).map(|p| render::cluster::Part { vertices: &p.vertices, indices: &p.indices, material: p.material }).collect();
        let shape = scene.add_mesh(&ClusterMesh::build_fixed(&parts, [0.0, 0.0, 0.0, 0.15]));
        pieces.push(piece(shape, Pose::Controller(side)));
    }
    for seat in [Seat::Pilot, Seat::Gunner] {
        let grip = Affine3A::from_rotation_translation(Quat::from_rotation_x(-0.12), Vec3::Y * cyclic_length(cockpit, seat));
        for part in 0..2 { pieces.push(Piece { local: grip, ..piece(fingers[1][part][0], Pose::Holding(seat, 1, part)) }); }
        let grip = Affine3A::from_rotation_translation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), Vec3::new(0.0, 0.0, -0.345));
        for part in 0..2 { pieces.push(Piece { local: grip, ..piece(fingers[0][part][0], Pose::Holding(seat, 0, part)) }); }
    }

    let inside = inside..pieces.len();
    // The objective's vehicles: painted, burnt out, and as the thermal sight
    // sees them (engine and tyres hottest, canvas near the air's warmth).
    let coat = scene.materials[m.shell as usize].layer;
    let cloth = scene.materials[m.strap as usize].layer;
    let mut livery = |layer: [i32; 2], c: [[f32; 3]; 6], flags: u32, nits: [f32; 6]| {
        let mut add = |k: usize, layer: i32, roughness: f32| scene.add_material(Material { tint: c[k], layer, roughness, flags, scale: nits[k], metal: 0.0 });
        models::Livery { body: add(0, layer[0], 0.85), canvas: add(1, layer[1], 0.95), glass: add(2, -1, 0.12), tyre: add(3, layer[0], 0.95), metal: add(4, layer[0], 0.6), engine: add(5, layer[0], 0.85) }
    };
    let painted = livery([coat, cloth], [[0.34, 0.27, 0.16], [0.36, 0.33, 0.22], [0.02, 0.025, 0.03], [0.035, 0.034, 0.032], [0.10, 0.095, 0.085], [0.34, 0.27, 0.16]], 0, [1.0; 6]);
    let burnt = livery([coat, cloth], [[0.045, 0.036, 0.030], [0.030, 0.026, 0.022], [0.01; 3], [0.02; 3], [0.09, 0.055, 0.035], [0.035, 0.030, 0.026]], 0, [1.0; 6]);
    let hot = livery([-1, -1], [[1.0; 3]; 6], EMISSIVE, [7_500.0, 5_000.0, 4_000.0, 11_000.0, 10_000.0, 22_000.0]);
    let burning = livery([-1, -1], [[1.0; 3]; 6], EMISSIVE, [20_000.0, 15_000.0, 12_000.0, 26_000.0, 22_000.0, 30_000.0]);
    type Shape = fn(&models::Livery) -> Vec<Vec<Primitive>>;
    // Everybody after the escort paints his own pick-up; the men dress alike.
    let mut coated = |c: [[f32; 3]; 3], roughness: f32| {
        let mut add = |tint: [f32; 3], layer: i32, roughness: f32| scene.add_material(Material { tint, layer, roughness, flags: 0, scale: 1.0, metal: 0.0 });
        models::Livery { body: add(c[0], if roughness < 0.5 { -1 } else { coat }, roughness), engine: add(c[1], if roughness < 0.5 { -1 } else { coat }, roughness), canvas: add(c[2], cloth, 0.95), ..painted }
    };
    let pickups = [[0.42, 0.40, 0.36], [0.30, 0.055, 0.035], [0.06, 0.13, 0.20]].map(|c| coated([c, [0.34, 0.20, 0.13], [0.20, 0.17, 0.11]], 0.55));
    // Olive with a blue panel: ours, from above too.
    let ours = coated([[0.17, 0.19, 0.11], [0.17, 0.19, 0.11], [0.05, 0.22, 0.75]], 0.75);
    let white = coated([[0.80, 0.80, 0.78], [0.45, 0.02, 0.01], [0.95, 0.24, 0.02]], 0.35);
    let (men, blood) = crate::soldiers::add(scene, coat, cloth);
    let remains = |pieces: &mut Vec<Piece>, parts: &[[usize; 1 + crate::soldiers::HEAT]], k: usize, hot: bool| {
        for (i, m) in parts.iter().enumerate() { pieces.push(Piece { shadow: !hot, ..piece(m[usize::from(hot)], Pose::Limb { k, i, hot }) }); }
        pieces.push(piece(blood[k % blood.len()][usize::from(hot)], Pose::Blood { k, hot }));
    };
    // The skins of the living enemy. The instances come after everything
    // else, so who is drawn by which is known by its place.
    let first = scene.instances.len();
    let (worn, skins) = crate::soldiers::skins(&world.plan.targets, &world.plan.sorties);
    for (n, &man) in skins.iter().enumerate() {
        let seen = men[man].alive(scene, man, first + pieces.len()).ok_or("one of the enemy without a skin")?;
        for hot in [false, true] { pieces.push(Piece { shadow: !hot, ..piece(seen[usize::from(hot)], Pose::Man { n, hot }) }); }
    }
    if std::env::var_os("RW_COUNT").is_some() { eprintln!("skins: {}, {} vertices of {}", skins.len(), scene.skinning.actors.iter().map(|a| a.vertex_count).sum::<u32>(), scene.vertices.len()); }
    let soldiers = Soldiers { of: (0..skins.len()).map(|n| (0..worn.len()).filter(|k| worn[*k] == Some(n)).collect()).collect(), men: skins };
    // The town's people once they are down.
    if town.is_some() { for n in 0..crate::soldiers::CIVILIANS { for hot in [false, true] {
        let (man, shirt) = crate::soldiers::citizen(n);
        remains(&mut pieces, &men[man].shirts[shirt], world.plan.targets.len() + n, hot);
    } } }
    let mut built = std::collections::HashMap::new();
    let mut dressed = std::collections::HashMap::new();
    for (k, t) in world.plan.targets.iter().enumerate() {
        if t.kind == TargetKind::Man {
            for hot in [false, true] { remains(&mut pieces, &men[crate::soldiers::who(k, t.kind)].pieces, k, hot); }
            continue;
        }
        // The man on the bed of a pick-up or at a gun.
        if crate::soldiers::manned(t.kind) { for hot in [false, true] { remains(&mut pieces, &men[crate::soldiers::who(k, t.kind)].pieces, k, hot); } }
        let (shape, coat) = match t.kind {
            TargetKind::Truck => (models::truck as Shape, painted),
            TargetKind::Aa => (models::gun as Shape, painted),
            TargetKind::Armour => (models::armour as Shape, painted),
            TargetKind::Rocket => (models::rocketeer as Shape, pickups[1]),
            TargetKind::Pickup => (models::pickup as Shape, pickups[(k % 2) * 2]),
            TargetKind::Man => unreachable!(),
            TargetKind::Car => (models::estate as Shape, white),
            TargetKind::Guard => (models::jeep as Shape, ours),
        };
        // One shape for each kind; the rest are other materials on it.
        let (first, shapes) = built.entry(t.kind).or_insert_with(|| {
            let parts = shape(&coat);
            (coat, parts.iter().map(|part| merged(scene, part)).collect::<Vec<_>>())
        });
        let mut set = |l: models::Livery| {
            let other = first.materials().into_iter().zip(l.materials()).collect::<Vec<_>>();
            dressed.entry((t.kind, l.body)).or_insert_with(|| shapes.iter().map(|&mesh| scene.mesh_with_materials(mesh, &other)).collect::<Vec<_>>()).clone()
        };
        let [ok, dead, hot, burning] = [coat, burnt, hot, burning].map(&mut set);
        for i in 0..ok.len() {
            pieces.push(Piece { alt: Some(dead[i]), shadow: true, ..piece(ok[i], Pose::Target(k, i)) });
            pieces.push(Piece { alt: Some(burning[i]), ..piece(hot[i], Pose::HotTarget(k, i)) });
        }
    }
    let scorch = { let mut p = Primitive { material: burnt.canvas, ..Default::default() }; scorch(&mut p); scene.add_mesh(&p.mesh()) };
    for k in 0..world.plan.targets.len() { pieces.push(piece(scorch, Pose::Scorch(k))); }
    let mut earths = Vec::new();
    let craters = [[[0.030, 0.022, 0.015], [0.105, 0.076, 0.048], [0.070, 0.050, 0.032]], [[0.022, 0.020, 0.018], [0.150, 0.140, 0.125], [0.085, 0.080, 0.072]], [[0.020, 0.004, 0.003], [0.085, 0.024, 0.018], [0.045, 0.004, 0.002]]].map(|c| {
        let earth = c.map(|tint| scene.add_material(Material { tint, layer: -1, roughness: 0.97, flags: 0, scale: 1.0, metal: 0.0 }));
        earths.push(earth);
        std::array::from_fn(|k| merged(scene, &crate::craters::shape(k as u32 + 1, earth)))
    });
    // As the thermal sight sees them, hottest in the middle, by how far cooled.
    let heated = |scene: &mut Scene, mesh: usize, parts: &[(u32, f32)]| -> Vec<usize> { crate::craters::GLOW.map(|left| {
        let swap: Vec<_> = parts.iter().map(|(m, share)| (*m, scene.add_material(Material { tint: [0.08; 3], layer: -1, roughness: 0.95, flags: EMISSIVE, scale: 34_000.0 * share * left / 0.08, metal: 0.0 }))).collect();
        scene.mesh_with_materials(mesh, &swap)
    }).to_vec() };
    let hot_craters: Vec<Vec<usize>> = craters[0].iter().map(|m| heated(scene, *m, &[(earths[0][0], 1.0), (earths[0][1], 0.5), (earths[0][2], 0.22)])).collect();
    for n in 0..crate::craters::LARGE + crate::craters::SMALL { for hot in [false, true] { pieces.push(piece(craters[0][0], Pose::Crater { n, hot })); } }
    for n in 0..crate::craters::MESSES { for hot in [false, true] { pieces.push(piece(blood[n % blood.len()][usize::from(hot)], Pose::Mess { n, hot })); } }
    let stuff = {
        let mut add = |tint: [f32; 3], roughness: f32| scene.add_material(Material { tint, layer: -1, roughness, flags: 0, scale: 1.0, metal: 0.0 });
        crate::breaches::Stuff { dark: add([0.006, 0.006, 0.007], 1.0), room: add([0.060, 0.055, 0.048], 0.95), brick: add([0.155, 0.085, 0.060], 0.95), plaster: add([0.23, 0.205, 0.175], 0.95), slab: add([0.27, 0.265, 0.25], 0.9), soot: add([0.055, 0.050, 0.046], 1.0), steel: add([0.045, 0.030, 0.022], 0.8) }
    };
    let breaches: Vec<usize> = {
        use crate::breaches::*;
        (0..SHAPES + POCKS).map(|k| merged(scene, &if k < SHAPES { hole(k as u32 + 1, stuff) } else { pock(k as u32 + 1, stuff) })).collect()
    };
    let hot_breaches: Vec<Vec<usize>> = breaches.iter().map(|m| heated(scene, *m, &[(stuff.dark, 1.0), (stuff.room, 0.8), (stuff.brick, 0.6), (stuff.plaster, 0.3), (stuff.slab, 0.7), (stuff.soot, 0.35), (stuff.steel, 0.9)])).collect();
    for n in 0..crate::breaches::LARGE + crate::breaches::SMALL { for hot in [false, true] { pieces.push(piece(breaches[0], Pose::Breach { n, hot })); } }
    let heap = merged(scene, &crate::breaches::heap(stuff));
    for n in 0..crate::breaches::HEAPS { pieces.push(Piece { shadow: true, ..piece(heap, Pose::Heap(n)) }); }
    let mut traffic = None;
    let mut things = std::collections::HashMap::new();
    let look = {
        let mut add = |tint: [f32; 3], layer: i32, roughness: f32, flags: u32| scene.add_material(Material { tint, layer, roughness, flags, scale: 1.0, metal: 0.0 });
        camp::Look { canvas: add([0.30, 0.29, 0.17], cloth, 0.95, TWO_SIDED), net: add([0.17, 0.20, 0.09], cloth, 0.95, TWO_SIDED), sand: add([0.46, 0.39, 0.26], cloth, 0.95, 0),
            wood: add([0.30, 0.21, 0.12], coat, 0.9, 0), drum: add([0.13, 0.17, 0.10], coat, 0.6, 0), metal: painted.metal, dark: add([0.012, 0.012, 0.010], -1, 0.95, 0) }
    };
    let mut shapes = std::collections::HashMap::new();
    for &(kind, at, heading) in &world.plan.scenery {
        let mesh = *shapes.entry(kind).or_insert_with(|| merged(scene, &camp::shape(kind, &look)));
        pieces.push(Piece { shadow: true, local: Affine3A::from_rotation_translation(Quat::from_rotation_y(-heading), at), ..piece(mesh, Pose::World) });
    }
    // The village. Three paints: walls, timber, shutters and roofs differ.
    let paint = |scene: &mut Scene, paint: u8| {
        let k = paint as usize % 3;
        let mut add = |tint: [f32; 3], layer: i32, roughness: f32| scene.add_material(Material { tint, layer, roughness, flags: 0, scale: 1.0, metal: 0.0 });
        village::Look { plaster: add([[0.72, 0.68, 0.60], [0.66, 0.52, 0.34], [0.60, 0.60, 0.58]][k], cloth, 0.95), stone: add([0.30, 0.29, 0.27], coat, 0.95),
            timber: add([[0.16, 0.085, 0.045], [0.23, 0.13, 0.07], [0.115, 0.075, 0.05]][k], cloth, 0.85), roof: add([[0.115, 0.095, 0.085], [0.26, 0.095, 0.055], [0.085, 0.09, 0.10]][k], cloth, 0.9),
            glass: add([0.02, 0.026, 0.032], -1, 0.10), frame: add([0.62, 0.60, 0.55], -1, 0.6), shutter: add([[0.05, 0.13, 0.07], [0.26, 0.04, 0.03], [0.12, 0.085, 0.05]][k], -1, 0.6),
            flowers: add([[0.50, 0.03, 0.04], [0.55, 0.10, 0.20], [0.50, 0.03, 0.04]][k], cloth, 0.9), metal: painted.metal }
    };
    // The town's rows are plastered in every colour, its towers are of concrete and glass.
    let urban = |scene: &mut Scene, kind: HouseKind, k: u8| {
        let k = k as usize % 3;
        let look = paint(scene, k as u8);
        let mut add = |tint: [f32; 3], layer: i32, roughness: f32| scene.add_material(Material { tint, layer, roughness, flags: 0, scale: 1.0, metal: 0.0 });
        match kind {
            HouseKind::Ministry => village::Look { plaster: add([0.62, 0.57, 0.47], cloth, 0.95), stone: add([0.52, 0.49, 0.43], coat, 0.92), timber: add([0.12, 0.27, 0.22], -1, 0.55), flowers: add([0.42, 0.03, 0.03], cloth, 0.9), ..look },
            HouseKind::Hall => village::Look { plaster: add([[0.42, 0.44, 0.45], [0.30, 0.36, 0.40], [0.52, 0.47, 0.38]][k], -1, 0.7), roof: add([[0.24, 0.25, 0.26], [0.30, 0.15, 0.11], [0.20, 0.22, 0.24]][k], -1, 0.7), shutter: add([[0.10, 0.16, 0.24], [0.45, 0.30, 0.06], [0.28, 0.06, 0.05]][k], -1, 0.6), ..look },
            HouseKind::Terrace => village::Look { plaster: add([[0.68, 0.46, 0.20], [0.62, 0.30, 0.22], [0.40, 0.52, 0.42]][k], cloth, 0.95), timber: add([[0.70, 0.64, 0.50], [0.34, 0.44, 0.56], [0.72, 0.58, 0.34]][k], cloth, 0.95), stone: add([0.40, 0.37, 0.33], coat, 0.92), ..look },
            HouseKind::Office => village::Look { plaster: add([[0.10, 0.12, 0.14], [0.42, 0.41, 0.39], [0.20, 0.13, 0.09]][k], -1, 0.5), glass: add([[0.03, 0.055, 0.075], [0.02, 0.03, 0.035], [0.05, 0.05, 0.045]][k], -1, 0.07), frame: add([[0.30, 0.32, 0.34], [0.55, 0.54, 0.52], [0.10, 0.09, 0.08]][k], -1, 0.45), ..look },
            _ => look,
        }
    };
    let mut homes = std::collections::HashMap::new();
    let mut cells = std::collections::HashMap::new();
    let rooms = {
        let mut add = |tint: [f32; 3]| scene.add_material(Material { tint, layer: cloth, roughness: 0.95, flags: 0, scale: 1.0, metal: 0.0 });
        ruins::Inside { core: add([0.30, 0.17, 0.12]), slab: add([0.24, 0.19, 0.14]), papers: [add([0.36, 0.30, 0.20]), add([0.20, 0.23, 0.19]), add([0.34, 0.20, 0.13]), add([0.27, 0.24, 0.19])] }
    };
    for (n, h) in world.plan.houses.iter().enumerate() {
        // Its other paints are the same shape in other materials.
        let (first, was) = *homes.entry((h.kind, 0)).or_insert_with(|| { let look = urban(scene, h.kind, 0); (scene.add_mesh(&village::mesh(&village::shape(h.kind, &look))), look) });
        let (mesh, _) = *homes.entry((h.kind, h.paint)).or_insert_with(|| { let look = urban(scene, h.kind, h.paint); (scene.mesh_with_materials(first, &was.to(&look)), look) });
        if !cells.contains_key(&(h.kind, h.paint)) {
            if !cells.contains_key(&(h.kind, 0)) {
                let (made, base) = ruins::pieces(h.kind, &was, &rooms);
                let base = if base.is_empty() { vec![village::flat(was.stone, &[Vec3::ZERO, Vec3::X * 0.02, Vec3::Z * 0.02])] } else { base };
                if std::env::var_os("RW_COUNT").is_some() { eprintln!("{:?}: {} pieces, {} vertices, {} clusters", h.kind, made.len(), made.iter().map(|m| m.vertices.len()).sum::<usize>(), made.iter().map(|m| m.clusters.len()).sum::<usize>()); }
                let made = scene.add_meshes_out_of(homes[&(h.kind, 0)].0, &made);
                cells.insert((h.kind, 0), (made, scene.add_mesh(&village::mesh(&base))));
            }
            if h.paint != 0 {
                let ((made, base), look) = (cells[&(h.kind, 0)].clone(), was.to(&homes[&(h.kind, h.paint)].1));
                let made = made.iter().map(|m| scene.mesh_with_materials(*m, &look)).collect();
                cells.insert((h.kind, h.paint), (made, scene.mesh_with_materials(base, &look)));
            }
        }
        pieces.push(Piece { shadow: true, alt: Some(cells[&(h.kind, h.paint)].1), local: ruins::stands(h), ..piece(mesh, Pose::House(n)) });
    }
    if !world.plan.houses.is_empty() { for n in 0..rotorwash::ruin::PIECES { pieces.push(Piece { shadow: true, ..piece(breaches[0], Pose::Cell(n)) }); } }
    for (k, b) in world.plan.bridges.iter().enumerate() {
        let look = paint(scene, k as u8);
        let mesh = scene.add_mesh(&village::mesh(&village::bridge(b.half, &look)));
        pieces.push(Piece { shadow: true, local: Affine3A::from_rotation_translation(Quat::from_rotation_y(-b.heading), b.at), ..piece(mesh, Pose::World) });
    }
    for way in &world.plan.decks {
        let (look, road) = (paint(scene, 2), scene.add_material(Material { tint: [0.17, 0.155, 0.135], layer: coat, roughness: 0.95, flags: 0, scale: 1.0, metal: 0.0 }));
        let mesh = scene.add_mesh(&village::mesh(&village::viaduct(way, crate::game::ROAD_HALF, road, &look)));
        pieces.push(Piece { shadow: true, ..piece(mesh, Pose::World) });
    }
    if let Some((site, _)) = &town {
        let look = city::Look::new(scene, coat, cloth, painted.metal);
        let stands = Affine3A::from_rotation_translation(Quat::from_rotation_y(-site.heading), site.at);
        let (ground, paint) = (merged(scene, &city::ground(&look)), merged(scene, &city::markings(&look)));
        pieces.push(Piece { shadow: true, local: stands, ..piece(ground, Pose::World) });
        pieces.push(Piece { local: stands, ..piece(paint, Pose::World) });
        let paints: Vec<models::Livery> = [[0.62, 0.62, 0.60], [0.03, 0.03, 0.035], [0.42, 0.03, 0.025], [0.05, 0.12, 0.26], [0.28, 0.29, 0.30]].iter().map(|c| models::Livery { body: scene.add_material(Material { tint: *c, layer: -1, roughness: 0.3, flags: 0, scale: 1.0, metal: 0.0 }), engine: painted.metal, canvas: painted.tyre, ..painted }).collect();
        // Printed at a tenth of their size.
        let mut press = crate::bake::Press::new();
        let mut print = |scene: &mut Scene, text: &str, w: f32, h: f32, k: usize| press.plate(scene, w * 0.1, h * 0.1, |c| {
            let (ground, ink) = [(Vec3::new(0.82, 0.80, 0.74), Vec3::new(0.03, 0.03, 0.03)), (Vec3::new(0.80, 0.78, 0.72), Vec3::new(0.55, 0.02, 0.02)), (Vec3::new(0.62, 0.05, 0.04), Vec3::new(0.85, 0.83, 0.78)), (Vec3::new(0.80, 0.62, 0.08), Vec3::new(0.04, 0.04, 0.04))][k % 4];
            c.ground(ground);
            let words: Vec<&str> = text.split(' ').collect();
            // Two lines on a card, one on a banner.
            let lines = if w > 2.0 || words.len() < 2 { vec![text.to_string()] } else { let half = words.len().div_ceil(2); vec![words[..half].join(" "), words[half..].join(" ")] };
            for (i, l) in lines.iter().enumerate() { c.fitted(l, 0.0, (i as f32 - (lines.len() - 1) as f32 * 0.5) * h * 0.042, h * if lines.len() > 1 { 0.03 } else { 0.05 }, w * 0.088, ink); }
        });
        let signs: Vec<usize> = city::SIGNS.iter().enumerate().map(|(k, text)| { let p = print(scene, text, 0.9, 0.62, k); merged(scene, &city::sign(&look, &p, 0.9, 0.62, false)) }).collect();
        for n in 0..city::CARRIED { pieces.push(piece(signs[n % signs.len()], Pose::Sign { n: Some(n), k: 0 })); }
        for (k, (text, _)) in city::BANNERS.iter().enumerate() { let p = print(scene, text, 6.4, 0.95, k + 1); let mesh = merged(scene, &city::sign(&look, &p, 6.4, 0.95, true)); pieces.push(Piece { shadow: true, ..piece(mesh, Pose::Sign { n: None, k }) }); }
        press.finish(scene);
        let square = rotorwash::city::Site::block(rotorwash::city::SQUARES[2]) + rotorwash::exfil::STAGE;
        let stage = merged(scene, &city::stage(&look));
        pieces.push(Piece { shadow: true, local: Affine3A::from_rotation_translation(Quat::from_rotation_y(-site.heading), site.place(square) + Vec3::Y * rotorwash::city::KERB), ..piece(stage, Pose::World) });
        let [green, dark] = [[0.13, 0.16, 0.09], [0.03, 0.03, 0.03]].map(|c| scene.add_material(Material { tint: c, layer: -1, roughness: 0.85, flags: 0, scale: 1.0, metal: 0.0 }));
        let worn = merged(scene, &city::gear(green, dark));
        for n in 1..rotorwash::exfil::PEOPLE { pieces.push(Piece { shadow: true, ..piece(worn, Pose::Mate(n)) }); }
        let first = scene.add_mesh(&city::many(&city::car(&paints[0])));
        for (thing, p, turn) in city::things() {
            // Stalls and tables differ in their cloth alone.
            let kind = match thing { city::Thing::Stall(k) => city::Thing::Stall(k % 4), city::Thing::Table(k) => city::Thing::Table(k % 4), t => t };
            let mesh = *things.entry(kind).or_insert_with(|| match kind {
                city::Thing::Lamp => merged(scene, &city::lamp(&look)),
                city::Thing::Stall(k) => scene.add_mesh(&city::many(&city::stall(&look, k))),
                city::Thing::Table(k) => scene.add_mesh(&city::many(&city::terrace(&look, k))),
                city::Thing::Fountain => merged(scene, &city::fountain(&look)),
                city::Thing::Car(k) => scene.mesh_with_materials(first, &[(paints[0].body, paints[k].body)]),
            });
            pieces.push(Piece { shadow: true, local: city::stand(site, thing, p, turn), ..piece(mesh, Pose::World) });
        }
        let recolour = |to: &models::Livery| paints[0].materials().into_iter().zip(to.materials()).collect::<Vec<_>>();
        let cars = (paints.iter().map(|p| scene.mesh_with_materials(first, &[(paints[0].body, p.body)])).collect::<Vec<_>>().try_into().unwrap(), scene.mesh_with_materials(first, &recolour(&burnt)), scene.mesh_with_materials(first, &recolour(&hot)));
        for k in 0..world.plan.traffic.as_ref().map_or(0, |t| t.cars.len()) { for hot in [false, true] { pieces.push(Piece { shadow: !hot, ..piece(first, Pose::Traffic { k, hot }) }); } }
        traffic = Some(cars);
    }
    // Tracers and impact flashes.
    // A round's light: a round head and a tail that runs to nothing, one metre
    // long and one across, flying along +Z.
    let streak = |material: u32| kit::lathe(material, &[(0.0, -0.5), (0.12, -0.3), (0.28, 0.0), (0.42, 0.25), (0.5, 0.38), (0.45, 0.45), (0.27, 0.488), (0.0, 0.5)], 12, Affine3A::from_quat(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
    let tracer = merged(scene, &[streak(tracer)]);
    let enemy = merged(scene, &[streak(enemy_tracer)]);
    for k in 0..ROUNDS { pieces.push(Piece { alt: Some(enemy), ..piece(tracer, Pose::Round(k)) }); }
    let hull = [kit::lathe(m.metal, &[(0.0, -0.95), (0.09, -0.95), (0.09, 0.62), (0.075, 0.78), (0.04, 0.88), (0.0, 0.90)], 16, Affine3A::from_quat(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))),
        kit::rbox(m.metal, Affine3A::from_translation(Vec3::Z * 0.75), Vec3::new(0.62, 0.012, 0.22), 0.004, 1), kit::rbox(m.metal, Affine3A::from_translation(Vec3::Z * 0.75), Vec3::new(0.012, 0.62, 0.22), 0.004, 1)];
    let hull = merged(scene, &hull);
    let flame = scene.add_mesh(&primitives::sphere(flame, 8, 12).mesh());
    for k in 0..HYDRAS_SHOWN { for f in [false, true] { pieces.push(piece(if f { flame } else { hull }, Pose::Hydra { k, flame: f })); } }
    for k in 0..MISSILES_SHOWN { pieces.push(piece(hull, Pose::Missile(k))); pieces.push(piece(flame, Pose::Flame(k))); }
    // What a vehicle blown up scatters: bits of its paint, soot and bare metal.
    let shards: Vec<usize> = [painted.body, burnt.body, burnt.metal, burnt.canvas, painted.metal].map(|mat| scene.add_mesh(&primitives::cube(mat).mesh())).into();

    if scene.instances.len() != first { return Err("instances added before the vehicles' own".into()); }
    let reserved = render::slots::Slots::reserve(scene, pieces.len()).first;
    debug_assert_eq!(first, reserved);
    for (n, p) in pieces.iter().enumerate() {
        if matches!(p.pose, Pose::Man { .. }) { scene.instances[first + n] = Scene::instance(&scene.meshes[p.mesh], Affine3A::from_translation(Vec3::Y * -1e4), render::scene::SKINNED); }
    }
    // They bounce on the objective's levelled yard.
    let yard = world.plan.objective;
    let mut debris = Debris::reserve(scene, SHARDS, camp_floor(yard), false);
    debris.set_gradual_recycling();
    debris.tuning.gravity = 11.0;
    let people = town.map(|(_, count)| city::people(scene, count + city::EXTRA));
    let meshes = Scene { meshes: scene.meshes.iter().map(copy).collect(), ..Scene::default() };
    for p in &mut pieces {
        if !matches!(p.pose, Pose::World | Pose::House(_)) { continue; }
        let flags = if p.shadow { 0 } else { render::scene::NO_SHADOW } | u32::from(p.hide) << render::scene::HIDE_IN_VIEW_SHIFT;
        p.placed = Some(Scene::instance(&meshes.meshes[p.mesh], p.local, flags));
    }
    Ok(Layout { things, cells, fingers, breaches, hot_breaches, hot_craters, craters, traffic, people, men, soldiers, blood, debris, shards, first, pieces, meshes, screens, aux, tedac, paper, tip, crew_body, outside_body, inside })
}

/// Rings of the route shown at once, the sides each is drawn with, and its
/// radius in metres.
const MISSILES_SHOWN: usize = 8;
const HYDRAS_SHOWN: usize = 32;
/// Shards of blown up vehicles at once, and how far round the objective
/// they find ground.
const SHARDS: usize = 4096;
const YARD: f32 = 130.0;

/// What debris comes down on in the camp round `yard`, which is level.
pub fn camp_floor(yard: Vec3) -> Occupancy {
    let mut floor = Occupancy::new(yard - Vec3::new(YARD, 1.0, YARD), yard + Vec3::new(YARD, 1.0, YARD), 0.5);
    floor.fill_box(yard - Vec3::Y * 0.5, Vec3::new(YARD, 0.5, YARD), 0.0, true);
    floor
}
/// Two to three pixels of a headset, in radians: nothing that shows the way
/// or the fire is thinner than that.
const THIN: f32 = 0.0028;
/// About one pixel.
const HAIR: f32 = 0.0009;

/// How far a plate's surface stands above the console, metres.
const PLATE: f32 = 0.0055;
/// How bright the displays glow, nits.
const SCREEN_NITS: f32 = 100.0;
/// The collective's pivot from the eye.
const COLLECTIVE: Vec3 = Vec3::new(-0.205, -0.70, 0.12);

/// A flat ring in the XZ plane, `inner` to `outer`, seen from both sides.
fn ring_disc(material: u32, inner: f32, outer: f32) -> Primitive {
    let mut p = Primitive { material, ..Default::default() };
    for k in 0..=72u32 {
        let (s, c) = (k as f32 / 72.0 * std::f32::consts::TAU).sin_cos();
        for r in [inner, outer] { p.vertices.push(render::cluster::Vertex { pos: [c * r, 0.0, s * r], normal: [0.0, 1.0, 0.0], uv: [0.0; 2] }); }
        if k < 72 { let a = k * 2; p.indices.extend([a, a + 1, a + 2, a + 2, a + 1, a + 3]); }
    }
    p.along_normals()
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

/// Ground burnt black in tongues, some seven metres round.
fn scorch(p: &mut Primitive) {
    const N: u32 = 64;
    p.vertices.push(render::cluster::Vertex { pos: [0.0; 3], normal: [0.0, 1.0, 0.0], uv: [0.5; 2] });
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        let r = 5.2 + 0.9 * (a * 5.0).sin() + 0.8 * (a * 11.0 + 1.0).sin() + if i % 2 == 0 { 0.9 } else { -0.5 } * (0.6 + 0.4 * (a * 7.0).cos());
        p.vertices.push(render::cluster::Vertex { pos: [a.cos() * r, 0.0, a.sin() * r], normal: [0.0, 1.0, 0.0], uv: [a.cos(), a.sin()] });
        p.indices.extend([0, (i + 1) % N + 1, i + 1]);
    }
}

/// The parts a kind of vehicle comes apart in.
pub fn vehicle_parts(kind: TargetKind) -> Vec<crate::wrecks::Shell> {
    let bare = models::Livery { body: 0, canvas: 0, glass: 0, tyre: 0, metal: 0, engine: 0 };
    match kind { TargetKind::Truck => models::truck(&bare), TargetKind::Aa => models::gun(&bare), TargetKind::Armour => models::armour(&bare), TargetKind::Pickup => models::pickup(&bare), TargetKind::Rocket => models::rocketeer(&bare), TargetKind::Man => return Vec::new(), TargetKind::Car => models::estate(&bare), TargetKind::Guard => models::jeep(&bare) }.iter().map(|part| crate::wrecks::Shell::new(part.iter().flat_map(|p| &p.vertices).map(|v| v.pos.into()))).collect()
}

/// The world transform of the aircraft drawn between its last two ticks.
pub fn aircraft(world: &World, alpha: f32) -> Affine3A {
    let (a, b) = (&world.prev, &world.body);
    Affine3A::from_rotation_translation(a.rot.slerp(b.rot, alpha), a.pos.lerp(b.pos, alpha))
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let d = (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    a + d * t
}

/// Who looks through which camera this frame (bit i: view i), and what
/// the players point at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Watch {
    /// Views from each seat's helmet.
    pub seats: [u8; 2],
    /// Views that see the thermal picture: vehicles are drawn hot there.
    pub flir: u8,
    /// Views out of the nose sight, which the gun would block.
    pub sight: u8,
    /// Views of a pilot who looks through the aircraft: nothing of it is there.
    pub through: u8,
    /// The live sight picture is rendered (as view 2) for its display.
    /// Whose display it is on.
    pub live: Option<Seat>,
    /// Switches under each player's pointer.
    pub hover: [Option<usize>; 2],
    /// Where on whose display each points.
    pub glass: [Option<(Seat, usize, Vec2)>; 2],
    /// The switch the checklist wants next, for the players' own seats.
    pub next: Option<usize>,
    /// A headset player's left and right hand in the body frame, a finger
    /// out.
    pub hands: [Option<Affine3A>; 2],
    /// The switch whose card is up, for whom, and whether it tells how it works.
    pub tip: Option<(Seat, usize, bool)>,
    /// The same hands closed round something, upright in each frame.
    pub fists: [Option<Affine3A>; 2],
    /// How far each hand is closed, and its forefinger bent, 0 to 1.
    pub curl: [[f32; 2]; 2],
    /// The controllers instead of the hands, in the frame of their grips.
    pub controllers: [Option<Affine3A>; 2],
    /// Whose checklist is in a hand, and how far that moved it.
    pub paper: Option<(Seat, Affine3A)>,
    /// The headset player's left and right hand hold the flight controls.
    pub holds: [bool; 2],
    /// Where the heads look (body frame).
    pub gaze: [Vec3; 2],
    /// How hard the guns shake what stands loose, 0 to 1.
    pub kick: f32,
}

/// The red the strobes throw on the ground and into the cockpit of a parked
/// aircraft; in the air there is nothing near enough to light.
pub fn strobe_lights(world: &World) -> Vec<LocalLight> {
    let since = world.tick % STROBE[0];
    if !world.systems.anti_collision || !world.systems.dc() || !world.on_ground || world.crashed || since >= STROBE[2] { return Vec::new(); }
    let fade = if since < STROBE[1] { 1.0 } else { (1.0 - (since - STROBE[1]) as f32 / (STROBE[2] - STROBE[1]) as f32).powi(2) };
    let h = aircraft(world, 1.0);
    STROBES.map(|at| LocalLight { position: h.transform_point3(at), direction: Vec3::NEG_Y, intensity_cd: Vec3::new(1.0, 0.045, 0.02) * STROBE_LUX * fade, range_m: 16.0,
        inner_cos: -0.99, outer_cos: -1.0, source_radius_m: 0.1, falloff: 1.0 }).into()
}

/// Where the moving part of switch `i` stands, body frame.
pub fn thrown(world: &World, i: usize) -> Affine3A {
    let (sw, look) = (&world.cockpit.switches[i], world.look(i));
    let face = Vec3::from(sw.face).normalize();
    let at = kit::face(Vec3::from(sw.at), face);
    let on_plate = |y: f32| Affine3A::from_translation(Vec3::Y * y);
    match sw.kind {
        // The bat thrown up the panel (on) or down it (off).
        Kind::Toggle | Kind::Guarded => at * on_plate(PLATE) * Affine3A::from_rotation_x(if look.position > 0.5 { -0.42 } else { 0.42 }),
        Kind::Button | Kind::Key => {
            let depth = if look.pressed < 0.15 { 0.0035 } else { 0.0 };
            at * on_plate(if sw.kind == Kind::Button { PLATE * 0.5 } else { 0.0 } - depth)
        }
        // Turning about the axle under the quadrant.
        Kind::Lever => at * on_plate(-art::LEVER) * Affine3A::from_rotation_x((1.0 - look.position) * 0.46) * on_plate(art::LEVER),
        Kind::Grip => Affine3A::IDENTITY,
    }
}

impl Layout {
    /// Instances for this frame.
    pub fn pose(&self, world: &World, alpha: f32, watch: &Watch, wake: &Wake, wrecks: &Wrecks, time: f32) -> Vec<GpuInstance> {
        let crew_views = watch.seats[0] | watch.seats[1];
        let (flir_views, sight_views) = (watch.flir, watch.sight);
        let mut hovers = watch.hover.iter().flatten();
        let blurred = world.systems.nr > BLUR;
        let h = aircraft(world, alpha);
        let rotor = lerp_angle(world.prev_rotor[0], world.rotor_azimuth, alpha);
        let tail = lerp_angle(world.prev_rotor[1], world.tail_azimuth, alpha);
        let turret = world.prev_turret.lerp(world.turret, alpha);
        let c = &world.controls;
        // What stands loose in the cockpit shakes with the machine, each at
        // its own beat; the head and the horizon keep still.
        let shake = (Wake::shake(world) + watch.kick * 0.5) * 0.011;
        let tremble = |k: f32| Quat::from_rotation_x((time * (71.0 + 9.0 * k)).sin() * shake) * Quat::from_rotation_z((time * (59.0 + 13.0 * k) + k).sin() * shake);
        let kick = wake.servo_kick().map(|k| k * 0.05);
        let stick = |seat: Seat| Affine3A::from_rotation_translation(tremble(seat.index() as f32) * Quat::from_rotation_x(-c.cyclic.y * 0.22 - kick[1]) * Quat::from_rotation_z(-c.cyclic.x * 0.22 - kick[0]), cyclic_base(&world.cockpit, seat));
        let lever = |seat: Seat| Affine3A::from_rotation_translation(tremble(2.0 + seat.index() as f32) * Quat::from_rotation_x(c.collective * 0.35), world.cockpit.eye(seat) + COLLECTIVE);
        let empty = GpuInstance { rows: [[0.0; 4]; 3], sphere: [0.0; 4], first_cluster: 0, cluster_count: 0, scale: 0.0, flags: 0 };
        let mut out = Vec::with_capacity(self.pieces.len());
        // The buildings that are no longer whole, piece by piece.
        let houses = &world.plan.houses;
        let broken: Vec<(usize, usize)> = houses.broken().iter().flat_map(|h| (0..rotorwash::ruin::grid(houses[*h as usize].kind).seeds.len()).map(|c| (*h as usize, c))).collect();
        for (k, p) in self.pieces.iter().enumerate() {
            if let Some(at) = p.placed {
                let Pose::House(h) = p.pose else { out.push(at); continue };
                if !houses.broken().contains(&(h as u32)) { out.push(at); continue; }
                out.push(Scene::instance(&self.meshes.meshes[p.alt.unwrap()], p.local, 0));
                continue;
            }
            if let Pose::Cell(n) = p.pose {
                let shown = broken.get(n).and_then(|&(h, c)| {
                    let house = &houses[h];
                    let at = if houses.ruin(h)?.stands(c) { ruins::stands(house) } else { wrecks.ruins.place(h as u32, house, c, alpha)? };
                    Some(Scene::instance(&self.meshes.meshes[self.cells[&(house.kind, house.paint)].0[c]], at, 0))
                });
                out.push(shown.unwrap_or(empty));
                continue;
            }
            let mut mesh = p.mesh;
            let mut hide = p.hide;
            if p.pose.aboard() { hide |= watch.through; }
            if k == self.crew_body { hide = !crew_views; }
            // The nose sight looks out past the airframe, not through it.
            if k == self.outside_body { hide = crew_views | sight_views | watch.through; }
            // The model's own windows are closed panes: no cockpit behind them.
            if self.inside.contains(&k) { hide |= !crew_views; }
            if matches!(p.pose, Pose::Turret | Pose::Barrel) { hide |= sight_views; }
            // Fast blades are a blur: only their shadows stay sharp-edged.
            if blurred && matches!(p.pose, Pose::Rotor | Pose::Tail) { hide = u8::MAX; }
            let xf = match p.pose {
                Pose::Body => Some(h * p.local),
                Pose::World | Pose::House(_) => Some(p.local),
                Pose::Cell(_) => None,
                Pose::RotorBlur => blurred.then(|| h * Affine3A::from_translation(world.frame.hub)),
                Pose::TailBlur => blurred.then(|| h * Affine3A::from_rotation_translation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(-0.22, 1.21, 4.25) * MODEL_SCALE)),
                Pose::Crew(seat) => { hide |= watch.seats[seat.index()] | sight_views; Some(h * Affine3A::from_translation(world.cockpit.eye(seat))) }
                Pose::Head(seat) => {
                    hide |= watch.seats[seat.index()] | sight_views;
                    let d = watch.gaze[seat.index()];
                    // A neck turns less than the eyes look.
                    let yaw = (-d.x).atan2(-d.z).clamp(-1.4, 1.4);
                    let pitch = d.y.clamp(-1.0, 1.0).asin().clamp(-0.7, 0.6);
                    Some(h * Affine3A::from_translation(world.cockpit.eye(seat)) * Affine3A::from_quat(head(yaw, pitch)))
                }
                Pose::Tedac { live } => (live == (watch.live == Some(Seat::Gunner))).then_some(h),
                Pose::Feed(side) => (watch.live == Some(Seat::Pilot) && world.camera_on(side)).then_some(h),
                Pose::Hand(side, part) => {
                    hide |= sight_views;
                    // Round something it is closed, whatever the buttons say.
                    let [grip, trigger] = watch.curl[side];
                    let round = watch.fists[side];
                    let closed = if round.is_some() { [1.0, 0.55 + 0.45 * trigger] } else { [grip, trigger] };
                    mesh = self.fingers[side][part][crate::fingers::step(closed[part])];
                    round.map(|at| at * crate::fingers::pointing(side)).or(watch.hands[side]).map(|at| h * at)
                }
                Pose::Controller(side) => { hide |= sight_views; watch.controllers[side].map(|at| h * at) }
                Pose::Paper(seat) => Some(match watch.paper { Some((whose, moved)) if whose == seat => h * moved, _ => h }),
                Pose::Tip { more } => {
                    hide |= sight_views;
                    // Right above the switch and as deep as its top is, square
                    // to the eyes and the same size to them.
                    watch.tip.filter(|t| t.2 == more).map(|(seat, i, _)| {
                        let (at, eye) = (Vec3::from(world.cockpit.switches[i].at), world.cockpit.eye(seat));
                        let far = (eye - at).length();
                        let back = (eye - at) / far;
                        let across = Vec3::Y.cross(back).normalize_or(Vec3::X);
                        let up = back.cross(across);
                        let foot = at + Vec3::from(world.cockpit.switches[i].face).normalize_or(back) * 0.028 + up * 0.022;
                        h * Affine3A::from_mat3_translation(glam::Mat3::from_cols(across, up, back) * ((eye - foot).length() / 0.55), foot)
                    })
                }
                Pose::Dot => {
                    hide |= sight_views;
                    watch.glass.iter().flatten().next().and_then(|&(seat, side, at)| world.cockpit.display(seat, side).map(|d| (d, at)))
                        .map(|(d, at)| h * kit::face(d.place(at) + d.out() * 0.0022, d.out()) * Affine3A::from_scale(Vec3::splat(0.0022)))
                }
                Pose::Hover | Pose::Next => {
                    hide |= sight_views;
                    let i = if matches!(p.pose, Pose::Hover) { hovers.next().copied() } else { watch.next.filter(|n| !watch.hover.contains(&Some(*n))) };
                    i.map(|i| {
                        let sw = &world.cockpit.switches[i];
                        let r = match sw.kind { Kind::Lever => 0.030, Kind::Grip => 0.052, Kind::Key => 0.017, Kind::Guarded => 0.038, _ => 0.028 };
                        let pulse = if matches!(p.pose, Pose::Next) { 1.0 + 0.14 * (time * 5.0).sin() } else { 1.0 };
                        let lift = if sw.kind == Kind::Grip { 0.0 } else { 0.008 };
                        h * kit::face(Vec3::from(sw.at) + Vec3::from(sw.face).normalize() * lift, Vec3::from(sw.face)) * Affine3A::from_scale(Vec3::splat(r * pulse))
                    })
                }
                Pose::Rotor => Some(h * Affine3A::from_rotation_translation(Quat::from_rotation_y(-rotor), world.frame.hub) * p.local),
                Pose::Tail => Some(h * Affine3A::from_rotation_translation(Quat::from_rotation_x(tail), Vec3::new(-0.22, 1.21, 4.25) * MODEL_SCALE) * p.local),
                Pose::Turret => Some(h * Affine3A::from_rotation_translation(Quat::from_rotation_y(-turret.x), rotorwash::TURRET) * p.local),
                Pose::Barrel => Some(h * Affine3A::from_rotation_translation(Quat::from_rotation_y(-turret.x) * Quat::from_rotation_x(turret.y), rotorwash::TURRET) * p.local),
                Pose::Strobe(at) => {
                    let on = world.systems.anti_collision && world.systems.dc() && world.tick % STROBE[0] < STROBE[1];
                    on.then(|| h * Affine3A::from_translation(at) * p.local)
                }
                Pose::Switch(i) => {
                    if wake.lamp(world.look(i).lit) { if let Some(alt) = p.alt { mesh = alt; } }
                    Some(h * thrown(world, i) * p.local)
                }
                Pose::Guard(i) => {
                    let sw = &world.cockpit.switches[i];
                    let face = Vec3::from(sw.face).normalize();
                    let open = if world.look(i).guard_open { -1.75 } else { 0.0 };
                    let hinge = Affine3A::from_translation(Vec3::new(0.0, PLATE, -0.027));
                    Some(h * kit::face(Vec3::from(sw.at), face) * hinge * Affine3A::from_rotation_x(open))
                }
                Pose::Cyclic(seat) => Some(h * stick(seat) * p.local),
                Pose::Collective(seat) => Some(h * lever(seat) * p.local),
                Pose::Holding(seat, side, part) => {
                    hide |= sight_views | !watch.seats[seat.index()];
                    (watch.holds[side] && watch.seats[seat.index()] != 0).then(|| {
                        mesh = self.fingers[side][part][crate::fingers::step([1.0, 0.55 + 0.45 * watch.curl[side][1]][part])];
                        h * if side == 1 { stick(seat) } else { lever(seat) } * p.local * crate::fingers::pointing(side)
                    })
                }
                Pose::Pedal(seat, side) => {
                    let push = c.pedals * side * 0.04;
                    let at = world.cockpit.eye(seat) + Vec3::new(side * 0.16, -0.95, -0.85 + push);
                    Some(h * Affine3A::from_translation(at) * p.local)
                }
                Pose::Target(k, i) | Pose::HotTarget(k, i) => {
                    let t = &world.plan.targets[k];
                    if !t.present { out.push(empty); continue; }
                    hide |= if matches!(p.pose, Pose::HotTarget(..)) { !flir_views } else { flir_views };
                    if wrecks.burnt(k, i, t) { if let Some(alt) = p.alt { mesh = alt; } }
                    let mut at = wrecks.pose(k, i, t, alpha);
                    // The gun turns on its carriage, and its barrels tip.
                    if t.kind == TargetKind::Aa && (1..6).contains(&i) && !wrecks.off(k, i) {
                        at = at * Affine3A::from_rotation_y(-wrecks.bodies.swing(k, alpha));
                        if i == 2 || i == 3 { at = at * Affine3A::from_translation(models::TRUNNION) * Affine3A::from_rotation_x(wrecks.bodies.tilt(k, alpha)) * Affine3A::from_translation(-models::TRUNNION); }
                    }
                    // So does the turret of an armoured car.
                    if t.kind == TargetKind::Armour && i == 1 && !wrecks.off(k, i) {
                        let turn = world.plan.column.as_ref().map_or(0.0, |c| c.turret(k, alpha));
                        at = at * Affine3A::from_translation(models::TURRET_RING) * Affine3A::from_rotation_y(-turn) * Affine3A::from_translation(-models::TURRET_RING);
                    }
                    // The man on the bed turns with his gun, or on his feet.
                    if (i == 7 || i == 6 && t.kind == TargetKind::Pickup) && matches!(t.kind, TargetKind::Pickup | TargetKind::Rocket) && !wrecks.off(k, i) {
                        let post = if t.kind == TargetKind::Pickup { Vec3::Z * 0.95 } else { models::on_bed(true) };
                        at = at * Affine3A::from_translation(post) * Affine3A::from_rotation_y(-wrecks.bodies.swing(k, alpha)) * Affine3A::from_translation(-post);
                    }
                    Some(at * p.local)
                }
                Pose::Man { n, hot } => {
                    let Some(k) = self.soldiers.wears(n, world, wrecks) else { out.push(empty); continue };
                    hide |= if hot { !flir_views } else { flir_views };
                    Some(wrecks.bodies.stands(k, &world.plan.targets[k], alpha))
                }
                Pose::Limb { k, hot, .. } | Pose::Blood { k, hot } => {
                    let (at, meshes) = match p.pose {
                        Pose::Limb { i, .. } => (wrecks.bodies.piece(k, i, alpha), { let of = match world.plan.targets.get(k) { Some(t) => &self.men[crate::soldiers::who(k, t.kind)].pieces, None => { let (man, shirt) = crate::soldiers::citizen(k - world.plan.targets.len()); &self.men[man].shirts[shirt] } }; &of[i] }),
                        _ => (wrecks.bodies.stain(k), &self.blood[k % self.blood.len()]),
                    };
                    let Some((at, cold)) = at else { out.push(empty); continue };
                    // Cooled down to the ground's own warmth it looks as cold.
                    let warm = cold < crate::soldiers::HEAT;
                    if hot && !warm { out.push(empty); continue; }
                    if hot { mesh = meshes[1 + cold]; }
                    if warm { hide |= if hot { !flir_views } else { flir_views }; }
                    Some(at)
                }
                // Rounds burn from the muzzle on, wide enough to see from the
                // gun's side. Magnified they start further out: nothing flares
                // across the nose sight, which looks along the barrel.
                Pose::Round(k) => {
                    let zoom = if watch.sight & 1 != 0 { world.tads_zoom } else { 0.0 };
                    world.rounds.get(k).filter(|r| r.age > 0.02 + 0.05 * zoom.min(2.0)).map(|r| {
                        if r.enemy { if let Some(alt) = p.alt { mesh = alt; } }
                        let dir = r.vel.normalize_or_zero();
                        let len = (r.vel.length() / 60.0).min(14.0);
                        // Between the last two ticks, as all that moves.
                        let at = r.pos - r.vel * ((1.0 - alpha) / rotorwash::TICK_HZ) - dir * len * 0.5;
                        // As wide as its light, so smaller further off; never
                        // so thin that it flickers from pixel to pixel.
                        let least = at.distance(world.body.pos) * HAIR * rotorwash::field_of_view(zoom) / rotorwash::field_of_view(0.0);
                        let wide = if r.enemy { 0.34f32 } else { 0.24 }.hypot(least);
                        Affine3A::from_scale_rotation_translation(Vec3::new(wide, wide, len), Quat::from_rotation_arc(Vec3::Z, dir), at)
                    })
                }
                // Clear of the ground by more than its coarser patches are off.
                Pose::Sign { n, k } => world.plan.city.as_ref().and_then(|c| city::held(c, n, k, world.clock() - (1.0 - alpha) / rotorwash::TICK_HZ)),
                Pose::Mate(n) => city::mate(world, n, world.clock() - (1.0 - alpha) / rotorwash::TICK_HZ),
                Pose::Crater { n, hot } => {
                    let Some((at, c)) = wrecks.craters.get(n, world.body.pos) else { out.push(empty); continue };
                    let cold = wrecks.craters.cooled(n, world.clock());
                    let Some(m) = (if hot { self.hot_craters[c.shape].get(cold).copied() } else { Some(self.craters[c.ground][c.shape]) }) else { out.push(empty); continue };
                    mesh = m;
                    if cold < crate::craters::HEAT { hide |= if hot { !flir_views } else { flir_views }; }
                    Some(at)
                }
                Pose::Mess { n, hot } => {
                    let Some((at, age)) = wrecks.craters.mess(n, world.clock()) else { out.push(empty); continue };
                    let cold = crate::soldiers::cooled(age);
                    let warm = cold < crate::soldiers::HEAT;
                    if hot && !warm { out.push(empty); continue; }
                    if hot { mesh = self.blood[n % self.blood.len()][1 + cold]; }
                    if warm { hide |= if hot { !flir_views } else { flir_views }; }
                    Some(at)
                }
                Pose::Breach { n, hot } => {
                    let Some((at, shape)) = wrecks.breaches.get(n, world.body.pos) else { out.push(empty); continue };
                    let cold = wrecks.breaches.cooled(n, world.clock());
                    let Some(m) = (if hot { self.hot_breaches[shape].get(cold).copied() } else { Some(self.breaches[shape]) }) else { out.push(empty); continue };
                    mesh = m;
                    if cold < crate::craters::HEAT { hide |= if hot { !flir_views } else { flir_views }; }
                    Some(at)
                }
                Pose::Heap(n) => wrecks.breaches.heap(n),
                Pose::Traffic { k, hot } => {
                    let (Some(t), Some((paints, burnt, warm))) = (&world.plan.traffic, &self.traffic) else { out.push(empty); continue };
                    let Some(c) = t.cars.get(k) else { out.push(empty); continue };
                    hide |= if hot { !flir_views } else { flir_views };
                    mesh = if hot { *warm } else if c.wreck.is_some() { *burnt } else { paints[c.paint] };
                    let (at, heading) = t.place(k, alpha);
                    // Wrecked it sits lower, on its rims.
                    Some(Affine3A::from_rotation_translation(Quat::from_rotation_y(-heading), at - Vec3::Y * if c.wreck.is_some() { 0.10 } else { 0.0 }))
                }
                Pose::Scorch(k) => Some(&world.plan.targets[k]).filter(|t| t.wrecked() && t.kind != TargetKind::Man).map(|t| Affine3A::from_scale_rotation_translation(Vec3::new(1.0, 1.0, 1.0) * (t.dead * 12.0).clamp(0.05, 1.0), Quat::from_rotation_y(k as f32 * 2.1), t.pos + Vec3::Y * 0.05)),
                Pose::Hydra { k, flame } => world.hydras.get(k).filter(|r| !flame || r.burning()).map(|r| {
                    let at = Affine3A::from_rotation_translation(Quat::from_rotation_arc(Vec3::NEG_Z, r.vel.normalize_or(Vec3::NEG_Z)), r.prev.lerp(r.pos, alpha));
                    if !flame { return at * Affine3A::from_scale(Vec3::new(0.42, 0.42, 0.75)); }
                    let wide = (Vec3::from(at.translation).distance(world.body.pos) * THIN).max(0.11 + 0.03 * (r.age * 190.0).sin());
                    at * Affine3A::from_scale_rotation_translation(Vec3::new(wide, wide, wide * 4.0), Quat::IDENTITY, Vec3::Z * (0.7 + wide * 3.0))
                }),
                Pose::Missile(k) | Pose::Flame(k) => world.missiles.iter().chain(&world.rockets).chain(world.seekers.up.as_ref().map(|s| &s.body)).nth(k).map(|r| {
                    let dir = r.vel.normalize_or(Vec3::NEG_Z);
                    let at = Affine3A::from_rotation_translation(Quat::from_rotation_arc(Vec3::NEG_Z, dir), r.prev.lerp(r.pos, alpha));
                    if matches!(p.pose, Pose::Missile(_)) { return at; }
                    let wide = (Vec3::from(at.translation).distance(world.body.pos) * THIN).max(0.16 + 0.05 * (r.age * 190.0).sin());
                    at * Affine3A::from_scale_rotation_translation(Vec3::new(wide, wide, wide * 3.2), Quat::IDENTITY, Vec3::Z * (0.95 + wide * 2.5))
                }),
            };
            let Some(xf) = xf else { out.push(empty); continue; };
            let mut flags = if p.shadow { 0 } else { render::scene::NO_SHADOW };
            if matches!(p.pose, Pose::Man { .. }) { flags |= render::scene::SKINNED; }
            flags |= u32::from(hide) << render::scene::HIDE_IN_VIEW_SHIFT;
            out.push(Scene::instance(&self.meshes.meshes[mesh], xf, flags));
        }
        out
    }

    pub fn first(&self) -> usize { self.first }

    /// Bend the living men the way they hold themselves now.
    pub fn bend(&self, gpu: &render::Gpu, renderer: &render::Renderer, world: &World, wrecks: &Wrecks, alpha: f32) -> Result<(), String> {
        let palettes: Vec<_> = self.soldiers.men.iter().enumerate().map(|(n, &man)| match self.soldiers.wears(n, world, wrecks) {
            Some(k) => wrecks.bodies.palette(k, world.plan.targets[k].kind, alpha),
            None => crate::soldiers::Bodies::unworn(man),
        }).collect();
        renderer.set_skinning_palettes(gpu, palettes.iter().map(Vec::as_slice))
    }
}

/// Body-frame direction a helmet looks with `yaw` (left positive) and `pitch`.
pub fn head(yaw: f32, pitch: f32) -> Quat { Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch) }

pub fn head_dir(yaw: f32, pitch: f32) -> Vec3 { head(yaw, pitch) * Vec3::NEG_Z }

#[allow(dead_code)]
pub fn flat(v: Vec3) -> Vec2 { Vec2::new(v.x, v.z) }
