//! The first flight as the players see it: where the test range lies, what to
//! do now in the words of their own controls, and which button that is.
use crate::buttons::Part;
use crate::menu::Hands;
use glam::Vec2;
use rotorwash::cockpit::Seat;
use rotorwash::lesson::Task;
use rotorwash::World;

/// The range on the map: the test car's place, the track there from afar, and where Shield hides.
pub struct Spot { pub at: Vec2, pub track: Vec<Vec2>, pub hide: Vec2 }

/// Metres round the car without trees, and how long the track is.
pub const CLEAR: f32 = 135.0;
const TRACK: f32 = 420.0;

/// The levellest dry meadow a short flight from `pad`; `height` is none where nothing can stand.
pub fn find(pad: Vec2, height: impl Fn(Vec2) -> Option<f32>) -> Option<Spot> {
    let turn = |k: usize, n: usize| Vec2::from_angle(k as f32 * std::f32::consts::TAU / n as f32);
    let rough = |p: Vec2| {
        let h = height(p)?;
        // Along the edges a slope is no harm.
        [(35.0, 1.0), (75.0, 0.7), (115.0, 0.45)].iter().flat_map(|&(r, w)| (0..8).map(move |k| (turn(k, 8) * r, w))).try_fold(0.0f32, |worst, (off, w)| Some(worst.max((height(p + off)? - h).abs() * w)))
    };
    let (_, at) = (0..11).flat_map(|r| (0..36).map(move |k| pad + turn(k, 36) * (520.0 + 45.0 * r as f32)))
        .filter_map(|p| Some((rough(p)? + p.distance(pad) * 0.004, p))).min_by(|a, b| a.0.total_cmp(&b.0))?;
    let level = height(at)?;
    // The way there that climbs least, not from the side the helicopter comes from.
    let from = (pad - at).normalize();
    let steep = |d: Vec2| (0..14).try_fold(0.0f32, |worst, k| { let s = 30.0 + 30.0 * k as f32; Some(worst.max((height(at + d * s)? - height(at + d * (s - 30.0))?).abs())) });
    let (_, way) = (0..24).map(|k| turn(k, 24)).filter(|d| d.dot(from) < 0.3).filter_map(|d| Some((steep(d)?, d))).min_by(|a, b| a.0.total_cmp(&b.0))?;
    let (_, hide) = (0..36).map(|k| turn(k, 36)).filter(|d| d.dot(way) < 0.6 && d.dot(from) < 0.7).filter_map(|d| { let p = at + d * (CLEAR + 22.0); Some(((height(p)? - level).abs(), p)) }).min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(Spot { at, track: (0..=14).rev().map(|k| at + way * (k as f32 * TRACK / 14.0).max(6.0)).collect(), hide })
}

/// What to do now, for whoever sits in `seat` with these `hands`.
pub fn hint(world: &World, seat: Seat, hands: Hands) -> Option<String> {
    let l = world.plan.lesson.as_ref()?;
    let task = l.task();
    if task == Task::Done { return None; }
    if l.flies > 0.0 { return Some("AUTOPILOT: PULLING UP".into()); }
    let who = task.seat();
    if task != Task::Raid && who != seat {
        return Some(if world.computers[who.index()] {
            match (seat, task) {
                (Seat::Pilot, Task::Gun) => "KEEP HER STILL. YOUR GUNNER SHOOTS".into(),
                (Seat::Pilot, _) => "KEEP HER STILL. YOUR GUNNER IS ON IT".into(),
                _ => "LOOK ROUND. YOUR PILOT IS FLYING".to_owned(),
            }
        } else { format!("WAIT FOR YOUR {}", if who == Seat::Pilot { "PILOT" } else { "GUNNER" }) });
    }
    let [vr, pad, keys] = match (task, seat) {
        (Task::Lift, _) => ["PUSH THE LEFT STICK UP TO CLIMB", "PUSH THE LEFT STICK UP TO CLIMB", "HOLD SPACE TO CLIMB"],
        (Task::Hold, _) => ["LET GO OF BOTH STICKS", "LET GO OF BOTH STICKS", "LET GO OF EVERY KEY"],
        (Task::Fly, _) => ["RIGHT STICK FORWARD TO FLY, LEFT STICK SIDEWAYS TO TURN. GO TO THE MARK", "RIGHT STICK FORWARD TO FLY, LEFT STICK SIDEWAYS TO TURN. GO TO THE MARK", "HOLD W TO FLY, Q AND E TO TURN. GO TO THE MARK"],
        (Task::Stop, _) => ["RIGHT STICK BACK TO SLOW DOWN. LET GO WHEN YOU HANG STILL", "RIGHT STICK BACK TO SLOW DOWN. LET GO WHEN YOU HANG STILL", "HOLD S TO SLOW DOWN. LET GO WHEN YOU HANG STILL"],
        (Task::Find, _) => ["LOOK ROUND THE EDGE OF THE FOREST. LEFT STICK UP ZOOMS IN", "RIGHT STICK LOOKS ROUND THE EDGE OF THE FOREST. LEFT STICK UP ZOOMS IN", "LOOK ROUND THE EDGE OF THE FOREST WITH THE MOUSE. W ZOOMS IN"],
        (Task::Gun, _) => ["CROSS ON A TRUCK. HOLD THE RIGHT GRIP AND PULL THE TRIGGER", "CROSS ON A TRUCK. HOLD RT TO FIRE", "CROSS ON A TRUCK. HOLD THE LEFT MOUSE BUTTON"],
        (Task::Tag, _) => ["CROSS ON THE TANK. PRESS Y", "CROSS ON THE TANK. PRESS LEFT ON THE CROSS", "CROSS ON THE TANK. PRESS THE LEFT ARROW"],
        (Task::Hellfire, _) => ["NOSE TO THE TANK. HOLD THE RIGHT GRIP AND PULL THE TRIGGER", "NOSE TO THE TANK. PULL RT", "NOSE TO THE TANK. LEFT MOUSE BUTTON"],
        (Task::Rockets, _) if world.weapon == rotorwash::hydra::Weapon::Hellfire => ["PRESS A FOR ROCKETS", "PRESS RB FOR ROCKETS", "PRESS G FOR ROCKETS"],
        (Task::Rockets, _) => ["NOSE TO A TRUCK. HOLD THE GRIP AND THE TRIGGER", "NOSE TO A TRUCK. HOLD RT", "NOSE TO A TRUCK. HOLD THE LEFT MOUSE BUTTON"],
        (Task::Raid, _) => ["STOP THE PICK-UPS"; 3],
        (Task::Done, _) => return None,
    };
    Some(match hands { Hands::Headset => vr, Hands::Pad => pad, Hands::Keyboard => keys }.into())
}

