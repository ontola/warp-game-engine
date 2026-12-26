//! People on foot in large numbers: everybody walks round a block, runs from
//! danger for a while, and lies where they fell. Where somebody is follows
//! from their [`Walk`] and the clock alone, so ten thousand of them cost a
//! game nothing a tick, and `render::crowd` draws them on the GPU by the same
//! rules (`shaders/crowd_walk.wgsl`: keep the two in step).
use glam::{Vec2, Vec3};

/// The radius people take a corner at, metres.
const CORNER: f32 = 1.5;

/// Seconds of a speech from one burst of applause to the next.
pub const ROUND: f32 = 9.0;

/// What somebody does who stands somewhere for a reason.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Part {
    /// Watches, shifts their weight, looks about.
    #[default]
    Bystander,
    /// Both hands on a weapon across the chest, turning to look all round.
    Guard,
    /// Speaks to a crowd: a hand at the microphone, the other one beating
    /// along, and a raised fist at the end of each round.
    Speaker,
    /// Listens, and cheers when the speaker's fist goes up; so many seconds
    /// after the front row, below one.
    Listener(f32),
}

fn smooth(a: f32, b: f32, v: f32) -> f32 { let t = ((v - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// How loudly a [`Part::Listener`] cheers at `time`, 0 to 1. Every round of
/// the speech ends in one, some of them wilder than others.
pub fn applause(time: f32) -> f32 {
    let (round, t) = ((time / ROUND).floor(), time.rem_euclid(ROUND));
    (0.55 + 0.45 * (round * 0.618_034).fract()) * smooth(5.6, 6.4, t) * (1.0 - smooth(7.4, 8.9, t))
}

/// How one person moves since the time `since`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    /// The middle of the block and its turn: its x axis is (cos yaw, -sin yaw) in x and z.
    pub middle: Vec3,
    pub yaw: f32,
    /// Half the size of the way round it, metres. The two are drawn as half
    /// floats: quarters of a metre are exact.
    pub half: Vec2,
    /// Metres along that way at `since`, seconds on the clock.
    pub along: f32,
    pub since: f32,
    /// Metres a second walking (0 stands, negative goes the other way round)
    /// and running, and for how many seconds they run first.
    pub walk: f32,
    pub run: f32,
    pub runs: f32,
    /// Where they look while they stand, radians from the way ahead.
    pub facing: f32,
    /// They fell at `since`.
    pub down: bool,
    /// What they do while they stand.
    pub part: Part,
}

/// The point `along` metres round a rounded rectangle, and the way there.
fn round_block(half: Vec2, along: f32) -> (Vec2, Vec2) {
    let r = CORNER.min(half.x).min(half.y);
    let side = 2.0 * (half - Vec2::splat(r));
    let bend = std::f32::consts::FRAC_PI_2 * r;
    let lap = 2.0 * (side.x + side.y + 2.0 * bend);
    let mut t = along - (along / lap).floor() * lap;
    let back = if t >= 0.5 * lap { t -= 0.5 * lap; -1.0 } else { 1.0 };
    let (p, way) = if t < side.x {
        (Vec2::new(t - 0.5 * side.x, -half.y), Vec2::X)
    } else if t < side.x + bend {
        let (s, c) = ((t - side.x) / r).sin_cos();
        (Vec2::new(0.5 * side.x + r * s, -0.5 * side.y - r * c), Vec2::new(c, s))
    } else if t < side.x + bend + side.y {
        (Vec2::new(half.x, t - side.x - bend - 0.5 * side.y), Vec2::Y)
    } else {
        let (s, c) = ((t - side.x - bend - side.y) / r).sin_cos();
        (Vec2::new(0.5 * side.x + r * c, 0.5 * side.y + r * s), Vec2::new(-s, c))
    };
    (p * back, way * back)
}

impl Walk {
    fn turned(&self, v: Vec2) -> Vec2 {
        let (s, c) = self.yaw.sin_cos();
        Vec2::new(c * v.x + s * v.y, c * v.y - s * v.x)
    }
    /// Metres along the way at `time`.
    pub fn reached(&self, time: f32) -> f32 {
        if self.down { return self.along; }
        let age = (time - self.since).max(0.0);
        let run = age.min(self.runs);
        self.along + run * self.run + (age - run) * self.walk
    }
    pub fn at(&self, time: f32) -> Vec3 {
        let p = self.turned(round_block(self.half, self.reached(time)).0);
        self.middle + Vec3::new(p.x, 0.0, p.y)
    }
    /// The way round the block where they are (x, z), as it counts up.
    pub fn way(&self, time: f32) -> Vec2 { self.turned(round_block(self.half, self.reached(time)).1) }
    /// How far a guard or a speaker has turned from where they look, radians;
    /// what they wear goes along.
    pub fn turned_by(&self, time: f32) -> f32 {
        if self.down || self.reached(time) != self.reached(time - 0.02) { return 0.0; }
        let own = std::f32::consts::TAU * self.middle.x.rem_euclid(1.0);
        match self.part {
            Part::Guard => 0.55 * (0.37 * time + own).sin() + 0.30 * (0.83 * time + 2.3 * own).sin(),
            Part::Speaker => 0.45 * (0.62 * time).sin(),
            _ => 0.0,
        }
    }
    pub fn running(&self, time: f32) -> bool { !self.down && time - self.since < self.runs }

    /// From `from` straight on along `dir` (x and z, one long) for `metres` at
    /// `speed`, and stand there: one side of a block that is laid along it.
    pub fn straight(from: Vec3, dir: Vec2, metres: f32, speed: f32, time: f32) -> Self {
        // As the picture has it, in half floats.
        let speed = (speed * 64.0).round() / 64.0;
        let half = Vec2::new((metres * 0.5 + CORNER + 0.25).mul_add(4.0, 0.0).ceil() / 4.0, 2.0);
        let mut out = Self { middle: from, yaw: (-dir.y).atan2(dir.x), half, along: 0.0, since: time, walk: 0.0, run: speed, runs: metres / speed.max(0.1), facing: 0.0, down: false, part: Part::Bystander };
        out.middle -= out.at(time) - from;
        out
    }

    /// Run from `from` for `seconds` at `speed`, starting now: the way round the
    /// block that leads off, and on foot in that direction afterwards.
    pub fn flee(&mut self, from: Vec3, speed: f32, seconds: f32, time: f32) {
        if self.down { return; }
        let off = self.at(time) - from;
        let side = if self.way(time).dot(Vec2::new(off.x, off.z)) >= 0.0 { 1.0 } else { -1.0 };
        *self = Self { along: self.reached(time), since: time, run: speed * side, runs: seconds, walk: self.walk.abs() * side, part: Part::Bystander, ..*self };
    }
    /// Fall where they are.
    pub fn fall(&mut self, time: f32) {
        if !self.down { *self = Self { along: self.reached(time), since: time, down: true, ..*self }; }
    }

    /// The record `crowd_walk.wgsl` reads: middle and turn, then four words of
    /// the way, the facing, and the seconds of running with what they do.
    pub fn record(&self) -> ([f32; 4], [u32; 4], f32, [f32; 2]) {
        let pair = |a: f32, b: f32| u32::from(half(a)) | u32::from(half(b)) << 16;
        (self.middle.extend(self.yaw).to_array(), [pair(self.half.x, self.half.y), self.along.to_bits(), self.since.to_bits(), pair(self.walk, self.run)],
            self.facing, [self.runs, match self.part {
                _ if self.down => 2.0,
                Part::Bystander => 1.0,
                Part::Guard => 3.0,
                Part::Speaker => 4.0,
                Part::Listener(late) => 5.0 + late.clamp(0.0, 0.99),
            }])
    }
}

/// A half float, rounded to nearest; for the sizes and speeds of a walk.
fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    let e = (bits >> 23 & 0xff) as i32 - 112;
    if e <= 0 { return sign; }
    if e >= 31 { return sign | 0x7bff; }
    // A carry out of the mantissa goes on into the exponent, as it should.
    sign | (((e as u32) << 10 | bits >> 13 & 0x3ff) + (bits >> 12 & 1)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk() -> Walk { Walk { middle: Vec3::new(100.0, 5.0, -40.0), yaw: 0.7, half: Vec2::new(28.0, 22.0), along: 3.0, since: 10.0, walk: 1.4, run: 0.0, runs: 0.0, facing: 0.0, down: false, part: Part::Bystander } }

    #[test]
    fn it_goes_round_without_a_jump() {
        let w = walk();
        for k in 0..20_000 {
            let t = 10.0 + k as f32 * 0.02;
            let (a, b) = (w.at(t), w.at(t + 0.02));
            assert!((a.distance(b) - 0.028).abs() < 0.003, "{} at {t}", a.distance(b));
            let step = Vec2::new(b.x - a.x, b.z - a.z);
            assert!(step.normalize().dot(w.way(t)) > 0.98);
        }
    }

    #[test]
    fn a_straight_way_starts_where_it_should_and_ends_there() {
        for k in 0..24 {
            let (dir, from) = (Vec2::from_angle(k as f32 * 0.7), Vec3::new(12.0, 3.0, -7.0));
            let w = Walk::straight(from, dir, 31.0, 4.7, 20.0);
            assert!(w.at(20.0).distance(from) < 1e-4);
            assert!(w.way(22.0).dot(dir) > 0.999);
            let end = from + Vec3::new(dir.x, 0.0, dir.y) * 31.0;
            assert!(w.at(27.0).distance(end) < 0.01 && w.at(90.0) == w.at(27.0), "{}", w.at(27.0));
        }
    }

    #[test]
    fn fleeing_leads_away_and_falling_stays() {
        for from in [Vec3::new(80.0, 5.0, -40.0), Vec3::new(120.0, 5.0, -40.0)] {
            let mut w = walk();
            let before = w.at(30.0);
            w.flee(from, 5.0, 2.0, 30.0);
            assert!(w.at(30.0).distance(before) < 1e-3);
            assert!(w.at(31.0).distance(from) >= before.distance(from) && w.running(31.0) && !w.running(32.5));
            w.fall(33.0);
            assert_eq!(w.at(33.0), w.at(90.0));
        }
    }

    #[test]
    fn half_floats_round() {
        for (v, bits) in [(0.0, 0), (1.0, 0x3c00), (-2.0, 0xc000), (28.25, 0x4f10), (1.9999, 0x4000)] { assert_eq!(half(v), bits, "{v}"); }
    }
}
