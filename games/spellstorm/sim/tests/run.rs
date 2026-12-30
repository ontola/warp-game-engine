//! The whole game with bots at the controllers (Godot's `--sim` report):
//! every mechanic comes up within a few minutes, nothing panics, and the
//! same seed plays out the same run bit for bit.

use kern::{Digest, Sim};
use spellstorm::{Seat, Settings, World};

fn bots(n: usize, seed: u64) -> World {
    let seats: Vec<Seat> = (0..n).map(Seat::bot).collect();
    World::new(&seats, seed, Settings::default())
}

fn digest(w: &World) -> String {
    let mut d = Digest::default();
    w.digest(&mut d);
    d.hex16()
}

#[test]
fn bots_play_a_level() {
    let mut w = bots(3, 7);
    let mut far = 0.0f32;
    for _ in 0..60 * 150 {
        w.step();
        far = far.max(w.lead_progress());
    }
    let s = |k: &str| w.stat(k);
    eprintln!(
        "{:?} furthest {far:.0} m, now {:?} in biome {}",
        w.stats, w.run.state, w.run.biome_index
    );
    for k in [
        "shots",
        "casts",
        "kills",
        "souls",
        "bullets",
        "swings",
        "rolls",
        "props_broken",
        "globes",
        "deflects",
    ] {
        assert!(s(k) > 0, "no {k}: {:?}", w.stats);
    }
    // Past both shrines: the wards opened once everyone took a tome.
    assert!(far > w.level.clearing_at[1], "the bots got only {far} m in");
}

#[test]
fn same_seed_same_run() {
    let mut a = bots(2, 42);
    let mut b = bots(2, 42);
    for i in 0..60 * 40 {
        a.step();
        b.step();
        if i % 60 == 0 {
            assert_eq!(digest(&a), digest(&b), "diverged at tick {i}");
        }
    }
    assert_eq!(digest(&a), digest(&b));
    let mut c = bots(2, 43);
    for _ in 0..60 * 40 {
        c.step();
    }
    assert_ne!(digest(&a), digest(&c), "another seed played the same");
}

#[test]
fn every_biome_survives_bots() {
    for b in 0..spellstorm::biome::biomes().len() {
        let mut w = bots(2, 3 + b as u64);
        w.run.biome_index = b;
        w.enter_level();
        for _ in 0..60 * 30 {
            w.step();
        }
        assert!(w.stat("shots") > 0, "biome {b}: {:?}", w.stats);
    }
}

#[test]
fn shrines_rise_ahead_and_before_their_ward() {
    // Wherever the wizards stand when a shrine rises, its tomes are not
    // behind the furthest one (Joep: they ran back for them), and never
    // past a shut ward (they could not be reached).
    for seed in [7, 11, 23] {
        let mut w = bots(3, seed);
        let mut seen = 0;
        for _ in 0..60 * 150 {
            w.step();
            if w.run.altars.len() > seen {
                let p = |v: glam::Vec3| w.level.progress_of(glam::Vec2::new(v.x, v.z));
                let front = w.wizards.iter().filter(|&&id| w.alive(id)).map(|&id| p(w.pos(id))).fold(f32::MIN, f32::max);
                for a in &w.run.altars[seen..] {
                    let at = p(a.pos);
                    // Up against a shut wall is as far ahead as anything can be.
                    let at_wall = w.run.wards.iter().any(|wd| wd.k >= 0 && !wd.opening && (wd.past(glam::Vec2::new(a.pos.x, a.pos.z)).0 + 2.0).abs() < 0.5);
                    // The boss's shrine stands in the middle of its arena, and
                    // the party can be anywhere in there, its far edge
                    // included: what counts is that the tomes are in it too.
                    if seen / 4 == 2 {
                        let c = w.level.clearings[2];
                        let off = glam::Vec2::new(a.pos.x - c.x, a.pos.z - c.y).length();
                        assert!(off < c.z, "seed {seed}: an altar {off} m from the middle of an arena of {} m", c.z);
                    } else {
                        assert!(at_wall || at + 2.5 >= front, "seed {seed}: shrine {} altar at {at} m, behind the front at {front} m (clearings {:?})", seen / 4, w.level.clearing_at);
                    }
                    for wd in w.run.wards.iter().filter(|wd| wd.k == (seen / 4) as i32 && !wd.opening) {
                        let (d, within) = wd.past(glam::Vec2::new(a.pos.x, a.pos.z));
                        assert!(!within || d < -1.0 || d > 12.0, "seed {seed}: an altar at {:?}, {d} m past the ward", a.pos);
                    }
                }
                seen = w.run.altars.len();
            }
        }
        assert!(seen > 0, "seed {seed}: no shrine rose");
    }
}

#[test]
fn nobody_gets_past_a_shut_wall_and_unlocks_wait_for_it() {
    // Joep: monsters must never be behind a wall of mist, wizards wait at it
    // until it opens, and a shrine's new element comes as you walk through.
    for seed in [7, 11, 23] {
        let mut w = bots(3, seed);
        let mut known: Vec<i32> = w.wizards.iter().map(|&id| w.wiz(id).unlocks).collect();
        for _ in 0..60 * 150 {
            w.step();
            for wd in w.run.wards.iter().filter(|wd| !wd.opening) {
                for &id in w.wizards.iter().chain(&w.enemies) {
                    // The arena's door holds the party in, not monsters out
                    // (World::keep_inside): a straggler may be left outside.
                    if !w.alive(id) || (wd.back && !w.a(id).wizard) {
                        continue;
                    }
                    let p = w.pos(id);
                    let q = glam::Vec2::new(p.x, p.z);
                    let (d, within) = wd.past(q);
                    let ahead = w.level.progress_of(q) - wd.at;
                    let behind = d > 0.3 && ((within && d < 4.0 && ahead.abs() < 12.0) || (ahead > 0.3 && ahead < 25.0));
                    assert!(!behind, "seed {seed} tick {}: {} {d} m past a shut wall (k {})", w.tick, if w.a(id).wizard { "a wizard" } else { "a monster" }, wd.k);
                }
            }
            for (i, &id) in w.wizards.iter().enumerate() {
                let u = w.wiz(id).unlocks;
                if u > known[i] {
                    known[i] = u;
                    for wd in w.run.wards.iter().filter(|wd| wd.k >= 0 && !wd.opening) {
                        let p = w.pos(id);
                        let q = glam::Vec2::new(p.x, p.z);
                        let (d, within) = wd.past(q);
                        let near = (w.level.progress_of(q) - wd.at).abs() < 8.0;
                        assert!(!(within && near && d > -6.0 && d < 0.0), "seed {seed} tick {}: unlocked to {u} while {d} m before shut wall {}", w.tick, wd.k);
                    }
                }
            }
        }
    }
}

