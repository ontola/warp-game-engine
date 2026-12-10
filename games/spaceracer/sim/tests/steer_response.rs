//! How fast a full stick step turns into heading, sideways motion and camera
//! turn on a straight road at cruise. Prints the numbers (`--nocapture`) and
//! guards the player handling against creeping back to a sluggish feel.
use glam::{Mat3, Vec3};
use spaceracer::chase::{Chase, Tuning};
use spaceracer::handling::{DT, HandlingGains, Input, Pilot, Surface, TOP_SPEED};
use spaceracer::race_rules::Pose;

pub struct Trace { pub heading: Vec<f64>, pub slip: Vec<f64>, pub camera: Vec<f64> }

/// As rules/effects.luau ships it, with camera `follow` (0: the original 6.5/s).
fn camera_tuning(follow: f64) -> Tuning {
    Tuning { distance: 13.5, height: 5.5, speed_pullback: 0.004, boost_pullback: 1., fov_base: 72., fov_speed: 8.,
        fov_surge: 8., fov_boost: 12., shake: 1.5, ship_screen: 0.5, follow }
}
/// Keep equal to `follow` in rules/effects.luau.
const SHIPPED_FOLLOW: f64 = 14.;

pub fn run(gains: HandlingGains, follow: f64, ticks: usize) -> Trace {
    let mut p = Pilot { speed: TOP_SPEED, energy: 100., ..Pilot::default() };
    let road = Surface { width: 1.0e6, rails: false, ..Surface::default() }; // never reaches a rail
    let mut cam = Chase::default();
    let mut t = Trace { heading: vec![], slip: vec![], camera: vec![] };
    let pose = |p: &Pilot| Pose { origin: Vec3::new(-p.x as f32, 0., p.distance as f32), basis: Mat3::from_rotation_y(-p.heading as f32) };
    // Settle straight first so the camera sits behind the ship.
    for _ in 0..240 {
        p.ground_step_tuned(Input { throttle: 1., ..Input::default() }, road, DT, gains);
        p.distance += p.speed * p.heading.cos() * DT;
        cam.update_tuned(pose(&p), p.speed, false, p.acceleration, DT, false, true, 16. / 9., camera_tuning(follow));
    }
    let (x0, cam0) = (p.x, cam.forward().x.atan2(cam.forward().z) as f64);
    for _ in 0..ticks {
        p.ground_step_tuned(Input { throttle: 1., steer: 1., ..Input::default() }, road, DT, gains);
        p.distance += p.speed * p.heading.cos() * DT;
        cam.update_tuned(pose(&p), p.speed, false, p.acceleration, DT, false, true, 16. / 9., camera_tuning(follow));
        t.heading.push(p.heading);
        t.slip.push(p.slip);
        t.camera.push(-(cam.forward().x.atan2(cam.forward().z) as f64 - cam0));
        let _ = x0;
    }
    t
}

/// Milliseconds until `v` first reaches `goal` (absolute).
pub fn ms_to(v: &[f64], goal: f64) -> f64 {
    v.iter().position(|x| x.abs() >= goal).map_or(f64::INFINITY, |i| (i + 1) as f64 * DT * 1000.)
}

fn report(name: &str, g: HandlingGains, follow: f64) -> Trace {
    let t = run(g, follow, 240);
    println!("{name:<34} nose 0.1/0.3 rad: {:>5.0}/{:>5.0} ms  sideways 30/80 m/s: {:>5.0}/{:>5.0} ms  camera 0.1/0.3 rad: {:>5.0}/{:>5.0} ms  | after 2 s: heading {:.2} rad",
        ms_to(&t.heading, 0.1), ms_to(&t.heading, 0.3), ms_to(&t.slip, 30.), ms_to(&t.slip, 80.), ms_to(&t.camera, 0.1), ms_to(&t.camera, 0.3), t.heading[239]);
    t
}

#[test]
fn steer_step_response() {
    println!("original handling (bots), camera 6.5/s:");
    let original = report("  gain 1", HandlingGains::default(), 0.);
    report("  gain 1.85", HandlingGains { steering: 1.85, ..HandlingGains::default() }, 0.);
    println!("player handling, camera {SHIPPED_FOLLOW}/s:");
    let player = HandlingGains::player();
    let t = report("  gain 1", player, SHIPPED_FOLLOW);
    report("  gain 1.85", HandlingGains { steering: 1.85, ..player }, SHIPPED_FOLLOW);
    report("  gain 1, with auto-straighten 1", HandlingGains { yaw_assist: 1., ..player }, SHIPPED_FOLLOW);
    // Players turn and slide at least as quickly as the original handling.
    assert!(ms_to(&t.heading, 0.3) < ms_to(&original.heading, 0.3));
    assert!(ms_to(&t.slip, 80.) < ms_to(&original.slip, 80.));
    // No auto-straighten for players: a held stick keeps turning the nose.
    assert!(t.heading[239].abs() > 1.5, "nose stopped turning: {}", t.heading[239]);
}

