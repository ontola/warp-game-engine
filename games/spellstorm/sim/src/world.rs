//! The game world (main.gd's Game): wizards, monsters and every spell let
//! loose, on a small ECS (hecs). Actors keep their health and statuses in
//! an `Actor` component; a wizard adds `Wizard`, a monster `Enemy`, and each
//! spell in flight is an entity with its own component. One tick runs the
//! systems in Godot's tree order: the game (crossing streams, floating
//! numbers), the ground's fields, the spells and pickups in the order they
//! were made, the run, the wizards, the monsters.

use crate::El;
use crate::actor::Actor;
use crate::enemy::Enemy;
use crate::fx::{self, C, Ev};
use crate::level::Level;
use crate::relics::Mods;
use crate::rng::{Pcg, Rand};
use crate::run::Run;
use crate::wizard::{Pad, Wizard, STAGES};
use glam::{Vec2, Vec3};
use hecs::Entity;
use std::collections::BTreeMap;

pub type Id = Entity;

/// One tick: Godot's physics runs at 60 Hz.
pub const DT: f64 = 1.0 / 60.0;

/// An element mix landing in one hit: each element and how many of it.
pub type Mix = Vec<(El, f64)>;

pub fn mix_of(counts: &[(El, u8)]) -> Mix {
    counts.iter().map(|&(e, n)| (e, n as f64)).collect()
}

pub fn one(e: El) -> Mix {
    vec![(e, 1.0)]
}

pub const WIZARDS: u8 = 0;
pub const MONSTERS: u8 = 1;

/// Room settings (main.gd _on_setting).
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub ff: f64,
    pub monster_hp: f64,
    pub monster_damage: f64,
    pub monster_count: f64,
    /// "Unlocks: All" in the menu.
    pub unlock_all: bool,
    /// --unlocks N: everyone at this many unlocks (tests, screenshots).
    pub forced_unlocks: i32,
    pub force_practice: bool,
    /// Bots always cast this recipe (screenshots).
    pub recipe: i32,
    /// The level the host's "Level" setting last sent us to (0 the first).
    pub level: i32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            // Off unless the table turns it on (Joep, 20 Dec).
            ff: 0.0,
            monster_hp: 1.0,
            monster_damage: 1.0,
            monster_count: 1.0,
            unlock_all: false,
            forced_unlocks: -1,
            force_practice: false,
            recipe: -1,
            level: 0,
        }
    }
}

impl Settings {
    pub fn set(&mut self, key: &str, value: &str) {
        match key {
            "friendly_fire" => {
                self.ff = match value {
                    "off" => 0.0,
                    "half" => 0.5,
                    "full" => 1.0,
                    "quarter" => 0.25,
                    _ => 0.0,
                }
            }
            "difficulty" => {
                let (hp, dmg, n) = match value {
                    "easy" => (0.7, 0.6, 0.8),
                    "hard" => (1.4, 1.35, 1.25),
                    _ => (1.0, 1.0, 1.0),
                };
                self.monster_hp = hp;
                self.monster_damage = dmg;
                self.monster_count = n;
            }
            "unlocks" => self.unlock_all = value == "all",
            _ => {}
        }
    }
}

/// Who sits where (main.gd _seat).
#[derive(Clone, Debug)]
pub struct Seat {
    pub name: String,
    pub robe: C,
    pub bot: bool,
    /// Unlocks this player earned before (-1: not even the practice strip).
    pub unlocks: i32,
    pub player_id: String,
}

pub const COLORS: [C; 6] = [
    fx::rgb(0.62, 0.12, 0.12),
    fx::rgb(0.15, 0.3, 0.65),
    fx::rgb(0.2, 0.5, 0.25),
    fx::rgb(0.55, 0.42, 0.12),
    fx::rgb(0.45, 0.18, 0.55),
    fx::rgb(0.15, 0.5, 0.52),
];
pub const NAMES: [&str; 6] = ["Morwen", "Aldric", "Isolde", "Thorne", "Ysolde", "Cael"];

impl Seat {
    pub fn bot(i: usize) -> Seat {
        Seat {
            name: NAMES[i % NAMES.len()].to_string(),
            robe: COLORS[i % COLORS.len()],
            bot: true,
            unlocks: -1,
            player_id: String::new(),
        }
    }

    pub fn player(i: usize, name: &str) -> Seat {
        Seat {
            name: name.to_string(),
            robe: COLORS[i % COLORS.len()],
            bot: false,
            unlocks: -1,
            player_id: String::new(),
        }
    }
}

/// Something that happens a moment later (Godot's timers and tweens).
#[derive(Clone, Debug)]
pub enum Later {
    /// A meteor shower's next rock.
    Meteor {
        caster: Id,
        spell: Box<crate::Spell>,
        at: Vec3,
    },
    /// The echo tome's second nova.
    Nova {
        caster: Id,
        spell: Box<crate::Spell>,
    },
    /// A glob of the venom cannon lands.
    Venom {
        caster: Id,
        at: Vec3,
        spell: Box<crate::Spell>,
        puddle: bool,
    },
    /// A toad's glob lands.
    Lob {
        caster: Id,
        at: Vec3,
        el: El,
        dmg: f64,
    },
    /// A dead monster's fuse is out.
    BlowUp {
        id: Id,
        el: El,
        r: f64,
        dmg: f64,
        field: f64,
    },
    /// A summoning circle is done.
    Spawn {
        kind: usize,
        at: Vec3,
        tag: i32,
        hp_scale: f64,
        champ: bool,
    },
    /// A necromancer's lobbed skull lands: its skeleton climbs out.
    Raise {
        master: Id,
        kind: usize,
        at: Vec3,
        hp_scale: f64,
    },
    /// Through the portal, once the screen is black.
    Travel,
    Shake(f32),
}

/// Marks an entity that ticks with the spells, and when it was made: they
/// run in that order, as Godot's children of the Fx node do.
#[derive(Clone, Copy, Debug)]
pub struct Order(pub u64);

pub struct World {
    pub ecs: hecs::World,
    pub level: Level,
    pub run: Run,
    pub settings: Settings,
    /// Godot's global randf(): every gameplay roll that is not the run's.
    pub rng: Pcg,
    pub tick: u64,
    pub time: f64,
    /// Seat order.
    pub wizards: Vec<Id>,
    /// Spawn order, living and dying (Game.enemies).
    pub enemies: Vec<Id>,
    /// Dead monsters still lying there while their death plays.
    pub corpses: Vec<Id>,
    /// What is due later: seconds left, and what.
    pub later: Vec<(f64, Later)>,
    /// Fields on the ground, in the order they were laid.
    pub fields: Vec<Id>,
    /// Spells, bullets and pickups, in the order they were made.
    pub fx: Vec<Id>,
    pub(crate) next_order: u64,
    pub events: Vec<Ev>,
    pub stats: BTreeMap<&'static str, u64>,
    /// Spell keys cast this session (the grimoire just counts them).
    pub grimoire: BTreeMap<String, String>,
    pub confluences: BTreeMap<String, String>,
    pub(crate) confluence_t: BTreeMap<(u64, u64), f64>,
    pub(crate) dmg_t: f64,
    /// The host paused the game or a menu is open: nothing moves.
    pub paused: bool,
    /// The music's beat this tick, set by the app before each step
    /// (crate::tempo); None plays exactly as without music.
    pub beat: Option<crate::tempo::Beat>,
    /// The run's seed; each new run takes the next one.
    pub seed: u64,
    /// Runs this session that ended in a wipe or a win (the HUD's run
    /// counter after a death says the next one's number).
    pub runs_ended: u32,
    /// Entity handles, handed out by the world itself so that a snapshot
    /// brings them back exactly (crate::snapshot).
    pub(crate) ids: crate::snapshot::Ids,
}