#[test]
fn a_shrine_still_offers_tomes_when_every_tome_is_carried() {
    // Joep, level 4: both wizards carried all 32 tomes, so the shrine raised
    // none, said "take your tome" and its wall never opened. Now it offers
    // repeats, and the bots take them.
    let mut w = bots(2, 7);
    let n = spellstorm::relics::all().len();
    for id in w.wizards.clone() {
        for r in 0..n {
            w.give_relic(id, r);
        }
    }
    let mut opened = false;
    for _ in 0..60 * 150 {
        w.step();
        if w.run.wards.iter().any(|wd| wd.k == 0 && wd.opening) {
            opened = true;
            break;
        }
    }
    assert!(!w.run.altars.is_empty(), "a shrine offers repeats once every tome is carried");
    assert!(opened, "the first wall must open");
}

fn tome(name: &str) -> usize {
    spellstorm::relics::all().iter().position(|t| t.name == name).unwrap()
}

#[test]
fn phoenix_feather_survives_one_blow_a_level() {
    let mut w = World::new(&[Seat::player(0, "Joep")], 7, Settings::default());
    let id = w.wizards[0];
    w.give_relic(id, tome("Phoenix Feather"));
    let big = [(spellstorm::el::El::Fire, 1.0)];
    w.hit(id, &big, 1e6, None, glam::Vec3::X, 1.0);
    assert!(w.a(id).alive && w.a(id).hp == 1.0);
    w.am(id).invuln = 0.0;
    w.hit(id, &big, 1e6, None, glam::Vec3::X, 1.0);
    assert!(!w.a(id).alive);
}

#[test]
fn vampire_fang_heals_the_striker() {
    let mut w = World::new(&[Seat::player(0, "Joep"), Seat::bot(1)], 7, Settings::default());
    let (a, b) = (w.wizards[0], w.wizards[1]);
    w.give_relic(a, tome("Vampire Fang"));
    w.am(a).hp = 50.0;
    w.am(b).team = 9;
    let dealt = w.hit(b, &[(spellstorm::el::El::Fire, 1.0)], 5.0, Some(a), glam::Vec3::X, 1.0);
    assert!(dealt > 0.0 && w.a(a).hp > 50.0, "{dealt} {}", w.a(a).hp);
}

#[test]
fn the_boss_arena_shuts_behind_the_party() {
    // Joep: in the boss's arena the whole of it is yours, and a wall of
    // mist shuts the way back once everyone is in.
    for seed in [7u64, 11] {
        let mut w = bots(2, seed);
        w.step();
        let at = w.level.clearing_at[2] - w.level.clearings[2].z;
        w.skip_to(at - 8.0);
        let mut shut = None;
        for _ in 0..60 * 60 {
            w.step();
            if w.run.biome_index != 0 {
                break;
            }
            if let Some(door) = w.run.wards.iter().find(|wd| wd.back && !wd.opening) {
                shut.get_or_insert(w.tick);
                for &id in &w.wizards {
                    let p = w.pos(id);
                    let prog = w.level.progress_of(glam::Vec2::new(p.x, p.z));
                    assert!(prog > door.at - 0.6, "seed {seed} tick {}: a wizard got back out of the arena ({prog} < {})", w.tick, door.at);
                }
            }
        }
        assert!(shut.is_some(), "seed {seed}: the arena never shut behind the party");
    }
}

#[test]
fn the_level_setting_goes_straight_there() {
    // Joep: pick a level in the host's settings and play it now.
    let mut w = bots(2, 7);
    w.step();
    w.set_option("level", "1. The Forsaken Chapel");
    assert_eq!(w.run.biome_index, 0);
    w.set_option("level", "4. The Drowned Caves");
    assert_eq!(w.run.biome_index, 3);
    for _ in 0..120 {
        w.step();
    }
    let tick = w.tick;
    // The same value again (the host resending on a reconnect) keeps the run.
    w.set_option("level", "4. The Drowned Caves");
    assert_eq!(w.run.biome_index, 3);
    assert_eq!(w.tick, tick);
    w.set_option("level", "1");
    assert_eq!(w.run.biome_index, 0);
}

#[test]
fn tomes_rise_on_the_path_clear_of_props() {
    // Joep: a shrine's tomes stood far out in the grass, one inside a
    // building, and the party took them for missing.
    let mut total = 0;
    for b in 0..spellstorm::biome::biomes().len() {
        for seed in 1u64..=std::env::var("TOME_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(12) {
            let mut w = bots(2, seed * 10 + b as u64);
            w.step();
            w.start_at(b as i32);
            let mut seen = 0;
            for _ in 0..60 * 100 {
                w.step();
                if w.run.biome_index != b {
                    break;
                }
                total += w.run.altars.len().saturating_sub(seen);
                for a in &w.run.altars[seen.min(w.run.altars.len())..] {
                    let q = glam::Vec2::new(a.pos.x, a.pos.z);
                    let on = w.level.point_at(w.level.progress_of(q));
                    assert!(q.distance(on) < spellstorm::level::PATH_W + 4.0, "biome {b} seed {seed}: tome {} {:.1} m off the path", a.shrine, q.distance(on));
                    assert!(w.level.statics.push_out(q, 0.6).distance(q) < 0.05, "biome {b} seed {seed}: tome {} inside a prop", a.shrine);
                }
                seen = w.run.altars.len();
            }
        }
    }
    assert!(total > 10, "only {total} tomes rose");
}

#[test]
fn a_boss_grows_with_the_tomes_the_party_carries() {
    // Joep: the Drowned King went down too easily with a stacked build.
    let mut w = bots(2, 7);
    w.step();
    let bare = w.boss_toughness();
    for &id in &w.wizards.clone() {
        let mut wz = w.ecs.get::<&mut spellstorm::wizard::Wizard>(id).unwrap();
        wz.relics.extend([0usize; 10]);
    }
    let stacked = w.boss_toughness();
    assert!(bare > 1.0, "a boss is tougher than its level makes it ({bare})");
    assert!(stacked > bare * 2.0, "ten tomes each make a boss much tougher ({bare} -> {stacked})");
}

#[test]
fn r3_shakes_the_staff_empty() {
    // Joep: holding the right stick's button shakes the staff; what was
    // loaded is gone and no mana comes back.
    let mut s = Settings::default();
    s.unlock_all = true;
    let mut w = World::new(&[Seat::player(0, "Ann")], 3, s);
    for _ in 0..30 {
        w.step();
    }
    let id = w.wizards[0];
    {
        let mut wz = w.wiz_mut(id);
        wz.queue.slots = vec![spellstorm::el::El::Poison, spellstorm::el::El::Poison];
    }
    let mana = w.wiz(id).mana;
    let r3 = 1u32 << spellstorm::wizard::Pad::RS;
    w.wiz_mut(id).input.held = r3;
    for _ in 0..40 {
        w.step();
    }
    w.wiz_mut(id).input.held = 0;
    w.step();
    let wz = w.wiz(id);
    assert!(wz.queue.slots.is_empty(), "holding R3 shakes the staff empty");
    assert!(wz.mana <= mana + 8.0, "shaking gives no mana back (only the regen while held)");
    assert!(wz.shake_t > 0.0 && wz.used & spellstorm::wizard::used::SHAKE != 0);
}

