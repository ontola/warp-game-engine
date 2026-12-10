//! LOD gate: decide, from pixels, at which screen size a prop may switch
//! from one authored level to the next, or reject the levels.
//!
//!   cargo run --release -p assets --example lod_gate -- LOD0.glb LOD1.glb [LOD2.glb ..] [--out DIR]
//!
//! Each neighbouring pair (n, n+1) is rendered alone on identical grey
//! plates from four sides, at the same camera pose, over a ladder of screen
//! sizes (the bounding sphere's projected diameter in pixels). A size passes
//! when the two pictures differ by less than the threshold on every side.
//! The switch size for level n+1 is the largest size at which it and every
//! smaller size pass, so the switch never pops. Writes `gate.json` and one
//! contact sheet per pair (level n, level n+1, difference) to `--out`.
//! Each row of `gate.json` is [size px, changed fraction, triangles level n
//! draws, triangles level n+1 draws] (the cluster LOD cut at that size).
//! `lods.json` lists the levels Warp may use, ready to copy beside level 0
//! as `NAME.lods.json` (the `warp` runtime then switches by screen size).
//! Exits non-zero when a level never passes (reject the asset).
//!
//! The metric: a pixel is "changed" when any sRGB channel moves by more than
//! `--tol` (default 24 of 255), after forgiving a one-pixel shift (each
//! pixel may match anywhere in the other picture's 3x3 neighbourhood). The score is changed pixels over the
//! object's disc area, on pictures rendered at twice the size and
//! box-filtered (the game draws props through TAA); `--max` (default 0.04) is the pass mark. Level 0
//! against itself scores 0 here (the render is deterministic), so the
//! numbers are the levels' real difference, including cluster LOD.
use app::{Controls, Draw, Frame, Game, Headless};
use glam::{Affine3A, Quat, Vec3};
use render::scene::Material;
use render::{primitives, Camera, Lighting, Scene};

/// Sizes tried, largest first (pixels of projected bounding diameter).
const SIZES: [f32; 11] = [400.0, 300.0, 220.0, 160.0, 120.0, 90.0, 64.0, 48.0, 32.0, 24.0, 16.0];
/// Plate offset between levels: far enough that one never shows in another's views.
const APART: f32 = 400.0;
const FOV: f32 = 0.8;

struct Gate { scene: Scene, cameras: Vec<Camera>, uploaded: bool }

impl Game for Gate {
    fn local_players(&self) -> usize { 1 }
    fn tick(&mut self, _: &[Controls]) {}
    fn draw(&mut self, frame: &mut Frame) -> Result<Draw, String> {
        let light = Lighting { taa: 0.0, ..Default::default() };
        if !std::mem::replace(&mut self.uploaded, true) { frame.set_scene(&self.scene, &light); }
        Ok(Draw { cameras: self.cameras.clone(), light, hud: render::hud::HudDrawList::new(frame.size) })
    }
}