/// From this strength (actor::impact, about 4 damage at once) a hit is a
/// blow that throws a monster back; from the second (about 20) it also bursts.
const BLOW: f64 = 0.3;
const HEAVY_BLOW: f64 = 0.7;
/// And from here (40 damage) it is heard as well, over the spell's own sound.
const CRUSHING_BLOW: f64 = 1.0;

/// What of its target a blow meets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Meets {
    /// Its resistances, its weaknesses and what heals it.
    Resistance,
    /// Only its weaknesses.
    Weakness,
    /// Nothing: a blow of no element.
    Nothing,
}

impl World {
    pub fn new(seats: &[Seat], seed: u64, settings: Settings) -> World {
        let mut w = World {
            ecs: hecs::World::new(),
            level: Level::build(0, seed.wrapping_mul(31)),
            run: Run::default(),
            settings,
            rng: Pcg::new(seed ^ 0x5eed),
            tick: 0,
            time: 0.0,
            wizards: Vec::new(),
            enemies: Vec::new(),
            corpses: Vec::new(),
            later: Vec::new(),
            fields: Vec::new(),
            fx: Vec::new(),
            next_order: 0,
            events: Vec::new(),
            stats: BTreeMap::new(),
            grimoire: BTreeMap::new(),
            confluences: BTreeMap::new(),
            confluence_t: BTreeMap::new(),
            dmg_t: 0.0,
            paused: false,
            beat: None,
            seed,
            runs_ended: 0,
            ids: Default::default(),
        };
        w.seat(seats);
        w.new_run();
        w
    }

    /// Put the wizards in their seats (main.gd _seat).
    pub fn seat(&mut self, seats: &[Seat]) {
        for id in std::mem::take(&mut self.wizards) {
            self.despawn(id);
        }
        let mut used: Vec<C> = Vec::new();
        for (i, s) in seats.iter().enumerate() {
            let mut robe = s.robe;
            if used.contains(&robe) {
                robe = COLORS[i % COLORS.len()];
            }
            used.push(robe);
            let (actor, wiz) = Wizard::make(i, s, robe, &self.settings);
            let id = self.spawn((actor, wiz));
            self.wizards.push(id);
        }
        self.unlocks_changed();
    }

    /// A player left the party mid-run: the AI takes their wizard over, the
    /// run goes on (nothing restarts, enemy scaling stays as it was). The
    /// wizard keeps its name and player id, so its player gets it back.
    pub fn hand_to_bot(&mut self, i: usize) {
        let Some(&id) = self.wizards.get(i) else { return };
        let recipe = self.settings.recipe;
        let mut w = self.wiz_mut(id);
        if w.bot.is_none() {
            w.bot = Some(crate::bot::Bot::new(recipe));
            w.stand_in = true;
        }
    }

    /// The wizard waiting for this player: the one they left behind (same
    /// player, else the same name), else any other a player left behind,
    /// else, with a full table, a bot's. None: they need a new one. The
    /// first number is how sure it is theirs, 0 the surest.
    pub fn waiting_for(&self, seat: &Seat) -> Option<(usize, usize)> {
        let full = self.wizards.len() >= 4;
        self.wizards
            .iter()
            .enumerate()
            .filter_map(|(i, &id)| {
                let w = self.wiz(id);
                let rank = match w.stand_in {
                    _ if w.bot.is_none() => return None,
                    true if !seat.player_id.is_empty() && w.player_id == seat.player_id => 0,
                    true if w.name == seat.name => 1,
                    true => 2,
                    false if full => 3,
                    false => return None,
                };
                Some((rank, i))
            })
            .min()
    }

    /// A player takes wizard `i` over from the AI, where it stands. Someone
    /// other than its last player gives it their own name and colour.
    fn take_over(&mut self, i: usize, seat: &Seat) {
        let id = self.wizards[i];
        let used: Vec<C> = self.wizards.iter().filter(|&&w| w != id).map(|&w| self.wiz(w).robe).collect();
        {
            let mut w = self.wiz_mut(id);
            w.bot = None;
            w.stand_in = false;
            w.pad = Default::default();
            let theirs = w.name == seat.name || (!seat.player_id.is_empty() && w.player_id == seat.player_id);
            w.name = seat.name.clone();
            w.player_id = seat.player_id.clone();
            if !theirs && !used.contains(&seat.robe) {
                w.robe = seat.robe;
            }
        }
        self.catch_up(i);
    }

    /// A player joins the run in progress (Joep): they get the wizard they
    /// left ([`World::waiting_for`]), so leaving and coming back never adds
    /// copies; else a new one beside a living one. Either way it knows what
    /// the others learned and has as many tomes. Returns its index.
    pub fn join(&mut self, seat: &Seat) -> usize {
        if let Some((_, i)) = self.waiting_for(seat) {
            self.take_over(i, seat);
            return i;
        }
        let i = self.wizards.len();
        let used: Vec<C> = self.wizards.iter().map(|&w| self.wiz(w).robe).collect();
        let robe = if used.contains(&seat.robe) { COLORS.iter().copied().find(|c| !used.contains(c)).unwrap_or(COLORS[i % COLORS.len()]) } else { seat.robe };
        let near = self.wizards.iter().copied().find(|&w| self.alive(w)).map(|w| self.pos(w));
        let (actor, wiz) = Wizard::make(i, seat, robe, &self.settings);
        let id = self.spawn((actor, wiz));
        self.wizards.push(id);
        if let Some(p) = near {
            let at = p + Vec3::new(1.2, 0.0, 0.8);
            let mut a = self.am(id);
            a.pos = at;
            a.vel = Vec3::ZERO;
        }
        self.catch_up(i);
        i
    }

    /// What the other players learned this one knows too, with as many
    /// tomes as the most any of them carries, picked at random among those
    /// their elements can use.
    fn catch_up(&mut self, i: usize) {
        let id = self.wizards[i];
        let others: Vec<Id> = self.wizards.iter().copied().filter(|&w| w != id && self.wiz(w).bot.is_none()).collect();
        let n = others.iter().map(|&w| self.wiz(w).relics.len()).max().unwrap_or(0);
        if let Some(u) = others.iter().map(|&w| self.wiz(w).unlocks).max() {
            let mut w = self.wiz_mut(id);
            w.unlocks = w.unlocks.max(u);
        }
        self.unlocks_changed();
        let (els, forms) = {
            let wz = self.wiz(id);
            (wz.open_elements(), crate::grammar::FORMS.iter().copied().filter(|&f| wz.form_open(f)).collect::<Vec<_>>())
        };
        let has = |need: crate::relics::Need| match need {
            crate::relics::Need::Nothing => true,
            crate::relics::Need::El(e) => e.parts().iter().all(|p| els.contains(p)),
            crate::relics::Need::Form(f) => forms.contains(&f),
        };
        let mut rng = Pcg::new(self.seed ^ (i as u64 + 1).wrapping_mul(0x9e37_79b9));
        // Stacking tomes may come twice; a one-off only once.
        let had = self.wiz(id).relics.clone();
        let mut picks = had.clone();
        while picks.len() < n {
            let avoid: Vec<usize> = picks.iter().copied().filter(|&r| !crate::relics::stacks(r)).collect();
            let more = crate::relics::pick(n - picks.len(), &mut rng, &avoid, &has);
            if more.is_empty() {
                break;
            }
            picks.extend(more);
        }
        for r in picks.split_off(had.len()) {
            self.give_relic(id, r);
        }
    }