/// Joep: a player who joins mid-run gets as many tomes as the others,
/// stands beside them and plays at once.
#[test]
fn a_player_joining_mid_run_gets_as_many_tomes() {
    let mut w = World::new(&[Seat::player(0, "Joep")], 7, Settings::default());
    let first = w.wizards[0];
    for r in [0, 1, 2] {
        w.give_relic(first, r);
    }
    let i = w.join(&Seat::player(1, "Guest"));
    assert_eq!(i, 1);
    let guest = w.wizards[1];
    assert_eq!(w.wiz(guest).relics.len(), w.wiz(first).relics.len());
    assert!(w.alive(guest));
    assert!((w.pos(guest) - w.pos(first)).length() < 3.0);
    for _ in 0..120 {
        w.step();
    }
    assert!(w.alive(guest));
}

#[test]
fn a_player_who_leaves_hands_their_wizard_to_the_ai() {
    let mut w = World::new(&[Seat::player(0, "Ann"), Seat::player(1, "Bob")], 7, Settings::default());
    for _ in 0..60 {
        w.step();
    }
    let bob = w.wizards[1];
    assert!(w.wiz(bob).bot.is_none());
    w.hand_to_bot(1);
    assert_eq!(w.wizards.len(), 2, "the wizard stays in the run");
    assert!(w.wiz(bob).bot.is_some());
    let at = w.pos(bob);
    for _ in 0..600 {
        w.step();
    }
    assert!(w.pos(bob).distance(at) > 0.5, "the AI walks Bob's wizard on");
    // Bob comes back, on a phone without a player id: his own wizard again,
    // with as many tomes as Ann found meanwhile.
    let ann = w.wizards[0];
    for r in [0, 1] {
        w.give_relic(ann, r);
    }
    assert_eq!(w.join(&Seat::player(5, "Bob")), 1);
    assert_eq!(w.wizards.len(), 2, "no second Bob");
    assert!(w.wiz(bob).bot.is_none());
    assert!(w.wiz(bob).relics.len() >= w.wiz(ann).relics.len());
    // A stranger takes a wizard someone left, under their own name.
    w.hand_to_bot(1);
    assert_eq!(w.join(&Seat::player(2, "Cas")), 1);
    assert_eq!(w.wiz(bob).name, "Cas");
}

#[test]
fn the_ending_seats_the_wizards_in_the_office_then_starts_again() {
    // Joep, 11 Dec: after the last boss the wizards sit behind the desk of
    // the Oval Office, may walk about, and a new run follows.
    let mut w = bots(3, 5);
    w.run.biome_index = spellstorm::biome::biomes().len() - 1;
    w.enter_level();
    w.skip_level();
    assert_eq!(w.run.state, spellstorm::run::State::Won);
    let steps = |w: &mut spellstorm::World, s: f64| for _ in 0..(s * 60.0) as usize { w.step() };
    steps(&mut w, spellstorm::run::OFFICE_IN + 0.5);
    let o = w.run.office.expect("in the office");
    for &id in &w.wizards {
        let p = w.pos(id);
        let q = glam::Vec2::new(p.x, p.z) - o;
        assert!((q / spellstorm::run::OFFICE_R).length() < 1.0, "a wizard outside the office at {q}");
        assert!(w.alive(id));
    }
    steps(&mut w, spellstorm::run::ASCEND_TIME);
    assert_eq!(w.run.state, spellstorm::run::State::Fight);
    assert_eq!(w.run.biome_index, 0);
    assert!(w.run.office.is_none());
}

#[test]
fn the_next_run_can_be_built_ahead_from_a_copy() {
    // The app builds the next run's scene on a helper thread during the
    // ending, from a copy taken on to that run: it must be the same level.
    let mut w = bots(2, 9);
    w.run.biome_index = spellstorm::biome::biomes().len() - 1;
    w.enter_level();
    w.skip_level();
    for _ in 0..120 { w.step() }
    let snap = w.save_frame();
    let mut ahead = World::new(&[], 0, Settings::default());
    ahead.load_frame(&snap);
    ahead.new_run();
    for _ in 0..(spellstorm::run::ASCEND_TIME * 60.0) as usize { w.step() }
    assert_eq!(w.run.biome_index, 0);
    assert_eq!(ahead.level.path, w.level.path);
    assert_eq!(ahead.wizards.len(), w.wizards.len());
}

/// Friendly fire off (Joep, 20 Dec): a friend's fire, poison, frost and
/// lightning do nothing to you, not only no damage; on, they burn as before.
#[test]
fn friendly_fire_off_sets_no_friend_alight() {
    use spellstorm::el::El;
    assert_eq!(Settings::default().ff, 0.0, "off by default");
    for ff in [0.0, 1.0] {
        let s = Settings { ff, ..Settings::default() };
        let mut w = World::new(&[Seat::player(0, "Ann"), Seat::player(1, "Bob")], 7, s);
        let (a, b) = (w.wizards[0], w.wizards[1]);
        let mix = [(El::Fire, 1.0), (El::Poison, 1.0), (El::Frost, 1.0), (El::Lightning, 1.0)];
        w.hit(b, &mix, 1.0, Some(a), glam::Vec3::X, ff);
        // And your own spell on yourself (Joep, 20 Dec).
        w.hit(a, &mix, 1.0, Some(a), glam::Vec3::X, ff);
        let me = w.a(a);
        if ff == 0.0 {
            assert!(me.burn == 0.0 && me.poison == 0.0 && me.hp == me.max_hp, "ff off hurts no one, yourself included");
        }
        drop(me);
        let t = w.a(b);
        if ff == 0.0 {
            assert!(t.burn == 0.0 && t.poison == 0.0 && t.chill == 0.0 && t.stun == 0.0 && t.frozen == 0.0, "ff off: burn {} poison {} chill {} stun {}", t.burn, t.poison, t.chill, t.stun);
            assert_eq!(t.hp, t.max_hp);
        } else {
            assert!(t.burn > 0.0 || t.poison > 0.0, "ff on still afflicts");
        }
    }
}

/// Joep (20 Dec): every tome taken restores its taker's full health.
#[test]
fn taking_a_tome_heals_fully() {
    let mut w = World::new(&[Seat::player(0, "Ann")], 7, Settings::default());
    let id = w.wizards[0];
    w.skip_level();
    let at = w.run.altars.first().expect("a shrine after the level").pos;
    w.am(id).hp = 20.0;
    for _ in 0..600 {
        w.am(id).pos = at;
        w.step();
        if w.wiz(id).took.len() > 0 {
            break;
        }
    }
    assert!(!w.wiz(id).took.is_empty(), "the tome was taken");
    assert!(w.a(id).hp >= w.a(id).max_hp - 1.0, "healed to full: {} of {}", w.a(id).hp, w.a(id).max_hp);
}

/// Joep (20 Dec): more players, more blood; alone it is as it was.
#[test]
fn blood_grows_with_the_players() {
    let one = World::new(&[Seat::bot(0)], 7, Settings::default());
    let four = World::new(&(0..4).map(Seat::bot).collect::<Vec<_>>(), 7, Settings::default());
    assert_eq!(one.blood_scale(true), 1.0);
    assert_eq!(one.blood_scale(false), 1.0);
    assert!((four.blood_scale(false) - 4.0).abs() < 1e-9);
    let k = four.blood_scale(true);
    assert!(k > 1.6 && k < 1.8, "plain kills x{k}");
}

