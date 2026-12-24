//! The upper eyelid of a close-up head. The body's own ends in an edge a
//! millimetre high from which the skin runs straight on to the brow: an open
//! eye looked like a hole cut in a mask. A lid lies on the ball of the eye
//! for some millimetres, turns in at a crease and leaves the rest of its skin
//! folded over that.
use super::warp_skin::{hash, smooth, unit, FACE, METRES};
use glam::{Vec3, Vec3Swizzles};
use render::humans::BodyVertex;

/// Rows of the skin across the upper lid, by their number among the skin's
/// vertices, which everyone shares. Each runs from the back of the lid over
/// its edge (`EDGE`) up to skin that stays; they go from the nose outward.
const COLUMNS: [[[u16; 8]; 12]; 2] = [
    [
        [915, 916, 75, 74, 71, 70, 109, 114],
        [914, 913, 68, 67, 66, 65, 113, 115],
        [960, 926, 64, 63, 62, 61, 106, 116],
        [961, 929, 60, 59, 58, 57, 105, 179],
        [990, 910, 54, 53, 56, 55, 104, 178],
        [898, 899, 2, 3, 6, 7, 103, 184],
        [897, 896, 1, 0, 5, 4, 102, 181],
        [957, 908, 909, 8, 9, 10, 101, 175],
        [967, 906, 907, 13, 11, 12, 100, 107],
        [977, 904, 905, 16, 14, 15, 99, 108],
        [985, 900, 901, 19, 17, 18, 98, 171],
        [953, 903, 902, 22, 20, 21, 97, 165],
    ],
    [
        [2528, 2527, 1742, 1743, 1738, 1739, 1776, 1782],
        [2529, 2526, 1735, 1734, 1733, 1732, 1780, 1781],
        [2575, 2539, 1731, 1730, 1729, 1728, 1773, 1783],
        [2574, 2542, 1727, 1726, 1725, 1724, 1772, 1840],
        [2604, 2523, 1721, 1720, 1723, 1722, 1771, 1841],
        [2511, 2510, 1669, 1668, 1673, 1672, 1770, 1845],
        [2512, 2509, 1670, 1667, 1674, 1671, 1769, 1843],
        [2571, 2521, 2522, 1675, 1676, 1677, 1768, 1837],
        [2581, 2519, 2520, 1680, 1678, 1679, 1767, 1775],
        [2591, 2517, 2518, 1683, 1681, 1682, 1766, 1774],
        [2599, 2513, 2516, 1686, 1684, 1685, 1765, 1833],
        [2568, 2514, 2515, 1689, 1687, 1688, 1764, 1826],
    ],
];
const EDGE: usize = 2;
/// How far beyond the body's own shape a face at rest opens its eyes, as a
/// share of what closes them (warp_human `expression`).
pub(super) const OPEN: f32 = 0.36;
/// How much of a lid is left towards its ends.
const FULL: [f32; 12] = [0.05, 0.25, 0.55, 0.85, 1., 1., 1., 1., 0.85, 0.6, 0.35, 0.15];

/// The rims of the lower lids, three rows of the skin's vertices from the
/// inner corner outward.
const LOWER: [[u16; 12]; 6] = [
    [973, 972, 963, 946, 945, 1280, 950, 949, 983, 982, 975, 965],
    [921, 918, 925, 922, 927, 1282, 933, 930, 937, 934, 941, 938],
    [920, 919, 924, 923, 928, 1283, 932, 931, 936, 935, 940, 939],
    [2586, 2587, 2577, 2559, 2560, 2881, 2563, 2564, 2596, 2597, 2589, 2579],
    [2532, 2531, 2536, 2535, 2540, 2882, 2544, 2543, 2548, 2547, 2552, 2551],
    [2533, 2534, 2537, 2538, 2541, 2883, 2545, 2546, 2549, 2550, 2553, 2554],
];

/// The edges between vertices of the skin that run along the lids: three to
/// four millimetres each on the body, so that an eye had a cornered outline.
pub(super) fn along() -> Vec<(u32, u32)> {
    let upper = COLUMNS.iter().flat_map(|side| side.windows(2).flat_map(|c| (1..8).map(|row| (c[0][row], c[1][row])).collect::<Vec<_>>()));
    let lower = LOWER.iter().flat_map(|row| row.windows(2).map(|e| (e[0], e[1])));
    upper.chain(lower).map(|(a, b)| (u32::from(a.min(b)), u32::from(a.max(b)))).collect()
}

fn numbers(body: &[BodyVertex]) -> Vec<usize> {
    (0..body.len()).filter(|&i| body[i].material == FACE).collect()
}

/// The front edge of the right or left upper lid, on which its lashes stand,
/// from the nose outward: where it is and how far it travels when the eye
/// closes, metres from between the eyes.
pub(super) fn edge(body: &[BodyVertex], eyes: Vec3, left: bool) -> Vec<(Vec3, Vec3)> {
    let skin = numbers(body);
    COLUMNS[usize::from(left)][1..11].iter().map(|column| {
        let v = &body[skin[column[EDGE] as usize]];
        ((v.position - eyes) * METRES, v.lid_closure * METRES)
    }).collect()
}

