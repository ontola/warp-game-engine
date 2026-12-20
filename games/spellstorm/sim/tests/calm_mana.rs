//! mods/base/calm_mana.luau (Joep, 20 Dec): with no monster about, mana stays
//! full; in a fight it is spent. Its own file: installed rules are global.
use spellstorm::{Seat, Settings, World};

#[test]
fn mana_is_unlimited_outside_a_fight() {
    let lines = spellstorm::rules::install(None).expect("the built-in rules load");
    assert!(!lines.iter().any(|l| l.contains("rror")), "{lines:?}");
    let mut w = World::new(&[Seat::player(0, "Ann")], 7, Settings::default());
    let id = w.wizards[0];
    w.skip_level();
    w.step();
    assert!(w.enemies.iter().all(|&e| !w.alive(e)), "a cleared level");
    w.wiz_mut(id).mana = 1.0;
    w.step();
    assert!(w.wiz(id).mana >= w.wiz(id).mana_max() - 0.01, "full again: {}", w.wiz(id).mana);
    let at = w.pos(id) + glam::Vec3::new(0.0, 0.0, -10.0);
    w.spawn_enemy(0, at, false, -1);
    w.wiz_mut(id).mana = 1.0;
    w.step();
    assert!(w.wiz(id).mana < w.wiz(id).mana_max() * 0.5, "a monster near: {}", w.wiz(id).mana);
}