/// Joep (20 Dec): the boss arena shuts as soon as the boss is up, with
/// everyone inside, even a wizard far behind or fallen outside, and the
/// boss can't be drawn back out of it.
#[test]
fn the_boss_arena_shuts_when_the_boss_comes() {
    let mut w = World::new(&(0..4).map(Seat::bot).collect::<Vec<_>>(), 5, Settings::default());
    // On to the boss: the level's packs gone, the lead at the arena.
    w.run.encounters.retain(|e| matches!(e.kind, spellstorm::run::EncKind::Boss));
    for e in w.enemies.clone() {
        let hp = w.a(e).hp;
        w.take(e, hp + 1.0);
    }
    let c = w.level.clearings[2];
    let lead = w.wizards[0];
    let far = w.wizards[1];
    let at = w.level.clearing_at[2];
    let p = w.level.point_at(at);
    w.am(lead).pos = glam::Vec3::new(p.x, 0.0, p.y);
    let back = w.level.point_at(at - c.z - 15.0);
    w.am(far).pos = glam::Vec3::new(back.x, 0.0, back.y);
    let mut boss = None;
    for _ in 0..600 {
        for &id in &w.wizards.clone() {
            if id != far { w.am(id).pos = glam::Vec3::new(p.x, 0.0, p.y); }
        }
        w.step();
        boss = w.enemies.iter().copied().find(|&e| w.ecs.get::<&spellstorm::enemy::Enemy>(e).is_ok_and(|x| x.cfg().boss));
        if boss.is_some() && w.run.sealed { break; }
    }
    let boss = boss.expect("the boss came");
    assert!(w.run.sealed, "the arena shut with the boss up");
    let gate = at - c.z - 0.5;
    for &id in &w.wizards {
        let q = w.pos(id);
        assert!(w.level.progress_of(glam::Vec2::new(q.x, q.z)) > gate + 2.0, "everyone inside");
    }
    // The boss pulled back towards the way in stays inside.
    for _ in 0..600 {
        let q = w.pos(boss);
        let out = back - glam::Vec2::new(q.x, q.z);
        w.am(boss).push += glam::Vec3::new(out.x, 0.0, out.y).normalize_or_zero() * 2.0;
        w.step();
        if !w.alive(boss) { break; }
    }
    let q = w.pos(boss);
    assert!(w.level.progress_of(glam::Vec2::new(q.x, q.z)) > gate - 1.5, "the boss stays in its arena");
}

/// Joep (20 Dec): a monster that walks into the blade while it still
/// sweeps is cut, once; the first tick's arc is not the whole swing.
#[test]
fn the_sword_cuts_what_walks_into_its_swing() {
    use spellstorm::wizard::Pad;
    let mut w = World::new(&[Seat::player(0, "Ann")], 3, Settings::default());
    for _ in 0..10 { w.step(); }
    w.run.encounters.clear();
    for e in w.enemies.clone() { let hp = w.a(e).hp; w.take(e, hp + 1.0); }
    for _ in 0..5 { w.step(); }
    let id = w.wizards[0];
    let me = w.pos(id);
    w.spawn_enemy(spellstorm::enemy::kind("skeleton"), me + glam::Vec3::new(6.0, 0.0, 0.0), false, -1);
    let e = *w.enemies.last().unwrap();
    w.am(e).hp = 500.0;
    w.am(e).max_hp = 500.0;
    w.wiz_mut(id).input.aim = glam::Vec2::new(0.0, -1.0);
    w.wiz_mut(id).input.held = 1 << Pad::RB;
    w.step();
    w.wiz_mut(id).input.held = 0;
    assert!(!w.wiz(id).swung.contains(&e), "out of reach at the press");
    let dir = w.wiz(id).swing_dir;
    let mut sounds = 0;
    for _ in 0..12 {
        let p = w.pos(id) + dir * 1.1;
        w.am(e).pos = p;
        w.step();
        sounds += w.events.iter().filter(|v| matches!(v, spellstorm::fx::Ev::Sound { key: "sword_hit", .. })).count();
    }
    assert_eq!(w.wiz(id).swung.iter().filter(|&&x| x == e).count(), 1, "cut once");
    assert!(w.a(e).hp < 500.0, "the cut landed");
    assert_eq!(sounds, 1, "one hit sound");
}

/// Joep (20 Dec): a new element is learned by everyone at once, when the
/// first wizard walks through its gate, not by each as they pass.
#[test]
fn everyone_learns_at_once() {
    let mut w = World::new(&[Seat::player(0, "Ann"), Seat::player(1, "Bob")], 7, Settings::default());
    for _ in 0..5 { w.step(); }
    let Some(gate) = w.run.wards.first().cloned() else { panic!("a level with a wall") };
    let (a, b) = (w.wizards[0], w.wizards[1]);
    let n = w.wiz(a).unlocks + 1;
    w.run.learn = vec![(a, n, Some(gate.clone())), (b, n, Some(gate.clone()))];
    let past = w.level.point_at(gate.at + 6.0);
    let before = w.level.point_at((gate.at - 10.0).max(0.0));
    for _ in 0..10 {
        w.am(a).pos = glam::Vec3::new(past.x, 0.0, past.y);
        w.am(b).pos = glam::Vec3::new(before.x, 0.0, before.y);
        w.step();
    }
    assert_eq!(w.wiz(a).unlocks, n);
    assert_eq!(w.wiz(b).unlocks, n, "the one behind learned it too");
}

