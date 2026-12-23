//! What every pure spell really does to monsters in play, beside what its
//! mana should buy: each element cast, burst, planted and as a cataclysm, on
//! one monster and on a pack of five, which walk at the wizard from the
//! moment the spell goes. They have no
//! resistance and too much health to die, so all of it is counted, shoving
//! out of reach included.
//! `cargo run --release -p spellstorm --example spell_damage`

use glam::{Vec2, Vec3};
use spellstorm::el::{self, El};
use spellstorm::grammar::{Form, Shape, Spell};
use spellstorm::relics::Mods;
use spellstorm::spells::{NovaN, OVERLOAD_REACH};
use spellstorm::{Seat, Settings, World, balance as b, compose};

const HP: f64 = 1e6;

/// Damage a cast of `s` does in all to `n` ghouls, over 20 seconds.
fn play(s: Option<&Spell>, n: usize) -> f64 {
    let mut w = World::new(&[Seat::player(0, "Ann")], 3, Settings::default());
    for _ in 0..10 {
        w.step();
    }
    w.run.encounters.clear();
    for e in w.enemies.clone() {
        let hp = w.a(e).hp;
        w.take(e, hp + 1.0);
    }
    for _ in 0..240 {
        w.step();
    }
    let me = w.wizards[0];
    let at = w.pos(me);
    // Ahead is the way with the most room.
    let ahead = (0..32)
        .map(|i| yaw_rot(Vec3::X, i as f32 * std::f32::consts::TAU / 32.0))
        .max_by_key(|&d| {
            let clear = |s: f32| (0..36).take_while(|&k| {
                let p = at + d * k as f32 * 0.4 + d.cross(Vec3::Y) * s;
                w.level.clamp_inside(p).distance(p) < 0.05
            }).count();
            clear(-3.0).min(clear(0.0)).min(clear(3.0))
        })
        .unwrap();
    let across = ahead.cross(Vec3::Y);
    w.enemies.clear();
    // Where a player lets it go: a cataclysm at a pack further off, a burst
    // and a plant when they are on you.
    let far = match s.map(|s| s.shape) {
        Some(Shape::Overload) => OVERLOAD_REACH,
        Some(Shape::Nova | Shape::Trap) => 1.8,
        _ => 4.0,
    };
    let mut stand = Vec::new();
    for i in 0..n {
        let side = (i as f32 - (n as f32 - 1.0) * 0.5) * 1.3;
        stand.push(at + ahead * far + across * side);
        w.spawn_enemy(spellstorm::enemy::kind("ghoul"), stand[i], false, -1);
    }
    let foes = w.enemies.clone();
    for &e in &foes {
        let mut a = w.am(e);
        (a.hp, a.max_hp, a.resist) = (HP, HP, [0.0; 13]);
    }
    let go = 150;
    let windup = s.map_or(0.0, |s| b::windup(s.shape));
    for t in 0..go + 1200 {
        // Risen, and standing still until the spell goes.
        if (t as f64) < go as f64 + windup * 60.0 {
            for (&e, &p) in foes.iter().zip(&stand) {
                w.am(e).pos = p;
            }
        }
        {
            let mut a = w.am(me);
            (a.hp, a.max_hp) = (HP, HP);
        }
        // Aim at the nearest, as a player does.
        let p = w.pos(me);
        let near = foes.iter().map(|&e| w.pos(e) - p).min_by(|a, b| a.length().total_cmp(&b.length())).unwrap();
        w.wiz_mut(me).input.aim = Vec2::new(near.x, near.z).normalize_or_zero();
        if let (true, Some(s)) = (t == go, s) {
            match s.shape {
                Shape::Nova => {
                    w.nova(me, s, NovaN { radius: s.n.radius, rate: s.n.rate }, p, true, None, 1.0);
                }
                Shape::Trap => {
                    w.plant_trap(me, s, p + ahead * 1.8);
                }
                Shape::Sentry => {
                    w.plant_sentry(me, s, p);
                }
                _ => {
                    let mut wz = w.wiz_mut(me);
                    wz.charge_t = 0.0;
                    wz.charge_need = b::windup(s.shape);
                    wz.charging = Some(Box::new(s.clone()));
                }
            }
        }
        w.step();
    }
    foes.iter().filter_map(|&e| w.actor(e)).map(|a| HP - a.hp).sum()
}

fn yaw_rot(v: Vec3, a: f32) -> Vec3 {
    glam::Quat::from_rotation_y(a) * v
}

fn main() {
    let columns = [(1, Form::Cast), (2, Form::Cast), (2, Form::Nova), (1, Form::Plant), (3, Form::Plant), (3, Form::Cast)];
    let nothing = [play(None, 1), play(None, 5)];
    println!("damage in play on one monster / a pack of five (idle: {:.0} / {:.0})", nothing[0], nothing[1]);
    println!("{:<10}{:>14}{:>14}{:>14}{:>14}{:>14}{:>14}  bolts, damage a second", "", "cast", "cast x2", "burst x2", "trap", "sentry", "cataclysm");
    for e in el::ALL {
        print!("{:<10}", e.name());
        for (n, form) in columns {
            let s = compose(&vec![e; n], form, &Mods::default());
            print!("{:>14}", format!("{:.0} / {:.0}", play(Some(&s), 1) - nothing[0], play(Some(&s), 5) - nothing[1]));
        }
        println!("  {:.1}", bolts(e));
    }
}

/// Damage a second of `e`'s loaded bolts when all of them hit.
fn bolts(e: El) -> f64 {
    let (eff, k) = (e.effect(), b::bolt_scale(e));
    (eff.dmg + b::BURN_DOSE * eff.burn + b::POISON_DOSE * eff.poison) * k * b::flight(Some(e)).rate
}
