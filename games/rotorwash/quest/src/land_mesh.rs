//! The land as plain meshes, for the low tier: ground in 512 m chunks, the
//! roads as ribbons on it, water as flat sheets and the forest as tiles of
//! simple conifers. Everything is asked of the same formula the simulation
//! flies over ([`Land`]), once, while the game loads; the renderer picks each
//! chunk's level by distance.
use glam::{Affine3A, Vec2, Vec3};
use render::cluster::{ClusterMesh, GpuCluster, Part, Vertex};
use render::scene::{GeometryCategory, Material, NO_SHADOW, SURFACE, Scene};
use render::terrain_field::{Sample, Style};
use render::world_constraints::World;

/// What the ground is asked.
pub struct Land<'a> {
    pub seed: u32,
    pub style: Style,
    pub world: &'a World,
    pub lands: render::biome::Lands,
    /// Height and crown radius of each kind of tree.
    pub sizes: &'a [[f32; 2]],
    pub centre: Vec2,
}

/// Side of a ground chunk (metres), and how far the ground reaches.
const CHUNK: f32 = 512.0;
const REACH: f32 = 10_000.0;
const COARSEST: f32 = 64.0;
/// How far the hem round a chunk hangs down.
const HEM: f32 = 12.0;
/// Side of a forest tile, and how far from the places and roads trees stand:
/// further off the ground's own colour is the forest.
const TILE: f32 = 128.0;
const WOODS: f32 = 1500.0;
/// The errors (metres, for an instance of scale 1) at which the low tier cuts a
/// mesh's levels (`forward.rs`, LOD_ERRORS). A level belongs to one of them
/// and the instance's `scale` says how far away it starts.
const CUTS: [f32; 5] = [0.0, 0.01, 0.03, 0.1, 0.3];
/// Pixels a metre spans at one metre in a Quest 2's eye image: what the
/// distances below are reckoned with, over the two a cut may be off
/// (`Graphics::forward_error_px`, fly.rs).
const PIXELS: f32 = 713.0 / 2.0;

/// How far from them a tree has its full shape; beyond it, nobody flies low.
const FULL: f32 = 250.0;

/// A mesh being made: vertices with a colour each, and the triangles of every
/// level, finest first. The levels share their vertices: a device may bind no
/// more than 128 MB of them (four million) for the whole scene.
#[derive(Default)]
struct Soup { vertices: Vec<Vertex>, levels: Vec<Vec<u32>> }

impl Soup {
    fn vertex(&mut self, pos: Vec3, normal: Vec3, colour: Vec3, noise: f32) -> u32 {
        self.vertices.push(Vertex { pos: pos.into(), normal: normal.into(), uv: [packed(colour), noise] });
        self.vertices.len() as u32 - 1
    }
}

/// ground.wgsl `game_corner` unpacks it.
fn packed(c: Vec3) -> f32 {
    let b = (c.max(Vec3::ZERO).powf(0.5) * 255.0 + 0.5).min(Vec3::splat(255.0)).as_uvec3();
    (b.x | b.y << 8 | b.z << 16) as f32
}

/// One mesh whose levels are each drawn from their entry in [`CUTS`] on.
fn mesh_of(soup: Soup, material: u32) -> Option<ClusterMesh> {
    if soup.levels.first().is_none_or(Vec::is_empty) { return None; }
    let (lo, hi) = soup.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), v| (lo.min(v.pos.into()), hi.max(v.pos.into())));
    let sphere = ((lo + hi) * 0.5).extend((hi - lo).length() * 0.5).to_array();
    let mut out = ClusterMesh { sphere, levels: soup.levels.len() as u32, ..Default::default() };
    let last = soup.levels.len() - 1;
    for (k, indices) in soup.levels.iter().enumerate() {
        let level = ClusterMesh::build_fixed(&[Part { vertices: &soup.vertices, indices, material }], sphere);
        let (corner, tri) = (out.cluster_verts.len() as u32, out.tris.len() as u32);
        out.cluster_verts.extend(level.cluster_verts);
        out.tris.extend(level.tris);
        out.clusters.extend(level.clusters.into_iter().map(|c| GpuCluster { first_vert: c.first_vert + corner, first_tri: c.first_tri + tri, depth: k as u32,
            own_error: CUTS[k], parent_error: if k == last { f32::MAX } else { CUTS[k + 1] }, ..c }));
    }
    out.vertices = soup.vertices;
    Some(out)
}

