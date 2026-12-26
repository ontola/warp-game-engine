//! Ordinary traffic in the town: cars that keep to the right, stop at red
//! lights and behind each other, and turn where the streets do. They have
//! nothing to do with any sortie, so shells and rockets on them count as
//! civilians hit. Streets that a sortie needs are closed to them.
use crate::city::{dice, Site, BLOCKS, PITCH, STREET};
use glam::{Vec2, Vec3};

/// The corners of the streets, `NODES.0` along +x and `NODES.1` along +y.
const NODES: (usize, usize) = (BLOCKS.x as usize + 1, BLOCKS.y as usize + 1);
/// Ways out of a corner: +x, +y, -x, -y. The next one is to the right.
const DIRS: [Vec2; 4] = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y];
/// Metres from the middle of the street to the middle of a lane.
const LANE: f32 = 2.9;
/// Radii of a bend to the right and to the left.
const BENDS: [f32; 2] = [4.5, 5.6];
/// From the middle of a crossing to where a car waits: its nose before the zebra.
const LINE: f32 = 15.2;
/// A car's length, and the gap it leaves.
const LONG: f32 = 4.7;
const GAP: f32 = 1.8;
/// Seconds of green for +x and -x, for +y and -y, and of red for all after each.
const GREEN: [f32; 2] = [9.0, 8.0];
const CLEAR: f32 = 3.5;
/// Metres a second a driver likes to go, and takes a bend at.
const CRUISE: [f32; 2] = [8.5, 12.5];
const BEND_SPEED: f32 = 4.5;
const PULL: f32 = 2.6;
const BRAKE: f32 = 3.2;
/// Shells within this far of a car's middle hit it; so many stop it for good.
const SHELL: f32 = 2.6;
const SHELLS: u32 = 3;
const MISSILE: f32 = 7.5;
/// Who hears it bang this near brakes hard for so many seconds, and then gets
/// away from it, as everybody does who hears it from further off.
const FRIGHT: f32 = 55.0;
const COWER: f32 = 1.6;
const HEARD: f32 = 230.0;
/// For so long, s, and so much faster than they like to go.
const FLEES: f32 = 45.0;
const HURRY: f32 = 1.55;
/// Who drives towards it and is nearer than this turns round.
const TURNS: f32 = 160.0;
pub const PAINTS: usize = 5;
/// Cars set alight all over the town once the army shoots, one every so many
/// seconds, none this near the middle.
pub const FIRES: usize = 9;
const SPREADS: f32 = 13.0;
const QUIET: f32 = 190.0;

/// How a car leaves the crossing at the end of its street.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Turn { Straight, Right, Left, /// Round in the street itself, from so many metres along.
    Back(f32) }

#[derive(Clone, Copy, Debug)]
pub struct Car {
    /// The street and the lane: corner times four plus the way out of it.
    edge: usize,
    /// Metres from that corner's middle; past the bend's start, along the bend.
    s: f32,
    speed: f32,
    cruise: f32,
    turn: Turn,
    hits: u32,
    cowers: f32,
    /// Seconds it still hurries away, and from where.
    flees: f32,
    from: Vec2,
    pub paint: usize,
    /// Seconds since it was shot to a wreck.
    pub wreck: Option<f32>,
    /// Where it is, in the town's directions, and which way it points; before too.
    at: (Vec2, Vec2),
    prev: (Vec2, Vec2),
}

#[derive(Clone, Debug)]
pub struct Traffic { pub site: Site, pub cars: Vec<Car>, open: Vec<bool>, dice: usize, fires: usize }