/// Joep (20 Dec): void on the staff shoots a beam, not balls.
#[test]
fn a_void_staff_shoots_a_beam() {
    use spellstorm::el::El;
    let mut w = World::new(&[Seat::player(0, "Ann")], 3, Settings::default());
    for _ in 0..5 { w.step(); }
    let id = w.wizards[0];
    {
        let mut wz = w.wiz_mut(id);
        let s = spellstorm::compose(&[El::Void, El::Void], spellstorm::grammar::Form::Enchant, &Default::default());
        wz.enchant = Some(Box::new(s));
        wz.enchant_time = 30.0;
        wz.enchant_store = 1000.0;
        wz.input.aim = glam::Vec2::new(0.0, -1.0);
        wz.input.fire = true;
    }
    let mut beams = 0;
    let mut bolts = 0;
    for _ in 0..40 {
        w.step();
        beams = beams.max(w.ecs.query::<&spellstorm::spells::Beam>().iter().count());
        bolts = bolts.max(w.ecs.query::<&spellstorm::spells::Bolt>().iter().count());
    }
    assert_eq!(beams, 1, "one beam while shooting");
    assert_eq!(bolts, 0, "no balls");
    w.wiz_mut(id).input.fire = false;
    for _ in 0..40 { w.step(); }
    assert_eq!(w.ecs.query::<&spellstorm::spells::Beam>().iter().count(), 0, "gone once you stop");
}
/// Joep (20 and 22 Dec): an orb knocked back into a boss always hurts it,
/// never heals it (the Gravekeeper's own void orbs showed "+10"), and does
/// the orb's own damage twice over: no share of the boss's health.
#[test]
fn a_knocked_back_orb_hurts_every_boss() {
    use spellstorm::enemy::{attack_scale, kind, kinds};
    use spellstorm::el::El;
    let there = glam::Vec3::new(0.0, 0.0, -8.0);
    for key in ["gravekeeper", "abbot", "drowned_king", "warden", "pit_lord", "crystal_mother"] {
        let c = &kinds()[kind(key)];
        for el in [c.el, c.nova, El::Void] {
            let dealt: Vec<f64> = [1.0, 4.0].iter().map(|&health| {
                let mut w = World::new(&[Seat::player(0, "Ann")], 3, Settings::default());
                for _ in 0..3 { w.step(); }
                w.run.encounters.clear();
                for e in w.enemies.clone() { let hp = w.a(e).hp; w.take(e, hp + 1.0); }
                let id = w.wizards[0];
                let me = w.pos(id);
                w.spawn_enemy(kind(key), me + there, false, -1);
                let boss = *w.enemies.last().unwrap();
                // Past its making (untouchable while it forms).
                for _ in 0..240 { w.am(boss).pos = me + there; w.am(id).pos = me; w.step(); }
                let max = w.a(boss).max_hp * health;
                {
                    let mut a = w.am(boss);
                    a.max_hp = max;
                    a.hp = max * 0.5;
                    a.invuln = 0.0;
                    a.wet = 0.0;
                }
                w.fire_bullet(boss, me + glam::Vec3::new(0.0, 0.0, -2.0), glam::Vec3::Z, 6.0, el, attack_scale(el, c.dmg * 0.5), 0.3, false);
                let b = *w.bullets().last().unwrap();
                w.deflect(b, id, glam::Vec3::NEG_Z);
                let mut dealt = 0.0;
                for _ in 0..90 {
                    w.am(id).pos = me;
                    let before = w.a(boss).hp;
                    w.step();
                    let after = w.a(boss).hp;
                    assert!(after <= before + 1e-9, "{key}, {el:?}: healed {}", after - before);
                    if !w.ecs.contains(b) { dealt = before - after; break; }
                }
                dealt
            }).collect();
            println!("{key} {el:?}: {:.1}", dealt[0]);
            assert!(dealt[0] > 0.9 * c.dmg && dealt[0] < 2.1 * c.dmg, "{key}, {el:?}: {}", dealt[0]);
            assert!((dealt[0] - dealt[1]).abs() < 0.01, "{key}, {el:?}: its health changed it: {dealt:?}");
        }
    }
}

/// Joep (22 Dec): fire adds up like poison. More fire burns a monster
/// harder, not only longer; it is soon over, and water puts all of it out.
/// A wizard's fire stays as it was: 7 a second, 6 s at most.
#[test]
fn fire_adds_up_on_monsters_not_on_wizards() {
    use spellstorm::balance as b;
    let burnt = |wizard: bool, doses: usize| {
        let mut w = World::new(&[Seat::player(0, "A")], 3, Settings::default());
        let id = if wizard { w.wizards[0] } else {
            w.spawn_enemy(spellstorm::enemy::kind("skeleton"), glam::Vec3::new(0.0, 0.0, 6.0), false, -1);
            *w.enemies.last().unwrap()
        };
        {
            let mut a = w.am(id);
            a.max_hp = 1e4;
            a.hp = 1e4;
            a.resist = [0.0; 13];
            a.armor = 1.0;
            a.wet = 0.0;
            for _ in 0..doses {
                a.status(&spellstorm::El::Fire.effect(), 1.0);
            }
        }
        let mut lost = [0.0; 2];
        for t in 0..60 * 20 {
            let was = w.a(id).hp;
            w.tick_status(id, 1.0 / 60.0);
            let d = was - w.a(id).hp;
            lost[1] += d;
            if t < 60 {
                lost[0] += d;
            }
        }
        assert_eq!(w.a(id).burn, 0.0, "it burns out");
        lost
    };
    let (one, three) = (burnt(false, 1), burnt(false, 3));
    println!("one dose {one:?}, three {three:?}");
    assert!((one[1] - b::BURN_DOSE).abs() < 0.1 && (three[1] - 3.0 * b::BURN_DOSE).abs() < 0.1);
    assert!(three[0] > 2.5 * one[0], "three times the fire burns about three times as hard");
    assert!((burnt(false, 50)[1] - b::BURN_CAP).abs() < 0.1, "capped");
    let (one, many) = (burnt(true, 1), burnt(true, 50));
    assert!((one[0] - 7.0).abs() < 0.1 && (many[0] - 7.0).abs() < 0.1, "a wizard burns as before: {one:?} {many:?}");
    assert!((many[1] - 42.0).abs() < 0.1);
}

/// The prices assume the numbers the knobs ship with.
#[test]
fn fire_and_poison_prices_match_the_knobs() {
    use spellstorm::{balance as b, knobs as k};
    for (name, v) in [("burn_dose", b::BURN_DOSE), ("burn_time", b::BURN_TIME), ("burn_cap", b::BURN_CAP), ("poison_dose", b::POISON_DOSE), ("poison_time", b::POISON_TIME), ("poison_cap", b::POISON_CAP)] {
        assert_eq!(k::value(name), Some(v), "{name}");
    }
}

/// Joep (22 Dec): how far a body flies back shows how much a hit did. One
/// rule for all: more damage throws further, heavy bodies less, bosses
/// barely; streams never shove, and a volley can't add up to a launch.
#[test]
fn a_harder_hit_throws_further() {
    use spellstorm::El;
    let thrown = |key: &str, scale: f64, times: usize, every: u32| {
        let mut w = World::new(&[Seat::player(0, "A")], 3, Settings::default());
        let me = w.wizards[0];
        let at = w.a(me).pos + glam::Vec3::new(3.0, 0.0, 0.0);
        w.spawn_enemy(spellstorm::enemy::kind(key), at, false, -1);
        let id = *w.enemies.last().unwrap();
        {
            let mut a = w.am(id);
            (a.hp, a.max_hp, a.resist) = (1e6, 1e6, [0.0; 13]);
        }
        // Void brings no push or status of its own; not on the undead.
        w.am(id).undead = false;
        let (mut moved, mut dmg, mut top) = (0.0, 0.0, 0.0f32);
        for t in 0..90 {
            if t % every == 0 && (t / every) < times as u32 {
                dmg += w.hit(id, &[(El::Void, 1.0)], scale, Some(me), glam::Vec3::X, 1.0);
            }
            let p = w.a(id).push.x;
            top = top.max(p);
            moved += p / 60.0;
            w.am(id).push *= (-5.0f32 / 60.0).exp();
        }
        (moved, dmg, top)
    };
    let (small, mid, big) = (thrown("imp", 0.8, 1, 90), thrown("imp", 3.0, 1, 90), thrown("imp", 10.0, 1, 90));
    let boss = thrown("gravekeeper", 10.0, 1, 90);
    let stream = thrown("imp", 0.05, 90, 1);
    let volley = thrown("imp", 3.0, 6, 1);
    println!("small {small:?} mid {mid:?} big {big:?} boss {boss:?} stream {stream:?} volley {volley:?}");
    assert!(small.0 < mid.0 * 0.6 && mid.0 < big.0 * 0.8);
    assert!(big.0 < 3.0 && boss.0 < big.0 * 0.25);
    assert_eq!(stream.0, 0.0, "a stream never shoves");
    assert!(volley.2 <= mid.2 * 1.01, "a volley pushes as hard as its hardest hit");
}