struct Level { path: String, triangles: usize, center: Vec3, radius: f32 }

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.windows(2).find(|w| w[0] == k).map(|w| w[1].clone());
    let mut paths = Vec::new();
    let mut i = 1;
    while i < args.len() {
        if args[i].starts_with("--") { i += 2; continue; }
        paths.push(args[i].clone()); i += 1;
    }
    if paths.len() < 2 { return Err("lod_gate LOD0.glb LOD1.glb [..] [--out DIR] [--tol 24] [--max 0.04]".into()); }
    let out = std::path::PathBuf::from(arg("--out").unwrap_or_else(|| "lod_gate".into()));
    let tol: i32 = arg("--tol").and_then(|v| v.parse().ok()).unwrap_or(24);
    let max: f32 = arg("--max").and_then(|v| v.parse().ok()).unwrap_or(0.04);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;

    let mut scene = Scene::default();
    scene.sky = Some(primitives::gradient_sky([0.3, 0.45, 0.7], [0.75, 0.8, 0.85], [0.35, 0.33, 0.3]));
    let ground_m = scene.add_material(Material { tint: [0.35; 3], layer: -1, roughness: 0.9, flags: 0, scale: 1.0, metal: 0.0 });
    let ground = scene.add_mesh(&primitives::cube(ground_m).mesh());
    let mut levels: Vec<Level> = Vec::new();
    for (k, path) in paths.iter().enumerate() {
        let model = assets::gltf::load(&mut scene, path.as_ref())?;
        let at = Vec3::new(k as f32 * APART, 0.0, 0.0);
        // Frame every level by level 0's bounds, as the game sizes the
        // prop: a level that drops a part sticking out (a handle) must
        // not be zoomed differently from its neighbour.
        let (center, radius) = match levels.first() {
            Some(l0) => (l0.center, l0.radius),
            None => ((model.min + model.max) * 0.5, ((model.max - model.min).length() * 0.5).max(0.01)),
        };
        scene.add_instance(ground, Affine3A::from_scale_rotation_translation(Vec3::new(160.0, radius * 0.02, 160.0), Quat::IDENTITY, at + Vec3::new(center.x, model.min.y - radius * 0.01, center.z)));
        scene.add_instance(model.mesh, Affine3A::from_translation(at));
        println!("level {k}: {path}: {} triangles", model.triangles);
        levels.push(Level { path: path.clone(), triangles: model.triangles, center: center + at, radius });
    }

    let gpu = render::Gpu::new()?;
    // Four views per frame (level a and level b from two sides), each
    // rendered at SS times the measured size and box-filtered down: the
    // game sees these props through TAA, so compare anti-aliased pictures.
    const SS: u32 = 2;
    let view = 512u32;
    let size = [view * SS * 2 + 8, view * SS * 2 + 8];
    let mut game = Gate { scene, cameras: Vec::new(), uploaded: false };
    let mut h = Headless::new(&gpu, size, 60.0)?;
    let rects = render::split_rects_with(4, size[0], size[1], game.split());
    let cam = |l: &Level, yaw: f32, px: f32| {
        let d = l.radius * rects[0].3 as f32 / (px * SS as f32 * (FOV * 0.5).tan());
        let dir = Vec3::new(yaw.cos(), 0.35, yaw.sin()).normalize();
        Camera { pos: l.center + dir * d, target: l.center, fov_y: FOV, near: (d - l.radius * 2.0).max(0.01) * 0.5 }
    };

    let mut report = Vec::new();
    let mut switches = Vec::new();
    let mut rejected = false;
    for pair in 0..levels.len() - 1 {
        let (a, b) = (&levels[pair], &levels[pair + 1]);
        let mut rows = Vec::new();
        let mut sheet: Vec<[Vec<u8>; 3]> = Vec::new();
        for &px in &SIZES {
            let mut worst = 0.0f32;
            let mut crops = None;
            for yaws in [[0.6f32, 0.6 + std::f32::consts::PI], [0.6 + std::f32::consts::FRAC_PI_2, 0.6 - std::f32::consts::FRAC_PI_2]] {
                game.cameras = vec![cam(a, yaws[0], px), cam(b, yaws[0], px), cam(a, yaws[1], px), cam(b, yaws[1], px)];
                h.frame(&mut game)?; // settle streaming and per-view state
                let rgba = h.frame(&mut game)?;
                for side in 0..2 {
                    let n = (px * 1.1).ceil() as usize + 2;
                    let ca = downsample(&rgba, size[0], rects[side * 2], n, SS);
                    let cb = downsample(&rgba, size[0], rects[side * 2 + 1], n, SS);
                    let mut cd = vec![0u8; n * n * 4];
                    let mut changed = 0u32;
                    for y in 0..n as i32 {
                        for x in 0..n as i32 {
                            let d = shifted_diff(&ca, &cb, n as i32, x, y).max(shifted_diff(&cb, &ca, n as i32, x, y));
                            if d > tol { changed += 1; }
                            let v = if d > tol { 255 } else { (d * 4).min(200) as u8 };
                            let o = (y as usize * n + x as usize) * 4;
                            cd[o..o + 4].copy_from_slice(&[v, if d > tol { 40 } else { v }, if d > tol { 40 } else { v }, 255]);
                        }
                    }
                    let score = changed as f32 / (std::f32::consts::PI * px * px * 0.25);
                    worst = worst.max(score);
                    if crops.is_none() { crops = Some([ca, cb, cd]); }
                }
            }
            // Triangles each level actually draws at this size (cluster LOD
            // cut, mean of four sides; includes the plate's few).
            let yaws4 = [0.6f32, 0.6 + std::f32::consts::FRAC_PI_2, 0.6 + std::f32::consts::PI, 0.6 - std::f32::consts::FRAC_PI_2];
            let mut drawn = [0u32; 2];
            for (k, l) in [a, b].into_iter().enumerate() {
                game.cameras = yaws4.iter().map(|&y| cam(l, y, px)).collect();
                h.frame(&mut game)?;
                drawn[k] = h.measure(&mut game)?.triangles / 4;
            }
            println!("pair {pair}->{}: {px:>5} px  worst side {worst:.4} {}  drawn {} / {} triangles", pair + 1, if worst <= max { "pass" } else { "FAIL" }, drawn[0], drawn[1]);
            rows.push((px, worst, drawn));
            if let Some(c) = crops { sheet.push(c); }
        }
        // Largest size from which every smaller size passes.
        let mut switch = None;
        for &(px, score, _) in rows.iter().rev() {
            if score <= max { switch = Some(px); } else { break; }
        }
        if switch.is_none() { rejected = true; }
        switches.push(switch);
        let ratio = b.triangles as f32 / a.triangles.max(1) as f32;
        println!("pair {pair}->{}: switch at {} px, triangles x{ratio:.2}", pair + 1, switch.map_or("never".into(), |s| format!("{s}")));
        write_sheet(&out.join(format!("pair{pair}.png")), &sheet)?;
        report.push(format!(
            "{{\"from\":\"{}\",\"to\":\"{}\",\"triangles\":[{},{}],\"switch_px\":{},\"rows\":[{}]}}",
            a.path, b.path, a.triangles, b.triangles, switch.map_or("null".into(), |s| format!("{s}")),
            rows.iter().map(|(p, s, d)| format!("[{p},{s:.4},{},{}]", d[0], d[1])).collect::<Vec<_>>().join(",")));
    }
    std::fs::write(out.join("gate.json"), format!("{{\"tol\":{tol},\"max\":{max},\"pairs\":[{}]}}\n", report.join(","))).map_err(|e| e.to_string())?;
    println!("{}", out.join("gate.json").display());
    // The levels Warp may use (NAME.lods.json beside level 0): each passing
    // level from the size where it and every level before it pass. The
    // first rejected level ends the chain.
    let mut below = f32::INFINITY;
    let mut entries = Vec::new();
    for (k, switch) in switches.iter().enumerate() {
        let Some(s) = switch else { break };
        below = below.min(*s);
        let name = std::path::Path::new(&levels[k + 1].path).file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        entries.push(format!("    {{\"model\": \"{name}\", \"below_px\": {below}}}"));
    }
    std::fs::write(out.join("lods.json"), format!("{{\"levels\": [\n{}\n]}}\n", entries.join(",\n"))).map_err(|e| e.to_string())?;
    println!("{} ({} of {} levels usable)", out.join("lods.json").display(), entries.len(), levels.len() - 1);
    if rejected { return Err("rejected: a level never matches its predecessor, even at the smallest size".into()); }
    Ok(())
}