/// The parts of hand `side`'s controller that it takes, to light up.
pub fn wanted(world: &World, seat: Seat, side: usize) -> &'static [Part] {
    let Some(l) = world.plan.lesson.as_ref().filter(|l| l.flies == 0.0 && l.task().seat() == seat) else { return &[] };
    match (l.task(), side) {
        (Task::Lift, 0) | (Task::Fly, _) | (Task::Stop, 1) | (Task::Find, 0) => &[Part::Stick],
        (Task::Tag, 0) => &[Part::Upper],
        (Task::Rockets, 1) if world.weapon == rotorwash::hydra::Weapon::Hellfire => &[Part::Lower],
        (Task::Gun | Task::Hellfire | Task::Rockets, 1) => &[Part::Grip, Part::Trigger],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A meadow on a slope: found, and the track comes up the gentle side.
    #[test]
    fn the_range_lies_on_the_meadow() {
        let meadow = Vec2::new(700.0, 100.0);
        let height = |p: Vec2| Some((p.distance(meadow) - 150.0).max(0.0) * if p.x > 700.0 { 0.05 } else { 0.4 });
        let s = find(Vec2::ZERO, height).unwrap();
        assert!(s.at.distance(meadow) < 60.0, "{}", s.at);
        assert!(s.track[0].x > 900.0 && s.track[0].distance(s.at) > 400.0, "{:?}", s.track);
        assert!(s.hide.distance(s.at) > CLEAR);
    }

    /// The part that lights up does something there and then, and whoever is to act is told what.
    #[test]
    fn every_step_lights_a_button_that_works() {
        use glam::Vec3;
        use rotorwash::escort::Road;
        let w = World::on_flat(0.0);
        let def = rotorwash::mission::Definition::read(rotorwash::MISSION_SOURCE).unwrap().lesson.unwrap();
        let at = Vec3::NEG_Z * 700.0;
        let range = rotorwash::lesson::Range { at, track: Road::new(vec![at + Vec3::X * 420.0, at + Vec3::X * 6.0]), hide: at + Vec3::X * -160.0 };
        let mut w = World::new(w.cockpit, w.plan.with_lesson(&def, range, true, |_, _| 0.0)).hot();
        w.flying = Some(Seat::Pilot);
        for k in 0..def.steps.len() {
            let targets = &mut w.plan.targets;
            w.plan.lesson.as_mut().unwrap().go_to(k, targets);
            let task = w.plan.lesson.as_ref().unwrap().task();
            let mut lit = 0;
            for side in 0..2 {
                let does = crate::buttons::does(&w, task.seat(), side);
                for part in wanted(&w, task.seat(), side) { lit += 1; assert!(does.iter().any(|d| d.0 == *part), "{task:?} side {side}: {does:?}"); }
            }
            assert_eq!(lit > 0, !matches!(task, Task::Hold | Task::Raid | Task::Done), "{task:?}");
            for hands in [Hands::Headset, Hands::Pad, Hands::Keyboard] { assert_eq!(hint(&w, task.seat(), hands).is_some(), task != Task::Done, "{task:?}"); }
        }
    }
}