    /// A fresh run (main.gd new_run): the next seed, the first biome.
    pub fn new_run(&mut self) {
        let s = self.seed;
        self.seed += 1;
        self.run_start(s);
    }

    /// A fresh run that starts in `biome`, or a random one for -1
    /// (main.gd start_at).
    pub fn start_at(&mut self, biome: i32) {
        use crate::rng::Rand;
        self.new_run();
        let n = crate::biome::biomes().len();
        let b = if biome < 0 { self.rng.pick(n) } else { (biome as usize).min(n - 1) };
        if b > 0 {
            self.run.biome_index = b;
            self.enter_level();
        }
    }

    /// A setting changed in the menu (main.gd _on_setting).
    /// Knobs were turned (live): what they set at the start applies now too.
    pub fn knobs_changed(&mut self) {
        for &id in &self.wizards {
            if let Ok(mut a) = self.ecs.get::<&mut Actor>(id) {
                a.speed = crate::knobs::wizard_speed() * a.mods.speed;
            }
        }
    }

    pub fn set_option(&mut self, key: &str, value: &str) {
        // Joep: "Level" in the host's settings goes straight there, a fresh
        // run in that level ("3. The Sunken Isles" or "3"). Only a change
        // moves: the value the host sends on connecting keeps the run.
        if key == "level" {
            let n: i32 = value.split(|c: char| !c.is_ascii_digit()).find(|t| !t.is_empty()).and_then(|t| t.parse().ok()).unwrap_or(1);
            let b = (n - 1).clamp(0, crate::biome::biomes().len() as i32 - 1);
            if b != self.settings.level {
                self.settings.level = b;
                self.start_at(b);
            }
            return;
        }
        self.settings.set(key, value);
        if key == "unlocks" {
            self.unlocks_changed();
        }
    }

    pub fn order(&mut self) -> Order {
        self.next_order += 1;
        Order(self.next_order)
    }

    /// Spawn a spell, bullet or pickup that ticks with the rest.
    pub fn spawn_fx<T: hecs::Component>(&mut self, c: T) -> Id {
        let o = self.order();
        let id = self.spawn((o, c));
        self.fx.push(id);
        id
    }

    pub fn ev(&mut self, e: Ev) {
        self.events.push(e);
    }

    pub fn burst(&mut self, at: Vec3, c: C, n: u32, speed: f32, size: f32, el: Option<El>) {
        self.events.push(Ev::Burst {
            at,
            c,
            n,
            speed,
            size,
            el,
        });
    }

    pub fn shake(&mut self, amount: f32) {
        self.events.push(Ev::Shake(amount));
    }

    /// A sound for the app (Ev::Sound); the sim itself never hears it.
    pub fn sound(&mut self, at: Vec3, key: &'static str, el: Option<El>) {
        self.ev(Ev::Sound { at, key, el, power: 1.0 });
    }

    /// sound() with more behind it (Ev::Sound power).
    pub fn sound_power(&mut self, at: Vec3, key: &'static str, el: Option<El>, power: f32) {
        self.ev(Ev::Sound { at, key, el, power });
    }

    pub fn count(&mut self, what: &'static str) {
        *self.stats.entry(what).or_insert(0) += 1;
    }

    pub fn stat(&self, what: &str) -> u64 {
        self.stats.get(what).copied().unwrap_or(0)
    }

    // --- Lookups -------------------------------------------------------