/// Put a mesh in the scene whose second level starts at `from` metres (the
/// third at three times that, then ten and thirty times).
fn stand(scene: &mut Scene, mesh: &ClusterMesh, from: f32, category: GeometryCategory) {
    let mesh = scene.add_mesh(mesh);
    let mut i = Scene::instance(&scene.meshes[mesh], Affine3A::IDENTITY, NO_SHADOW);
    i.scale = from / (CUTS[1] * PIXELS);
    i.set_category(category);
    scene.instances.push(i);
}

fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// A tileable noise picture, mean about 0.5 (sRGB).
fn noise() -> image::RgbaImage {
    const N: usize = 256;
    let hash = |x: usize, y: usize, s: u32| {
        let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ s.wrapping_mul(0x9e37_79b9);
        h ^= h >> 13; h = h.wrapping_mul(0x5bd1_e995); h ^= h >> 15;
        (h & 0xffff) as f32 / 65535.0
    };
    image::RgbaImage::from_fn(N as u32, N as u32, |x, y| {
        let (mut v, mut total) = (0.0, 0.0);
        for (o, cells) in [8usize, 16, 32, 64, 128].into_iter().enumerate() {
            let f = |a: u32| a as f32 * cells as f32 / N as f32;
            let (fx, fy) = (f(x), f(y));
            let (i, j) = (fx as usize, fy as usize);
            let (u, w) = (smooth(0.0, 1.0, fx.fract()), smooth(0.0, 1.0, fy.fract()));
            let at = |a: usize, b: usize| hash((i + a) % cells, (j + b) % cells, o as u32);
            let k = 0.75f32.powi(o as i32);
            v += k * ((at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - w) + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * w);
            total += k;
        }
        let v = ((v / total - 0.5) * 1.9 + 0.5).clamp(0.0, 1.0);
        let b = (v * 255.0) as u8;
        image::Rgba([b, b, b, 255])
    })
}