fn node(edge: usize) -> Vec2 { let n = edge / 4; (Vec2::new((n % NODES.0) as f32, (n / NODES.0) as f32) - Vec2::new(NODES.0 as f32 - 1.0, NODES.1 as f32 - 1.0) * 0.5) * PITCH }
/// The corner a street leads to, if there is one that way.
fn end(edge: usize) -> Option<usize> {
    let (n, d) = (edge / 4, edge % 4);
    let (x, y) = (n % NODES.0, n / NODES.0);
    match d { 0 if x + 1 < NODES.0 => Some(n + 1), 1 if y + 1 < NODES.1 => Some(n + NODES.0), 2 if x > 0 => Some(n - 1), 3 if y > 0 => Some(n - NODES.0), _ => None }
}
fn length(edge: usize) -> f32 { if edge % 2 == 0 { PITCH.x } else { PITCH.y } }
/// The street after `edge` for a car that turns that way there.
fn after(edge: usize, turn: Turn) -> Option<usize> {
    let d = edge % 4;
    Some(end(edge)? * 4 + match turn { Turn::Straight => d, Turn::Right => (d + 1) % 4, Turn::Left => (d + 3) % 4, Turn::Back(_) => (d + 2) % 4 })
}
/// Along the street: where the bend begins, how long it is, and where the car
/// is in the next street when it comes out.
fn bend(edge: usize, turn: Turn) -> (f32, f32, f32) {
    let long = length(edge);
    match turn {
        Turn::Straight => (long, 0.0, 0.0),
        Turn::Right => (long - LANE - BENDS[0], BENDS[0] * std::f32::consts::FRAC_PI_2, LANE + BENDS[0]),
        Turn::Left => (long + LANE - BENDS[1], BENDS[1] * std::f32::consts::FRAC_PI_2, BENDS[1] - LANE),
        Turn::Back(s) => (s, LANE * std::f32::consts::PI, long - s),
    }
}
/// Place and direction of a car.
fn pose(edge: usize, s: f32, turn: Turn) -> (Vec2, Vec2) {
    let d = DIRS[edge % 4];
    let right = d.perp();
    let from = node(edge) + right * LANE;
    let (starts, _, _) = bend(edge, turn);
    if turn == Turn::Straight || s <= starts { return (from + d * s, d); }
    let (r, side) = match turn { Turn::Right => (BENDS[0], 1.0), Turn::Back(_) => (LANE, -1.0), _ => (BENDS[1], -1.0) };
    let a = (s - starts) / r;
    (from + d * (starts + r * a.sin()) + right * side * r * (1.0 - a.cos()), d * a.cos() + right * side * a.sin())
}

/// How much a street draws, 0 to 1: most round the squares, least at the edge.
fn busy(edge: usize) -> f32 {
    let p = node(edge) + DIRS[edge % 4] * length(edge) * 0.5;
    let half = Vec2::new(NODES.0 as f32 - 1.0, NODES.1 as f32 - 1.0) * PITCH * 0.5;
    let out = (p / half).abs().max_element();
    0.12 + 0.88 * (1.0 - ((out - 0.18) / 0.55).clamp(0.0, 1.0)).powi(2)
}