/// A low brow or an old one lets its skin hang over the edge of the lid, and
/// the lashes would come out through it: lift it until `need` metres of lid
/// and fold fit between that edge and the skin that stays.
fn make_room(body: &[BodyVertex], at: &mut [Vec3], eyes: Vec3, columns: &[[u16; 8]; 12], skin: &[usize], need: f32) {
    let place = |k: u16, at: &[Vec3]| (at[skin[k as usize]] - eyes) * METRES;
    let mut lack: Vec<(f32, f32, f32)> = columns.iter().zip(FULL).map(|(c, full)| {
        let (edge, top) = (place(c[EDGE], at), place(c[7], at));
        (top.x, top.y, (need - (top.y - edge.y.min(place(c[1], at).y))).max(0.) * full)
    }).collect();
    for _ in 0..2 {
        for i in 1..lack.len() - 1 {
            lack[i].2 = (lack[i - 1].2 + 2. * lack[i].2 + lack[i + 1].2) * 0.25;
        }
    }
    let side = lack[0].0.signum();
    for (_, at) in body.iter().zip(at.iter_mut()).filter(|(v, _)| matches!(v.material, FACE | 13) && v.lid_closure == Vec3::ZERO) {
        let p = (*at - eyes) * METRES;
        if p.x * side < 0. || p.z < -0.005 || p.y.abs() > 0.04 {
            continue;
        }
        let Some((y, lack)) = lack.windows(2).find_map(|w| {
            let t = (p.x - w[0].0) / (w[1].0 - w[0].0);
            (0. ..=1.).contains(&t).then(|| (w[0].1 + (w[1].1 - w[0].1) * t, w[0].2 + (w[1].2 - w[0].2) * t))
        }) else { continue };
        // All of it at the lid, none at the top of the brow.
        let up = smooth(y - 0.004, y - 0.001, p.y) * smooth(y + 0.018, y, p.y);
        at.y += lack * up / METRES;
    }
}