impl Land<'_> {
    fn sample(&self, x: f32, z: f32) -> Sample { self.world.eval(x, z, 0.0, self.seed, &self.style) }

    /// Metres to the nearest road, pad or plot anywhere on the land, and to
    /// the nearest pad or plot alone.
    fn places(&self, lo: Vec2, side: f32) -> (f32, f32) {
        let away = |x: f32, z: f32| { let p = Vec2::new(x, z); (p.clamp(lo, lo + side) - p).length() };
        self.world.segments.iter().fold((f32::MAX, f32::MAX), |(any, pad), s| {
            let d = away(s.a[0], s.a[2]);
            (any.min(d), if s.w[3] > 0.5 { pad.min(d) } else { pad })
        })
    }

    /// How much of the ground a forest covers, 0..1.
    fn woods(&self, s: &Sample) -> f32 {
        if s.rock > 0.3 || s.scree > 0.3 || s.water > 0.01 || s.snow > 0.05 || s.up < 0.82 || s.pos.y > self.style.snow_line - 250.0 { return 0.0; }
        let site = render::forest_field::site(s.up, s.wet, &self.style);
        render::forest_field::share(s.pos.x, s.pos.z, self.seed, site, 8.0) * self.world.zoning(s.pos.x, s.pos.z).density
            * smooth(2.0, 9.0, self.world.clearance(s.pos.x, s.pos.z))
    }

    /// Linear albedo of the ground, as terrain_surface.wgsl mixes it from its
    /// pictures (swiss palette), and how much the noise shows.
    fn colour(&self, s: &Sample, slope: f32) -> Vec3 {
        let broad = render::terrain_field::noised(Vec2::new(s.pos.x, s.pos.z) / 140.0, self.seed.wrapping_add(5)).x * 0.5 + 0.5;
        let woods = self.woods(s);
        let grass = Vec3::new(0.105, 0.138, 0.026).lerp(Vec3::new(0.062, 0.135, 0.028), (broad + 0.4 * s.wet).clamp(0.0, 1.0));
        let mut c = grass.lerp(Vec3::new(0.075, 0.082, 0.036), smooth(0.25, 0.8, s.moor));
        c = c.lerp(Vec3::new(0.026, 0.044, 0.015), smooth(0.1, 0.7, woods) * 0.85);
        c = c.lerp(Vec3::new(0.12, 0.10, 0.07), smooth(0.85, 0.7, s.up) * 0.4);
        c = c.lerp(Vec3::new(0.21, 0.205, 0.195), s.scree.clamp(0.0, 1.0));
        c = c.lerp(Vec3::new(0.155, 0.155, 0.15), s.rock.max(smooth(0.72, 0.5, slope)).clamp(0.0, 1.0));
        c = c.lerp(Vec3::new(0.84, 0.87, 0.92), s.snow);
        if s.water > 0.0 { c = c.lerp(Vec3::new(0.05, 0.05, 0.035), 0.8); }
        c
    }

    /// One chunk of ground with its water.
    fn chunk(&self, lo: Vec2) -> (Soup, f32, Soup) {
        let (near, pad) = self.places(lo, CHUNK);
        let cell = if pad < 40.0 { 4.0 } else if near < 250.0 { 8.0 } else if near < 2500.0 { 16.0 } else if near < 5000.0 { 32.0 } else { COARSEST };
        let n = (CHUNK / cell) as usize;
        // A cell more on every side, for the normals.
        let side = n + 3;
        let samples: Vec<Sample> = (0..side * side).map(|k| self.sample(lo.x + ((k % side) as f32 - 1.0) * cell, lo.y + ((k / side) as f32 - 1.0) * cell)).collect();
        let at = |i: usize, j: usize| &samples[(j + 1) * side + i + 1];
        let normal = |i: usize, j: usize| {
            let h = |a: usize, b: usize| samples[b * side + a].pos.y;
            let (a, b) = (i + 1, j + 1);
            Vec3::new(h(a - 1, b) - h(a + 1, b), 2.0 * cell, h(a, b - 1) - h(a, b + 1)).normalize()
        };
        let mut soup = Soup::default();
        for j in 0..=n { for i in 0..=n {
            let (s, up) = (at(i, j), normal(i, j));
            let (x, z) = (lo.x + i as f32 * cell, lo.y + j as f32 * cell);
            let mut y = s.pos.y;
            // Out of the way of the roads, which lie on it as ribbons.
            if let Some(road) = self.world.near(x, z).filter(|r| r.distance < r.half + cell) { y = y.min(road.height - 0.25 - 0.02 * cell); }
            soup.vertex(Vec3::new(x, y, z), up, self.colour(s, up.y), 1.0);
        } }
        // A hem all round hides the gap to a neighbour of another level.
        let id = |i: usize, j: usize| (j * (n + 1) + i) as u32;
        let edges: [Vec<u32>; 4] = [(0..=n).map(|i| id(i, 0)).collect(), (0..=n).map(|i| id(i, n)).collect(), (0..=n).map(|j| id(0, j)).collect(), (0..=n).map(|j| id(n, j)).collect()];
        let hems = edges.each_ref().map(|edge| edge.iter().map(|&k| { let mut v = soup.vertices[k as usize]; v.pos[1] -= HEM; soup.vertices.push(v); soup.vertices.len() as u32 - 1 }).collect::<Vec<_>>());
        let mut step = 1;
        while step <= n / 8 && soup.levels.len() < CUTS.len() {
            let mut out = Vec::new();
            for j in (0..n).step_by(step) { for i in (0..n).step_by(step) {
                let (a, b, c, d) = (id(i, j), id(i + step, j), id(i, j + step), id(i + step, j + step));
                // Across the flatter diagonal: ridges stay sharp.
                let y = |k: u32| soup.vertices[k as usize].pos[1];
                if (y(a) - y(d)).abs() < (y(b) - y(c)).abs() { out.extend([a, c, d, a, d, b]); } else { out.extend([a, c, b, b, c, d]); }
            } }
            for (edge, hem) in edges.iter().zip(&hems) { for k in (0..n).step_by(step) { out.extend([edge[k], hem[k], edge[k + step], edge[k + step], hem[k], hem[k + step]]); } }
            soup.levels.push(out);
            step *= 2;
        }
        // Water: every cell with a wet corner, level with that corner.
        let mut water = Soup { levels: vec![Vec::new()], ..Default::default() };
        let level = |i: usize, j: usize| { let s = at(i, j); (s.water > 0.02).then_some(s.pos.y + s.water) };
        for j in 0..n { for i in 0..n {
            let corners = [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)];
            let wet: Vec<f32> = corners.iter().filter_map(|&(a, b)| level(a, b)).collect();
            if wet.is_empty() { continue; }
            let mean = wet.iter().sum::<f32>() / wet.len() as f32;
            let ids = corners.map(|(a, b)| {
                let (x, z) = (lo.x + a as f32 * cell, lo.y + b as f32 * cell);
                let deep = at(a, b).water.max(0.0);
                water.vertex(Vec3::new(x, level(a, b).unwrap_or(mean), z), Vec3::Y, Vec3::new(0.035, 0.075, 0.065).lerp(Vec3::new(0.010, 0.032, 0.040), smooth(0.2, 2.5, deep)), 0.0)
            });
            water.levels[0].extend([ids[0], ids[2], ids[1], ids[1], ids[2], ids[3]]);
        } }
        (soup, cell, water)
    }

    /// The roads, 32 pieces to a mesh.
    fn roads(&self) -> Vec<Soup> {
        let roads: Vec<_> = self.world.segments.iter().filter(|s| s.w[3] == 0.0).collect();
        let gravel = Vec3::new(0.165, 0.155, 0.14);
        roads.chunk_by(|a, b| a.w[2] == b.w[2] && a.b[0] == b.a[0] && a.b[2] == b.a[2]).flat_map(|track| {
            // Centre, half width and the way across at every point.
            let across = |s: &render::world_constraints::Segment| Vec2::new(-(s.b[2] - s.a[2]), s.b[0] - s.a[0]).normalize_or(Vec2::X);
            let points: Vec<(Vec3, f32, Vec2)> = (0..=track.len()).map(|k| {
                let (before, after) = (track[k.saturating_sub(1)], track[k.min(track.len() - 1)]);
                let (at, half) = if k == track.len() { (before.b, before.w[1]) } else { (after.a, after.w[0]) };
                (Vec3::new(at[0], at[1], at[2]), half, (across(before) + across(after)).normalize_or(Vec2::X))
            }).collect();
            (0..track.len()).step_by(32).map(|from| {
                let to = (from + 32).min(track.len());
                let mut soup = Soup::default();
                for (step, lift, skirt) in [(1, 0.02, 0.6), (2, 0.25, 1.0), (4, 0.9, 1.8), (8, 2.2, 3.0)] {
                    let mut level = Vec::new();
                    let mut last: Option<[u32; 4]> = None;
                    for k in (from..to).step_by(step).chain([to]) {
                        let (p, half, side) = points[k];
                        let at = |off: f32, down: f32| p + Vec3::new(side.x * off, lift - down, side.y * off);
                        let verge = Vec3::new(0.10, 0.12, 0.05);
                        let row = [(-half - skirt * 1.6, skirt, verge), (-half, 0.0, gravel), (half, 0.0, gravel), (half + skirt * 1.6, skirt, verge)].map(|(o, d, c)| soup.vertex(at(o, d), Vec3::Y, c, 0.7));
                        if let Some(l) = last { for i in 0..3 { level.extend([l[i], row[i], l[i + 1], l[i + 1], row[i], row[i + 1]]); } }
                        last = Some(row);
                    }
                    soup.levels.push(level);
                }
                soup
            }).collect::<Vec<_>>()
        }).collect()
    }

    /// A tile of forest: the trees the simulation knows, on their own spots.
    fn tile(&self, rules: &[render::placement::Rule], lo: Vec2, full: bool) -> (Soup, usize) {
        use render::placement;
        let ground = placement::TerrainWorld { seed: self.seed, style: &self.style, constraints: Some(self.world) };
        let trees: Vec<_> = placement::place(rules, &ground, lo + TILE * 0.5, TILE * 0.71).into_iter()
            .filter(|t| ((t.pos.x - lo.x) / TILE).floor() == 0.0 && ((t.pos.z - lo.y) / TILE).floor() == 0.0)
            .filter_map(|t| self.sizes.get(t.variant as usize).map(|[h, r]| (t.pos, h * t.scale.y, r * t.scale.y, t.yaw, t.variant))).collect();
        let mut soup = Soup { levels: vec![Vec::new(); if full { 4 } else { 2 }], ..Default::default() };
        for (n, &(foot, height, crown, yaw, kind)) in trees.iter().enumerate() {
            // Spruce and pine dark, the broadleaves lighter; every tree its own shade.
            let shade = 0.8 + 0.4 * (yaw * 7.31).sin().abs();
            let green = if kind < 2 { Vec3::new(0.030, 0.058, 0.021) } else { Vec3::new(0.062, 0.102, 0.030) } * shade;
            let (low, high) = (green * 0.6, green * 1.25);
            // Its far shapes borrow every other corner of the near one.
            let plain = if full {
                let tiers = [(0.10, 1.0, 0.55), (0.32, 0.76, 0.78), (0.56, 0.48, 1.0)].map(|(from, wide, to)| soup.cone(foot + Vec3::Y * height * from, crown * wide, height * (to - from), 6, yaw + from * 5.0, low, high));
                let bark = Vec3::new(0.075, 0.055, 0.04);
                let trunk = soup.cone(foot - Vec3::Y * height * 0.03, crown * 0.10, height * 0.35, 3, yaw, bark, bark);
                for t in tiers.iter().chain([&trunk]) { fan(&mut soup.levels[0], t, 1); }
                fan(&mut soup.levels[1], &tiers[0], 2);
                fan(&mut soup.levels[1], &tiers[2], 2);
                let mut whole = tiers[0].clone();
                whole[0] = tiers[2][0];
                (whole, 2)
            } else { (soup.cone(foot + Vec3::Y * height * 0.06, crown * 0.92, height * 0.94, 3, yaw, low, high), 1) };
            let far = soup.levels.len() - 2;
            fan(&mut soup.levels[far], &plain.0, plain.1);
            // Furthest off one wide tree stands for three.
            if n % 3 == 0 { let wide = soup.cone(foot, crown * 1.7, height * 0.96, 3, yaw, low, high); fan(&mut soup.levels[far + 1], &wide, 1); }
        }
        (soup, trees.len())
    }

    /// Put all of it in `scene`.
    pub fn build(&self, scene: &mut Scene) {
        let started = web_time::Instant::now();
        let picture = scene.add_image("ground noise", noise());
        let surface = |scene: &mut Scene, kind: i32| scene.add_material(Material { tint: [1.0; 3], layer: -2 - kind, roughness: 0.95, flags: SURFACE, scale: picture as f32, metal: 0.0 });
        let (ground, water) = (surface(scene, 0), surface(scene, 1));
        let grid = |side: f32, reach: f32| {
            let first = ((self.centre - reach) / side).floor() * side;
            let n = (2.0 * reach / side).ceil() as usize + 1;
            (0..n * n).map(move |k| first + Vec2::new((k % n) as f32, (k / n) as f32) * side).collect::<Vec<_>>()
        };
        let mut told = Vec::new();
        let mut note = |scene: &Scene, name: &str, more: String| told.push(format!("{name} {} kB, {} meshes{more} after {:.1} s", (scene.vertices.len() * 32 + scene.tris.len() * 4) / 1000, scene.meshes.len(), started.elapsed().as_secs_f32()));
        let chunks = grid(CHUNK, REACH);
        for (levels, cell, wet) in render::par::map(chunks.len(), |k| {
            let (levels, cell, wet) = self.chunk(chunks[k]);
            (mesh_of(levels, ground), cell, mesh_of(wet, water))
        }) {
            // Twice as coarse from 60 cells away.
            if let Some(m) = levels { stand(scene, &m, cell * 60.0, GeometryCategory::Terrain); }
            if let Some(m) = wet { stand(scene, &m, 1.0, GeometryCategory::Terrain); }
        }
        note(scene, "ground", String::new());
        for levels in self.roads() { if let Some(m) = mesh_of(levels, ground) { stand(scene, &m, 180.0, GeometryCategory::Terrain); } }
        note(scene, "roads", String::new());
        let mut rules = render::placement::thinned(self.lands.rules(), "zone:town");
        rules.retain(|r| render::placement::base_rule(r.id) == render::placement::TREE);
        let tiles: Vec<(Vec2, bool)> = grid(TILE, REACH).into_iter().filter_map(|lo| { let away = self.places(lo, TILE).0; (away < WOODS).then_some((lo, away < FULL)) }).collect();
        let mut trees = 0;
        for (mesh, full, n) in render::par::map(tiles.len(), |k| { let (lo, full) = tiles[k]; let (soup, n) = self.tile(&rules, lo, full); (mesh_of(soup, ground), full, n) }) {
            trees += n;
            if let Some(m) = mesh { stand(scene, &m, if full { 110.0 } else { 1100.0 }, GeometryCategory::Trees); }
        }
        note(scene, "forest", format!(", {trees} trees"));
        eprintln!("land: {}", told.join("; "));
    }
}

impl Soup {
    /// The corners of an open cone standing on `foot`, dark at the hem and
    /// light at the top: the top, then the hem.
    #[allow(clippy::too_many_arguments)]
    fn cone(&mut self, foot: Vec3, radius: f32, height: f32, sides: u32, yaw: f32, low: Vec3, high: Vec3) -> Vec<u32> {
        let top = self.vertex(foot + Vec3::Y * height, Vec3::Y, high, 0.0);
        std::iter::once(top).chain((0..sides).map(|k| {
            let d = Vec2::from_angle(yaw + k as f32 * std::f32::consts::TAU / sides as f32);
            self.vertex(foot + Vec3::new(d.x, 0.0, d.y) * radius, Vec3::new(d.x, 0.45, d.y).normalize(), low, 0.0)
        })).collect()
    }
}

/// A cone's sides over every `step`th corner of its hem.
fn fan(out: &mut Vec<u32>, cone: &[u32], step: usize) {
    let hem = &cone[1..];
    for k in (0..hem.len()).step_by(step) { out.extend([cone[0], hem[(k + step) % hem.len()], hem[k]]); }
}
