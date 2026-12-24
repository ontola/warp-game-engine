//! Cut vinyl graphics for the timing controls and spectator boards. Metres
//! throughout. One material batch per colour, no per-sign texture pages.
use super::roadside_model::Model;
use glam::{Vec2, Vec3};
use render::cluster::Vertex;

type Stroke = [f32; 4];

// Condensed, angular lettering laid out on a 6 x 10 drafting grid.
fn strokes(ch: u8) -> &'static [Stroke] {
    match ch {
        b'S' => &[
            [0., 9., 6., 9.],
            [1., 9., 1., 5.],
            [0., 5., 6., 5.],
            [5., 5., 5., 1.],
            [0., 1., 6., 1.],
        ],
        b'T' => &[[0., 9., 6., 9.], [3., 9., 3., 0.]],
        b'A' => &[
            [0.9, 0., 0.9, 8.9],
            [0., 9., 6., 9.],
            [5.1, 9., 5.1, 0.],
            [1., 4.7, 5., 4.7],
        ],
        b'R' | b'P' => &[
            [1., 0., 1., 10.],
            [1., 9., 6., 9.],
            [5., 9., 5., 4.9],
            [1., 5., 6., 5.],
        ],
        b'F' => &[[1., 0., 1., 10.], [1., 9., 6., 9.], [1., 5., 5., 5.]],
        b'I' => &[[3., 0., 3., 10.]],
        b'N' => &[
            [0.9, 0., 0.9, 10.],
            [0.9, 9.5, 5.1, 0.5],
            [5.1, 10., 5.1, 0.],
        ],
        b'H' => &[[1., 0., 1., 10.], [5., 0., 5., 10.], [1., 5., 5., 5.]],
        b'W' => &[
            [0.4, 10., 1.15, 0.],
            [1.15, 0., 3., 5.8],
            [3., 5.8, 4.85, 0.],
            [4.85, 0., 5.6, 10.],
        ],
        _ => unreachable!("unsupported race lettering"),
    }
}

fn label(m: &mut Model, mat: u32, text: &[u8], z: f32, origin: Vec2, baseline: Vec2, height: f32) {
    let dir = baseline.normalize();
    let up = dir.perp();
    let unit = baseline.length() / (text.len() as f32 * 8.0 - 2.0);
    for (i, &ch) in text.iter().enumerate() {
        let map = |p: Vec2| {
            let slant = (p.y - 5.) * 0.145;
            (origin + dir * (unit * (i as f32 * 8. + p.x + slant)) + up * (height * p.y * 0.1))
                .to_array()
        };
        let mut line = |[x, y, u, v]: Stroke| {
            let a = Vec2::new(x, y);
            let b = Vec2::new(u, v);
            let w = (b - a).normalize().perp() * 0.94;
            m.panel(mat, z, [a - w, b - w, b + w, a + w].map(map));
        };
        for &s in strokes(ch) {
            line(s);
        }
        if ch == b'R' {
            line([3.1, 5., 5.3, 0.3]);
        }
    }
}

pub(super) fn tower(m: &mut Model, finish: bool, [ink, ivory, red, amber, steel]: [u32; 5]) {
    // Steel corner posts flank a taut printed sleeve. The top stays open
    // above the road, clear of the chase camera and jumping cars.
    m.block(ink, [0., -0.045, 0.], [1.22, 0.94, 0.74]);
    m.block(steel, [0., 0.43, 0.], [1.16, 0.10, 0.68]);
    for x in [-0.533, 0.533] {
        for z in [-0.225, 0.225] {
            m.block(steel, [x, 2.29, z], [0.054, 3.72, 0.054]);
        }
    }
    let accent = if finish { ink } else { red };
    m.block(accent, [0., 2.245, 0.], [1.012, 3.51, 0.426]);
    m.block(ink, [0., 4.075, 0.], [1.15, 0.15, 0.56]);
    m.block(red, [0., 4.16, 0.], [1.18, 0.044, 0.58]);
    for y in [0.59, 3.55] {
        m.block(ink, [0., y, 0.], [1.14, 0.145, 0.55]);
        m.block(amber, [0., y + 0.006, 0.281], [0.96, 0.037, 0.016]);
    }
    for x in [-0.46, 0.46] {
        m.block(
            if finish { red } else { ivory },
            [x, 2.07, 0.217],
            [0.049, 2.80, 0.014],
        );
    }
    label(
        m,
        ivory,
        if finish { b"FINISH" } else { b"START" },
        0.226,
        Vec2::new(0.302, 0.785),
        Vec2::Y * 2.56,
        0.604,
    );
    if finish {
        for i in 0..6 {
            let x = -0.5 + i as f32 / 6.;
            let y = 3.64 + (i % 2) as f32 * 0.176;
            m.panel(
                ivory,
                0.223,
                [
                    [x, y],
                    [x + 0.167, y],
                    [x + 0.167, y + 0.176],
                    [x, y + 0.176],
                ],
            );
        }
    } else {
        for x in [-0.46, 0.46] {
            m.panel(
                ivory,
                0.223,
                [[x, 3.65], [0., 3.82], [0., 3.995], [x, 3.83]],
            );
        }
    }
}