/// One wizard and one monster of `key` with a lot of health, `away` metres
/// ahead of them where there is room, and nothing else near.
fn duel(key: &str, away: f32) -> (World, spellstorm::world::Id, spellstorm::world::Id, glam::Vec3) {
    let mut w = World::new(&[Seat::player(0, "Ann")], 3, Settings::default());
    for _ in 0..10 { w.step(); }
    w.run.encounters.clear();
    for e in w.enemies.clone() { let hp = w.a(e).hp; w.take(e, hp + 1.0); }
    for _ in 0..240 { w.step(); }
    let me = w.wizards[0];
    let at = w.pos(me);
    let ahead = (0..32)
        .map(|i| glam::Quat::from_rotation_y(i as f32 * std::f32::consts::TAU / 32.0) * glam::Vec3::X)
        .max_by_key(|&d| (0..40).take_while(|&k| { let p = at + d * k as f32 * 0.4; w.level.clamp_inside(p).distance(p) < 0.05 }).count())
        .unwrap();
    w.spawn_enemy(spellstorm::enemy::kind(key), at + ahead * away, false, -1);
    let foe = *w.enemies.last().unwrap();
    (w.am(foe).hp, w.am(foe).max_hp) = (1e6, 1e6);
    w.wiz_mut(me).input.aim = glam::Vec2::new(ahead.x, ahead.z);
    (w, me, foe, ahead)
}

/// Joep (23 Dec): the plain staff has no element, so it is never a critical,
/// also not on a skeleton, who is weak to earth. Nothing resists it either.
#[test]
fn the_bare_staff_is_never_a_critical() {
    use spellstorm::spells::BoltSpell;
    let bare = BoltSpell { counts: vec![], primary: None, scales: vec![] };
    let mut did = Vec::new();
    for key in ["skeleton", "bone_archer", "sprite", "ghoul", "shieldbearer", "bile"] {
        let (mut w, me, foe, ahead) = duel(key, 3.0);
        w.am(foe).shield = false;
        w.strike(foe, &bare, 1.0, me, ahead);
        did.push(1e6 - w.a(foe).hp);
        w.hit_plain(foe, 0.4, Some(me), ahead, 1.0);
        let a = w.a(foe);
        assert!(!a.shown.weak && !a.shown.resist, "{key}");
        assert_eq!(a.last_el, None, "{key}");
    }
    assert!(did[0] > 1.0 && did.iter().all(|d| (d - did[0]).abs() < 1e-6), "{did:?}");
    // An earth bolt still is one on a skeleton.
    let (mut w, me, foe, ahead) = duel("skeleton", 3.0);
    w.hit(foe, &[(spellstorm::El::Earth, 1.0)], 0.4, Some(me), ahead, 1.0);
    assert!(w.a(foe).shown.weak);
}

/// Joep (23 Dec): water attacks have to do damage too. The jet keeps a
/// walking monster in its stream, and the Tidal Wave (it did 5) hits.
#[test]
fn water_hurts() {
    use spellstorm::{El, Form};
    let cast = |n: usize, away: f32| {
        let (mut w, me, foe, _) = duel("ghoul", away);
        w.am(foe).resist = [0.0; 13];
        let stand = w.pos(foe);
        let s = spellstorm::compose(&vec![El::Water; n], Form::Cast, &Default::default());
        for t in 0..600 {
            if t < 180 { w.am(foe).pos = stand; }
            if t == 120 {
                let mut wz = w.wiz_mut(me);
                wz.charge_t = 0.0;
                wz.charge_need = 1.0;
                wz.charging = Some(Box::new(s.clone()));
            }
            (w.am(me).hp, w.am(me).max_hp) = (1e6, 1e6);
            w.step();
        }
        1e6 - w.a(foe).hp
    };
    let (jet, wave) = (cast(1, 4.0), cast(3, 7.0));
    println!("jet {jet:.0} wave {wave:.0}");
    assert!(jet > 90.0, "jet {jet}");
    assert!(wave > 100.0 && wave < 250.0, "wave {wave}");
}

/// A full queue of one element costs half as much again as two of it, so on
/// a pack it does more (23 Dec: most did a fraction, a Blizzard next to
/// nothing). On one monster it is worth at least half of the two.
#[test]
fn a_cataclysm_beats_two_of_its_element() {
    use spellstorm::{El, Form};
    let cast = |e: El, n: usize, pack: usize| {
        let far = if n == 3 { spellstorm::spells::OVERLOAD_REACH } else { 4.0 };
        let (mut w, me, first, ahead) = duel("ghoul", far);
        for i in 1..pack {
            let side = ((i + 1) / 2) as f32 * if i % 2 == 0 { 1.3 } else { -1.3 };
            let at = w.pos(first) + ahead.cross(glam::Vec3::Y) * side;
            w.spawn_enemy(spellstorm::enemy::kind("ghoul"), at, false, -1);
        }
        let foes: Vec<_> = w.enemies.iter().copied().filter(|&f| w.a(f).alive).collect();
        let stand: Vec<_> = foes.iter().map(|&f| w.pos(f)).collect();
        for &f in &foes {
            let mut a = w.am(f);
            (a.hp, a.max_hp, a.resist) = (1e6, 1e6, [0.0; 13]);
        }
        let s = spellstorm::compose(&vec![e; n], Form::Cast, &Default::default());
        let windup = spellstorm::balance::windup(s.shape);
        for t in 0..900 {
            if (t as f64) < 120.0 + windup * 60.0 {
                for (&f, &p) in foes.iter().zip(&stand) { w.am(f).pos = p; }
            }
            if t == 120 {
                let mut wz = w.wiz_mut(me);
                wz.charge_t = 0.0;
                wz.charge_need = windup;
                wz.charging = Some(Box::new(s.clone()));
            }
            let p = w.pos(me);
            let near = foes.iter().map(|&f| w.pos(f) - p).min_by(|a, b| a.length().total_cmp(&b.length())).unwrap();
            w.wiz_mut(me).input.aim = glam::Vec2::new(near.x, near.z).normalize_or_zero();
            (w.am(me).hp, w.am(me).max_hp) = (1e6, 1e6);
            w.step();
        }
        foes.iter().map(|&f| 1e6 - w.a(f).hp).sum::<f64>()
    };
    for e in spellstorm::el::BASE {
        let (one, two) = ((cast(e, 3, 1), cast(e, 2, 1)), (cast(e, 3, 5), cast(e, 2, 5)));
        println!("{:<10} one: {:.0} against {:.0}; pack: {:.0} against {:.0}", e.name(), one.0, one.1, two.0, two.1);
        assert!(two.0 > two.1, "{}: {:.0} against {:.0} on a pack", e.name(), two.0, two.1);
        assert!(one.0 > one.1 * 0.5, "{}: {:.0} against {:.0} on one", e.name(), one.0, one.1);
    }
}