impl Traffic {
    /// The streets that the sorties of `plan` need are closed to it: those
    /// round the march, and where a vehicle stands or the VIP drives.
    pub fn of(plan: &crate::mission::Plan, site: Site, count: usize) -> Self {
        let square = Site::block(crate::city::SQUARES[2]);
        let mut closed: Vec<Vec2> = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].map(|d| square + d * PITCH * 0.5).into();
        let clear = |p: Vec2| (0..NODES.0 * NODES.1).all(|n| p.distance(node(n * 4)) > 12.0);
        closed.extend(plan.targets.iter().filter(|t| t.kind != crate::mission::TargetKind::Man && t.pos.y < site.at.y + 1.5).map(|t| site.inside(t.pos)).filter(|p| clear(*p)));
        if let Some(e) = &plan.escort {
            for w in e.road.points().windows(2) { for k in 0..8 { let p = site.inside(w[0].lerp(w[1], k as f32 / 8.0)); if clear(p) { closed.push(p); } } }
        }
        Self::new(site, count, &closed)
    }

    /// About `count` cars, spread over the streets. None drive in the streets that
    /// `closed` (places in the town's directions) lies in.
    pub fn new(site: Site, count: usize, closed: &[Vec2]) -> Self {
        let edges = NODES.0 * NODES.1 * 4;
        let mut open: Vec<bool> = (0..edges).map(|e| end(e).is_some() && !closed.iter().any(|p| {
            let q = *p - node(e);
            let along = q.dot(DIRS[e % 4]);
            q.dot(DIRS[e % 4].perp()).abs() < 7.5 && (0.0..length(e)).contains(&along)
        })).collect();
        // A street nobody can leave again is no use either, nor one with only a
        // turn to the left across those who come the other way.
        loop {
            let shut: Vec<usize> = (0..edges).filter(|&e| {
                let way = |t: Turn| after(e, t).is_some_and(|n| open[n]);
                let facing = (0..edges).any(|o| open[o] && o % 4 == (e + 2) % 4 && end(o) == end(e));
                open[e] && !way(Turn::Straight) && !way(Turn::Right) && (facing || !way(Turn::Left))
            }).collect();
            if shut.is_empty() { break; }
            for e in shut { open[e] = false; }
        }
        let mut out = Self { site, cars: Vec::new(), open, dice: 0, fires: 0 };
        let mut places: Vec<(usize, f32)> = (0..edges).filter(|e| out.open[*e]).flat_map(|e| [12.0, 24.0, 36.0, 48.0].map(|s| (e, s))).collect();
        // The nearer the middle the busier.
        places.sort_by(|a, b| { let luck = |p: &(usize, f32)| dice(p.0 * 64 + p.1 as usize, 60) / busy(p.0); luck(a).total_cmp(&luck(b)) });
        places.truncate(count);
        for (i, (edge, s)) in places.into_iter().enumerate() {
            let turn = out.choose(edge, None);
            let at = pose(edge, s, turn);
            let cruise = CRUISE[0] + (CRUISE[1] - CRUISE[0]) * dice(i, 61);
            out.cars.push(Car { edge, s, speed: cruise * 0.6, cruise, turn, hits: 0, cowers: 0.0, flees: 0.0, from: Vec2::ZERO, paint: (dice(i, 62) * PAINTS as f32) as usize, wreck: None, at, prev: at });
        }
        out
    }

    /// The next sortie begins while somebody looks: the same cars drive on and
    /// the wrecks stay, but for those in a street it needs.
    pub fn go_on(&mut self, before: Self) {
        self.cars = before.cars;
        (self.dice, self.fires) = (before.dice, before.fires);
        let open = &self.open;
        self.cars.retain(|c| c.wreck.is_none() || open[c.edge]);
    }

    /// Where a car goes at the end of `edge`: to the left only where it must,
    /// and away from `danger`.
    fn choose(&mut self, edge: usize, danger: Option<Vec2>) -> Turn {
        self.dice += 1;
        let ways = |t: Turn| after(edge, t).is_some_and(|n| self.open[n]);
        if let Some(p) = danger && ways(Turn::Straight) && ways(Turn::Right) {
            let far = |t: Turn| after(edge, t).and_then(end).map_or(0.0, |n| node(n * 4).distance(p));
            return if far(Turn::Straight) >= far(Turn::Right) { Turn::Straight } else { Turn::Right };
        }
        match (ways(Turn::Straight), ways(Turn::Right)) {
            // Rather to where it is busy, or the centre would empty.
            (true, true) => {
                let pull = |t: Turn| after(edge, t).map_or(0.0, busy);
                let (on, off) = (pull(Turn::Straight) * 0.68, pull(Turn::Right) * 0.32);
                if dice(self.dice, 63) < on / (on + off) { Turn::Straight } else { Turn::Right }
            }
            (true, false) => Turn::Straight,
            (false, true) => Turn::Right,
            // Shut in: out by whatever way there is.
            _ => [Turn::Left, Turn::Right].into_iter().find(|t| after(edge, *t).is_some_and(|n| end(n).is_some())).unwrap_or(Turn::Straight),
        }
    }

    /// Whether the light at the end of `edge` is green, `time` on the clock.
    fn green(edge: usize, time: f32) -> bool {
        let Some(n) = end(edge) else { return false };
        let round = GREEN[0] + GREEN[1] + 2.0 * CLEAR;
        let t = (time + dice(n, 64) * round) % round;
        if edge % 2 == 0 { t < GREEN[0] } else { (GREEN[0] + CLEAR..GREEN[0] + CLEAR + GREEN[1]).contains(&t) }
    }

    /// One tick. `others`: middles of vehicles of the sortie, in the town's directions.
    pub fn tick(&mut self, others: &[Vec2], time: f32, dt: f32) {
        let was: Vec<Car> = self.cars.clone();
        // Who is in which street: nobody else is in anybody's way.
        let mut streets: Vec<Vec<u16>> = vec![Vec::new(); NODES.0 * NODES.1 * 4];
        for (i, c) in was.iter().enumerate() { streets[c.edge].push(i as u16); }
        // The hindmost and the foremost in each street, and the corners a vehicle of the sortie is near.
        let ends: Vec<(f32, f32)> = streets.iter().map(|l| l.iter().fold((f32::MAX, f32::MIN), |(a, b), &j| { let s = was[j as usize].s; (a.min(s), b.max(s)) })).collect();
        let taken: Vec<bool> = (0..NODES.0 * NODES.1).map(|n| others.iter().any(|p| p.distance(node(n * 4)) < 28.0)).collect();
        let on = |edge: usize| streets[edge].iter().map(|&j| (j as usize, &was[j as usize]));
        for i in 0..self.cars.len() {
            let c = was[i];
            self.cars[i].prev = c.at;
            if let Some(w) = c.wreck { self.cars[i].wreck = Some(w + dt); continue; }
            if c.cowers > 0.0 { self.cars[i].cowers = c.cowers - dt; } else if c.flees > 0.0 { self.cars[i].flees = c.flees - dt; }
            // It is ahead: round in the street, if nobody comes there.
            let mut c = c;
            // It has to come out before the line of the way back, or it stands in the crossing at a red light.
            if c.flees > 0.0 && c.cowers <= 0.0 && !matches!(c.turn, Turn::Back(_)) && (LINE + 6.0..length(c.edge) - LINE - 2.0 * LANE).contains(&c.s) && c.at.1.dot(c.from - c.at.0) > 0.0 && c.from.distance(c.at.0) < TURNS {
                let back = after(c.edge, Turn::Back(c.s)).unwrap_or(c.edge);
                let there = length(c.edge) - c.s;
                let clear = |o: &Car| o.s > there + 9.0 || o.s < there - 11.0 - o.speed * o.speed / (2.0 * BRAKE);
                // Nor may another begin on it from the other side.
                let busy = on(c.edge).any(|(j, o)| j != i && matches!(o.turn, Turn::Back(_)) && (o.s - c.s).abs() < 12.0);
                if self.open[back] && !busy && on(back).all(|(_, o)| clear(o) && !matches!(o.turn, Turn::Back(_))) { c.turn = Turn::Back(c.s + 0.4); self.cars[i].turn = c.turn; }
            }
            let (starts, long, out) = bend(c.edge, c.turn);
            let next = after(c.edge, c.turn).unwrap_or(c.edge);
            // How much road there is to the tail of whoever is ahead, here or
            // round the corner, less the gap.
            let mut free = f32::INFINITY;
            // And in the next street, past the crossing.
            let mut room = f32::INFINITY;
            for (j, o) in on(c.edge).chain(on(next).filter(|_| next != c.edge)) {
                if j == i { continue; }
                if o.edge == c.edge && o.s > c.s { free = free.min(o.s - c.s); }
                else if o.edge == next && o.s >= out { free = free.min(starts + long - c.s + o.s - out); room = room.min(o.s - out + if o.speed > 3.0 { 6.0 } else { 0.0 }); }
            }
            // Somebody turns round into this street, or into the next.
            for (street, from) in [(c.edge, c.s), (next, c.s - starts - long + out)] {
                let Some(facing) = end(street).map(|n| n * 4 + (street % 4 + 2) % 4) else { continue };
                for (_, o) in on(facing).filter(|(j, _)| *j != i) {
                    if let Turn::Back(s) = o.turn { let there = length(street) - s - LONG; if there > from - 2.0 { free = free.min(there - from); } }
                }
            }
            free -= LONG + GAP;
            for p in others {
                let d = *p - c.at.0;
                let ahead = d.dot(c.at.1);
                if (0.0..40.0).contains(&ahead) && d.dot(c.at.1.perp()).abs() < 2.7 { free = free.min(ahead - 5.5 - GAP); }
            }
            // Red, no room beyond, or somebody of the cross street still on the crossing.
            let line = length(c.edge) - LINE;
            if c.s <= line + 0.3 && !matches!(c.turn, Turn::Back(_)) {
                let ahead = end(c.edge);
                // A vehicle of the sortie goes first.
                let busy = ahead.is_some_and(|n| taken[n])
                    || ahead.is_some_and(|n| (0..4).filter(|d| d % 2 != c.edge % 2).any(|d| {
                        let away = n * 4 + d;
                        away != next && ends[away].0 < 9.0
                            || end(away).is_some_and(|m| { let to = m * 4 + (d + 2) % 4; to != next && ends[to].1 > length(to) - LINE + 0.4 })
                    }));
                // Who runs for their life takes a red light where nobody comes.
                let slips = || c.flees > 0.0 && (time / 0.9) as usize % 4 == c.edge % 4 && ahead.is_some_and(|n| (0..4).filter(|d| *d != (c.edge + 2) % 4).all(|d| {
                    // Nobody on the crossing or about to be.
                    let away = n * 4 + d;
                    ends[away].0 > 11.0 && end(away).is_none_or(|m| { let to = m * 4 + (d + 2) % 4; to == c.edge || on(to).all(|(_, o)| { let left = length(to) - LINE - o.s; left > 4.0 + 4.5 * o.speed.max(3.0) || left >= 0.0 && o.speed < 0.5 && !Self::green(to, time) }) })
                }));
                if busy || !Self::green(c.edge, time) && !slips() || room < LONG + GAP + 2.0 { free = free.min(line - c.s); }
            }
            let mut most = if c.cowers > 0.0 { 0.0 } else { (c.cruise * if c.flees > 0.0 { HURRY } else { 1.0 }).min((2.0 * BRAKE * free.max(0.0)).sqrt()) };
            if c.turn != Turn::Straight { most = most.min((BEND_SPEED * BEND_SPEED + 2.0 * BRAKE * (starts - c.s).max(0.0)).sqrt()); }
            let me = &mut self.cars[i];
            me.speed = if most > c.speed { (c.speed + PULL * dt).min(most) } else { (c.speed - 9.0 * dt).max(most) };
            // The last bit of road runs out as slowly as the square root does.
            if free < 0.05 { me.speed = 0.0; }
            me.s += me.speed * dt;
            if me.s >= starts + long {
                (me.s, me.edge) = (me.s - starts - long + out, next);
                let turn = self.choose(next, (c.flees > 0.0).then_some(c.from));
                self.cars[i].turn = turn;
            }
            let me = &mut self.cars[i];
            me.at = pose(me.edge, me.s, me.turn);
        }
    }

    /// Where a car is `alpha` of the way from the last tick to this one, and
    /// its heading as a target's is.
    pub fn place(&self, i: usize, alpha: f32) -> (Vec3, f32) {
        let c = &self.cars[i];
        let d = c.prev.1.lerp(c.at.1, alpha).normalize_or(c.at.1);
        (self.site.place(c.prev.0.lerp(c.at.0, alpha)) + Vec3::Y * STREET, self.site.heading + d.x.atan2(-d.y))
    }

    /// The town rises `since` seconds after the first shot: the next car is set
    /// alight when it is time. Its driver has left it.
    pub fn rise(&mut self, since: f32) -> Option<Vec3> {
        if self.fires >= FIRES || since < SPREADS * (self.fires as f32 + 0.6) { return None; }
        self.fires += 1;
        self.torch(self.fires, 0.0)
    }
    /// They have burnt for a while when a sortie begins with them.
    pub fn risen(&mut self) { while self.fires < FIRES { self.fires += 1; self.torch(self.fires, 25.0 + 9.0 * self.fires as f32); } }
    fn torch(&mut self, n: usize, age: f32) -> Option<Vec3> {
        // Spread round the town: the car nearest to a place in each part of it.
        let turn = (n as f32 + dice(n, 67) * 0.7) * std::f32::consts::TAU * 0.382;
        let half = node((NODES.0 * NODES.1 - 1) * 4);
        let spot = Vec2::from_angle(turn) * (0.45 + 0.45 * dice(n, 68)) * half;
        let middle = |c: &Car| c.s > 16.0 && c.s < length(c.edge) - LINE;
        let i = (0..self.cars.len()).filter(|&i| { let c = &self.cars[i]; c.wreck.is_none() && middle(c) && c.at.0.length() > QUIET })
            .min_by(|&a, &b| self.cars[a].at.0.distance(spot).total_cmp(&self.cars[b].at.0.distance(spot)))?;
        let c = &mut self.cars[i];
        (c.wreck, c.speed, c.prev) = (Some(age), 0.0, c.at);
        Some(self.place(i, 1.0).0)
    }

    /// Somebody shoots at `at`: whoever drives near gets away from it.
    pub fn gunfire(&mut self, at: Vec3) {
        let p = self.site.inside(at);
        let mut again = Vec::new();
        for (i, c) in self.cars.iter_mut().enumerate().filter(|(_, c)| c.wreck.is_none()) {
            if c.at.0.distance(p) > HEARD * 0.6 || c.flees > FLEES * 0.5 && c.from.distance(p) < 30.0 { continue; }
            (c.flees, c.from) = (FLEES * (0.6 + 0.8 * dice(i, 66)), p);
            if c.s < length(c.edge) - LINE - 4.0 && !matches!(c.turn, Turn::Back(_)) { again.push(i); }
        }
        for i in again { let edge = self.cars[i].edge; self.cars[i].turn = self.choose(edge, Some(p)); }
    }

    /// Something goes off at `at`: the cars wrecked by it.
    pub fn bang(&mut self, at: Vec3, missile: bool) -> Vec<usize> {
        let (p, up) = (self.site.inside(at), at.y - self.site.at.y);
        let mut out = Vec::new();
        let mut again = Vec::new();
        for (i, c) in self.cars.iter_mut().enumerate().filter(|(_, c)| c.wreck.is_none()) {
            let far = c.at.0.distance(p).hypot((up - 1.0).max(0.0));
            // Nobody stops in the middle of a crossing.
            if far < FRIGHT && c.s < length(c.edge) - LINE { c.cowers = COWER * (0.6 + 0.8 * dice(i, 65)); }
            if far < HEARD {
                (c.flees, c.from) = (FLEES * (0.6 + 0.8 * dice(i, 66)), p);
                // Whoever has not begun to turn yet takes the better way.
                if c.s < length(c.edge) - LINE - 4.0 && !matches!(c.turn, Turn::Back(_)) { again.push(i); }
            }
            if missile && far < MISSILE { c.hits = SHELLS; } else if !missile && far < SHELL { c.hits += 1; }
            if c.hits >= SHELLS { c.wreck = Some(0.0); c.speed = 0.0; c.prev = c.at; out.push(i); }
        }
        for i in again {
            let edge = self.cars[i].edge;
            self.cars[i].turn = self.choose(edge, Some(p));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn apart(t: &Traffic) -> f32 {
        // As three discs over the length of each.
        let discs = |c: &Car| [-1.45f32, 0.0, 1.45].map(|k| c.at.0 + c.at.1 * k);
        let mut least = f32::MAX;
        for (i, a) in t.cars.iter().enumerate() { for b in &t.cars[..i] {
            if a.at.0.distance(b.at.0) > 9.0 { continue; }
            for p in discs(a) { for q in discs(b) { least = least.min(p.distance(q)); } }
        } }
        least
    }

    #[test]
    fn traffic_flows_for_ten_minutes_and_nobody_touches() {
        // All streets, and with those round the march and a few more closed.
        for closed in [vec![], vec![Vec2::new(-84.0, 36.0), Vec2::new(-168.0, 36.0), Vec2::new(-126.0, 0.0), Vec2::new(-126.0, 72.0), Vec2::new(40.0, -72.0)]] {
            let mut t = Traffic::new(Site::default(), 170, &closed);
            assert!(t.cars.len() > 150, "{}", t.cars.len());
            let start = t.cars.clone();
            let (mut gone, mut least) = (vec![0.0f32; t.cars.len()], f32::MAX);
            for k in 0..600 * 30 {
                t.tick(&[], k as f32 / 30.0, 1.0 / 30.0);
                for (g, c) in gone.iter_mut().zip(&t.cars) { *g += c.speed / 30.0; }
                if k % 5 == 0 { least = least.min(apart(&t)); }
            }
            assert!(least > 1.95, "{least} m between two");
            let slowest = gone.iter().fold(f32::MAX, |a, b| a.min(*b));
            let mean = gone.iter().sum::<f32>() / gone.len() as f32 / 600.0;
            eprintln!("mean {mean:.1} m/s, slowest {slowest:.0} m, {least:.2} m apart");
            assert!(slowest > 600.0 && mean > 2.5, "{slowest} m, {mean} m/s");
            assert!(start.iter().zip(&t.cars).all(|(a, b)| a.paint == b.paint));
            for p in &closed { assert!(t.cars.iter().all(|c| c.at.0.distance(*p) > 5.0)); }
        }
    }

    #[test]
    fn most_drive_in_the_centre_and_go_on_doing_so() {
        let mut t = Traffic::new(Site::default(), 520, &[]);
        let half = -node(0);
        // Cars to the street, in the inner third and at the edge.
        let share = |t: &Traffic| {
            let inner = |p: Vec2| (p / half).abs().max_element() < 0.4;
            let streets = |to: bool| (0..NODES.0 * NODES.1 * 4).filter(|e| end(*e).is_some() && inner(node(*e) + DIRS[e % 4] * length(*e) * 0.5) == to).count() as f32;
            let cars = |to: bool| t.cars.iter().filter(|c| inner(c.at.0) == to).count() as f32;
            (cars(true) / streets(true), cars(false) / streets(false))
        };
        let at_first = share(&t);
        for k in 0..400 * 30 { t.tick(&[], k as f32 / 30.0, 1.0 / 30.0); }
        let later = share(&t);
        eprintln!("{at_first:?} cars to a street, then {later:?}");
        assert!(at_first.0 > 2.5 * at_first.1 && later.0 > 1.6 * later.1, "{at_first:?} {later:?}");
    }

    #[test]
    fn who_drives_towards_a_shot_turns_round() {
        let mut t = Traffic::new(Site::default(), 300, &[]);
        for k in 0..30 * 30 { t.tick(&[], k as f32 / 30.0, 1.0 / 30.0); }
        let towards = |t: &Traffic| t.cars.iter().filter(|c| c.wreck.is_none() && c.at.0.length() < 150.0 && c.at.1.dot(-c.at.0.normalize()) > 0.5 && c.speed > 1.0).count();
        let before = towards(&t);
        t.gunfire(Vec3::Y);
        let mut round = 0;
        for k in 900..900 + 12 * 30 {
            let was = t.cars.clone();
            t.tick(&[], k as f32 / 30.0, 1.0 / 30.0);
            round += was.iter().zip(&t.cars).filter(|(a, b)| matches!(a.turn, Turn::Back(_)) && a.edge != b.edge).count();
            assert!(was.iter().zip(&t.cars).all(|(a, b)| a.at.0.distance(b.at.0) < 0.8), "a jump");
        }
        eprintln!("{before} towards it, {round} turned round, {} still towards it; {:.2} m apart", towards(&t), apart(&t));
        assert!(round >= 5 && towards(&t) * 2 <= before.max(2) && apart(&t) > 1.4);
    }

    #[test]
    fn a_missile_wrecks_a_car_and_those_behind_wait() {
        let mut t = Traffic::new(Site::default(), 170, &[]);
        let at = t.place(3, 1.0).0;
        assert!(t.bang(at, true).contains(&3));
        assert!(t.cars[3].wreck.is_some());
        for k in 0..60 * 30 { t.tick(&[], k as f32 / 30.0, 1.0 / 30.0); }
        assert!(t.place(3, 1.0).0.distance(at) < 0.01);
        assert!(apart(&t) > 1.6, "{}", apart(&t));
    }

    #[test]
    fn they_get_away_from_a_fight_without_touching_and_drive_on_into_the_next_sortie() {
        let mut t = Traffic::new(Site::default(), 520, &[]);
        let run = |t: &mut Traffic, from: usize, secs: usize| { let mut least = f32::MAX; for k in from * 30..(from + secs) * 30 { t.tick(&[], k as f32 / 30.0, 1.0 / 30.0); if k % 5 == 0 { least = least.min(apart(t)); } } least };
        run(&mut t, 0, 60);
        let near = |t: &Traffic| t.cars.iter().filter(|c| c.wreck.is_none() && c.at.0.length() < 200.0).count();
        let before = near(&t);
        let mut least = f32::MAX;
        for k in 0..4 { t.bang(Vec3::Y, k == 0); least = least.min(run(&mut t, 60 + k * 15, 15)); }
        eprintln!("{before} cars near before, {} after, {least:.2} m apart", near(&t));
        assert!(near(&t) * 3 < before * 2 && least > 1.6, "{before} {} {least}", near(&t));
        let closed = Vec2::new(-84.0, 36.0);
        let mut next = Traffic::new(Site::default(), 520, &[closed]);
        let was: Vec<Vec2> = t.cars.iter().map(|c| c.at.0).collect();
        next.go_on(t);
        assert_eq!(next.cars.len(), was.len());
        assert!(next.cars.iter().zip(&was).all(|(c, p)| c.at.0 == *p));
        run(&mut next, 120, 40);
        assert!(next.cars.iter().all(|c| c.wreck.is_some() || c.at.0.distance(closed) > 5.0));
    }

    #[test]
    fn they_stop_before_what_stands_in_the_street() {
        let mut t = Traffic::new(Site::default(), 170, &[]);
        let block = pose(t.cars[0].edge, 60.0, Turn::Straight).0;
        for k in 0..90 * 30 { t.tick(&[block], k as f32 / 30.0, 1.0 / 30.0); }
        let near = t.cars.iter().map(|c| c.at.0.distance(block)).fold(f32::MAX, f32::min);
        assert!((4.5..12.0).contains(&near), "{near}");
    }
}
