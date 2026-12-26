//! Rivers that run downhill.
//!
//! The terrain function draws a river along the zero line of a noise and
//! gives it the height of the valley floor there, so left alone it climbs
//! wherever the floor does. [`Rivers::trace`] follows those lines over a
//! game's area, finds for each the nearest profile that only falls, and keeps
//! the difference as a coarse grid: how far the land round the river moves up
//! or down ("lift"). Where a line crosses a real pass no water can be, so
//! there it runs dry and a river starts on either side.
//!
//! Give the result to `world_constraints::Constraints::rivers`: physics and
//! the GPU's mesh both add the grid to every sample.

use crate::terrain_field::{self, Sample, Style};
use glam::{IVec2, Vec2};
use std::collections::HashMap;

/// A river's course: the middle of its channel, a point every few metres.
#[derive(Clone, Debug)]
pub struct Course { pub points: Vec<Vec2>, pub levels: Vec<f32>, pub closed: bool }

/// Metres between the samples the courses are traced from.
const STEP: f32 = 12.0;
/// Detail the field is read at: the bends are all there.
const CUT: f32 = 4.0;

/// The rivers' courses within `half` metres of `centre`.
pub fn courses(seed: u32, style: &Style, centre: Vec2, half: f32) -> Vec<Course> {
    let n = (2.0 * half / STEP).ceil() as usize + 1;
    let origin = centre - Vec2::splat(half);
    let node = |i: usize, j: usize| origin + Vec2::new(i as f32, j as f32) * STEP;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut value = vec![0.0f32; n * n];
    std::thread::scope(|scope| {
        for (k, rows) in value.chunks_mut(n * n.div_ceil(threads)).enumerate() {
            let first = k * n.div_ceil(threads);
            scope.spawn(move || for (at, v) in rows.iter_mut().enumerate() {
                let p = node(at % n, first + at / n);
                *v = terrain_field::eval(p.x, p.y, CUT, seed, style).channel;
            });
        }
    });
    // Where the channel's middle crosses a grid edge, and the two edges it
    // joins in each cell.
    let mut points: HashMap<(IVec2, bool), Vec2> = HashMap::new();
    let mut joins: HashMap<(IVec2, bool), Vec<(IVec2, bool)>> = HashMap::new();
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let at = IVec2::new(i as i32, j as i32);
            // The edges round the cell: along x from its corner, then along z.
            let edges = [((at, false), (i, j), (i + 1, j)), ((at + IVec2::X, true), (i + 1, j), (i + 1, j + 1)), ((at + IVec2::Y, false), (i, j + 1), (i + 1, j + 1)), ((at, true), (i, j), (i, j + 1))];
            let mut crossed = Vec::new();
            for (key, a, b) in edges {
                let (va, vb) = (value[a.1 * n + a.0], value[b.1 * n + b.0]);
                // Far from the line the field is capped: a flip of sign there
                // is not a river.
                if (va < 0.0) == (vb < 0.0) || va.abs() + vb.abs() > 12.0 * STEP { continue; }
                points.entry(key).or_insert_with(|| node(a.0, a.1).lerp(node(b.0, b.1), va / (va - vb)));
                crossed.push(key);
            }
            // Four crossings: two bends that nearly touch, each at its corner.
            for pair in crossed.chunks_exact(2) {
                joins.entry(pair[0]).or_default().push(pair[1]);
                joins.entry(pair[1]).or_default().push(pair[0]);
            }
        }
    }
    let mut keys: Vec<_> = joins.keys().copied().collect();
    keys.sort_by_key(|(p, z)| (joins[&(*p, *z)].len(), p.y, p.x, *z));
    let mut out = Vec::new();
    for key in keys {
        // A line's end first, then what is left: the closed ones.
        let Some(next) = joins.get(&key).cloned() else { continue };
        let closed = next.len() == 2;
        let (mut line, mut at) = (vec![points[&key]], key);
        while let Some(to) = joins.remove(&at).and_then(|n| n.into_iter().find(|k| joins.contains_key(k))) { line.push(points[&to]); at = to; }
        if line.len() < 4 { continue; }
        let levels = line.iter().map(|p| terrain_field::eval(p.x, p.y, 0.0, seed, style).river_level).collect();
        out.push(Course { points: line, levels, closed });
    }
    out
}