/// Joep (24 Dec): a sword cut should land like a hit: it shows (a spark
/// where the blade met the body, a jerk of the body) and throws a light
/// monster back a little, a heavy one hardly.
#[test]
fn a_sword_cut_lands_and_shoves_light_ones_more() {
    use spellstorm::wizard::Pad;
    let mut moved = Vec::new();
    for kind in ["skeleton", "brute"] {
        let mut w = World::new(&[Seat::player(0, "Ann")], 3, Settings::default());
        for _ in 0..10 { w.step(); }
        w.run.encounters.clear();
        for e in w.enemies.clone() { let hp = w.a(e).hp; w.take(e, hp + 1.0); }
        for _ in 0..5 { w.step(); }
        let id = w.wizards[0];
        let me = w.pos(id);
        w.spawn_enemy(spellstorm::enemy::kind(kind), me + glam::Vec3::new(0.0, 0.0, -1.3), false, -1);
        let e = *w.enemies.last().unwrap();
        w.am(e).hp = 5000.0;
        w.am(e).max_hp = 5000.0;
        w.wiz_mut(id).input.aim = glam::Vec2::new(0.0, -1.0);
        w.wiz_mut(id).input.held = 1 << Pad::RB;
        let p0 = w.pos(e);
        w.step();
        w.wiz_mut(id).input.held = 0;
        let hits = w.events.iter().filter(|v| matches!(v, spellstorm::fx::Ev::SwordHit { .. })).count();
        assert_eq!(hits, 1, "{kind}: one spark for the one cut");
        let bleeds = w.events.iter().find_map(|v| match v { spellstorm::fx::Ev::SwordHit { bleeds, .. } => Some(*bleeds), _ => None }).unwrap();
        assert_eq!(bleeds.is_some(), kind == "brute", "{kind}: flesh bleeds, bone doesn't");
        assert!(w.events.iter().any(|v| matches!(v, spellstorm::fx::Ev::Shake(_))), "{kind}: the camera feels it");
        assert!(w.a(e).hurt_s >= 0.7, "{kind}: the body jerks like a real blow");
        assert_eq!(w.a(e).stagger > 0.0, kind == "skeleton", "{kind}: only a light one stops in its tracks");
        for _ in 0..30 { w.step(); }
        let d = w.pos(e) - p0;
        moved.push(-d.z);
    }
    assert!(moved[0] > 0.8 && moved[0] < 1.8, "a skeleton goes back a step: {}", moved[0]);
    assert!(moved[1] < 0.4 * moved[0], "a brute hardly moves: {moved:?}");
}

/// Joep (24 Dec): the sword should be worth using. A plain cut does well
/// over what a plain bolt stream does in the second a swing takes, and no
/// element makes a sword two and a half times another (at 2.5 bolts a
/// cut a slow earth rock makes a sword three times an air gust).
#[test]
fn every_sword_is_worth_a_swing() {
    use spellstorm::wizard::Pad;
    use spellstorm::El;
    let mut cuts = Vec::new();
    for el in [None, Some(El::Fire), Some(El::Frost), Some(El::Water), Some(El::Lightning), Some(El::Earth), Some(El::Air), Some(El::Poison), Some(El::Void)] {
        let mut w = World::new(&[Seat::player(0, "Ann")], 3, Settings::default());
        for _ in 0..10 { w.step(); }
        w.run.encounters.clear();
        for e in w.enemies.clone() { let hp = w.a(e).hp; w.take(e, hp + 1.0); }
        for _ in 0..5 { w.step(); }
        let id = w.wizards[0];
        if let Some(e) = el { let _ = w.wiz_mut(id).queue.add(e); }
        let me = w.pos(id);
        // A dummy that resists nothing and stands still.
        w.spawn_enemy(spellstorm::enemy::kind("practice_caster"), me + glam::Vec3::new(0.0, 0.0, -1.3), false, -1);
        let e = *w.enemies.last().unwrap();
        w.am(e).hp = 5000.0;
        w.am(e).max_hp = 5000.0;
        w.wiz_mut(id).input.aim = glam::Vec2::new(0.0, -1.0);
        w.wiz_mut(id).input.held = 1 << Pad::RB;
        w.step();
        w.wiz_mut(id).input.held = 0;
        for _ in 0..240 { w.am(e).pos = me + glam::Vec3::new(0.0, 0.0, -3.0); w.step(); }
        cuts.push((el, 5000.0 - w.a(e).hp));
    }
    let plain_bolt_dps = 6.0 * spellstorm::balance::PLAIN_BOLT * spellstorm::El::Earth.effect().dmg;
    assert!(cuts[0].1 > 1.5 * plain_bolt_dps, "a plain cut {:.1} against a plain bolt stream's {plain_bolt_dps:.1} a second", cuts[0].1);
    let lo = cuts.iter().map(|c| c.1).fold(f64::MAX, f64::min);
    let hi = cuts.iter().map(|c| c.1).fold(0.0, f64::max);
    assert!(hi < 2.5 * lo, "cuts by element: {cuts:?}");
}

/// A monster right up against you is hit by every element's bolts. A
/// lightning spark starts at the gem, over a metre ahead, and used to miss
/// whatever stood nearer than that.
#[test]
fn bolts_hit_what_stands_against_you() {
    use spellstorm::El;
    for el in spellstorm::el::ALL {
        for near in [1.0, 1.3, 2.0] {
            let mut w = World::new(&[Seat::player(0, "Ann")], 3, Settings::default());
            for _ in 0..10 { w.step(); }
            w.run.encounters.clear();
            for e in w.enemies.clone() { w.take(e, 1e6); }
            for _ in 0..5 { w.step(); }
            let id = w.wizards[0];
            let at = w.pos(id) + glam::Vec3::new(0.0, 0.0, -near);
            w.spawn_enemy(spellstorm::enemy::kind("practice_caster"), at, false, -1);
            let e = *w.enemies.last().unwrap();
            for _ in 0..90 {
                { let mut a = w.am(e); (a.pos, a.hp, a.max_hp, a.stun) = (at, 5000.0, 5000.0, 1.0); }
                w.step();
            }
            for k in 0..150 {
                { let mut a = w.am(e); (a.pos, a.stun) = (at, 1.0); }
                // The first shots go off with the staff still drawn back.
                if k == 60 { w.am(e).hp = 5000.0; }
                {
                    let mut wz = w.wiz_mut(id);
                    wz.queue.slots = vec![el];
                    wz.ammo = wz.full_ammo();
                    wz.input.aim = glam::Vec2::new(0.0, -1.0);
                    wz.input.fire = true;
                }
                w.step();
            }
            let did = 5000.0 - w.a(e).hp;
            assert!(did > 5.0, "{} bolts do {did:.1} in 1.5 s to a monster {near} m off", El::name(el));
        }
    }
}

