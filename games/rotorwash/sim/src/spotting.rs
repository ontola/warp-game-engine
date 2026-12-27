//! Who has been seen. Nobody knows every enemy: command gives the place of
//! some, of others only the area, and the rest have to be spotted. Whoever
//! keeps their eyes on one for a moment marks it for both seats; a quick look
//! round marks nobody. The displays, the AI gunner and the AI pilot all go by
//! this, so that the computer never knows more than a person could.
use crate::flight::Ground;
use crate::mission::{Target, TargetKind};
use crate::{turret_direction, Event, Seat, World, field_of_view, TADS, TADS_FOV};
use glam::{Vec2, Vec3};
use serde::Serialize;

/// What the crew knows of one target.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Intel {
    /// How far it has been made out, 0 to 1.
    pub seen: f32,
    /// It is marked, and for how long.
    pub known: bool,
    pub since: f32,
    /// Nothing stands between it and the aircraft (looked at in turn), and the
    /// seconds since that was so.
    pub clear: bool,
    pub ago: f32,
    /// Where it was then.
    pub last: Vec3,
    /// How well it has the aircraft in sight: `NOTICES` and they shoot.
    eyes: f32,
    /// Seconds since it last fired.
    fired: f32,
    /// The computer pilot has called it out: it goes by that itself, but the
    /// gunner still has to find it.
    pub called: bool,
}

/// Somewhere here, says command: the middle is not where they are.
#[derive(Clone, Debug, Serialize)]
pub struct Area { pub at: Vec3, pub radius: f32, pub who: Vec<usize>,
    /// Command has said so by now.
    pub told: bool }

impl Area {
    /// The place command knows best: a small circle, and they are not in its middle.
    pub(crate) fn narrow(self) -> Self { Self { at: self.at + Vec3::new(9.0, 0.0, -7.0), radius: NARROW, told: true, ..self } }
}

/// Seconds out of sight until one that drives is lost, and how long the mark
/// of where it was last seen stays.
const LOST: f32 = 60.0;
pub const GHOST: f32 = 75.0;
/// The computer crew goes by one that drives for this long after losing it.
const FRESH: f32 = 6.0;
/// How far from the middle of the gunner's sight somebody may be to be tagged,
/// as a share of the height of the picture, and how near the last tagged spot
/// tagging lets go of it, metres.
const TAG_NEAR: f32 = 0.16;
const SAME_SPOT: f32 = 8.0;
/// How far beside the pilot's look somebody may be to be pointed out, radians.
const POINT_NEAR: f32 = 0.05;
/// How large something must look to be made out at all, and at once, radians.
const SMALL: f32 = 0.0046;
const LARGE: f32 = 0.0125;
/// From the middle of the view: as good as it gets, and too far aside.
const CENTRE: f32 = 0.07;
const ASIDE: f32 = 0.42;
/// Seconds it takes at best, and until what was half made out is forgotten.
const QUICKEST: f32 = 0.9;
const FORGETS: f32 = 6.0;
/// Out of sight for less than this it counts as seen: lines of sight take turns.
const BLINK: f32 = 0.6;
/// Radius of the area where command knows best who is there, metres.
pub(crate) const NARROW: f32 = 28.0;
/// How close together a squad stands, metres.
const SQUAD: f32 = 7.5;

/// How far from either end the woods are looked at, and how many metres of
/// leaves hide what is behind them: the edge of a crown does not, a tree does.
const WOODS: f32 = 170.0;
const HIDES: f32 = 2.2;
/// Seconds somebody has to have the aircraft in clear sight before they shoot,
/// and how long they go on where they lost it.
const NOTICES: f32 = 0.9;
const GUESSES: f32 = 1.8;