/// A pass or a hollow at least this high or deep (metres) stays; lower ones
/// are cut or filled.
const REAL: f32 = 120.0;
/// Metres from the river over which the land moves along, and metres between
/// the grid's nodes.
const REACH: f32 = 420.0;
const CELL: f32 = 24.0;
/// A river starts this far from the top of a pass.
const DRY: [f32; 2] = [90.0, 220.0];

/// The grid: at each node how far the land moves up, and the share of the
/// river's water that is there.
#[derive(Clone, Debug, PartialEq)]
pub struct Rivers { pub origin: Vec2, pub cell: f32, pub size: [u32; 2], pub nodes: Vec<[f32; 2]> }

/// One place's correction: metres up, share of the water, and how the lift
/// changes per metre along x and z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lift { pub up: f32, pub flow: f32, pub slope: Vec2 }

impl Rivers {
    /// The rivers within `half` metres of `centre`, made to fall.
    pub fn trace(seed: u32, style: &Style, centre: Vec2, half: f32) -> Self {
        Self::along(&courses(seed, style, centre, half), centre, half)
    }

    /// The same for [`courses`] found before.
    pub fn along(courses: &[Course], centre: Vec2, half: f32) -> Self { Self::graded(courses, centre, half, |_| None, f32::MAX) }

    /// And a river that passes where `held` gives it a height (a town, say) runs
    /// there at that height, and falls no steeper than `grade` before and after:
    /// the valley comes along.
    pub fn graded(courses: &[Course], centre: Vec2, half: f32, held: impl Fn(Vec2) -> Option<f32>, grade: f32) -> Self {
        let n = (2.0 * half / CELL).ceil() as usize + 1;
        let origin = centre - Vec2::splat(half);
        // Per node: summed weight, lift and flow, and the nearest river.
        let mut sums = vec![([0.0f32; 3], f32::MAX); n * n];
        let traced: Vec<_> = courses.iter().map(|c| { let (mut levels, flow) = falling(c); ease(c, &mut levels, &held, grade); (c.clone(), levels, flow) }).collect();
        for (course, levels, flow) in &traced {
            for (i, p) in course.points.iter().enumerate() {
                let at = (*p - origin) / CELL;
                let r = REACH / CELL;
                let span = |v: f32| (v - r).ceil().max(0.0) as usize..=((v + r).floor() as usize).min(n - 1);
                for z in span(at.y) { for x in span(at.x) {
                    let d = at.distance(Vec2::new(x as f32, z as f32)) * CELL;
                    if d >= REACH { continue; }
                    let edge = 1.0 - (d / REACH) * (d / REACH);
                    let w = edge * edge / (d * d + 60.0).powi(2);
                    let (s, near) = &mut sums[z * n + x];
                    for (s, v) in s.iter_mut().zip([1.0, levels[i] - course.levels[i], flow[i]]) { *s += w * v; }
                    *near = near.min(d);
                } }
            }
        }
        let nodes = sums.iter().map(|([w, up, flow], near)| {
            if *w <= 0.0 { return [0.0, 1.0]; }
            let k = smooth(REACH, 60.0, *near);
            [up / w * k, 1.0 + (flow / w - 1.0) * k]
        }).collect();
        let mut rivers = Self { origin, cell: CELL, size: [n as u32; 2], nodes };
        for _ in 0..6 { rivers.settle(&traced); }
        rivers
    }