/// Swings once with `loaded` in the queue or `on` laid on the sword, at
/// `foes` ghouls that stand in reach; returns the damage of the one swing
/// (with what burns and seeps on after), its SwordHits and the mana it gave.
fn swing_once(loaded: &[spellstorm::El], on: &[spellstorm::El], tome: Option<&str>, foes: usize) -> (f64, usize, f64) {
    use spellstorm::{wizard::Pad, Form};
    let (mut w, me, first, ahead) = duel("ghoul", 1.3);
    if let Some(name) = tome {
        w.give_relic(me, spellstorm::relics::all().iter().position(|r| r.name == name).unwrap());
    }
    for i in 1..foes {
        let side = if i % 2 == 0 { 0.9 } else { -0.9 };
        let at = w.pos(first) + ahead.cross(glam::Vec3::Y) * side;
        w.spawn_enemy(spellstorm::enemy::kind("ghoul"), at, false, -1);
    }
    let all: Vec<_> = w.enemies.iter().copied().filter(|&f| w.a(f).alive).collect();
    let stand: Vec<_> = all.iter().map(|&f| w.pos(f)).collect();
    let (mut sparks, mut gave, mut last) = (0, 0.0, 0.0);
    for t in 0..1400 {
        for (&f, &p) in all.iter().zip(&stand) {
            let mut a = w.am(f);
            (a.pos, a.stun, a.resist) = (p, 1.0, [0.0; 13]);
            if t <= 120 { (a.hp, a.max_hp) = (1e6, 1e6); }
        }
        { let mut a = w.am(me); a.hp = a.max_hp; }
        if t == 120 {
            let mut wz = w.wiz_mut(me);
            wz.input.aim = glam::Vec2::new(ahead.x, ahead.z);
            wz.queue.slots = loaded.to_vec();
            wz.ammo = wz.full_ammo();
            if !on.is_empty() {
                wz.lay_enchant(spellstorm::compose(on, Form::Enchant, &Default::default()));
            }
            wz.input.held = 1 << Pad::RB;
        }
        if (120..150).contains(&t) {
            w.wiz_mut(me).mana = 20.0;
            last = 20.0;
        }
        w.step();
        if (120..150).contains(&t) {
            w.wiz_mut(me).input.held = 0;
            gave += w.wiz(me).mana - last - spellstorm::balance::MANA_REGEN / 60.0;
            sparks += w.events.iter().filter(|v| matches!(v, spellstorm::fx::Ev::SwordHit { .. })).count();
        }
    }
    (all.iter().map(|&f| 1e6 - w.a(f).hp).sum(), sparks, gave)
}

/// A swing cuts each monster once, with one spark, enchanted or not (an
/// enchanted one used to land twice), and gives its mana once, however many
/// it cuts: a pack in reach is no mana spring.
#[test]
fn a_swing_cuts_each_once_and_pays_once() {
    for on in [&[][..], &[spellstorm::El::Earth][..]] {
        for foes in [1, 3] {
            let (_, sparks, gave) = swing_once(&[], on, None, foes);
            assert_eq!(sparks, foes, "enchanted with {on:?}");
            assert!((gave - spellstorm::balance::MANA_PER_SWING).abs() < 0.2, "{on:?}, {foes} cut: {gave:.2} mana");
        }
    }
}

/// An enchantment costs mana, so its sword cuts harder than the free one of
/// the same element.
#[test]
fn an_enchanted_sword_beats_a_loaded_one() {
    for e in spellstorm::el::ALL {
        let (on, free) = (swing_once(&[], &[e], None, 1).0, swing_once(&[e], &[], None, 1).0);
        assert!(on > 1.3 * free, "{}: {on:.0} enchanted, {free:.0} loaded", e.name());
    }
}

/// What a tome says, it does on an enchantment too: Whetstone on its cuts,
/// Runed Staff on how much there is of it. Keen Gem is for bolts, so the
/// sword is not its business.
#[test]
fn sword_and_enchantment_tomes_work() {
    use spellstorm::{El, Form};
    let cut = |loaded: &[El], on: &[El], tome| swing_once(loaded, on, tome, 1).0;
    let earth = [El::Earth];
    for (loaded, on) in [(&earth[..], &[][..]), (&[][..], &earth[..])] {
        let bare = cut(loaded, on, None);
        let whet = cut(loaded, on, Some("Whetstone")) / bare;
        assert!((whet - 2.0).abs() < 0.05, "Whetstone x{whet:.2}, enchanted with {on:?}");
        let keen = cut(loaded, on, Some("Keen Gem")) / bare;
        assert!((keen - 1.0).abs() < 0.01, "Keen Gem x{keen:.2} on a sword");
    }
    let store = |tome: Option<&str>| {
        let (mut w, me, _, _) = duel("ghoul", 3.0);
        if let Some(name) = tome {
            w.give_relic(me, spellstorm::relics::all().iter().position(|r| r.name == name).unwrap());
        }
        let s = spellstorm::compose(&earth, Form::Enchant, &w.a(me).mods);
        w.wiz_mut(me).lay_enchant(s);
        let n = w.wiz(me).enchant_store;
        n
    };
    assert_eq!(store(Some("Runed Staff")), 2.0 * store(None));
}

/// Keen Gem makes enchanted bolts hit harder too.
#[test]
fn keen_gem_works_on_enchanted_bolts() {
    use spellstorm::{El, Form};
    let shoot = |tome: bool| {
        let (mut w, me, foe, ahead) = duel("ghoul", 3.0);
        if tome {
            w.give_relic(me, spellstorm::relics::all().iter().position(|r| r.name == "Keen Gem").unwrap());
        }
        let at = w.pos(foe);
        w.wiz_mut(me).lay_enchant(spellstorm::compose(&[El::Earth; 3], Form::Enchant, &Default::default()));
        w.am(foe).resist = [0.0; 13];
        for _ in 0..180 {
            { let mut a = w.am(foe); (a.pos, a.stun) = (at, 1.0); }
            w.wiz_mut(me).input.aim = glam::Vec2::new(ahead.x, ahead.z);
            w.wiz_mut(me).input.fire = true;
            w.step();
        }
        1e6 - w.a(foe).hp
    };
    let more = shoot(true) / shoot(false);
    assert!((more - 1.8).abs() < 0.1, "x{more:.2}");
}

/// A sentry does not shove what it shoots at out of its own reach: the one
/// that pushes most does at least half of what an earth one does (it was a
/// sixth).
#[test]
fn a_sentry_keeps_its_targets() {
    use spellstorm::{El, Form};
    let did = |e: El| {
        let (mut w, me, foe, _) = duel("ghoul", 4.0);
        w.am(foe).resist = [0.0; 13];
        let s = spellstorm::compose(&[e; 3], Form::Plant, &Default::default());
        let p = w.pos(me);
        w.plant_sentry(me, &s, p);
        for _ in 0..1200 {
            (w.am(me).hp, w.am(me).max_hp) = (1e6, 1e6);
            w.step();
        }
        1e6 - w.a(foe).hp
    };
    let earth = did(El::Earth);
    for e in [El::Air, El::Water] {
        let d = did(e);
        assert!(d > 0.5 * earth, "{} {d:.0}, earth {earth:.0}", e.name());
    }
}
