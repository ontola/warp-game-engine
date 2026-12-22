//! Shooting on the beat of the music: the same damage and the same use of
//! what is loaded as at the staff's own rate.
use glam::{Vec2, Vec3};
use spellstorm::tempo::Beat;
use spellstorm::{El, Seat, Settings, World};

/// A wizard fires `els` at a wall of a monster for `seconds`; returns the
/// ticks a bolt left on, the damage dealt, the elements burnt and how far
/// the blows threw the monster in all, metres.
fn fire(els: &[El], bpm: Option<f64>, seconds: u64) -> (Vec<u64>, f64, usize, f64) {
    let mut w = World::new(&[Seat::player(0, "A")], 5, Settings { unlock_all: true, ..Default::default() });
    w.step();
    let id = w.wizards[0];
    let kind = spellstorm::enemy::kinds().iter().position(|c| c.key == "skeleton").unwrap();
    let near = w.pos(id) + Vec3::new(0.0, 0.0, -4.0);
    w.spawn_enemy(kind, near, false, -1);
    let foe = *w.enemies.last().unwrap();
    let at = w.pos(foe);
    let (mut shots, mut damage, mut burnt, mut thrown) = (vec![], 0.0, 0, 0.0);
    for t in 0..seconds * 60 {
        {
            let mut a = w.am(foe);
            a.max_hp = 1e6;
            a.hp = 1e6;
            a.pos = at;
            a.stun = 1.0;
            a.burn = 0.0;
            a.poison = 0.0;
        }
        w.beat = bpm.map(|b| Beat { beats: (t as f64 / 60.0 + 0.11) * b / 60.0, period: 60.0 / b });
        let before = {
            let mut wz = w.wiz_mut(id);
            wz.input.aim = Vec2::new(0.0, -1.0);
            wz.input.fire = true;
            if wz.queue.is_empty() && !els.is_empty() {
                wz.queue.slots = els.to_vec();
                wz.ammo = wz.full_ammo();
            }
            wz.queue.slots.len()
        };
        let n = w.stats.get("shots").copied().unwrap_or(0);
        w.step();
        if w.stats.get("shots").copied().unwrap_or(0) > n { shots.push(t); }
        burnt += before - w.wiz(id).queue.slots.len();
        damage += 1e6 - w.a(foe).hp;
        thrown += w.a(foe).push.length() as f64 / 60.0;
    }
    (shots, damage, burnt, thrown)
}

#[test]
fn bolts_keep_their_damage_and_their_ammo_on_the_beat() {
    for els in [&[][..], &[El::Fire], &[El::Frost], &[El::Water], &[El::Lightning], &[El::Air], &[El::Poison]] {
        let (own, dmg, burnt, far) = fire(els, None, 40);
        for bpm in [84.0, 120.0, 150.0] {
            let (on, d, b, f) = fire(els, Some(bpm), 40);
            println!("{els:?} {bpm}: shots {} -> {}, damage {dmg:.0} -> {d:.0}, elements {burnt} -> {b}, thrown {far:.1} -> {f:.1} m", own.len(), on.len());
            assert!((d / dmg - 1.0).abs() < 0.06, "{els:?} at {bpm} bpm: damage {dmg:.0} becomes {d:.0}");
            assert!((b as f64 - burnt as f64).abs() <= 1.0 + burnt as f64 * 0.05, "{els:?} at {bpm} bpm: {burnt} elements become {b}");
            for t in &on[1..] {
                // Every shot on an eighth of a beat, to the tick.
                let e = (*t as f64 / 60.0 + 0.11) * bpm / 60.0 * 8.0;
                assert!((e - e.round()).abs() * 60.0 / bpm / 8.0 < 0.0084, "{els:?} at {bpm} bpm: tick {t}");
            }
        }
    }
}