/// How many metres of the line from `end` to `far` run through crowns, near `end`.
fn leaves(ground: &dyn Ground, end: Vec3, far: Vec3) -> f32 {
    const STEP: f32 = 9.0;
    let long = end.distance(far);
    let way = (far - end) / long.max(0.01);
    let flat = Vec2::new(way.x, way.z);
    let (mut through, mut met) = (0.0, Vec::<Vec3>::new());
    for k in 0..=(long.min(WOODS) / STEP) as i32 {
        let p = end + way * (k as f32 * STEP);
        if p.y - ground.about(p.x, p.z) > 32.0 { break; }
        for t in ground.trees(p.x, p.z, STEP * 0.5 + 5.0) {
            if met.contains(&t.foot) { continue; }
            met.push(t.foot);
            // Along the part that passes this trunk, half a metre at a time.
            let by = Vec2::new(t.foot.x - end.x, t.foot.z - end.z).dot(flat) / flat.length_squared().max(1e-4);
            let reach = t.crown / flat.length().max(0.3);
            let (a, b) = ((by - reach).max(0.0), (by + reach).min(long));
            for n in 0..((b - a) * 2.0).max(0.0) as i32 {
                let q = end + way * (a + n as f32 * 0.5);
                let share = (q.y - t.foot.y) / t.height;
                if (0.08..1.0).contains(&share) && Vec2::new(q.x - t.foot.x, q.z - t.foot.z).length() < t.crown * (1.0 - share) { through += 0.5; }
            }
            if through >= HIDES { return through; }
        }
    }
    through
}

/// Whether `to` can be seen from `from`: past the land, the houses and the
/// trees round both ends. The same for both sides.
pub fn clear_line(world: &World, ground: &dyn Ground, from: Vec3, to: Vec3) -> bool {
    let far = from.distance(to);
    if (1..24).any(|s| { let p = from.lerp(to, s as f32 / 24.0); p.y < ground.about(p.x, p.z) + 0.3 }) { return false; }
    if world.plan.houses.walls(&world.plan.bridges, from, to, 0.0).any(|b| b.enter(from, to).is_some()) { return false; }
    // The woods round either end: over the middle the line runs above them.
    leaves(ground, to, from) + if far > WOODS { leaves(ground, from, to) } else { 0.0 } < HIDES
}

/// How wide it is to the eye, metres.
fn size(t: &Target) -> f32 { if t.kind == TargetKind::Man { 1.8 } else { 4.6 } }

impl Intel {
    pub fn new(at: Vec3) -> Self { Self { seen: 0.0, known: false, since: 0.0, clear: false, ago: 99.0, last: at, eyes: 0.0, fired: 99.0, called: false } }
}

/// What the crew knows when a sortie begins. At the camp: where the trucks are,
/// and that somewhere among them there are guns.
pub fn brief(plan: &crate::mission::Plan) -> Vec<Intel> {
    plan.targets.iter().map(|t| { let i = Intel::new(t.pos); if plan.escort.is_none() && plan.column.is_none() && plan.lesson.is_none() && t.kind == TargetKind::Truck { Intel { known: true, seen: 1.0, ago: 0.0, ..i } } else { i } }).collect()
}

impl World {
    /// Somebody has made it out.
    pub fn knows(&self, k: usize) -> bool { self.intel[k].known }

    /// Known, and about where they saw it: what drives is somewhere else after a while.
    pub fn fresh(&self, k: usize) -> bool { self.intel[k].known && (self.intel[k].ago < FRESH || self.plan.targets[k].velocity().length() <= 1.0) }

    /// The pilot points out whom they look at, also somebody not made out yet:
    /// that one stays marked until it is down. Again on the same one, or on
    /// nobody, lets go.
    pub(crate) fn point_out(&mut self, look: Vec3) {
        let from = self.body.point(self.eye(Seat::Pilot));
        let best = self.near_the_look(from, self.body.rot * look, POINT_NEAR);
        self.pointed = best.filter(|k| self.pointed != Some(*k));
        self.spot = None;
        self.tagged(Seat::Pilot);
    }