    pub fn a(&self, id: Id) -> hecs::Ref<'_, Actor> {
        self.ecs.get::<&Actor>(id).expect("actor")
    }

    pub fn am(&mut self, id: Id) -> hecs::RefMut<'_, Actor> {
        self.ecs.get::<&mut Actor>(id).expect("actor")
    }

    pub fn actor(&self, id: Id) -> Option<hecs::Ref<'_, Actor>> {
        self.ecs.get::<&Actor>(id).ok()
    }

    pub fn pos(&self, id: Id) -> Vec3 {
        self.actor(id).map(|a| a.pos).unwrap_or(Vec3::ZERO)
    }

    pub fn alive(&self, id: Id) -> bool {
        self.actor(id).is_some_and(|a| a.alive)
    }

    pub fn team(&self, id: Id) -> u8 {
        self.actor(id).map(|a| a.team).unwrap_or(MONSTERS)
    }

    pub fn mods(&self, id: Id) -> Mods {
        self.actor(id).map(|a| a.mods).unwrap_or_default()
    }

    /// Every actor a spell can touch: all wizards (a fallen wizard's grave
    /// can still be hit) and the monsters that live.
    pub fn living(&self) -> Vec<Id> {
        let mut out = self.wizards.clone();
        for &e in &self.enemies {
            if self.alive(e) {
                out.push(e);
            }
        }
        out
    }

    pub fn living_enemies(&self) -> Vec<Id> {
        self.enemies
            .iter()
            .copied()
            .filter(|&e| self.alive(e))
            .collect()
    }

    pub fn any_wizard_alive(&self) -> bool {
        self.wizards.iter().any(|&w| self.alive(w))
    }

    // --- Hits ----------------------------------------------------------

    /// Land `mix` on `target` with strength `scale` (1 for a burst, dt for a
    /// stream). `ff` scales damage from a teammate. Returns damage done
    /// (Actor.hit_spell, with the shieldbearer's shield in front).
    pub fn hit(
        &mut self,
        target: Id,
        mix: &[(El, f64)],
        scale: f64,
        src: Option<Id>,
        dir: Vec3,
        ff: f64,
    ) -> f64 {
        self.hit_with(target, mix, scale, src, dir, ff, Meets::Resistance)
    }

    /// A blow of no element: the bare staff, its bolts, a stomp. It weighs
    /// what `scale` of an earth hit does, but no monster is weak to it and
    /// none resists it (Joep, 23 Dec: the plain staff was a critical on
    /// skeletons, who are weak to earth).
    pub fn hit_plain(&mut self, target: Id, scale: f64, src: Option<Id>, dir: Vec3, ff: f64) -> f64 {
        self.hit_with(target, &[(El::Earth, 1.0)], scale, src, dir, ff, Meets::Nothing)
    }

    /// A boss's orb knocked back into it: the orb's own damage, whatever the
    /// boss resists or drinks (Joep, 20 and 22 Dec: it always hurts, never
    /// heals, and is no share of the boss's health). A weakness still counts.
    pub fn hit_back(&mut self, target: Id, mix: &[(El, f64)], scale: f64, src: Option<Id>, dir: Vec3) -> f64 {
        self.hit_with(target, mix, scale, src, dir, 1.0, Meets::Weakness)
    }

    #[allow(clippy::too_many_arguments)]
    fn hit_with(
        &mut self,
        target: Id,
        mix: &[(El, f64)],
        scale: f64,
        src: Option<Id>,
        dir: Vec3,
        ff: f64,
        meets: Meets,
    ) -> f64 {
        let plain = meets == Meets::Nothing;
        let pierce = meets != Meets::Resistance;
        let scale = crate::rules::hit(self, target, src, if plain { &[] } else { mix }, scale);
        let (src_team, mods) =
            match src.and_then(|s| self.ecs.get::<&Actor>(s).ok().map(|a| (a.team, a.mods))) {
                Some((t, m)) => (Some(t), m),
                None => (None, Mods::default()),
            };
        let Ok(mut a) = self.ecs.get::<&mut Actor>(target) else {
            return 0.0;
        };
        if !a.alive {
            return 0.0;
        }
        let ally = src_team == Some(a.team) && src != Some(target);
        // Friendly fire scales what a friend's spell does to you, its
        // burning, poison, chill and stun as well as its damage (Joep, 20
        // Dec: with it off you still set each other on fire). Only water
        // still puts a burning friend out.
        // Your own spells count as a friend's (Joep, 20 Dec): with
        // friendly fire off they don't hurt you either.
        let own = src == Some(target);
        let ally_k = if ally || own { ff.max(0.0) } else { 1.0 };
        if a.invuln > 0.0 && !ally {
            return 0.0;
        }
        let shield = a.shield && dir.length() >= 0.01;
        let before = a.push.length();
        let keep = a.armor;
        if shield {
            let fwd = Vec3::new(a.yaw.sin(), 0.0, a.yaw.cos());
            let front = dir.normalize().dot(fwd) < -0.35;
            let conducts = mix
                .iter()
                .any(|(e, _)| matches!(e, El::Lightning | El::Storm));
            if front && a.open_t <= 0.0 && !conducts {
                a.armor *= 0.2;
                a.shown.resist = true;
                if scale > 0.2 {
                    let at = a.pos + fwd * 0.5 + Vec3::Y;
                    self.events.push(Ev::Burst {
                        at,
                        c: fx::rgb(1.0, 0.85, 0.5),
                        n: 6,
                        speed: 3.0,
                        size: 0.12,
                        el: None,
                    });
                }
            }
        }
        let mut dmg = 0.0;
        let mut heal = 0.0;
        let mut shove = 0.0;
        let mut shock_hit = false;
        // Read before this hit adds its own statuses (Hunter's Mark).
        let afflicted = a.afflicted();
        let mut top_el = None;
        let mut top_d = 0.0;
        for &(e, count) in mix {
            let n = count * scale * if plain { 1.0 } else { mods.el[e.idx()] } * if src_team == Some(WIZARDS) { crate::knobs::spell_damage() } else { 1.0 };
            let eff = e.effect();
            let mult = if plain { 1.0 } else { 1.0 - a.resistance(e) };
            // What its damage meets; its statuses still meet the resistance.
            let bite = if pierce { mult.max(1.0) } else { mult };
            if eff.dmg > 0.0 {
                if bite > 1.05 {
                    a.shown.weak = true;
                } else if bite < 0.95 {
                    a.shown.resist = true;
                }
            }
            if !pierce && a.heals_from.is_some_and(|h| e.contains(h)) {
                heal += eff.dmg * n;
                continue;
            }
            if !pierce && e == El::Void && a.undead {
                heal += eff.dmg * n * 0.5;
                continue;
            }
            let mut d = eff.dmg * n * bite;
            if d > top_d {
                top_d = d;
                top_el = (!plain).then_some(e);
            }
            if eff.shock > 0.0 {
                if a.wet > 0.0 {
                    d *= 2.0;
                }
                shock_hit = true;
                if ally_k > 0.0 {
                    a.stun = a.stun.max(if scale > 0.2 { 0.3 } else { 0.08 } * ally_k.min(1.0));
                }
            }
            // Anything heavy breaks ice, a bare staff too.
            if e == El::Earth && a.frozen > 0.0 {
                d *= 2.0;
                a.frozen = 0.0;
                let at = a.pos + Vec3::Y * 0.8;
                self.events.push(Ev::Burst {
                    at,
                    c: fx::el_c(El::Ice),
                    n: 14,
                    speed: 5.0,
                    size: 0.35,
                    el: None,
                });
            }
            dmg += d;
            shove += eff.push * n * mult.max(0.0) * mods.push;
            if ally_k <= 0.0 {
                if eff.wet > 0.0 && a.burn > 0.0 {
                    a.burn = 0.0;
                    let at = a.pos + Vec3::Y;
                    self.events.push(Ev::Puff { at, c: fx::el_c(El::Steam), size: 1.2 });
                }
                continue;
            }
            if a.status(&eff, n * mult.max(0.0) * mods.status * ally_k) {
                let at = a.pos + Vec3::Y;
                self.events.push(Ev::Puff {
                    at,
                    c: fx::el_c(El::Steam),
                    size: 1.2,
                });
            }
        }
        if ally {
            dmg *= ff;
            shove *= ff.max(0.35);
        } else if own {
            dmg *= ff.max(0.0);
        }
        dmg *= mods.dmg * a.armor;
        if afflicted {
            dmg *= mods.afflicted;
        }
        if heal > 0.0 {
            a.healed(heal);
        }
        if shove > 0.0 && dir.length() > 0.01 {
            let m = a.mass;
            a.push += dir.normalize() * (shove * 2.2 / m) as f32;
        }
        if dmg > 0.0 {
            a.last_el = top_el;
            a.last_dir = dir;
            a.last_melee = a.melee_hit;
            a.take(dmg);
            a.hurt(dmg, dir);
            // One rule for every blow: the more it really did, the further a
            // monster is thrown (heavy ones less) and the bigger the hit
            // looks and sounds. Streams and fires do a little every tick, so
            // they never count as a blow; and a blow tops the push up to its
            // own strength instead of adding, so many can't pin or launch.
            let s = crate::actor::impact(dmg);
            if s >= BLOW && !ally && !own {
                let way = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
                if !a.wizard {
                    let want = (crate::knobs::hit_knockback() * (s - BLOW) / a.mass.max(0.5)) as f32;
                    let have = a.push.dot(way);
                    a.push += way * (want - have).max(0.0);
                }
                if s >= HEAVY_BLOW {
                    let at = a.pos - way * a.radius * 0.6 + Vec3::Y;
                    let size = (0.4 + 0.7 * s) as f32;
                    if s >= CRUSHING_BLOW {
                        // Its sparks and its element's impact sound.
                        self.events.push(Ev::Impact { at, el: top_el, size });
                    } else {
                        // Sparks only: a middling hit has its own sound.
                        let c = fx::lighten(top_el.map_or(fx::rgb(1.0, 0.85, 0.5), fx::el_c), 0.3);
                        self.events.push(Ev::Burst { at, c, n: (12.0 * s) as _, speed: 3.0 + 2.0 * s as f32, size: 0.12 + 0.08 * s as f32, el: None });
                    }
                }
            }
            if shock_hit {
                a.flash = 0.12;
            }
        }
        if shield {
            a.armor = keep;
            if a.push.length() - before > 3.0 {
                a.open_t = 1.8;
            }
        }
        // Vampire Fang heals the striker, Bramble Mail strikes back.
        let back = if a.melee_hit { a.mods.thorns * dmg } else { 0.0 };
        drop(a);
        if let (Some(s), false, true) = (src, ally || own, dmg > 0.0) {
            if mods.leech > 0.0 {
                if let Ok(mut c) = self.ecs.get::<&mut Actor>(s) {
                    c.healed(dmg * mods.leech);
                }
            }
            if back > 0.0 {
                let per = El::Earth.effect().dmg.max(0.1);
                self.hit_plain(s, back / per, Some(target), Vec3::ZERO, 1.0);
            }
        }
        dmg
    }

    /// Plain damage, no element (burning, poison, a monster's blast).
    pub fn take(&mut self, id: Id, dmg: f64) {
        if let Ok(mut a) = self.ecs.get::<&mut Actor>(id) {
            a.take(dmg);
        }
    }

    /// Whatever died since the last flush gets its death: souls and blood,
    /// a grave, the boss's fall. Run after each step of each thing.
    pub fn flush_deaths(&mut self) {
        loop {
            let mut dying: Vec<Id> = Vec::new();
            for (id, a) in self.ecs.query_mut::<&mut Actor>() {
                if a.dying {
                    a.dying = false;
                    dying.push(id);
                }
            }
            if dying.is_empty() {
                return;
            }
            // In the order they were made, as a list walk would meet them.
            dying.sort_by_key(|id| id.to_bits());
            for id in dying {
                if self.ecs.satisfies::<&Wizard>(id).unwrap_or(false) {
                    self.wizard_died(id);
                } else if self.ecs.satisfies::<&Enemy>(id).unwrap_or(false) {
                    self.enemy_died(id);
                }
            }
        }
    }

    // --- Moving --------------------------------------------------------

    /// Godot's tick_status: water, burning and poison, then the timers.
    pub fn tick_status(&mut self, id: Id, dt: f64) {
        let wading = self.level.in_water(self.pos(id));
        let mut ripple = None;
        let mut a = self.am(id);
        a.wading = wading;
        if wading && a.alive {
            a.wet = a.wet.max(1.5);
            a.ripple_t -= dt;
            if a.ripple_t <= 0.0 {
                a.ripple_t = if a.vel.length() > 0.5 { 0.45 } else { 1.2 };
                ripple = Some((a.pos, a.radius + 0.5));
            }
        }
        if a.burn > 0.0 {
            // A big fire burns hard and is soon over; a wizard's burns evenly.
            let rate = if a.wizard {
                crate::balance::WIZARD_BURN_DPS
            } else {
                (a.burn / crate::knobs::burn_time().max(0.1)).max(crate::balance::BURN_FLOOR)
            };
            let lost = a.burn.min(rate * dt);
            a.burn -= lost;
            if a.burn < 0.01 {
                a.burn = 0.0;
            }
            a.last_el = Some(El::Fire);
            a.last_melee = false;
            let d = lost * (1.0 - a.resistance(El::Fire)) * a.armor;
            a.take(d);
        }
        if a.poison > 0.0 {
            // The dose seeps out: fast while it is big, the last of it slowly.
            let seep = a.poison.min(
                (a.poison / crate::knobs::poison_time().max(0.1)).max(crate::balance::POISON_FLOOR) * dt,
            );
            a.poison -= seep;
            if a.poison < 0.01 {
                a.poison = 0.0;
            }
            if a.burn <= 0.0 {
                a.last_el = Some(El::Poison);
            }
            a.last_melee = false;
            let d = seep * (1.0 - a.resistance(El::Poison)) * a.armor;
            a.take(d);
        }
        a.cool(dt);
        drop(a);
        if let Some((at, r)) = ripple {
            self.ev(Ev::Ripple { at, r, time: 0.9 });
        }
    }

    /// Move toward `desired` (a velocity), knockback on top (Actor.drive).
    pub fn drive(&mut self, id: Id, desired: Vec3, dt: f64) {
        let a = self.am(id);
        let mut desired = if a.can_act() && a.stagger <= 0.0 { desired } else { Vec3::ZERO };
        desired.y = 0.0;
        let mut target = desired;
        if a.slick > 0.0 {
            // On ice you keep sliding where you were going.
            target = a.vel.lerp(desired * 1.3, (1.5 * dt) as f32) - a.push;
        }
        let mut v = target + a.push;
        v.y = 0.0;
        drop(a);
        self.move_and_slide(id, v, dt);
        let mut a = self.am(id);
        a.push *= (-5.0 * dt).exp() as f32;
    }

    /// Godot's move_and_slide for a floating body: slide along the walls
    /// and props, then out of other bodies in the way, then stay inside.
    pub fn move_and_slide(&mut self, id: Id, v: Vec3, dt: f64) {
        let (from, r, blocks) = {
            let a = self.a(id);
            (a.pos, a.radius, a.blocks)
        };
        let mut p = self.level.statics.slide(
            Vec2::new(from.x, from.z),
            Vec2::new(v.x, v.z) * dt as f32,
            r,
        );
        if blocks {
            // In handle order, not storage order: a world loaded from a
            // snapshot (rollback) stores entities in another order.
            let mut others: Vec<(Id, Vec3, f32)> = self.ecs.query::<&Actor>().iter().filter(|(oid, o)| *oid != id && o.solid).map(|(oid, o)| (oid, o.pos, o.radius)).collect();
            others.sort_by_key(|(oid, ..)| oid.to_bits());
            for (_, pos, radius) in others {
                let d = p - Vec2::new(pos.x, pos.z);
                let want = r + radius;
                let l = d.length();
                if l < want && l > 1e-4 {
                    p += d / l * (want - l);
                }
            }
            p = self.level.statics.push_out(p, r);
        }
        let mut at = Vec3::new(p.x, 0.0, p.y);
        at = self.keep_inside(id, at);
        at = self.wall_block(id, from, at);
        let mut a = self.am(id);
        a.vel = (at - from) / dt as f32;
        a.vel.y = 0.0;
        a.pos = at;
    }

    /// Whether `q` is past a wall of mist: further along the path than it
    /// and not well short of its line. Path and line together: where the
    /// path bends back the line alone runs on into ground before the wall,
    /// and where it ends the path alone let you wade round it (Joep, isles).
    pub(crate) fn past_wall(&self, wd: &crate::run::Ward, q: Vec2) -> bool {
        let s = if wd.back { -1.0 } else { 1.0 };
        let ahead = (self.level.progress_of(q) - wd.at) * s;
        let (d, _) = wd.past(q);
        (-0.3..30.0).contains(&ahead) && d > -1.0 && d < 25.0
    }

    /// A shut wall of mist as a wall you bump into: a step from this side
    /// to past it slides along it or stops, for wizards and monsters alike
    /// (nothing comes in behind one, Joep).
    /// Never moves anyone who is already where they are.
    fn wall_block(&self, id: Id, from: Vec3, p: Vec3) -> Vec3 {
        let (wizard, monster) = {
            let a = self.a(id);
            (a.wizard, a.team != WIZARDS)
        };
        if (!wizard && !monster) || self.run.office.is_some() {
            return p;
        }
        let a = Vec2::new(from.x, from.z);
        let mut b = Vec2::new(p.x, p.z);
        // A boss arena's wall behind holds the monsters in too (Joep, 20
        // Dec): it only stops a step outward, so stragglers still get in.
        for wd in self.run.wards.iter().filter(|w| if wizard { w.holds } else { !w.opening && (!w.back || w.k == -2) }) {
            let crosses = |q: Vec2| {
                !self.past_wall(wd, a) && self.past_wall(wd, q)
            };
            if !crosses(b) {
                continue;
            }
            // Slide along the wall, else stay put.
            let step = b - a;
            let slide = a + wd.across() * step.dot(wd.across());
            b = if crosses(slide) { a } else { slide };
        }
        Vec3::new(b.x, p.y, b.y)
    }

    /// Walls have gaps where they meet and a hard shove can squeeze
    /// through: in a walled level nobody ends up outside the band. (Walls
    /// of mist: wall_block.)
    fn keep_inside(&self, _id: Id, mut p: Vec3) -> Vec3 {
        // In the ending's office: its oval walls and the desk.
        if let Some(o) = self.run.office {
            let mut q = Vec2::new(p.x, p.z) - o;
            let r = crate::run::OFFICE_R - Vec2::splat(0.9);
            let k = (q / r).length();
            if k > 1.0 {
                q /= k;
            }
            let d = q - crate::run::DESK_AT;
            let h = crate::run::DESK_HALF + Vec2::splat(0.35);
            if d.x.abs() < h.x && d.y.abs() < h.y {
                // Out the nearer side.
                let (ox, oy) = (h.x - d.x.abs(), h.y - d.y.abs());
                if ox < oy { q.x += ox * d.x.signum(); } else { q.y += oy * d.y.signum(); }
            }
            // Round the chained demons.
            for (at, _) in crate::run::OFFICE_DEMONS {
                let d = q - at;
                if d.length() < 1.0 {
                    q = at + d.normalize_or(Vec2::X) * 1.0;
                }
            }
            return Vec3::new(o.x + q.x, p.y, o.y + q.y);
        }
        if !self.level.corridor {
            return p;
        }
        let q = Vec2::new(p.x, p.z);
        // Only well out of it: the walls themselves are what you bump
        // into. Holding 0.4 m inside the band's edge was an invisible wall
        // where two stretches of the band barely meet but the floor runs
        // on between the walls (Joep, catacombs, 11 Dec).
        let d = self.level.bound(q);
        if d > 0.4 {
            let o = self.level.bound_out(q);
            p.x -= o.x * (d - 0.4);
            p.z -= o.y * (d - 0.4);
        }
        p
    }

    /// The first wall or prop between `a` and `b`: where, and which prop.
    pub fn ray(&self, a: Vec3, b: Vec3) -> Option<(Vec3, Option<usize>)> {
        self.level
            .statics
            .ray(a, b, 0.0)
            .map(|h| (a + (b - a) * h.t, h.prop))
    }

    // --- One tick ------------------------------------------------------

    pub fn step(&mut self) {
        self.events.clear();
        self.tick += 1;
        // Paused, even the clock stops: the shaders and effects run on it.
        if self.paused {
            return;
        }
        self.time += DT;
        let dt = DT;
        self.confluence(dt);
        self.dmg_t -= dt;
        if self.dmg_t <= 0.0 {
            self.dmg_t = 0.3;
            for id in self.wizards.clone().into_iter().chain(self.enemies.clone()) {
                self.numbers(id);
            }
        }
        for id in self.fields.clone() {
            if self.ecs.contains(id) {
                self.field_step(id, dt);
                self.flush_deaths();
            }
        }
        self.fields.retain(|&f| self.ecs.contains(f));
        for id in self.fx.clone() {
            if self.ecs.contains(id) {
                self.fx_step(id, dt);
                self.flush_deaths();
            }
        }
        self.fx.retain(|&f| self.ecs.contains(f));
        self.run_step(dt);
        self.flush_deaths();
        for id in self.wizards.clone() {
            self.wizard_step(id, dt);
            self.flush_deaths();
        }
        for id in self.enemies.clone() {
            if self.ecs.contains(id) {
                self.enemy_step(id, dt);
                self.flush_deaths();
            }
        }
        self.enemies.retain(|&e| self.ecs.contains(e));
        self.corpse_step(dt);
        self.later_step(dt);
        self.flush_deaths();
        crate::rules::tick(self);
        self.flush_deaths();
    }

    /// Do `what` in `seconds`.
    pub fn later(&mut self, seconds: f64, what: Later) {
        self.later.push((seconds, what));
    }

    /// Timers fire after the nodes have ticked, in the order they were set.
    fn later_step(&mut self, dt: f64) {
        let mut due = Vec::new();
        for (t, what) in std::mem::take(&mut self.later) {
            let t = t - dt;
            if t <= 0.0 {
                due.push(what);
            } else {
                self.later.push((t, what));
            }
        }
        for what in due {
            match what {
                Later::Meteor { caster, spell, at } => {
                    if self.ecs.contains(caster) {
                        self.overload(caster, &spell, at);
                    }
                }
                Later::Nova { caster, spell } => {
                    if self.ecs.contains(caster) {
                        let at = self.pos(caster);
                        self.nova(
                            caster,
                            &spell,
                            crate::spells::nova_n(&spell.n),
                            at,
                            true,
                            None,
                            1.0,
                        );
                    }
                }
                Later::Lob {
                    caster,
                    at,
                    el,
                    dmg,
                } => self.lob_land(caster, at, el, dmg),
                Later::Venom { caster, at, spell, puddle } => self.venom_splat(caster, at, &spell, puddle),
                Later::BlowUp {
                    id,
                    el,
                    r,
                    dmg,
                    field,
                } => self.blow_up(id, el, r, dmg, field),
                Later::Raise { master, kind, at, hp_scale } => self.raise_land(master, kind, at, hp_scale),
                Later::Spawn {
                    kind,
                    at,
                    tag,
                    hp_scale,
                    champ,
                } => self.summoned(kind, at, tag, hp_scale, champ),
                Later::Travel => self.travelled(),
                Later::Shake(k) => self.shake(k),
            }
            self.flush_deaths();
        }
    }

    /// Small floating numbers for what an actor took and healed since the
    /// last time: white on monsters, gold and bigger on a weakness, grey and
    /// smaller when it resists, red on wizards, green for healing.
    pub(crate) fn numbers(&mut self, id: Id) {
        let Some(a) = self.actor(id) else { return };
        let s = a.shown;
        // The killing blow shows a little bigger.
        let killed = !a.alive && !a.wizard;
        let top = a.pos + Vec3::Y * if a.wizard { 2.6 } else { 1.4 + a.radius * 1.4 };
        let wizard = a.wizard;
        let pos = a.pos;
        drop(a);
        // The killing blow sits in the middle: drawing at a death would
        // change every roll after it.
        let side = if killed { Vec3::ZERO } else { Vec3::new(self.rng.range(-0.35, 0.35), 0.0, 0.0) };
        if s.dmg >= 1.0 {
            let mut text = format!("{}", s.dmg.round() as i64);
            let mut c = fx::rgb(0.95, 0.92, 0.85);
            let mut size = 30.0;
            if wizard {
                c = fx::rgb(1.0, 0.3, 0.25);
            } else if s.weak {
                text.push('!');
                c = fx::rgb(1.0, 0.72, 0.15);
                size = 42.0;
            } else if s.resist {
                c = fx::rgb(0.6, 0.62, 0.68);
                size = 24.0;
            }
            if killed {
                size *= 1.25;
            }
            self.ev(Ev::Text {
                at: top + side,
                text,
                c,
                size,
                time: 0.8,
            });
        } else if s.resist && !wizard {
            // Shrugged off: a dull grey glance off it, and the word where
            // the number would be (Joep).
            self.burst(pos + Vec3::Y, fx::rgb(0.6, 0.62, 0.68), 6, 2.5, 0.1, None);
            self.ev(Ev::Text {
                at: top + side,
                text: "RESIST".into(),
                c: fx::rgb(0.6, 0.62, 0.68),
                size: 24.0,
                time: 0.8,
            });
        }
        if s.heal >= 1.0 {
            let text = format!("+{}", s.heal.round() as i64);
            self.ev(Ev::Text {
                at: top - side + Vec3::Y * 0.25,
                text,
                c: fx::rgb(0.4, 1.0, 0.45),
                size: 28.0,
                time: 0.9,
            });
        }
        self.am(id).shown = Default::default();
    }

    /// Two wizards' streams that cross meet in the middle: the elements of
    /// both mix by the queue rules (water and fire make steam) and burst.
    fn confluence(&mut self, dt: f64) {
        let streams = self.streams();
        for v in self.confluence_t.values_mut() {
            *v -= dt;
        }
        for i in 0..streams.len() {
            for j in i + 1..streams.len() {
                let (ia, ca, fa, ta, sa) = &streams[i];
                let (ib, cb, fb, tb, sb) = &streams[j];
                if ca == cb {
                    continue;
                }
                let Some(hit) = segments(
                    Vec2::new(fa.x, fa.z),
                    Vec2::new(ta.x, ta.z),
                    Vec2::new(fb.x, fb.z),
                    Vec2::new(tb.x, tb.z),
                ) else {
                    continue;
                };
                let key = (ia.to_bits().get(), ib.to_bits().get());
                if self.confluence_t.get(&key).copied().unwrap_or(0.0) > 0.0 {
                    continue;
                }
                self.confluence_t.insert(key, 0.45);
                let mut q = crate::queue::Queue::new();
                q.size = 10;
                for &e in sa.iter().chain(sb.iter()) {
                    q.add(e);
                }
                let s = crate::grammar::compose(&q.slots, crate::Form::Nova, &Mods::default());
                if s.shape != crate::Shape::Nova {
                    continue;
                }
                let key = s.key.clone();
                let name = s.name.clone();
                let n = crate::spells::NovaN {
                    radius: 2.4,
                    rate: 0.9,
                };
                self.nova(*ca, &s, n, Vec3::new(hit.x, 0.0, hit.y), false, None, 1.0);
                self.confluences.entry(key).or_insert(name);
            }
        }
        self.confluence_t.retain(|_, v| *v > -1.0);
    }

    /// A spell was cast (Game.on_cast): counted, and new ones go in the
    /// grimoire.
    pub fn on_cast(&mut self, s: &crate::Spell) {
        if s.key.is_empty()
            || matches!(
                s.shape,
                crate::Shape::Staff | crate::Shape::Stomp | crate::Shape::Fizzle
            )
        {
            return;
        }
        self.count("casts");
        if !self.grimoire.contains_key(&s.key) {
            self.grimoire.insert(s.key.clone(), s.name.clone());
            self.ev(Ev::Grimoire {
                key: s.key.clone(),
                name: s.name.clone(),
            });
        }
    }

    pub fn summon_circle(&mut self, at: Vec3) {
        let c = fx::rgb(0.8, 0.08, 0.05);
        self.ev(Ev::Ring {
            at,
            c,
            r: 1.2,
            time: 0.8,
        });
        self.burst(at, c, 12, 2.0, 0.25, None);
        self.ev(Ev::LightPop {
            at,
            c,
            energy: 2.0,
            range: 4.0,
            time: 0.9,
        });
        self.ev(Ev::Summon { at });
    }

    /// Mana, queue and forms for everyone: the most learned player's stage.
    pub fn group_stage(&self) -> usize {
        if self.settings.forced_unlocks >= 0 {
            return self.settings.forced_unlocks.clamp(0, STAGES as i32 - 1) as usize;
        }
        if self.settings.unlock_all {
            return STAGES - 1;
        }
        let mut s = -1;
        for &id in &self.wizards {
            let w = self.ecs.get::<&Wizard>(id).unwrap();
            if w.bot.is_none() {
                s = s.max(w.unlocks.clamp(0, STAGES as i32 - 1));
            }
        }
        if s < 0 { STAGES - 1 } else { s as usize }
    }

    /// Everyone's queue and mana follow the stage when it changes.
    pub fn unlocks_changed(&mut self) {
        let stage = self.group_stage();
        for id in self.wizards.clone() {
            let mut w = self.ecs.get::<&mut Wizard>(id).unwrap();
            w.refresh(stage, &self.settings);
        }
    }

    /// A player's controller this tick.
    pub fn set_pad(&mut self, seat: usize, pad: &Pad) {
        if let Some(&id) = self.wizards.get(seat) {
            let mut w = self.ecs.get::<&mut Wizard>(id).unwrap();
            if w.bot.is_none() {
                w.input = pad.clone();
            }
        }
    }

    pub fn wiz(&self, id: Id) -> hecs::Ref<'_, Wizard> {
        self.ecs.get::<&Wizard>(id).expect("wizard")
    }

    pub fn wiz_mut(&mut self, id: Id) -> hecs::RefMut<'_, Wizard> {
        self.ecs.get::<&mut Wizard>(id).expect("wizard")
    }

    /// The streams running now: (entity, caster, from, to, slots).
    fn streams(&self) -> Vec<(Id, Id, Vec3, Vec3, Vec<El>)> {
        let mut out = Vec::new();
        for &id in &self.fx {
            if let Ok(s) = self.ecs.get::<&crate::spells::Stream>(id) {
                if s.running {
                    out.push((id, s.caster, s.from, s.to, s.slots.clone()));
                }
            }
        }
        out
    }
}