    /// Where a floor is steep the lift changes faster than the grid's first
    /// average follows: hand what is still missing along each course to the
    /// nodes of its cells.
    fn settle(&mut self, traced: &[(Course, Vec<f32>, Vec<f32>)]) {
        let w = self.size[0] as usize;
        let mut sums = vec![[0.0f32; 2]; self.nodes.len()];
        for (course, levels, _) in traced {
            for (i, p) in course.points.iter().enumerate() {
                let at = (*p - self.origin) / self.cell;
                let (x, z) = (at.x as usize, at.y as usize);
                if at.min_element() < 0.0 || x + 1 >= w || z + 1 >= self.size[1] as usize { continue; }
                let missing = levels[i] - course.levels[i] - self.at(p.x, p.y).up;
                let (tx, tz) = (at.x - x as f32, at.y - z as f32);
                for (node, k) in [(z * w + x, (1.0 - tx) * (1.0 - tz)), (z * w + x + 1, tx * (1.0 - tz)), ((z + 1) * w + x, (1.0 - tx) * tz), ((z + 1) * w + x + 1, tx * tz)] {
                    sums[node][0] += k * missing;
                    sums[node][1] += k;
                }
            }
        }
        for (node, [up, k]) in self.nodes.iter_mut().zip(sums) { if k > 1e-3 { node[0] += up / k; } }
    }

    /// The correction at (x, z), bilinear between the nodes.
    pub fn at(&self, x: f32, z: f32) -> Lift {
        let (w, h) = (self.size[0] as usize, self.size[1] as usize);
        let (fx, fz) = ((x - self.origin.x) / self.cell, (z - self.origin.y) / self.cell);
        if fx < 0.0 || fz < 0.0 || fx >= (w - 1) as f32 || fz >= (h - 1) as f32 { return Lift { up: 0.0, flow: 1.0, slope: Vec2::ZERO }; }
        let (i, j) = (fx as usize, fz as usize);
        let (tx, tz) = (fx - i as f32, fz - j as f32);
        let [a, b, c, d] = [self.nodes[j * w + i], self.nodes[j * w + i + 1], self.nodes[(j + 1) * w + i], self.nodes[(j + 1) * w + i + 1]];
        let mix = |k: usize| (a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - tz) + (c[k] * (1.0 - tx) + d[k] * tx) * tz;
        let slope = Vec2::new((b[0] - a[0]) * (1.0 - tz) + (d[0] - c[0]) * tz, (c[0] - a[0]) * (1.0 - tx) + (d[0] - b[0]) * tx) / self.cell;
        Lift { up: mix(0), flow: mix(1), slope }
    }

    /// The grid as words of the constraints' index buffer.
    pub fn words(&self) -> Vec<u32> { self.nodes.iter().flat_map(|n| n.map(f32::to_bits)).collect() }
}