#[test]
fn infinite_boost_holds_without_spending_energy() {
    use spaceracer::race::{Controls, Race};
    let mut race = Race::new(32, "normal", "city", 1, 3);
    race.infinite_boost = true;
    let held = Controls { drive: Input { throttle: 1., boost: true, ..Input::default() }, ..Controls::default() };
    for _ in 0..(race.balance.countdown * 120.) as usize + 2 { race.step(&[held]); }
    race.pilots[0].lap = 2; // where a normal boost would spend energy
    // Lap 1, holding boost: always boosting, and no tick spends a boost's
    // energy (22). Unsteered it still hits walls (25 per hit), which is fine.
    let tap = Controls { drive: Input { throttle: 1., ..Input::default() }, ..Controls::default() };
    for k in 0..240 {
        // Every 30th tick the button is let go, so the next tick is a fresh press.
        if k % 30 == 0 { race.step(&[tap]); }
        let before = race.pilots[0].energy;
        race.step(&[held]);
        let p = &race.pilots[0];
        if p.crashed || p.airborne || p.recovery > 0. { continue; }
        assert!(p.boost > 0., "not boosting");
        assert!((before - p.energy - p.boost_cost).abs() > 0.5, "boost spent energy: {before} -> {}", p.energy);
    }
}

/// A glancing rail hit on a narrow road (Joep, 10 December 2026: the bounce
/// knocked players rail to rail, "tak, tak, tak"). Counts rail contacts on
/// alternating sides with the stick let go at the hit.
fn narrow_road_hits(gains: HandlingGains) -> (usize, f64) {
    let road = Surface { width: 18., rails: true, ..Surface::default() };
    let mut p = Pilot { speed: TOP_SPEED, energy: 100., x: 8., ..Pilot::default() };
    let (mut sides, mut last, mut away, mut flash) = (0, 0., 0f64, 0.);
    let mut hit_at = None;
    for tick in 0..480 {
        // Aim into the rail, let go at the hit.
        let steer = if hit_at.is_none() { 1. } else { 0. };
        p.ground_step_tuned(Input { throttle: 1., steer, ..Input::default() }, road, DT, gains);
        if p.flash > flash && p.x.signum() != last { sides += 1; last = p.x.signum(); hit_at.get_or_insert(tick); }
        flash = p.flash;
        if hit_at == Some(tick) { away = -p.slip * p.x.signum(); }
    }
    (sides, away)
}

#[test]
fn rail_hits_slide_along_instead_of_bouncing_across() {
    let original = narrow_road_hits(HandlingGains { rail_bounce: 1., ..HandlingGains::player() });
    let player = narrow_road_hits(HandlingGains::player());
    println!("narrow road, stick let go at a glancing hit: full bounce {} rail sides, bounce {:.0} m/s off the rail; player {} sides, bounce {:.0} m/s",
        original.0, original.1, player.0, player.1);
    assert!(player.0 <= 1, "player crossed to the other rail: {player:?}");
    assert!(original.0 >= 2, "the full bounce should still reach the far rail: {original:?}");
    assert!(player.1 < original.1 * 0.5);
}

/// Nose centering (party setting, players default 0) straightens the nose
/// only after the stick is let go; while it is held it changes nothing.
#[test]
fn centering_straightens_only_after_release() {
    let road = Surface { width: 1.0e6, rails: false, ..Surface::default() };
    let drive = |centering: f64| {
        let g = HandlingGains { centering, ..HandlingGains::player() };
        let mut p = Pilot { speed: TOP_SPEED, energy: 100., ..Pilot::default() };
        for _ in 0..240 { p.ground_step_tuned(Input { throttle: 1., ..Input::default() }, road, DT, g); }
        for _ in 0..15 { p.ground_step_tuned(Input { throttle: 1., steer: 1., ..Input::default() }, road, DT, g); }
        let held = p.heading;
        for _ in 0..60 { p.ground_step_tuned(Input { throttle: 1., ..Input::default() }, road, DT, g); }
        (held, p.heading)
    };
    let (held_off, after_off) = drive(0.);
    let (held_on, after_on) = drive(1.);
    println!("centering 0: held {held_off:.3} after 0.5 s {after_off:.3}; centering 1: held {held_on:.3} after 0.5 s {after_on:.3}");
    assert!((held_off - held_on).abs() < 1e-9, "held steering is never fought");
    assert!((after_off - held_off).abs() < 1e-9, "default keeps the nose angle");
    assert!(after_on.abs() < 0.1 * held_on.abs(), "centering straightens within half a second");
}
