//! What the free attacks and the enchantments really do: damage a second of
//! loaded bolts, of the sword, and of both held together, and what one
//! enchantment does in all. On ghouls with no resistance held in reach of
//! the sword, driven through the pad like a player.
//! `cargo run --release -p spellstorm --example free_attacks`

use glam::{Vec2, Vec3};
use spellstorm::el::El;
use spellstorm::grammar::Form;
use spellstorm::relics::{self, Mods};
use spellstorm::wizard::Pad;
use spellstorm::{Seat, Settings, World, balance as b, compose};

const HP: f64 = 1e6;

#[derive(Clone, Copy)]
struct Try {
    fire: bool,
    sword: bool,
    foes: usize,
}

/// Damage done with `loaded` in the queue (kept full) in `secs`, or with
/// `enchant` on until it is spent; and the seconds it took.
fn play(t: Try, loaded: &[El], enchant: &[El], tome: Option<&str>, secs: f64) -> (f64, f64) {
    let mut w = World::new(&[Seat::player(0, "Ann")], 3, Settings::default());
    for _ in 0..10 {
        w.step();
    }
    w.run.encounters.clear();
    for e in w.enemies.clone() {
        w.take(e, HP);
    }
    for _ in 0..240 {
        w.step();
    }
    w.enemies.clear();
    let me = w.wizards[0];
    if let Some(name) = tome {
        let i = relics::all().iter().position(|r| r.name == name).expect("a tome");
        w.give_relic(me, i);
    }
    let at = w.pos(me);
    let stand = |i: usize| at + Vec3::new((i as f32 - (t.foes as f32 - 1.0) * 0.5) * 0.9, 0.0, -1.3);
    for i in 0..t.foes {
        w.spawn_enemy(spellstorm::enemy::kind("ghoul"), stand(i), false, -1);
    }
    let foes = w.enemies.clone();
    let hold = |w: &mut World| {
        for (i, &e) in foes.iter().enumerate() {
            let mut a = w.am(e);
            (a.pos, a.push, a.resist, a.max_hp, a.stun) = (stand(i), Vec3::ZERO, [0.0; 13], HP, 1.0);
        }
        let mut a = w.am(me);
        (a.pos, a.push, a.hp) = (at, Vec3::ZERO, a.max_hp);
        drop(a);
        w.wiz_mut(me).input.aim = Vec2::new(0.0, -1.0);
    };
    for _ in 0..150 {
        hold(&mut w);
        w.step();
    }
    for &e in &foes {
        w.am(e).hp = HP;
    }
    if !enchant.is_empty() {
        let mods = w.a(me).mods;
        let s = compose(enchant, Form::Enchant, &mods);
        w.wiz_mut(me).lay_enchant(s);
    }
    let mut time = 0.0;
    for k in 0..(secs * 60.0) as u32 {
        hold(&mut w);
        {
            let mut wz = w.wiz_mut(me);
            if !enchant.is_empty() && (wz.enchant.is_none() || wz.enchant_time <= 0.0) {
                break;
            }
            wz.queue.slots = loaded.to_vec();
            wz.ammo = wz.full_ammo();
            wz.input.fire = t.fire;
            // Tapped every other tick: it swings as soon as it can.
            wz.input.held = if t.sword && k % 2 == 0 { 1 << Pad::RB } else { 0 };
        }
        w.step();
        time += 1.0 / 60.0;
    }
    {
        let mut wz = w.wiz_mut(me);
        wz.input.fire = false;
        wz.input.held = 0;
    }
    // Fire and poison still on them come out.
    if !enchant.is_empty() {
        for _ in 0..1200 {
            hold(&mut w);
            w.step();
        }
    }
    (foes.iter().map(|&e| HP - w.a(e).hp).sum(), time)
}

fn main() {
    let bolts = Try { fire: true, sword: false, foes: 1 };
    let sword = Try { fire: false, sword: true, foes: 1 };
    let both = Try { fire: true, sword: true, foes: 1 };
    let three = |t: Try| Try { foes: 3, ..t };
    println!("damage a second over 20 s, one ghoul in reach (three in brackets)");
    println!("{:<20}{:>16}{:>16}{:>16}", "loaded", "bolts", "sword", "both");
    let mut rows: Vec<Vec<El>> = vec![vec![]];
    rows.extend(spellstorm::el::ALL.map(|e| vec![e]));
    rows.extend(spellstorm::el::BASE.map(|e| vec![e; 3]));
    for q in &rows {
        let name = q.first().map_or("nothing".into(), |e| format!("{} x{}", e.name(), q.len()));
        print!("{name:<20}");
        for t in [bolts, sword, both] {
            let dps = |t| play(t, q, &[], None, 20.0).0 / 20.0;
            print!("{:>16}", format!("{:.0} ({:.0})", dps(t), dps(three(t))));
        }
        println!();
    }
    println!("\none enchantment, all it does to one ghoul / its store (seconds it lasts)");
    println!("{:<20}{:>8}{:>18}{:>18}{:>18}{:>18}", "enchant", "store", "bolts", "sword", "both", "sword on three");
    for q in rows.iter().skip(1) {
        let store = b::enchant_store(&compose(q, Form::Enchant, &Mods::default()));
        print!("{:<20}{store:>8.0}", format!("{} x{}", q[0].name(), q.len()));
        for t in [bolts, sword, both, three(sword)] {
            let (d, s) = play(t, &[], q, None, 60.0);
            print!("{:>18}", format!("{d:.0} ({s:.1} s)"));
        }
        println!();
    }
    println!("\nwith a tome, against none: bolts, sword, enchanted bolts, enchanted sword (damage a second)");
    for tome in ["Keen Gem", "Whetstone", "Quicksilver Grip", "Runed Staff"] {
        print!("{tome:<20}");
        for (t, ench) in [(bolts, false), (sword, false), (bolts, true), (sword, true)] {
            let f = [El::Fire];
            let run = |tome| {
                let (d, s) = if ench { play(t, &[], &f, tome, 60.0) } else { play(t, &f, &[], tome, 20.0) };
                (d / s, d)
            };
            let (a, z) = (run(Some(tome)), run(None));
            print!("  x{:.2} (all x{:.2})", a.0 / z.0, a.1 / z.1);
        }
        println!();
    }
}