impl Lift {
    /// Move one sample of the land.
    pub fn apply(&self, s: &mut Sample) {
        let gone = s.water * (1.0 - self.flow);
        let speed = s.current.length();
        if speed > 0.0 {
            // terrain_field's `current`, with the new slope along the bed.
            let deep = 0.55 + 0.45 * smooth(0.0, 0.42, s.water);
            let along = s.current / speed;
            let grade = ((speed / deep - 0.35) / 7.0).max(0.0);
            let fall = grade * grade - along.dot(self.slope);
            s.current = along * ((0.35 + 7.0 * fall.abs().sqrt()).min(5.8) * deep * if fall >= 0.0 { 1.0 } else { -1.0 });
        }
        s.pos.y += self.up - gone;
        s.water -= gone;
        s.film *= self.flow;
        s.wet *= 0.4 + 0.6 * self.flow;
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Bring `levels` to the heights that are `held`, and the rest within `grade` of them
/// and of each other. Leaves a course alone that passes none.
fn ease(course: &Course, levels: &mut [f32], held: &impl Fn(Vec2) -> Option<f32>, grade: f32) {
    let fixed: Vec<Option<f32>> = course.points.iter().map(|p| held(*p)).collect();
    if fixed.iter().all(|f| f.is_none()) { return; }
    let n = levels.len();
    let mut along = vec![0.0f32; n];
    for i in 1..n { along[i] = along[i - 1] + course.points[i].distance(course.points[i - 1]); }
    // The highest line under and the lowest over all of it that keep to the grade.
    let sweep = |from: &[f32], low: bool| {
        let mut y = from.to_vec();
        let pick = |a: f32, b: f32| if low { a.min(b) } else { a.max(b) };
        let step = |i: usize, j: usize| (along[i] - along[j]).abs() * if low { grade } else { -grade };
        for i in 1..n { y[i] = pick(y[i], y[i - 1] + step(i, i - 1)); }
        for i in (0..n - 1).rev() { y[i] = pick(y[i], y[i + 1] + step(i, i + 1)); }
        y
    };
    let (under, over) = (sweep(levels, true), sweep(levels, false));
    let middle: Vec<f32> = under.iter().zip(&over).map(|(a, b)| (a + b) * 0.5).collect();
    let bound = |none: f32| fixed.iter().map(|f| f.unwrap_or(none)).collect::<Vec<f32>>();
    let (top, bottom) = (sweep(&bound(f32::MAX), true), sweep(&bound(f32::MIN), false));
    let mut y: Vec<f32> = (0..n).map(|i| fixed[i].unwrap_or(middle[i].max(bottom[i]).min(top[i]))).collect();
    // A river that would dip before a place held above it fills up to there.
    let mut from = 0;
    while from + 1 < n {
        let first = (from + 1..n).find(|&i| levels[i] != levels[from]).unwrap_or(n - 1);
        let falls = levels[first] <= levels[from];
        let to = (first..n - 1).find(|&i| if falls { levels[i + 1] > levels[i] } else { levels[i + 1] < levels[i] }).unwrap_or(n - 1);
        if falls { for i in (from..to).rev() { y[i] = y[i].max(y[i + 1]); } }
        else { for i in from + 1..=to { y[i] = y[i].max(y[i - 1]); } }
        from = to;
    }
    // And one pass filled up does not stand as a step beside the next stretch.
    for (level, (y, top)) in levels.iter_mut().zip(sweep(&y, false).into_iter().zip(&top)) { *level = y.min(*top); }
}

/// The profile nearest to a course's own that falls from every pass to every
/// hollow, and the share of water along it.
fn falling(course: &Course) -> (Vec<f32>, Vec<f32>) {
    let n = course.points.len();
    let mut along = vec![0.0f32; n];
    for i in 1..n { along[i] = along[i - 1] + course.points[i].distance(course.points[i - 1]); }
    // The turns that count: tops and hollows by at least `REAL`.
    let f = &course.levels;
    let (mut turns, mut top, mut low, mut rising) = (vec![], 0usize, 0usize, None);
    for i in 0..n {
        if f[i] > f[top] { top = i; }
        if f[i] < f[low] { low = i; }
        if rising != Some(false) && f[top] - f[i] > REAL { turns.push((top, true)); rising = Some(false); low = i; }
        else if rising != Some(true) && f[i] - f[low] > REAL { turns.push((low, false)); rising = Some(true); top = i; }
    }
    let mut out = f.clone();
    let mut ends: Vec<usize> = turns.iter().map(|t| t.0).chain([0, n - 1]).collect();
    ends.sort_unstable();
    ends.dedup();
    for pair in ends.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let part = &mut out[a..=b];
        let down = part[0] >= part[part.len() - 1];
        if !down { part.reverse(); }
        fall(part);
        if !down { part.reverse(); }
    }
    // Falls and flats eased over some 60 m; an average keeps the order.
    for _ in 0..2 {
        let was = out.clone();
        for i in 0..n { let r = 4.min(i).min(n - 1 - i); out[i] = was[i - r..=i + r].iter().sum::<f32>() / (2 * r + 1) as f32; }
    }
    let tops: Vec<f32> = turns.iter().filter(|t| t.1 && t.0 > 0 && t.0 < n - 1).map(|t| along[t.0]).collect();
    let flow = along.iter().map(|s| tops.iter().map(|t| smooth(DRY[0], DRY[1], (s - t).abs())).fold(1.0, f32::min)).collect();
    (out, flow)
}

/// Least squares under "never rises": pool neighbours that do.
fn fall(v: &mut [f32]) {
    let mut pools: Vec<(f32, usize)> = Vec::new();
    for x in v.iter() {
        let mut pool = (*x, 1);
        while let Some(last) = pools.last().filter(|l| l.0 < pool.0).copied() {
            pools.pop();
            let count = last.1 + pool.1;
            pool = ((last.0 * last.1 as f32 + pool.0 * pool.1 as f32) / count as f32, count);
        }
        pools.push(pool);
    }
    let mut i = 0;
    for (x, count) in pools { v[i..i + count].fill(x); i += count; }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_river_is_held_where_a_town_is_and_eases_to_the_rest() {
        // Falls 40 m in its first 500, and again further on.
        let points: Vec<Vec2> = (0..400).map(|k| Vec2::new(k as f32 * 10.0, 0.0)).collect();
        let own: Vec<f32> = points.iter().map(|p| 300.0 - (p.x / 1500.0).floor() * 80.0).collect();
        let c = Course { points: points.clone(), levels: own.clone(), closed: false };
        let mut y = own.clone();
        ease(&c, &mut y, &|p| (1800.0..2400.0).contains(&p.x).then_some(250.0), 0.09);
        assert!(points.iter().zip(&y).filter(|(p, _)| (1800.0..2400.0).contains(&p.x)).all(|(_, y)| *y == 250.0));
        assert!(y.windows(2).all(|w| w[0] >= w[1] - 1e-3 && w[0] - w[1] <= 0.9 + 1e-3), "{y:?}");
        assert!((y[0] - 300.0).abs() < 1.0);
        let mut same = own.clone();
        ease(&c, &mut same, &|_| None, 0.09);
        assert_eq!(same, own);
    }

    /// Walking down any river its water never climbs, but for a hollow it
    /// ends in; and where it crosses a pass there is no water.
    #[test]
    fn rivers_run_downhill() {
        let (seed, style, half) = (1, Style::swiss(), 3500.0);
        let rivers = Rivers::trace(seed, &style, Vec2::ZERO, half);
        let (mut before, mut after, mut metres, mut steep) = (0.0, 0.0, 0.0, 0.0);
        for course in courses(seed, &style, Vec2::ZERO, half) {
            let (want, flow) = falling(&course);
            let level: Vec<f32> = course.points.iter().map(|p| terrain_field::eval(p.x, p.y, 0.0, seed, &style).river_level + rivers.at(p.x, p.y).up).collect();
            for i in 1..course.points.len() {
                // Only where water flows, away from the grid's edge.
                if flow[i] < 0.5 || course.points[i].abs().max_element() > half - 500.0 { continue; }
                let down = if want[i] <= want[i - 1] { 1.0 } else { -1.0 };
                before += ((course.levels[i] - course.levels[i - 1]) * down).max(0.0);
                after += ((level[i] - level[i - 1]) * down).max(0.0);
                let step = course.points[i].distance(course.points[i - 1]);
                if (level[i] - level[i - 1]) * down > 0.02 * step { steep += step; }
                metres += step;
            }
        }
        assert!(metres > 3000.0 && before > 50.0, "{metres} m of river, {before} m of climb");
        assert!(after < before * 0.15 && steep < metres * 0.03, "it climbed {before:.0} m and still climbs {after:.1} m over {metres:.0} m, {steep:.0} m of it steeper than 2 %");
    }

    #[test]
    fn a_profile_falls_and_a_pass_is_dry() {
        let levels: Vec<f32> = (0..400).map(|i| { let x = i as f32; 100.0 - (x - 200.0).abs() * 0.8 + 10.0 * (x * 0.15).sin() }).collect();
        let c = Course { points: (0..400).map(|i| Vec2::new(i as f32 * 10.0, 0.0)).collect(), levels, closed: false };
        let (out, flow) = falling(&c);
        let top = (0..400).max_by(|a, b| c.levels[*a].total_cmp(&c.levels[*b])).unwrap();
        assert!(out[top + 4..].windows(2).all(|w| w[1] <= w[0] + 1e-3) && out[..top - 4].windows(2).all(|w| w[1] >= w[0] - 1e-3));
        assert!(flow[top] < 0.1 && flow[100] == 1.0 && flow[0] == 1.0);
    }
}