pub(super) fn feather(m: &mut Model, ink: u32, ivory: u32, red: u32, steel: u32) {
    m.block(ink, [0., 1.72, 0.], [0.058, 3.96, 0.058]);
    for y in [0.25, 0.81, 3.61] {
        m.block(steel, [0., y, 0.], [0.071, 0.095, 0.071]);
    }
    // Camber with a small twist. Share the edge of each cloth band with
    // the next, including the seam that follows the curved outer hem.
    let mut last = [[0., 0.81], [0.77, 1.10]];
    let point = |edge: [[f32; 2]; 2], t: f32| {
        let [x, y] = Vec2::from(edge[0]).lerp(Vec2::from(edge[1]), t).to_array();
        let phase = t * 4.85 + y * 1.6;
        Vec3::new(x, y, x * (0.092 * phase.sin() + 0.078))
    };
    for (mat, y, x, tip) in [
        (ink, 1.30, 0.81, 1.60),
        (ivory, 1.42, 0.82, 1.72),
        (red, 2.14, 0.82, 2.44),
        (ivory, 2.36, 0.82, 2.66),
        (red, 2.47, 0.82, 2.77),
        (ivory, 2.57, 0.82, 2.87),
        (red, 3.03, 0.8, 3.19),
        (red, 3.32, 0.70, 3.37),
        (red, 3.51, 0.55, 3.52),
        (red, 3.62, 0.35, 3.62),
        (red, 3.68, 0.11, 3.68),
    ] {
        let edge = [[0., y], [x, tip]];
        let part = m.paint(mat);
        for i in 0..5 {
            let a = i as f32 * 0.2;
            let b = (i + 1) as f32 * 0.2;
            let corners = [
                point(last, a),
                point(last, b),
                point(edge, b),
                point(edge, a),
            ];
            let n = (corners[1] - corners[0])
                .cross(corners[3] - corners[0])
                .normalize();
            let base = part.vertices.len() as u32;
            part.vertices.extend(corners.map(|p| Vertex {
                pos: p.to_array(),
                normal: n.to_array(),
                uv: [0., 0.],
            }));
            part.indices
                .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        last = edge;
    }
}

pub(super) fn board([ink, ivory, red]: [u32; 3], dark: bool) -> Model {
    // Low folding board. The two feet are inside the loose body's limits.
    let mut m = Model::default();
    for x in [-0.84, 0.84] {
        m.block(ink, [x, 0.07, 0.], [0.17, 0.14, 0.46]);
        m.block(ink, [x, 0.33, 0.], [0.072, 0.58, 0.11]);
    }
    let (base, lettering) = if dark { (ink, ivory) } else { (ivory, ink) };
    m.block(base, [0., 0.515, 0.], [2.5, 0.75, 0.105]);
    label(
        &mut m,
        lettering,
        b"WARP",
        0.061,
        Vec2::new(-0.65, 0.305),
        Vec2::X * 1.32,
        0.42,
    );
    for x in [-1.23, 0.79] {
        for j in 0..2 {
            let x = x + j as f32 * 0.185;
            m.panel(
                red,
                0.061,
                [
                    [x, 0.14],
                    [x + 0.122, 0.14],
                    [x + 0.278, 0.89],
                    [x + 0.156, 0.89],
                ],
            );
        }
    }
    m
}
