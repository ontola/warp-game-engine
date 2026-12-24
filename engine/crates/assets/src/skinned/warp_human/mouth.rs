//! The mouth of a close-up face. The hm08 head is open between the lips and
//! has nothing behind them: this finds the rim of the lips, says how each
//! point of the face goes with the jaw (the upper lip stays where it is) and
//! builds what is seen behind it: the inside of the cheeks, teeth, a tongue.
use super::*;
use std::collections::HashMap;

const LINING: u32 = 45;
const DEEP: u32 = 46;
pub(super) const TEETH: u32 = 47;
const TONGUE: u32 = 48;

pub(super) fn finish(surface: &mut Surface, tag: u32, age: f32, teeth: Option<Vec3>) {
    let (tint, roughness) = match tag {
        LINING => (Vec3::new(0.40, 0.13, 0.11), 0.85),
        DEEP => (Vec3::new(0.15, 0.035, 0.03), 0.95),
        // Every light in the renderer comes from outside, so what stands
        // in the shade of the lips is painted darker and duller than it is.
        // Enamel wears down to the yellower dentine.
        TEETH if teeth.is_some() => (0.8 * Vec3::from_array(teeth.unwrap().to_array().map(crate::skinned::srgb_to_linear)), 0.3),
        TEETH => (Vec3::new(0.71, 0.66, 0.58).lerp(Vec3::new(0.61, 0.51, 0.36), 0.8 * age), 0.3),
        TONGUE => (Vec3::new(0.60, 0.22, 0.18), 0.8),
        _ => return,
    };
    let m = &mut surface.material;
    m.albedo = tint.extend(1.).into();
    m.roughness = roughness;
    // No enamel is as yellow as gold: that is a metal. Rubbed dull, or its
    // flat front mirrors nothing but the ground, and as pale as gold is.
    if let (TEETH, Some(c)) = (tag, teeth) {
        use crate::skinned::warp_skin::smooth;
        let c = Vec3::from_array(c.to_array().map(crate::skinned::srgb_to_linear));
        let most = c.max_element().max(1e-3);
        let metal = smooth(0.6, 0.8, 1. - c.min_element() / most) * smooth(0.15, 0.35, most);
        let gold = 0.95 * (c / most).lerp(Vec3::ONE, 0.12);
        m.albedo = tint.lerp(gold, metal).extend(1.).into();
        m.metallic = 0.8 * metal;
        m.roughness += 0.2 * metal;
    }
}

pub(super) struct Mouth {
    eyes: Vec3,
    /// The rim of the upper and the lower lip from the right corner to the
    /// left one, both with the corners: a body vertex and its place, metres
    /// from the eyes.
    upper: Vec<(usize, Vec3)>,
    lower: Vec<(usize, Vec3)>,
    /// Welded points that belong to the lower lip or the chin.
    below: HashMap<IVec3, bool>,
    chin_drop: f32,
    /// The lower rim as a plain arc: height at the middle, slope, bend.
    arc: [f32; 3],
}

fn key(p: Vec3) -> IVec3 {
    (p * 50000.).round().as_ivec3()
}

fn across(rim: &[(usize, Vec3)], x: f32) -> Vec3 {
    let at = rim.partition_point(|r| r.1.x < x).clamp(1, rim.len() - 1);
    let (a, b) = (rim[at - 1].1, rim[at].1);
    a.lerp(b, ((x - a.x) / (b.x - a.x).max(1e-6)).clamp(0., 1.))
}

/// Least squares fit of `y = a + b x + c x^2`.
fn arc(points: impl Iterator<Item = Vec3>) -> [f32; 3] {
    let (mut m, mut v) = (Mat3::ZERO, Vec3::ZERO);
    for p in points {
        // In centimetres, to keep the sums of one size.
        let row = Vec3::new(1., p.x * 100., p.x * p.x * 10000.);
        m += Mat3::from_cols(row * row.x, row * row.y, row * row.z);
        v += row * p.y;
    }
    if m.determinant().abs() < 1e-6 {
        return [0.; 3];
    }
    let [a, b, c] = (m.inverse() * v).to_array();
    [a, b * 100., c * 10000.]
}