/// Where two segments cross (Geometry2D.segment_intersects_segment).
pub fn segments(a0: Vec2, a1: Vec2, b0: Vec2, b1: Vec2) -> Option<Vec2> {
    let r = a1 - a0;
    let s = b1 - b0;
    let den = r.perp_dot(s);
    if den.abs() < 1e-9 {
        return None;
    }
    let t = (b0 - a0).perp_dot(s) / den;
    let u = (b0 - a0).perp_dot(r) / den;
    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
        Some(a0 + r * t)
    } else {
        None
    }
}

/// Godot's `Vector3.rotated(UP, a)`.
pub fn yaw_rot(v: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    Vec3::new(v.x * c + v.z * s, v.y, -v.x * s + v.z * c)
}

/// Godot's `a.signed_angle_to(b, UP)` for flat vectors.
pub fn signed_angle(a: Vec3, b: Vec3) -> f32 {
    let cross = a.cross(b);
    let angle = cross.length().atan2(a.dot(b));
    if cross.y < 0.0 { -angle } else { angle }
}

pub fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// Godot's `lerp_angle`.
pub fn lerp_angle(from: f32, to: f32, w: f32) -> f32 {
    let diff = (to - from) % std::f32::consts::TAU;
    let d = (2.0 * diff) % std::f32::consts::TAU - diff;
    from + d * w
}