/// Box-filter an n x n window around the centre of `rect` (at SS times the
/// resolution) down to n x n RGBA.
fn downsample(rgba: &[u8], stride: u32, rect: (u32, u32, u32, u32), n: usize, ss: u32) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    let (x0, y0) = (rect.0 as i64 + rect.2 as i64 / 2 - (n as i64 * ss as i64) / 2, rect.1 as i64 + rect.3 as i64 / 2 - (n as i64 * ss as i64) / 2);
    for y in 0..n {
        for x in 0..n {
            let mut acc = [0u32; 3];
            for sy in 0..ss as i64 {
                for sx in 0..ss as i64 {
                    let (gx, gy) = ((x0 + x as i64 * ss as i64 + sx).clamp(rect.0 as i64, (rect.0 + rect.2 - 1) as i64), (y0 + y as i64 * ss as i64 + sy).clamp(rect.1 as i64, (rect.1 + rect.3 - 1) as i64));
                    let i = ((gy * stride as i64 + gx) * 4) as usize;
                    for c in 0..3 { acc[c] += rgba[i + c] as u32; }
                }
            }
            let o = (y * n + x) * 4;
            for c in 0..3 { out[o + c] = (acc[c] / (ss * ss)) as u8; }
            out[o + 3] = 255;
        }
    }
    out
}

/// Colour difference of `a`'s pixel against its best match within `b`'s 3x3
/// neighbourhood: forgives a one-pixel shift (the cluster cut's own contract,
/// and what TAA blurs in game). Call both ways round.
fn shifted_diff(a: &[u8], b: &[u8], n: i32, x: i32, y: i32) -> i32 {
    let i = ((y * n + x) * 4) as usize;
    let mut best = i32::MAX;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (qx, qy) = (x + dx, y + dy);
            if qx < 0 || qy < 0 || qx >= n || qy >= n { continue; }
            let j = ((qy * n + qx) * 4) as usize;
            best = best.min((0..3).map(|c| (a[i + c] as i32 - b[j + c] as i32).abs()).max().unwrap_or(0));
        }
    }
    best
}

/// One row per size: level a, level b, difference (red: over tolerance),
/// each crop scaled to a fixed 128 px cell so small sizes stay readable.
fn write_sheet(path: &std::path::Path, rows: &[[Vec<u8>; 3]]) -> Result<(), String> {
    let cell = 128usize;
    let (w, hgt) = (cell * 3, cell * rows.len().max(1));
    let mut img = vec![30u8; w * hgt * 4];
    for (r, crops) in rows.iter().enumerate() {
        for (c, crop) in crops.iter().enumerate() {
            let n = ((crop.len() / 4) as f64).sqrt() as usize;
            if n == 0 { continue; }
            for y in 0..cell {
                for x in 0..cell {
                    let (sx, sy) = (x * n / cell, y * n / cell);
                    let s = (sy * n + sx) * 4;
                    let d = (((r * cell + y) * w) + c * cell + x) * 4;
                    img[d..d + 4].copy_from_slice(&crop[s..s + 4]);
                }
            }
        }
    }
    render::write_png(path, w as u32, hgt as u32, &img)
}