impl Mouth {
    pub fn of(body: &[BodyVertex], indices: &[u32], caricature: u8) -> Option<Self> {
        let eyes = eye_midpoint(body);
        let metres = |i: usize| (body[i].position - eyes) * warp_skin::METRES;
        let (mut middle, mut weight) = (Vec3::ZERO, 0.);
        for (i, v) in body.iter().enumerate().filter(|(_, v)| v.material == warp_skin::FACE && v.expression[0] > 0.75) {
            middle += metres(i) * v.expression[0];
            weight += v.expression[0];
        }
        if weight == 0. {
            return None;
        }
        let middle = middle / weight;
        let near: Vec<[usize; 3]> = indices.chunks_exact(3)
            .map(|t| [0, 1, 2].map(|k| t[k] as usize))
            .filter(|t| body[t[0]].material == warp_skin::FACE && metres(t[0]).distance(middle) < 0.055)
            .collect();
        // The rim: edges with a triangle on one side only.
        let mut edges: HashMap<[[i32; 3]; 2], (u32, usize, usize)> = HashMap::new();
        for t in &near {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let mut ends = [key(body[a].position).to_array(), key(body[b].position).to_array()];
                ends.sort();
                edges.entry(ends).or_insert((0, a, b)).0 += 1;
            }
        }
        let mut next: HashMap<IVec3, usize> = HashMap::new();
        for &(count, a, b) in edges.values() {
            if count == 1 {
                next.insert(key(body[a].position), b);
            }
        }
        // That is also the outline of the part looked at, and more: the rim
        // is the closed line that stays nearest the middle of the lips.
        let mut starts: Vec<usize> = next.values().copied().filter(|&v| metres(v).distance(middle) < 0.022).collect();
        starts.sort();
        let reach = |rim: &[usize]| rim.iter().map(|&v| metres(v).distance(middle)).fold(0., f32::max);
        let rim = starts.into_iter().filter_map(|start| {
            let mut rim = vec![start];
            while let Some(&v) = next.get(&key(body[rim[rim.len() - 1]].position)) {
                if key(body[v].position) == key(body[start].position) {
                    return (rim.len() >= 12).then_some(rim);
                }
                if rim.len() > next.len() {
                    return None;
                }
                rim.push(v);
            }
            None
        }).min_by(|a, b| reach(a).total_cmp(&reach(b)))?;
        let mut rim: Vec<_> = rim.into_iter().map(|v| (v, metres(v))).collect();
        let start = (0..rim.len()).max_by(|&a, &b| rim[a].1.x.total_cmp(&rim[b].1.x))?;
        rim.rotate_left(start);
        // From the left corner round to it again, by way of the right one.
        let right = (0..rim.len()).min_by(|&a, &b| rim[a].1.x.total_cmp(&rim[b].1.x))?;
        let mut one: Vec<_> = rim[..=right].iter().rev().copied().collect();
        let mut other: Vec<_> = rim[right..].to_vec();
        other.push(rim[0]);
        let height = |rim: &[(usize, Vec3)]| rim.iter().map(|r| r.1.y).sum::<f32>() / rim.len() as f32;
        if height(&one) < height(&other) {
            std::mem::swap(&mut one, &mut other);
        }
        let (upper, lower) = (one, other);
        // Which lip a point belongs to: the one it is nearer to over the
        // skin (the slit is not skin).
        let mut links: HashMap<IVec3, Vec<(IVec3, f32)>> = HashMap::new();
        for t in &near {
            for k in 0..3 {
                let (a, b) = (body[t[k]].position, body[t[(k + 1) % 3]].position);
                links.entry(key(a)).or_default().push((key(b), a.distance(b)));
                links.entry(key(b)).or_default().push((key(a), a.distance(b)));
            }
        }
        let mut reached: HashMap<IVec3, (f32, bool)> = HashMap::new();
        let mut open = Vec::new();
        for (rim, low) in [(&upper, false), (&lower, true)] {
            for r in &rim[1..rim.len() - 1] {
                reached.insert(key(body[r.0].position), (0., low));
                open.push(key(body[r.0].position));
            }
        }
        while !open.is_empty() {
            for at in std::mem::take(&mut open) {
                let (far, low) = reached[&at];
                for &(to, step) in &links[&at] {
                    if reached.get(&to).is_none_or(|r| far + step < r.0 - 1e-6) {
                        reached.insert(to, (far + step, low));
                        open.push(to);
                    }
                }
            }
        }
        let below = reached.into_iter().map(|(k, r)| (k, r.1)).collect();
        let chin_drop = f32::from(caricature) / 255. * portrait::CHIN_DROP_MM / (1000. * warp_skin::METRES);
        let corner = 0.5 * (lower[lower.len() - 1].1.x - lower[0].1.x);
        let arc = arc(lower.iter().map(|r| r.1).filter(|p| p.x.abs() < 0.75 * corner));
        Some(Self { eyes, upper, lower, below, chin_drop, arc })
    }

    /// Bring parted lips together at rest: a head whose lips were sculpted
    /// or have aged showed a white line of teeth. Both lips give half,
    /// easing out over a centimetre.
    pub fn close(&self, body: &mut [BodyVertex]) {
        for v in body.iter_mut().filter(|v| v.material == warp_skin::FACE) {
            let p = (v.position - self.eyes) * warp_skin::METRES;
            let Some(&low) = self.below.get(&key(v.position)) else { continue };
            if p.x <= self.lower[0].1.x || p.x >= self.lower[self.lower.len() - 1].1.x {
                continue;
            }
            let (upper, lower) = (across(&self.upper, p.x), across(&self.lower, p.x));
            let gap = (upper.y - lower.y).max(0.);
            let own = if low { lower } else { upper };
            let ease = 1. - ramp(0.001, 0.011, p.distance(own));
            v.position.y += if low { 0.5 } else { -0.5 } * gap * ease / warp_skin::METRES;
        }
    }

    /// Take out the plain pocket the hm08 head has behind its lips, in the
    /// colour of the skin and still when the jaw drops.
    pub fn clear(&self, body: &[BodyVertex], indices: &mut Vec<u32>) {
        const BODY: u32 = 4;
        let skin: Vec<[u32; 3]> = indices.chunks_exact(3).filter(|t| body[t[0] as usize].material == BODY).map(|t| [t[0], t[1], t[2]]).collect();
        let at = |i: u32| key(body[i as usize].position);
        let mut around: HashMap<IVec3, Vec<usize>> = HashMap::new();
        for (n, t) in skin.iter().enumerate() {
            t.iter().for_each(|&i| around.entry(at(i)).or_default().push(n));
        }
        let mut open: Vec<IVec3> = self.upper.iter().chain(&self.lower).map(|r| key(body[r.0].position)).collect();
        let mut pocket = std::collections::HashSet::new();
        while let Some(p) = open.pop() {
            for n in around.remove(&p).into_iter().flatten() {
                pocket.insert(skin[n]);
                open.extend(skin[n].map(at));
            }
        }
        // A head that is one piece with it keeps it.
        if pocket.len() * 4 > skin.len() {
            return;
        }
        *indices = indices.chunks_exact(3).filter(|t| !pocket.contains(*t)).flatten().copied().collect();
    }

    /// How far the point at `position` (normalized units) goes with the jaw
    /// in speech. The chin and the middle of the lower lip drop, the middle
    /// of the upper lip and what is above it stay. The corners go almost
    /// half the way and take the ends of both lips along, so that the mouth opens
    /// round and the skin beside it gives over a couple of centimetres.
    pub fn jaw(&self, position: Vec3) -> f32 {
        const CORNER: f32 = 0.42;
        let p = (position - self.eyes) * warp_skin::METRES;
        let line = 0.5 * (across(&self.upper, p.x).y + across(&self.lower, p.x).y);
        let below = self.below.get(&key(position)).copied().filter(|_| (p.y - line).abs() < 0.03).unwrap_or(p.y < line);
        let corner = if p.x < 0. { -self.upper[0].1.x } else { self.upper[self.upper.len() - 1].1.x };
        let aside = (p.x.abs() / corner.max(1e-4)).min(1.).powf(2.6);
        // By way of the corners parts of the chin lie nearer the upper lip:
        // well below the mouth all goes with the jaw.
        let low = if below { ramp(line + 0.010, line + 0.002, p.y) } else { ramp(line - 0.002, line - 0.010, p.y) };
        let lower = {
            // Closed, the lower lip follows the peak of the upper one. Open,
            // it is a plain arc: what dips below that drops less.
            let [a, b, c] = self.arc;
            let dip = (across(&self.lower, p.x).y - (a + b * p.x + c * p.x * p.x)) / -JAW_TRAVEL.y;
            let even = 1. + if a == 0. { 0. } else { dip.clamp(-0.3, 0.) } * ramp(-0.018, -0.002, p.y - line);
            let held = (1. - CORNER) * aside * ramp(line - 0.022, line, p.y);
            (1. - held) * (1. + (even - 1.) * (1. - aside))
        };
        let upper = CORNER * aside * ramp(line + 0.024, line, p.y);
        let drop = upper + (lower - upper) * low;
        let q = position;
        drop * ramp(0.838 - self.chin_drop, 0.860 - self.chin_drop, q.y) * ramp(0.015, 0.046, q.z) * ramp(0.037, 0.014, q.x.abs())
    }

    /// Add the inside of the mouth; returns how far each new vertex goes
    /// with the jaw.
    pub fn build(&self, body: &mut Vec<BodyVertex>, indices: &mut Vec<u32>) -> Vec<f32> {
        let mut inside = Inside { eyes: self.eyes, body, indices, jaw: Vec::new() };
        let last = self.upper.len() - 1;
        let (left, right) = (self.upper[last].1, self.upper[0].1);
        let middle = 0.5 * (across(&self.upper, 0.).lerp(across(&self.lower, 0.), 0.5) + left.lerp(right, 0.5));
        let half = 0.5 * (left.x - right.x);
        // The cheeks from the inside: the rim of the lips, wider behind the
        // teeth, and dark where it narrows to the throat.
        let ring: Vec<_> = self.upper.iter().map(|r| (*r, 1.)).chain(self.lower[1..self.lower.len() - 1].iter().rev().map(|r| (*r, -1.))).collect();
        let hub = Vec3::new(middle.x, middle.y - 0.004, middle.z - 0.050);
        let mut rows: Vec<Vec<u32>> = Vec::new();
        for (row, (back, swell)) in [(0., 0.), (0.004, 0.006), (0.018, 0.013), (0.036, 0.011)].into_iter().enumerate() {
            let tag = if row < 2 { LINING } else { DEEP };
            let place = |((v, p), up): ((usize, Vec3), f32)| {
                let open = (1. - ((p.x - middle.x) / half).powi(2)).max(0.).sqrt();
                let q = Vec3::new(middle.x + (p.x - middle.x) * (1. - 0.25 * back / 0.036), p.y + up * swell * open, p.z - back);
                (v, q)
            };
            rows.push(ring.iter().map(|&r| {
                let (v, q) = place(r);
                let jaw = self.jaw(inside.body[v].position);
                let mut like = inside.body[v].clone();
                if row > 1 {
                    like.expression = [0.; 2];
                }
                like.lid_closure = Vec3::ZERO;
                inside.point(tag, q, (hub + Vec3::Z * 0.03 - q).normalize_or(Vec3::Z), jaw, like.expression)
            }).collect());
            if row == 1 {
                // The same ring again for the dark part behind it.
                let again = ring.iter().map(|&r| {
                    let (v, q) = place(r);
                    let jaw = self.jaw(inside.body[v].position);
                    inside.point(DEEP, q, (hub + Vec3::Z * 0.03 - q).normalize_or(Vec3::Z), jaw, inside.body[v].expression)
                }).collect();
                rows.push(again);
            }
        }
        for (a, b) in [(0, 1), (2, 3), (3, 4)] {
            for i in 0..ring.len() {
                let j = (i + 1) % ring.len();
                inside.tri(rows[a][i], rows[a][j], rows[b][i], true);
                inside.tri(rows[a][j], rows[b][j], rows[b][i], true);
            }
        }
        let end = inside.point(DEEP, hub, Vec3::Z, 0.5, [0.; 2]);
        for i in 0..ring.len() {
            inside.tri(rows[4][i], rows[4][(i + 1) % ring.len()], end, true);
        }
        // Two arches of teeth behind the lips, widest incisors in the middle
        // above; metres from the midline outwards.
        let size = half / 0.024;
        let front = across(&self.upper, 0.).z.min(across(&self.lower, 0.).z) - 0.0035;
        for (widths, up) in [([0.0084, 0.0066, 0.0077, 0.0070, 0.0068, 0.0098], true), ([0.0053, 0.0059, 0.0068, 0.0070, 0.0072, 0.0105], false)] {
            let deep = if up { 0. } else { 0.0022 };
            // The biting edge: the upper teeth show a little under the lip
            // once it leaves the lower one, and cover the tips of the lower.
            let line = middle.y + if up { -0.0036 } else { -0.0022 };
            for side in [-1., 1.] {
                let mut along = 0.;
                for (k, width) in widths.into_iter().enumerate() {
                    let width = width * size;
                    let arch = |s: f32| {
                        // A parabola, walked by its length.
                        let x = s * (1. - 5.2 * s / size).max(0.6);
                        Vec3::new(side * x, 0., -26. * x * x / size)
                    };
                    let (a, b) = (arch(along + 0.0001), arch(along + width - 0.0001));
                    along += width;
                    let tall = if up { [0.0115, 0.0100, 0.0110, 0.0095, 0.0090, 0.0085][k] } else { [0.0085, 0.0088, 0.0095, 0.0080, 0.0075, 0.0070][k] } * size;
                    let edge = line + if up { [0., 0.0007, 0.0002, 0.0008, 0.0012, 0.0016][k] } else { [0., 0., 0.0003, -0.0004, -0.0008, -0.0012][k] };
                    let origin = Vec3::new(middle.x, 0., front - deep);
                    inside.tooth(origin + a, origin + b, edge, if up { tall } else { -tall }, if up { 0. } else { 1. });
                }
            }
        }
        // The tongue lies behind the lower teeth.
        inside.tongue(Vec3::new(middle.x, middle.y - 0.0085, front - 0.026), Vec3::new(0.017 * size, 0.0060, 0.021));
        inside.jaw
    }
}