pub fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    if a == b {
        return if x < a { 0.0 } else { 1.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Godot's `Vector3.move_toward`.
pub fn move_toward(from: Vec3, to: Vec3, delta: f32) -> Vec3 {
    let d = to - from;
    let l = d.length();
    if l <= delta || l < 1e-6 {
        to
    } else {
        from + d / l * delta
    }
}

#[cfg(test)]
mod ward_tests {
    use super::*;

    /// Walks up to every shut wall of mist along the path, in many levels,
    /// and reports where the hold moves a wizard who is still on this side.
    #[test]
    fn walls_hold_only_past_them() {
        let mut bad = vec![];
        for seed in 1..40u64 {
            for b in 0..crate::biome::biomes().len() {
                let mut w = World::new(&[Seat::player(0, "Joep")], seed, Settings::default());
                w.run.biome_index = b;
                w.enter_level();
                let id = w.wizards[0];
                for wd in w.run.wards.clone() {
                    if !wd.holds || wd.back {
                        continue;
                    }
                    // Just past it on the path: held back to this side.
                    for k in 1..4 {
                        let q = w.level.point_at(wd.at + 0.3 * k as f32);
                        let (d0, within) = wd.past(q);
                        if !within || d0 < -0.4 {
                            continue;
                        }
                        let before = w.level.point_at(wd.at - 0.6);
                        let out = w.wall_block(id, Vec3::new(before.x, 0.0, before.y), Vec3::new(q.x, 0.0, q.y));
                        let (d1, _) = wd.past(Vec2::new(out.x, out.z));
                        if d1 > -0.4 {
                            bad.push(format!("seed {seed} biome {b} wall at {:.1}: not held at d {d0:.2}", wd.at));
                        }
                    }
                    let mut s = wd.at - 25.0;
                    while s < wd.at - 1.0 {
                        let c = w.level.point_at(s);
                        let n = (w.level.point_at(s + 0.5) - w.level.point_at(s - 0.5)).normalize_or(Vec2::Y);
                        let across = Vec2::new(-n.y, n.x);
                        for off in [-1.5f32, 0.0, 1.5] {
                            let q = c + across * off;
                            if w.level.corridor && w.level.bound(q) > -0.5 {
                                continue;
                            }
                            // A step on along the path is never held
                            // short of the wall (Joep, 25 Nov: invisible
                            // walls in sharp bends).
                            let p = Vec3::new(q.x, 0.0, q.y);
                            let to = p + Vec3::new(n.x, 0.0, n.y) * 0.1;
                            let out = w.wall_block(id, p, to);
                            if out.distance(to) > 0.01 {
                                bad.push(format!("seed {seed} biome {b} wall at {:.1}: path {:.1} off {off} moved {:.2} m", wd.at, s, out.distance(p)));
                            }
                        }
                        s += 0.5;
                    }
                }
            }
        }
        for l in bad.iter().take(30) {
            eprintln!("{l}");
        }
        assert!(bad.is_empty(), "{} spots on this side of a wall were moved", bad.len());
    }
    /// Monsters come in on this side of every wall still up, wherever a
    /// wave picks (Joep saw them spawn behind the mist).
    #[test]
    fn no_spawns_behind_walls() {
        let mut bad = vec![];
        for seed in 1..30u64 {
            for b in 0..crate::biome::biomes().len() {
                let mut w = World::new(&[Seat::player(0, "Joep")], seed, Settings::default());
                w.run.biome_index = b;
                w.enter_level();
                for wd in w.run.wards.clone() {
                    if wd.opening || wd.back {
                        continue;
                    }
                    for gx in -20..=20 {
                        for gz in -20..=20 {
                            let q = wd.c + Vec2::new(gx as f32, gz as f32) * 1.5;
                            let out = w.before_walls(Vec3::new(q.x, 0.0, q.y));
                            if w.past_wall(&wd, Vec2::new(out.x, out.z)) {
                                bad.push(format!("seed {seed} biome {b} wall at {:.1}: spawn at prog {:.1} d {:.1} stays behind", wd.at, w.level.progress_of(Vec2::new(out.x, out.z)), wd.past(Vec2::new(out.x, out.z)).0));
                            }
                        }
                    }
                }
            }
        }
        for l in bad.iter().take(30) {
            eprintln!("{l}");
        }
        assert!(bad.is_empty(), "{} spawns behind a wall", bad.len());
    }

    /// Walks at every shut wall from this side, straight and slanted, in
    /// small steps as a wizard moves: nobody gets round its end (Joep waded
    /// round one on the isles) and the hold never jumps a wizard.
    #[test]
    fn walls_have_no_way_round() {
        let mut bad = vec![];
        for seed in 1..30u64 {
            for b in 0..crate::biome::biomes().len() {
                let mut w = World::new(&[Seat::player(0, "Joep")], seed, Settings::default());
                w.run.biome_index = b;
                w.enter_level();
                let id = w.wizards[0];
                let wade = !w.level.isles.is_empty();
                for wd in w.run.wards.clone() {
                    if !wd.holds || wd.back {
                        continue;
                    }
                    let across = wd.across();
                    let mut t = wd.lo - 8.0;
                    while t < wd.hi + 8.0 {
                        let start = wd.c + across * t - wd.n * 2.5;
                        t += 1.0;
                        let prog = w.level.progress_of(start);
                        if !(wd.at - 8.0..wd.at - 1.0).contains(&prog) || (!wade && w.level.bound(start) > -0.5) {
                            continue;
                        }
                        for slant in [-0.8f32, -0.4, 0.0, 0.4, 0.8] {
                            let dir = (wd.n + across * slant).normalize();
                            let mut p = Vec3::new(start.x, 0.0, start.y);
                            for _ in 0..120 {
                                let to = p + Vec3::new(dir.x, 0.0, dir.y) * 0.1;
                                let out = w.wall_block(id, p, w.keep_inside(id, to));
                                if out.distance(to) > 0.6 {
                                    bad.push(format!("seed {seed} biome {b} wall at {:.1}: jumped {:.2} m", wd.at, out.distance(to)));
                                    break;
                                }
                                p = out;
                            }
                            let q = Vec2::new(p.x, p.z);
                            let (d, _) = wd.past(q);
                            let ahead = w.level.progress_of(q) - wd.at;
                            if d > 1.0 && (0.5..15.0).contains(&ahead) && (wade || w.level.bound(q) < 0.0) {
                                bad.push(format!("seed {seed} biome {b} wall at {:.1}: round it from t {t:.1} slant {slant} to d {d:.1} ahead {ahead:.1} end t {:.1} lo {:.1} hi {:.1} bound {:.1}", wd.at, (q - wd.c).dot(across), wd.lo, wd.hi, w.level.bound(q)));
                            }
                        }
                    }
                }
            }
        }
        for l in bad.iter().take(30) {
            eprintln!("{l}");
        }
        assert!(bad.is_empty(), "{} ways round a wall", bad.len());
    }
}