/// Give the upper lids of a body whose vertices are `at` their form, as they
/// are at rest: `OPEN` further than on the body. Shut they stay as they were:
/// what a point moves here, its travel makes good.
pub(super) fn form(body: &mut [BodyVertex], at: &mut [Vec3], eyes: Vec3, seed: u32, age: f32, asked: &super::Features) {
    let skin = numbers(body);
    let ridden = asked.eye_size.unwrap_or(0.) * 0.34 + asked.eye_open_middle.unwrap_or(0.) * 0.17;
    for (left, columns) in COLUMNS.iter().enumerate() {
        // Over the middle of the eye, metres.
        let mut middle = [0f32; 3];
        let mine = |v: &BodyVertex| (v.position.x > eyes.x) == (left == 1);
        for c in &columns[4..7] {
            let k = skin[c[EDGE] as usize];
            middle[0] += (at[k].y - eyes.y) * METRES / 3.;
            middle[1] -= body[k].lid_closure.y * METRES / 3.;
        }
        let (lo, hi) = body.iter().zip(at.iter()).filter(|(v, _)| v.material == 6 && mine(v)).fold((f32::MAX, f32::MIN), |(lo, hi), (_, p)| (lo.min(p.y), hi.max(p.y)));
        middle[2] = ((lo + hi) * 0.5 - eyes.y) * METRES;
        let [edge, travel, pupil] = middle;
        // A lid rests on the top of the iris, whose edge lies 5.8 mm over the
        // pupil: white above it is a stare. People differ less in that than
        // in the shape of their eyes.
        let more = ridden * travel;
        let high = edge + OPEN * travel - pupil;
        let rest = 0.0044 + more + 0.15 * (high - more - 0.0060);
        let open = (rest + pupil - edge) / travel.max(0.001);
        for (v, at) in body.iter_mut().zip(at.iter_mut()).filter(|(v, _)| v.lid_closure != Vec3::ZERO) {
            if mine(v) {
                *at -= v.lid_closure * open;
                v.lid_closure *= 1. + open;
            }
        }
    }
    let hood = asked.eyelids.unwrap_or_else(|| 1.3 * (unit(hash(seed ^ 0x429)) - 0.5));
    for (left, columns) in COLUMNS.iter().enumerate() {
        let ball: Vec<Vec3> = body.iter().zip(at.iter()).filter(|(v, _)| v.material == 6 && (v.position.x > eyes.x) == (left == 1)).map(|(_, p)| *p).collect();
        let (lo, hi) = ball.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let centre = ((lo + hi) * 0.5 - eyes) * METRES;
        // How far off the ball lies that way: old ones bulge.
        let rays: Vec<Vec3> = ball.iter().map(|p| (*p - eyes) * METRES - centre).filter(|p| p.z > 0.).collect();
        let ball = |way: Vec3| {
            let way = way.normalize_or(Vec3::Z);
            let (sum, all) = rays.iter().fold((0., 0.), |(sum, all), p| {
                let w = (-p.normalize_or(Vec3::Z).distance_squared(way) / (2. * 0.2 * 0.2)).exp();
                (sum + w * p.length(), all + w)
            });
            sum / f32::max(all, 1e-6)
        };
        make_room(body, at, eyes, columns, &skin, 0.0062 * (1. - 0.45 * hood.max(0.) - 0.30 * age.clamp(0., 1.)));
        let old: Vec<[Vec3; 8]> = columns.iter().map(|c| c.map(|k| (at[skin[k as usize]] - eyes) * METRES)).collect();
        // The edge has steps: a curve from corner to corner.
        // Some shapes of face roll it up in front of the eye, and what then
        // hangs lowest is the back of the lid.
        let mut edge: Vec<Vec3> = old.iter().zip(FULL).map(|(c, full)| {
            let mut e = c[EDGE];
            e.y = e.y.min(c[1].y + 0.0001);
            let way = e - centre;
            let off = way.length() - ball(way);
            c[EDGE].lerp(centre + way.normalize_or(Vec3::Z) * (way.length() - off + off.clamp(0.0006, 0.0012)), full)
        }).collect();
        for _ in 0..2 {
            edge = (0..edge.len()).map(|i| if i == 0 || i + 1 == edge.len() { edge[i] } else { (edge[i - 1] + edge[i] * 2. + edge[i + 1]) * 0.25 }).collect();
        }
        for (i, column) in columns.iter().enumerate() {
            let (full, was, e) = (FULL[i], &old[i], edge[i]);
            let top = was[7];
            // How much of the lid shows, along the ball.
            let room = (top.y - e.y).max(0.);
            let shows = (0.0030 * (1. - 0.75 * hood.max(0.) - 0.35 * hood.min(0.))).min(0.60 * room);
            // A point of the lid: up from its edge over the ball, and off it.
            let on = |up: f32, off: f32| {
                let from = e - centre;
                let r = from.yz().length();
                let (s, c) = (up / r).sin_cos();
                let way = glam::Vec2::new(from.y * c + from.z * s, from.z * c - from.y * s) / r;
                let across = e.x + (top.x - e.x) * (up / room.max(0.001)).min(1.);
                Vec3::new(across, centre.y + way.x * (r + off), centre.z + way.y * (r + off))
            };
            let crease = on(shows, -0.0004);
            let fold = on(shows * 0.97, 0.0010 + 0.0004 * hood);
            let to = [
                // The back rises a little, or it shows below the edge.
                was[0].with_y(was[0].y.max(e.y + 0.0004)),
                (e + Vec3::new(was[1].x - was[2].x, 0.0002, -0.0012)).lerp(was[1], 0.2),
                e,
                on(shows * 0.5, 0.0002),
                crease,
                fold,
                fold.lerp(top, 0.5) + Vec3::Z * 0.0003,
                top,
            ];
            for (row, (&k, to)) in column.iter().zip(to).enumerate() {
                let k = skin[k as usize];
                let full = if row == EDGE { 1. } else { full };
                let to = at[k].lerp(to / METRES + eyes, full);
                if body[k].lid_closure != Vec3::ZERO {
                    body[k].lid_closure += at[k] - to;
                }
                at[k] = to;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lids_rest_on_the_iris_and_shut_where_they_did() {
        for seed in 0..12u64 {
            let person = render::humans::Instance::person(seed, Vec3::ZERO, 0., &Default::default());
            let (mut body, _) = person.fitted_mesh(false);
            let eyes = super::super::warp_human::eye_midpoint(&body);
            let shut = |body: &[BodyVertex], at: &[Vec3]| body.iter().zip(at).map(|(v, p)| *p + v.lid_closure).collect::<Vec<_>>();
            let mut at: Vec<Vec3> = body.iter().map(|v| v.position).collect();
            let was = shut(&body, &at);
            form(&mut body, &mut at, eyes, seed as u32 * 7919, 0.1 * (seed % 8) as f32, &Default::default());
            for ((v, was), now) in body.iter().zip(was).zip(shut(&body, &at)) {
                assert!(v.lid_closure == Vec3::ZERO || now.distance(was) < 1e-5, "{seed}: a shut lid moved");
            }
            for (v, p) in body.iter_mut().zip(at) {
                v.position = p;
            }
            for left in [false, true] {
                let ball: Vec<f32> = body.iter().filter(|v| v.material == 6 && (v.position.x > eyes.x) == left).map(|v| v.position.y).collect();
                let pupil = (0.5 * (ball.iter().fold(f32::MAX, |a, b| a.min(*b)) + ball.iter().fold(f32::MIN, |a, b| a.max(*b))) - eyes.y) * METRES;
                let edge = edge(&body, eyes, left);
                let high = edge[4].0.y - pupil;
                assert!((0.0028..0.0058).contains(&high), "{seed}: lid {high} over the pupil");
                assert!(edge.iter().all(|(_, travel)| travel.y < 0.), "{seed}: a lash that stays when the eye shuts");
            }
        }
    }
}