struct Inside<'a> {
    eyes: Vec3,
    body: &'a mut Vec<BodyVertex>,
    indices: &'a mut Vec<u32>,
    jaw: Vec<f32>,
}

impl Inside<'_> {
    /// `p` in metres from the eyes.
    fn point(&mut self, material: u32, p: Vec3, normal: Vec3, jaw: f32, expression: [f32; 2]) -> u32 {
        self.body.push(BodyVertex {
            position: p / warp_skin::METRES + self.eyes,
            normal,
            material,
            uv: [0.; 2],
            limb_weights: [0.; 4],
            expression,
            lid_closure: Vec3::ZERO,
            head_weight: 1.,
        });
        self.jaw.push(jaw);
        self.body.len() as u32 - 1
    }

    /// The winding comes from how a part is laid out, never from its shape,
    /// so every head has the same indices.
    fn tri(&mut self, a: u32, b: u32, c: u32, flip: bool) {
        self.indices.extend(if flip { [a, c, b] } else { [a, b, c] });
    }

    /// One tooth between `a` and `b` along the arch: a rounded front from
    /// its biting edge at height `edge` to the gum `tall` away.
    fn tooth(&mut self, a: Vec3, b: Vec3, edge: f32, tall: f32, jaw: f32) {
        let across = (b - a).normalize_or(Vec3::X);
        let mut out = Vec3::new(-across.z, 0., across.x);
        if out.z < 0. {
            out = -out;
        }
        let width = a.distance(b);
        let flip = across.x * tall < 0.;
        let first = self.body.len() as u32;
        const N: u32 = 4;
        for j in 0..=N {
            for i in 0..=N {
                let (u, v) = (i as f32 / N as f32 * 2. - 1., j as f32 / N as f32);
                // Narrower at the gum, corners rounded at the edge.
                let neck = 1. - 0.16 * v * v;
                let corner = 0.10 * width * u.abs().powi(4) * (1. - v).powi(3);
                let bulge = 0.0011 * (1. - u.powi(4)) + 0.0009 * (1. - (2. * v - 0.9).powi(2)) - if j == 0 { 0.0008 } else { 0. };
                let mut p = (a + b) * 0.5 + across * (0.5 * width * u * neck) + out * bulge;
                p.y = edge + tall * v + corner * tall.signum();
                let n = out + across * (0.65 * u.powi(3)) + Vec3::Y * (tall.signum() * (0.7 * (v - 0.45) - if j == 0 { 0.8 } else { 0. }));
                self.point(TEETH, p, n.normalize(), jaw, [0.; 2]);
            }
        }
        for j in 0..N {
            for i in 0..N {
                let k = first + i + j * (N + 1);
                self.tri(k, k + 1, k + N + 1, flip);
                self.tri(k + 1, k + N + 2, k + N + 1, flip);
            }
        }
        // The biting edge has a thickness.
        let back: Vec<u32> = (0..=N).map(|i| {
            let front = (self.body[(first + i) as usize].position - self.eyes) * warp_skin::METRES;
            self.point(TEETH, front - out * 0.0022 + Vec3::Y * (0.0002 * tall.signum()), Vec3::Y * -tall.signum(), jaw, [0.; 2])
        }).collect();
        for i in 0..N as usize {
            let k = first + i as u32;
            self.tri(k, k + 1, back[i], !flip);
            self.tri(k + 1, back[i + 1], back[i], !flip);
        }
    }

    fn tongue(&mut self, centre: Vec3, radii: Vec3) {
        let first = self.body.len() as u32;
        const ROUND: u32 = 14;
        const RISE: u32 = 5;
        for j in 0..=RISE {
            let (up, out) = (j as f32 / RISE as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
            for i in 0..ROUND {
                let (s, c) = (i as f32 / ROUND as f32 * std::f32::consts::TAU).sin_cos();
                let d = Vec3::new(c * out, up, s * out);
                // A shallow groove down the middle.
                let groove = 0.0012 * (1. - ramp(0., 0.25, d.x.abs())) * up;
                self.point(TONGUE, centre + d * radii - Vec3::Y * groove, (d / radii).normalize(), 0.92, [0.; 2]);
            }
        }
        for j in 0..RISE {
            for i in 0..ROUND {
                let (a, b) = (first + i + j * ROUND, first + (i + 1) % ROUND + j * ROUND);
                self.tri(a, b, a + ROUND, true);
                self.tri(b, b + ROUND, a + ROUND, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_upper_lip_stays_while_the_lower_one_drops_and_the_mouth_is_closed_behind() {
        for (seed, caricature) in [(7, 0), (11, 0), (42, 0), (91, 0), (841, 255), (42, 255)] {
            let person = Instance::person(seed, Vec3::ZERO, 0., &Default::default());
            let (mut body, mut indices) = person.fitted_mesh(false);
            let mouth = Mouth::of(&body, &indices, caricature).expect("the lips have a rim");
            let middle = mouth.upper.len() / 2;
            assert!(mouth.jaw(body[mouth.upper[middle].0].position) < 0.02);
            assert!(mouth.jaw(body[mouth.lower[mouth.lower.len() / 2].0].position) > 0.7);
            // Vertices at one place move as one, and neighbours never far apart.
            let skin = body.len();
            let before = indices.len();
            mouth.clear(&body, &mut indices);
            assert!(indices.len() < before);
            for t in indices.chunks_exact(3).filter(|t| body[t[0] as usize].material == warp_skin::FACE) {
                let [a, b, c] = [0, 1, 2].map(|k| body[t[k] as usize].position);
                for (p, q) in [(a, b), (b, c), (c, a)] {
                    let stretch = (mouth.jaw(p) - mouth.jaw(q)).abs();
                    // (Across the slit no two are neighbours, and on the chin
                    // no point stays behind.)
                    let chin = [p, q].iter().all(|&p| {
                        let p = (p - mouth.eyes) * warp_skin::METRES;
                        p.y < across(&mouth.lower, p.x).y - 0.012 && p.x.abs() < 0.024
                    });
                    assert!(stretch < if chin { 0.3 } else { 0.75 }, "{seed}: {stretch} between {} and {}", (p - mouth.eyes) * warp_skin::METRES, (q - mouth.eyes) * warp_skin::METRES);
                }
            }
            let jaw = mouth.build(&mut body, &mut indices);
            assert_eq!(jaw.len(), body.len() - skin);
            assert!(indices.iter().all(|&i| (i as usize) < body.len()));
            // Faces look where their normals do, but for the pinch at the
            // corners of the lips.
            let (mut wrong, mut all) = (0., 0.);
            for t in indices.chunks_exact(3).filter(|t| t[0] as usize >= skin) {
                let [a, b, c] = [0, 1, 2].map(|k| &body[t[k] as usize]);
                let n = (b.position - a.position).cross(c.position - a.position);
                all += n.length();
                if n.dot(a.normal + b.normal + c.normal) < 0. {
                    wrong += n.length();
                }
            }
            assert!(wrong < 0.05 * all, "{seed}: {}", wrong / all);
            // Nothing of it stands out in front of the lips.
            for v in &body[skin..] {
                let p = (v.position - mouth.eyes) * warp_skin::METRES;
                assert!(p.is_finite() && v.normal.is_normalized());
                assert!(p.z <= across(&mouth.upper, p.x).z.max(across(&mouth.lower, p.x).z) + 1e-4, "{seed}: {} at {p}", v.material);
            }
        }
    }
}