    /// The gunner tags who is nearest the sight, or with nobody there the spot
    /// it looks at. Again on the same lets go. Their own gun goes on as it was.
    pub(crate) fn tag_from_the_sight(&mut self, look: Vec3, ground: &dyn Ground) {
        let (from, dir) = self.sight_line(look);
        let best = self.near_the_look(from, dir, TAG_NEAR * if self.steady() { self.camera_view() } else { crate::TADS_FOV[0] });
        if best.is_some() {
            (self.pointed, self.spot) = (best.filter(|k| self.pointed != Some(*k)), None);
            return self.tagged(Seat::Gunner);
        }
        let was = self.spot.take();
        self.pointed = None;
        let Some(at) = self.surface(from, dir, ground).map(|d| from + dir * d) else { return };
        if was.is_some_and(|w| w.distance(at) < SAME_SPOT) { return; }
        self.spot = Some(at);
        self.events.push(Event::SpotTagged { pos: at });
    }

    fn tagged(&mut self, by: Seat) {
        if let Some(k) = self.pointed { self.tell(k); self.events.push(Event::Pointed { target: k, seat: by.index() }); }
    }

    /// The live enemy that can be made out within `near` radians of a look.
    fn near_the_look(&self, from: Vec3, dir: Vec3, near: f32) -> Option<usize> {
        self.plan.targets.iter().enumerate().filter(|(k, t)| t.alive() && t.centre().distance(from) < 2600.0 && (self.intel[*k].clear || self.intel[*k].ago < BLINK))
            .map(|(k, t)| { let to = t.centre() - from; (k, dir.angle_between(to) - size(t) / to.length().max(1.0)) }).filter(|(_, a)| *a < near)
            .min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
    }

    /// What is tagged: who, or only where.
    pub fn tag(&self) -> Option<(Option<usize>, Vec3)> {
        self.pointed_at().map(|(k, at)| (Some(k), at)).or(self.spot.map(|at| (None, at)))
    }

    /// Whom one of them tagged and where: there, or where they last saw it.
    pub fn pointed_at(&self) -> Option<(usize, Vec3)> {
        self.pointed.filter(|k| self.plan.targets[*k].alive()).map(|k| (k, if self.in_sight(k) { self.plan.targets[k].centre() } else { self.intel[k].last + Vec3::Y }))
    }

    /// It is known and in plain sight, so a mark may lie on it: no mark shows
    /// through a house or a hill. The one the sight is locked on always has one.
    pub fn in_sight(&self, k: usize) -> bool { self.in_plain_sight(k) || self.track == Some(k) }
    /// The same, whatever the sight is locked on.
    pub fn in_plain_sight(&self, k: usize) -> bool { self.intel[k].known && self.intel[k].ago < BLINK }

    /// Where one was last seen that is out of sight, and how fresh that is, 1 to 0.
    pub fn ghost(&self, k: usize) -> Option<(Vec3, f32)> {
        let i = &self.intel[k];
        (!self.in_sight(k) && self.plan.targets[k].alive() && i.since > 0.0 && (i.ago < GHOST || self.pointed == Some(k))).then(|| (i.last, if self.pointed == Some(k) { 1.0 } else { 1.0 - i.ago / GHOST }))
    }

    /// The driver saw one about there: where to look, not a mark on it.
    pub(crate) fn hint(&mut self, k: usize) {
        let fresh = self.fresh(k);
        let i = &mut self.intel[k];
        if !fresh { (i.last, i.ago, i.since) = (self.plan.targets[k].pos, BLINK, i.since.max(0.01)); }
    }

    /// Nobody finds anybody: command narrows down where the nearest is, a
    /// little more each time.
    pub(crate) fn narrow_down(&mut self) {
        let from = self.body.pos;
        let hidden: Vec<usize> = (0..self.intel.len()).filter(|&k| self.plan.targets[k].alive() && !self.fresh(k)).collect();
        let Some(&k) = hidden.iter().min_by(|a, b| self.plan.targets[**a].pos.distance(from).total_cmp(&self.plan.targets[**b].pos.distance(from))) else { return };
        let at = self.plan.targets[k].pos;
        if let Some(a) = self.plan.areas.iter_mut().find(|a| a.told && a.who.contains(&k)) {
            (a.at, a.radius) = (a.at.lerp(at, 0.5), (a.radius * 0.6).max(NARROW * 0.5));
            return;
        }
        let who = hidden.into_iter().filter(|&j| self.plan.targets[j].pos.distance(at) < 40.0).collect();
        self.plan.areas.push(Area { at: at + Vec3::new(18.0, 0.0, -14.0), radius: 60.0, who, told: true });
    }

    /// It is under the crosshair.
    pub fn tell(&mut self, k: usize) {
        let i = &mut self.intel[k];
        if !i.known { (i.known, i.since, i.seen) = (true, 0.0, 1.0); }
        (i.last, i.ago) = (self.plan.targets[k].pos, 0.0);
    }

    /// Enemy `k` sees the aircraft, or did a moment ago. Nobody sees through
    /// what the crew cannot see through.
    pub fn seen_by(&self, k: usize) -> bool { self.intel[k].eyes > NOTICES }

    #[cfg(test)]
    pub(crate) fn stared_at(&mut self) { self.intel = self.plan.targets.iter().map(|t| Intel { eyes: NOTICES + GUESSES, ..Intel::new(t.pos) }).collect(); }

    /// One tick of looking.
    pub(crate) fn spot_enemies(&mut self, ground: &dyn Ground, dt: f32) {
        let n = self.plan.targets.len();
        if n == 0 { return; }
        for e in &self.events { if let Event::EnemyShot { target } = e { self.intel[*target].fired = 0.0; } }
        let eye = self.body.point(TADS);
        // One line of sight a tick, in turn.
        for step in 0..n {
            self.looking = (self.looking + 1) % n;
            let t = &self.plan.targets[self.looking];
            if t.alive() && t.pos.distance(eye) < 2600.0 {
                self.intel[self.looking].clear = clear_line(self, ground, eye, t.centre() + Vec3::Y * 0.3);
                break;
            }
            self.intel[self.looking].clear = false;
            if step + 1 == n { return; }
        }
        // Whom either of them has before their eyes: the best one only.
        let mut before = [None; 2];
        for seat in [Seat::Pilot, Seat::Gunner] {
            let camera = seat == Seat::Gunner && self.through_camera();
            let (gaze, zoom) = if camera { (self.tads + self.pan, TADS_FOV[0] / field_of_view(self.tads_zoom)) } else { (self.heads[seat.index()], 1.0) };
            let gaze = self.body.rot * turret_direction(gaze);
            let warm = camera && self.vision[1].thermal();
            before[seat.index()] = (0..n).filter(|&k| self.plan.targets[k].alive() && self.intel[k].clear && !self.intel[k].known).filter_map(|k| {
                let (t, i) = (&self.plan.targets[k], &self.intel[k]);
                let to = t.centre() - eye;
                let large = ((size(t) / to.length().max(1.0) * zoom - SMALL) / (LARGE - SMALL)).min(1.0);
                let off = gaze.angle_between(to) * zoom;
                let centre = 1.0 - ((off - CENTRE) / (ASIDE - CENTRE)).clamp(0.0, 1.0);
                if large <= 0.0 || centre <= 0.0 { return None; }
                let stands_out = if i.fired < 1.0 { 2.2 } else if t.velocity().length() > 3.0 { 1.5 } else { 1.0 } * if warm { 1.5 } else { 1.0 };
                Some((k, (large * centre * centre * stands_out).min(1.2)))
            }).max_by(|a, b| a.1.total_cmp(&b.1));
        }
        let mut found = None;
        let pointed = self.pointed;
        for k in 0..n {
            let alive = self.plan.targets[k].alive();
            let (at, moves) = (self.plan.targets[k].pos, self.plan.targets[k].velocity().length() > 1.0);
            let i = &mut self.intel[k];
            i.fired += dt;
            i.eyes = if i.clear { (i.eyes + dt).min(NOTICES + GUESSES) } else { (i.eyes - dt).max(0.0) };
            if !alive { i.seen = 0.0; continue; }
            if i.clear && i.known { (i.ago, i.last) = (0.0, at); } else { i.ago += dt; }
            if i.known {
                i.since += dt;
                if i.ago > LOST && moves && pointed != Some(k) { (i.known, i.seen) = (false, 0.0); }
                continue;
            }
            let look = before.iter().flatten().filter(|b| b.0 == k).map(|b| b.1).fold(0.0, f32::max);
            i.seen = if look > 0.0 { i.seen + look * dt / QUICKEST } else { (i.seen - dt / FORGETS).max(0.0) };
            // A person looks for themselves: the computer pilot only calls out.
            let pilots = !before[1].is_some_and(|b| b.0 == k);
            if i.seen >= 1.0 && pilots && self.computers == [true, false] {
                if !std::mem::replace(&mut i.called, true) { self.events.push(Event::Spotted { target: k, seat: 0 }); }
                i.seen = 0.0;
                continue;
            }
            if i.seen >= 1.0 {
                (i.known, i.since, i.ago, i.last) = (true, 0.0, 0.0, at);
                let seat = usize::from(before[1].is_some_and(|b| b.0 == k));
                self.events.push(Event::Spotted { target: k, seat });
                found = Some(k);
            }
        }
        // In the town they stand in ranks and squads: who sees one sees those
        // beside him, unless a wall hides them.
        if let Some(k) = found.filter(|_| self.plan.city.is_some()) {
            let (at, kind) = (self.plan.targets[k].pos, self.plan.targets[k].kind);
            for j in 0..n { let t = &self.plan.targets[j]; if t.alive() && t.kind == kind && t.pos.distance(at) < SQUAD && self.intel[j].clear { self.tell(j); } }
        }
        // An area is done with once everybody in it is found or down.
        let (intel, targets) = (&self.intel, &self.plan.targets);
        self.plan.areas.retain(|a| a.who.iter().any(|&k| targets[k].standing() && !intel[k].known));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::{Body, Flat};
    use crate::{angles, SeatInput, TICK_HZ};

    /// In the air at 60 m, `far` metres from the only truck, nose at it.
    fn before_a_truck(far: f32) -> (World, usize) {
        let mut w = World::on_flat(0.0).hot();
        let k = w.plan.targets.iter().position(|t| t.kind == TargetKind::Truck).unwrap();
        for (i, t) in w.plan.targets.iter_mut().enumerate() { t.present = i == k; }
        for i in &mut w.intel { i.known = false; }
        w.body = Body::parked(w.plan.targets[k].pos + Vec3::new(0.0, 60.0, far), 0.0);
        w.on_ground = false;
        w.flying = Some(Seat::Pilot);
        w.controls.collective = w.frame.hover_collective;
        w.centre = 1.0;
        (w, k)
    }
    fn look(w: &mut World, ground: &dyn Ground, seconds: f32, turn: impl Fn(&World, f32) -> Vec3) -> usize {
        let mut spotted = 0;
        for n in 0..(seconds * TICK_HZ) as usize {
            let mut input = [SeatInput { look: Vec3::Z, ..Default::default() }; 2];
            input[1].look = turn(w, n as f32 / TICK_HZ);
            w.tick(input, ground);
            spotted += w.events.iter().filter(|e| matches!(e, Event::Spotted { .. })).count();
        }
        spotted
    }

    #[test]
    fn whom_the_pilot_points_out_stays_marked_behind_a_hill() {
        let (mut w, k) = before_a_truck(900.0);
        let at = |w: &World| (w.body.rot.inverse() * (w.plan.targets[k].centre() - w.body.point(w.eye(Seat::Pilot)))).normalize();
        let still = [SeatInput { look: Vec3::Z, ..Default::default() }; 2];
        for _ in 0..240 { w.tick(still, &Flat(0.0)); }
        assert!(!w.knows(k));
        let mut input = still;
        input[0] = SeatInput { look: at(&w), point: true, ..Default::default() };
        w.tick(input, &Flat(0.0));
        assert!(w.knows(k) && w.pointed == Some(k) && w.missile_target().is_some_and(|t| t.0 == Some(k)));
        w.intel[k].ago = 200.0;
        assert!(w.ghost(k).is_some_and(|g| g.1 == 1.0), "for as long as it takes");
        // Again on the same one lets go.
        input[0].look = at(&w);
        w.tick(input, &Flat(0.0));
        assert_eq!(w.pointed, None);
    }

    /// The gunner tags for the pilot's missiles, and their own gun and laser
    /// have nothing to do with it.
    #[test]
    fn the_gunner_tags_an_enemy_or_a_spot() {
        let g = Flat(0.0);
        let (mut w, k) = before_a_truck(900.0);
        let to = |w: &World| (w.body.rot.inverse() * (w.plan.targets[k].centre() - w.body.point(w.eye(Seat::Gunner)))).normalize();
        let still = [SeatInput { look: Vec3::Z, ..Default::default() }; 2];
        for _ in 0..240 { w.tick(still, &g); }
        let mut input = still;
        input[1] = SeatInput { look: to(&w), point: true, ..Default::default() };
        w.tick(input, &g);
        assert!(w.pointed == Some(k) && w.locked().is_none(), "{:?}", w.tag());
        assert_eq!(w.missile_target().map(|t| t.0), Some(Some(k)));
        // Beside it: the ground there.
        input[1].look = (to(&w) + Vec3::new(0.4, -0.05, 0.0)).normalize();
        w.tick(input, &g);
        let spot = w.spot.expect("a spot");
        assert!(w.pointed.is_none() && spot.y.abs() < 0.5);
        assert_eq!(w.missile_target(), Some((None, spot)));
        // Again lets go.
        w.tick(input, &g);
        assert!(w.tag().is_none());
    }

    /// A tree before somebody hides them, and the aircraft from them; a twig
    /// does not, and neither does a tree beside the line.
    #[test]
    fn a_tree_hides_both_from_each_other() {
        struct Wood(f32);
        impl Ground for Wood {
            fn height(&self, _: f32, _: f32) -> f32 { 0.0 }
            fn trees(&self, x: f32, z: f32, reach: f32) -> Vec<crate::trees::Tree> {
                [-560.0f32, -30.0].iter().map(|&at| crate::trees::Tree { foot: Vec3::new(self.0, 0.0, at), height: 24.0, crown: 3.5 })
                    .filter(|t| Vec2::new(x - t.foot.x, z - t.foot.z).length() < reach).collect()
            }
        }
        let w = World::on_flat(0.0);
        let (man, high, low) = (Vec3::new(0.0, 1.2, -600.0), Vec3::new(0.0, 60.0, 0.0), Vec3::new(0.0, 8.0, 0.0));
        for from in [high, low] {
            assert!(!clear_line(&w, &Wood(0.0), from, man) && !clear_line(&w, &Wood(0.0), man, from), "behind a tree, from {from}");
            assert!(clear_line(&w, &Wood(4.5), from, man) && clear_line(&w, &Wood(4.5), man, from), "beside it, from {from}");
        }
    }

    #[test]
    fn a_look_marks_and_a_sweep_does_not() {
        let at = |w: &World| turret_direction(angles(w.body.rot.inverse() * (w.plan.targets.iter().find(|t| t.present).unwrap().centre() - w.body.point(TADS))));
        let (mut w, k) = before_a_truck(350.0);
        assert_eq!(look(&mut w, &Flat(0.0), 3.0, |_, t| turret_direction(Vec2::new(t * std::f32::consts::TAU / 3.0 - 3.1, -0.15))), 0, "swept past it");
        assert_eq!(look(&mut w, &Flat(0.0), 2.0, |w, _| at(w)), 1);
        assert!(w.knows(k));
        let (mut w, _) = before_a_truck(2200.0);
        assert_eq!(look(&mut w, &Flat(0.0), 6.0, |w, _| at(w)), 0, "a dot on the horizon");
        // Behind a hill it is not there.
        struct Hill(f32);
        impl Ground for Hill { fn height(&self, x: f32, z: f32) -> f32 { 90.0 * (-((z - self.0) / 40.0).powi(2) - (x * 0.0)).exp() } }
        let (mut w, k) = before_a_truck(350.0);
        let hill = Hill(w.plan.targets[k].pos.z + 170.0);
        assert_eq!(look(&mut w, &hill, 4.0, |w, _| at(w)), 0, "through a hill");
    }
}
