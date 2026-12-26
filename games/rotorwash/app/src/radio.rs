//! One net for both seats. The simulation owns the facts, the mixer owns
//! the floor. A new priority can discard waiting lines, never a live voice.
use audio::synth::{mixer::Completion, CompiledPatch, Handle, Node, Patch, Play, SoundSender, Unit};
use glam::Vec3;
use rotorwash::{city::Mood, column, escort, exfil, mission::{Phase, TargetKind}, Event, World};
use std::{collections::HashMap, path::Path, sync::Arc};

struct Line {
    audio: Arc<[f32]>,
    words: String,
}

fn patch(name: &str, samples: Arc<[f32]>) -> Result<Arc<CompiledPatch>, String> {
    let node = Node { unit: Unit::Clip { name: name.into(), samples, looping: false }, inputs: vec![] };
    Ok(Arc::new(Patch { name: name.into(), nodes: vec![node], ..Default::default() }.compile()?))
}

pub struct Radio {
    lines: HashMap<String, Line>,
    net: Net,
    live: Option<(Completion, Handle)>,
    pause: f32,
    pub caption: Option<String>,
}

impl Radio {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let bank = audio::sfx::load_clip(&dir.join("radio.ogg"))?;
        let index = std::fs::read_to_string(dir.join("radio.tsv")).map_err(|e| e.to_string())?;
        let mut lines = HashMap::new();
        for row in index.lines().skip(1) {
            let bad = || format!("invalid radio cue: {row}");
            let mut fields = row.split('\t');
            let name = fields.next().ok_or_else(bad)?;
            let mut bound = || fields.next().and_then(|v| v.parse::<usize>().ok()).ok_or_else(bad);
            let audio = bank.0.get(bound()?..bound()?).filter(|a| !a.is_empty()).ok_or_else(bad)?;
            let words = fields.nth(1).ok_or_else(bad)?.to_owned();
            if lines.insert(name.to_owned(), Line { audio: audio.into(), words }).is_some() { return Err(bad()); }
        }
        Ok(Self { lines, net: Net::default(), live: None, pause: 0.0, caption: None })
    }

    pub fn restart(&mut self) {
        // Once more: they know what it is about.
        self.net = Net { again: self.net.again || self.net.airborne, ..Net::default() };
        self.live = None;
        self.caption = None;
        self.pause = 0.0;
    }

    pub fn next_sortie(&mut self) {
        // A seamless transition in the air. Let the last report finish.
        self.net = Net { airborne: true, checked: true, again: self.net.again, ..Net::default() };
    }

    pub fn no_shot(&mut self, w: &World, angle: f32) {
        if w.computers[1] && !w.hold_fire() && w.clock() >= self.net.turn_after {
            self.net.turn_after = w.clock() + 24.0;
            let turn = if angle < -1.7 { "g_turnleft" } else if angle > 1.7 { "g_turnright" } else { "g_blocked" };
            self.net.offer(w.clock(), Priority::Crew, 2.0, &[turn]);
        }
    }

    pub fn tick(&mut self, w: &World, tx: &SoundSender) {
        let now = w.clock();
        self.net.listen(w);
        // Nobody finishes a sentence while they fall out of the sky.
        if w.crashed {
            if let Some((_, voice)) = self.live.take() { tx.stop(&voice); }
            self.caption = None;
            return;
        }
        if let Some((done, _)) = &self.live {
            if !done.finished() { return; }
            self.live = None;
            self.caption = None;
            let urgent = self.net.pending.first().is_some_and(|q| q.priority >= Priority::Urgent);
            self.net.ready = now + if urgent { self.pause.min(0.18) } else { self.pause };
        }
        if !w.systems.dc() { return; }
        let Some(cue) = self.net.next(w) else { return };
        let (key, bearing, gap) = match cue {
            Cue::Line(id, gap) => (id.to_string(), None, gap),
            Cue::Spot { seat, what, hour, range } => {
                let who = if seat == 0 { 'p' } else { 'g' };
                (format!("{who}_{what}"), Some((format!("{who}_{hour}"), range)), 0.85)
            }
        };
        let Some(line) = self.lines.get(&key) else { return };
        let name = match key.as_bytes()[0] {
            b'p' => "PILOT", b'g' => "GUNNER", b'd' => "DRIVER", b't' => "SHIELD", _ => "COMMAND",
        };
        let mut text = format!("{name}: {}", line.words);
        let samples = if let Some((id, range)) = bearing {
            let Some(direction) = self.lines.get(&id) else { return };
            text.push_str(&format!(" {} {range} m.", direction.words));
            // One voice, including the clock bearing. No opportunity for
            // another transmission to slip between noun and bearing.
            Arc::from([&line.audio[..], &direction.audio[..]].concat())
        } else { line.audio.clone() };
        let Ok(sound) = patch(&key, samples) else { return };
        let (voice, receipt) = tx.play_tracked(&sound, &[], Play::default().db(2.5));
        self.live = Some((receipt, voice));
        self.pause = gap;
        self.caption = Some(text.to_uppercase());
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Priority { Crew, Report, Urgent, Critical }

struct Exchange {
    lines: Vec<&'static str>,
    priority: Priority,
    expires: f32,
}

#[derive(Debug, PartialEq)]
enum Cue {
    Line(&'static str, f32),
    Spot { seat: usize, what: &'static str, hour: i32, range: u32 },
}

#[derive(Clone, Copy)]
struct Contact { target: usize, seat: usize, spotted: f32 }

/// What the gunner tagged, and what has been said about it.
#[derive(Clone, Copy)]
struct Tag { target: Option<usize>, pos: Vec3, since: f32, launched: Option<f32>, told: bool }

#[derive(Default)]
struct Net {
    /// The briefing has been given already.
    again: bool,
    tag: Option<Tag>,
    tags: u32,
    pending: Vec<Exchange>,
    ready: f32,
    checked: bool,
    lift: bool,
    airborne: bool,
    inbound: bool,
    arrived: bool,
    line: bool,
    tension: bool,
    ended: bool,
    contact: Option<Contact>,
    spot_after: f32,
    recent: Vec<(Vec3, f32)>,
    turn_after: f32,
    warning_after: f32,
    missile_after: f32,
    launch_after: f32,
    driver_after: f32,
}

impl Net {
    fn offer(&mut self, now: f32, priority: Priority, lifetime: f32, lines: &[&'static str]) {
        if self.pending.iter().any(|q| q.lines.first() == lines.first()) { return; }
        if priority >= Priority::Urgent {
            self.pending.retain(|q| q.priority >= priority);
            self.contact = None;
            self.ready = self.ready.min(now + 0.08);
        }
        let at = self.pending.partition_point(|q| q.priority >= priority);
        self.pending.insert(at, Exchange { lines: lines.to_vec(), priority, expires: now + lifetime });
    }

    fn listen(&mut self, w: &World) {
        use Priority::*;
        use exfil::Say;
        let now = w.clock();
        self.pending.retain(|q| q.expires > now);
        if self.contact.is_some_and(|c| now - c.spotted > 2.8) { self.contact = None; }
        if self.ended || w.crashed { return; }
        let crew = w.computers.contains(&true);
        let march = w.plan.city.as_ref().and_then(|c| c.standoff.as_ref());
        if matches!(w.progress.phase, Phase::Failed | Phase::Complete) {
            self.ended = true;
            self.pending.clear();
            self.contact = None;
            let end = if w.progress.phase == Phase::Failed { "c_abort" }
                else if w.plan.exfil.is_some() { "t_car" }
                else if w.plan.escort.is_some() { "d_safe" }
                else if w.plan.column.is_some() { "c_end" } else { "c_done" };
            self.offer(now, Critical, 6.0, &[end]);
            return;
        }
        // The pad starts a few centimetres below the wheels. An AI pilot
        // can switch the battery on before the first ground contact.
        if !self.checked && (crew || march.is_some()) && w.systems.dc() && w.on_ground && w.progress.phase == Phase::StartUp {
            self.checked = true;
            if w.systems.nr < 0.9 {
                if march.is_some() && !self.again { self.offer(now, Report, 30.0, &["c_ready", "p_ready", "p_check", "g_check", "p_copy"]); }
                else { self.offer(now, Crew, 10.0, &["p_check", "g_check", "p_copy"]); }
            }
        }
        if !self.lift && w.on_ground && w.systems.nr > 0.94 {
            self.lift = true;
            if crew { self.offer(now, Crew, 3.0, &["g_lift"]); }
        }
        if !w.on_ground && !self.airborne && w.body.pos.y > w.plan.base.y + 3.0 {
            self.airborne = true;
            self.pending.retain(|q| q.priority > Crew);
            if w.progress.phase == Phase::Transit {
                if march.is_some() && !self.again {
                    // The way there is for who is who, and what they are up against.
                    self.offer(now, Report, 75.0, &["p_air", "c_unrest", "c_varga", "g_army", "c_army", "c_shield", "c_rules", "p_brief"]);
                }
                else if march.is_some() { self.offer(now, Report, 14.0, &["p_air", "c_brief", "p_brief"]); }
                else if crew { self.offer(now, Crew, 4.0, &["p_air"]); }
            }
        }
        if let Some(s) = march {
            if !self.inbound && !w.on_ground && s.came.is_none() && (700.0..1500.0).contains(&w.body.pos.distance(s.square)) {
                self.inbound = true;
                if crew { self.offer(now, Crew, 9.0, &["g_inbound", "p_street"]); }
            }
            if let Some(came) = s.came {
                if !self.arrived {
                    self.arrived = true;
                    self.pending.clear();
                    self.offer(now, Report, 11.0, &["p_here", "t_here"]);
                }
                if !self.line && now - came >= 24.0 && s.mood == Mood::Calm {
                    self.line = true;
                    self.offer(now, Report, 11.0, &["t_line", "p_line", "c_wait"]);
                }
                if !self.tension && now >= s.opens - 19.0 && s.mood == Mood::Warned {
                    self.tension = true;
                    if crew { self.offer(now, Crew, 8.0, &["g_tense", "p_tense"]); }
                }
            }
        }
        for e in &w.events {
            match *e {
                Event::Tension(mood) => {
                    self.pending.clear();
                    self.contact = None;
                    self.ready = now;
                    match mood {
                        Mood::Warned => self.offer(now, Critical, 13.0, &["t_warn", "c_warn", "p_wait"]),
                        Mood::Aiming => self.offer(now, Critical, 2.0, &["t_aim"]),
                        Mood::Shooting => {
                            self.offer(now, Critical, 10.0, &["t_shots", "c_free", "g_copy"]);
                            self.spot_after = now + 9.0;
                        }
                        Mood::Calm => {}
                    }
                }
                Event::Team(say) => match say {
                    Say::Ready => self.offer(now, Report, 10.0, &["t_stage", "g_stage"]),
                    Say::Cover => self.offer(now, Report, 16.0, &["t_cover", "p_cover"]),
                    Say::Moving => self.offer(now, Urgent, 11.0, &["t_move", "g_move"]),
                    Say::Halfway => self.offer(now, Report, 9.0, &["t_half", "p_half"]),
                    Say::Hurt => self.offer(now, Urgent, 4.0, &["t_hurt"]),
                    Say::Dying => self.offer(now, Urgent, 5.0, &["t_dying"]),
                    Say::Ours | Say::Close if now >= self.warning_after => {
                        self.warning_after = now + 9.0;
                        self.offer(now, Urgent, 4.0, &[if say == Say::Ours { "t_ours" } else { "t_close" }]);
                    }
                    _ => {}
                },
                Event::Civilian { .. } | Event::HoldFire if now >= self.warning_after => {
                    self.warning_after = now + 9.0;
                    self.offer(now, Urgent, 4.0, &[if w.hold_fire() { "c_wait" } else { "c_civ" }]);
                }
                Event::Call { call } => self.escort(w, call),
                Event::Column { call } => self.column(now, call),
                Event::Spotted { seat, target } if w.computers[seat] => self.spot(w, seat, target),
                Event::Incoming { .. } if crew && now >= self.missile_after => {
                    self.missile_after = now + 9.0;
                    self.offer(now, Urgent, 1.5, &[if w.computers[1] { "g_missile" } else { "p_missile" }]);
                }
                // The gunner says what was tagged, the pilot answers.
                Event::Pointed { target, seat: 1 } if crew => {
                    self.spot_after = self.spot_after.max(now + 4.0);
                    self.tagged(now, Some(target), w.plan.targets[target].pos, match w.plan.targets[target].kind {
                        TargetKind::Armour => "g_tagarmor", TargetKind::Man => "g_tagman", _ => "g_tagcar",
                    });
                }
                Event::SpotTagged { pos } if crew => self.tagged(now, None, pos, "g_tagspot"),
                Event::Launch { .. } if w.computers[0] && self.tag.is_some_and(|t| t.launched.is_none()) => {
                    self.launch_after = now + 15.0;
                    if let Some(t) = &mut self.tag { t.launched = Some(now); }
                    self.pending.retain(|q| q.lines.first() != Some(&"p_turning"));
                    self.offer(now, Report, 1.6, &[if self.tags % 2 == 1 { "p_tag" } else { "p_tag2" }]);
                }
                Event::Launch { .. } if crew && now >= self.launch_after => {
                    self.launch_after = now + 15.0;
                    self.offer(now, Crew, 0.7, &["p_launch"]);
                }
                _ => {}
            }
        }
        self.follow(w);
    }

    fn tagged(&mut self, now: f32, target: Option<usize>, pos: Vec3, line: &'static str) {
        self.tags += 1;
        self.tag = Some(Tag { target, pos, since: now, launched: None, told: false });
        self.pending.retain(|q| !q.lines.iter().any(|l| l.starts_with("g_tag") || *l == "p_turning"));
        self.offer(now, Priority::Report, 1.2, &[line]);
    }

    /// What becomes of the tag: why no missile comes, or whether it hit.
    fn follow(&mut self, w: &World) {
        let now = w.clock();
        let Some(t) = self.tag else { return };
        let down = t.target.is_some_and(|k| !w.plan.targets[k].alive());
        if let Some(at) = t.launched {
            if !w.missiles.is_empty() || now - at < 0.5 { return; }
            self.tag = None;
            if w.computers.contains(&true) {
                if down { self.offer(now, Priority::Report, 2.5, &["g_taghit"]); }
                else if t.target.is_some() { self.offer(now, Priority::Report, 2.5, &["g_tagmiss"]); }
            }
        } else if down || now - t.since > 25.0 { self.tag = None; }
        // The pilot is the computer and has had the time to answer.
        else if !t.told && w.computers[0] && now - t.since > 1.4 {
            if let Some(t) = &mut self.tag { t.told = true; }
            let people = w.plan.people().is_some_and(|c| c.crowd.crowded(&c.site, t.pos, 14.0, 1, now));
            let line = if w.missiles_left == 0 { "p_empty" } else if people { "p_nocivil" } else if w.hold_fire() { return } else { "p_turning" };
            self.offer(now, Priority::Report, 2.5, &[line]);
        }
    }

    fn escort(&mut self, w: &World, call: escort::Call) {
        use escort::Call::*;
        use Priority::*;
        let now = w.clock();
        let aboard = w.plan.escort.as_ref().is_some_and(|e| e.ready >= escort::ABOARD);
        match call {
            // When continuing from the square the VIP is already in the car.
            Hello | Boarding if aboard => {}
            Hello => self.offer(now, Report, 5.0, &["d_hello"]),
            Boarding => self.offer(now, Report, 5.0, &["d_board"]),
            Ready => self.offer(now, Report, 2.0, &["d_ready"]),
            Rolling => self.offer(now, Report, 9.0, &["d_roll", "p_roll"]),
            Hurt => self.offer(now, Urgent, 4.0, &["d_hurt"]),
            Dying => self.offer(now, Urgent, 4.0, &["d_dying"]),
            Rockets => self.offer(now, Urgent, 3.0, &["d_rocket"]),
            Block => self.offer(now, Urgent, 4.0, &["d_block"]),
            Area | Exact => self.offer(now, Crew, 3.0, &[if call == Area { "c_area" } else { "c_exact" }]),
            Village | Resort => self.offer(now, Report, 5.0, &[if call == Village { "d_village" } else { "d_resort" }]),
            _ if now < self.driver_after => {}
            _ => {
                let id = match call {
                    Behind => "d_back", Left => "d_left", Right => "d_right",
                    MenLeft => "d_menleft", MenRight => "d_menright", _ => unreachable!(),
                };
                self.driver_after = now + 6.0;
                self.spot_after = now + 5.0;
                self.contact = None;
                self.offer(now, Report, 3.0, &[id]);
            }
        }
    }

    fn column(&mut self, now: f32, call: column::Call) {
        use column::Call::*;
        use Priority::*;
        match call {
            Hello => self.offer(now, Report, 10.0, &["c_column", "g_column"]),
            Close => self.offer(now, Urgent, 6.0, &["t_near"]),
            Halfway => self.offer(now, Report, 5.0, &["c_half"]),
            Second => self.offer(now, Report, 5.0, &["c_second"]),
            Halted | Round | Shut => {
                self.pending.retain(|q| !matches!(q.lines.first(), Some(&"c_halt" | &"c_round" | &"c_shut")));
                self.offer(now, Report, 4.0, &[match call { Halted => "c_halt", Round => "c_round", _ => "c_shut" }]);
            }
        }
    }

    // Only one candidate, even if a sweep finds eight. Let the most
    // threatening contact win, then calculate its bearing at transmission.
    fn spot(&mut self, w: &World, seat: usize, k: usize) {
        let now = w.clock();
        let t = &w.plan.targets[k];
        if now < self.spot_after || !t.alive() || !w.intel[k].clear { return; }
        self.recent.retain(|(_, at)| now - at < 32.0);
        if self.recent.iter().any(|(pos, _)| pos.distance(t.pos) < 70.0) { return; }
        let score = |k: usize| {
            let t = &w.plan.targets[k];
            t.pos.distance(w.body.pos) * match t.kind {
                TargetKind::Aa | TargetKind::Rocket => 0.24,
                TargetKind::Armour | TargetKind::Pickup => 0.55,
                _ => 1.0,
            }
        };
        if let Some(old) = self.contact {
            if w.plan.targets[old.target].alive() && w.intel[old.target].clear && score(old.target) <= score(k) { return; }
        }
        self.contact = Some(Contact { seat, target: k, spotted: now });
    }

    fn report(&mut self, w: &World) -> Option<Cue> {
        let now = w.clock();
        let Contact { seat, target: k, spotted } = self.contact?;
        if now < spotted + 0.28 { return None; }
        self.contact = None;
        let t = &w.plan.targets[k];
        if !w.computers[seat] || !t.alive() || !w.intel[k].clear || now - spotted > 2.8 { return None; }
        let what = match t.kind {
            TargetKind::Aa => "aa", TargetKind::Rocket => "rocket", TargetKind::Truck => "truck",
            TargetKind::Armour => "armor", TargetKind::Pickup => "pickup", TargetKind::Car | TargetKind::Guard => return None,
            TargetKind::Man => {
                if w.plan.houses.roof(t.pos.x, t.pos.z).is_some_and(|y| (t.pos.y - y).abs() < 0.6) { "roof" }
                else if w.plan.targets.iter().enumerate().any(|(j, other)| j != k && other.kind == t.kind
                    && other.alive() && w.in_plain_sight(j) && other.pos.distance(t.pos) < 35.0) { "group" }
                else { "man" }
            }
        };
        let to = t.pos - w.body.pos;
        let angle = rotorwash::angles(w.body.rot.inverse() * to).x;
        let hour = ((angle / std::f32::consts::TAU * 12.0).round() as i32 - 1).rem_euclid(12) + 1;
        let range = ((to.length() / 50.0).round() as u32).max(1) * 50;
        self.spot_after = now + 11.0;
        self.recent.push((t.pos, now));
        Some(Cue::Spot { seat, what, hour, range })
    }

    fn next(&mut self, w: &World) -> Option<Cue> {
        let now = w.clock();
        if now < self.ready { return None; }
        // Keep the net clear just before the square turns. Even the longest
        // routine call must finish before the warning or the rifles come down.
        if !self.ended && let Some(s) = w.plan.city.as_ref().and_then(|c| c.standoff.as_ref())
            && let Some(came) = s.came {
            match s.mood {
                Mood::Calm if now > (came + s.opens) * 0.5 - 4.6 => return None,
                Mood::Warned if now > s.opens - 8.6 => return None,
                Mood::Aiming if self.pending.first().is_none_or(|q| q.priority != Priority::Critical) => return None,
                _ => {}
            }
        }
        while !self.pending.is_empty() {
            let q = &mut self.pending[0];
            let line = q.lines.remove(0);
            let gap = if line == "t_shots" { 0.065 }
                else if q.lines.is_empty() { 1.1 } else { 0.35 };
            if q.lines.is_empty() { self.pending.remove(0); }
            if line.starts_with(['p', 'g']) && !w.computers.contains(&true) { continue; }
            if matches!(line, "t_cover" | "p_cover") && !w.plan.exfil.as_ref().is_some_and(|e| e.step == exfil::Step::Cover) { continue; }
            return Some(Cue::Line(line, gap));
        }
        self.report(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rotorwash::{city, mission::Definition, flight::Flat, SeatInput, TICK_HZ};
    use audio::synth::{mixer, Layout};

    fn city_world() -> World {
        let w = World::on_flat(0.0);
        let mut march = Definition::read(rotorwash::MISSION_SOURCE).unwrap().protest.unwrap();
        march.people = 4000;
        let site = city::Site { at: Vec3::X * 1500.0, heading: 0.0 };
        let mut plan = w.plan;
        plan.houses = city::houses(&site).into();
        let mut w = World::new(w.cockpit, plan.with_city(&march, site, true, &[], |_, _| 0.0)).hot();
        w.on_ground = false;
        w.body.pos = w.plan.objective + Vec3::Y * 120.0;
        w.progress.phase = Phase::Engage;
        w.computers = [true, false];
        w
    }

    fn radio() -> Radio {
        Radio::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../sounds")).unwrap()
    }

    #[test]
    fn a_cold_start_checks_both_headsets_when_the_wheels_settle() {
        let mut w = World::on_flat(0.0);
        let mut net = Net::default();
        w.computers = [true, false];
        w.on_ground = false;
        w.systems.battery = true;
        net.listen(&w);
        assert!(net.next(&w).is_none());
        w.on_ground = true;
        for expected in ["p_check", "g_check", "p_copy"] {
            net.listen(&w);
            assert!(matches!(net.next(&w), Some(Cue::Line(id, _)) if id == expected));
            w.tick += 300;
        }
        net.listen(&w);
        assert!(net.next(&w).is_none());
    }

    /// Command briefs before the crew talks among itself, and on the way there;
    /// after TRY AGAIN in one sentence.
    #[test]
    fn command_briefs_first_and_only_once() {
        let mut w = city_world();
        let mut radio = radio();
        let say = |net: &mut Net, w: &mut World| {
            let mut said = Vec::new();
            for _ in 0..12 {
                net.listen(w);
                net.ready = 0.0;
                if let Some(Cue::Line(id, _)) = net.next(w) { said.push(id); }
                w.tick += 60;
            }
            said
        };
        let pad = |w: &mut World| {
            w.progress.phase = Phase::StartUp;
            w.on_ground = true;
            w.systems.nr = 0.0;
            w.body.pos = w.plan.base;
        };
        let up = |w: &mut World| {
            w.progress.phase = Phase::Transit;
            w.on_ground = false;
            w.body.pos = w.plan.base + Vec3::Y * 20.0;
        };
        pad(&mut w);
        assert_eq!(say(&mut radio.net, &mut w), ["c_ready", "p_ready", "p_check", "g_check", "p_copy"]);
        up(&mut w);
        assert_eq!(say(&mut radio.net, &mut w)[..7], ["p_air", "c_unrest", "c_varga", "g_army", "c_army", "c_shield", "c_rules"]);
        radio.restart();
        pad(&mut w);
        assert_eq!(say(&mut radio.net, &mut w), ["p_check", "g_check", "p_copy"]);
        up(&mut w);
        assert_eq!(say(&mut radio.net, &mut w)[..2], ["p_air", "c_brief"]);
        for id in radio.lines.keys() { assert!(!id.is_empty()); }
    }

    /// A tag is called out, answered, and it is told how that went.
    #[test]
    fn a_tag_is_answered() {
        let mut w = city_world();
        let mut net = Net::default();
        let k = w.plan.city.as_ref().unwrap().foes.start;
        let mut step = |w: &mut World, events: Vec<Event>, seconds: f32| {
            w.events = events;
            net.listen(w);
            w.events.clear();
            net.ready = 0.0;
            let line = net.next(w);
            w.tick += (seconds * TICK_HZ) as u64;
            line
        };
        assert!(matches!(step(&mut w, vec![Event::Pointed { target: k, seat: 1 }], 1.0), Some(Cue::Line("g_tagman" | "g_tagcar" | "g_tagarmor", _))));
        assert!(matches!(step(&mut w, vec![Event::Launch { pos: Vec3::ZERO }], 1.0), Some(Cue::Line("p_tag", _))));
        w.plan.targets[k].health = 0.0;
        assert!(matches!(step(&mut w, vec![], 1.0), Some(Cue::Line("g_taghit", _))));
        w.missiles_left = 0;
        assert!(matches!(step(&mut w, vec![Event::SpotTagged { pos: Vec3::ZERO }], 1.6), Some(Cue::Line("g_tagspot", _))));
        assert!(matches!(step(&mut w, vec![], 1.0), Some(Cue::Line("p_empty", _))));
    }

    #[test]
    fn both_seats_have_every_direction_and_contact_type() {
        let r = radio();
        for seat in ["p", "g"] {
            for hour in 1..=12 { assert!(r.lines.contains_key(&format!("{seat}_{hour}"))); }
            for kind in ["roof", "man", "group", "aa", "truck", "pickup", "armor", "rocket"] {
                assert!(r.lines.contains_key(&format!("{seat}_{kind}")));
            }
        }
        for (id, line) in r.lines {
            assert!(!line.words.is_empty() && line.audio.iter().any(|a| a.abs() > 0.1), "{id}");
        }
    }

    #[test]
    fn changing_sortie_keeps_the_current_voice_but_cancels_the_old_reply() {
        let mut r = radio();
        let (tx, mut mix) = mixer(Layout::stereo(), 8, 48_000.0);
        let mut w = city_world();
        w.events = vec![Event::Call { call: escort::Call::Rolling }];
        r.tick(&w, &tx);
        let first = r.caption.clone().unwrap();
        assert!(first.starts_with("DRIVER:"));
        r.next_sortie();
        w.events = vec![Event::Column { call: column::Call::Hello }];
        r.tick(&w, &tx);
        assert_eq!(r.caption.as_ref(), Some(&first));
        w.events.clear();
        mix.render_seconds(5.0);
        r.tick(&w, &tx);
        w.tick += 120;
        r.tick(&w, &tx);
        assert!(r.caption.unwrap().starts_with("COMMAND: DUO, COLUMN"));
    }

    #[test]
    fn one_report_for_eight_spots_and_no_replay_of_the_squad() {
        let mut w = city_world();
        let mut net = Net::default();
        let first = w.plan.city.as_ref().unwrap().foes.start;
        for k in first..first+8 {
            w.tell(k);
            w.intel[k].clear = true;
            w.events.push(Event::Spotted { seat: 0, target: k });
        }
        net.listen(&w);
        w.events.clear();
        assert_eq!(net.next(&w), None);
        w.tick = 50;
        assert!(matches!(net.next(&w), Some(Cue::Spot { seat: 0, what: "group", hour: 6, .. })));
        assert_eq!(net.next(&w), None);
        w.tick = 15 * 120;
        net.spot(&w, 0, first);
        assert!(net.contact.is_none());
        let roof = w.plan.targets.iter().position(|t| t.alive() && t.pos.y > 10.0 && t.kind == TargetKind::Man).unwrap();
        w.intel[roof].clear = true;
        w.computers = [false, true];
        let mut other = Net::default();
        other.spot(&w, 1, roof);
        w.tick += 60;
        w.body.pos = w.plan.targets[roof].pos - Vec3::X * 298.0;
        assert_eq!(other.next(&w), Some(Cue::Spot { seat: 1, what: "roof", hour: 3, range: 300 }));
    }

    #[test]
    fn stale_hidden_dead_and_swapped_contacts_are_silent() {
        let mut w = city_world();
        let k = w.plan.city.as_ref().unwrap().foes.start;
        for reason in 0..4 {
            w.computers = [true, false];
            w.intel[k].clear = true;
            w.plan.targets[k].health = 1.0;
            let mut net = Net::default();
            net.spot(&w, 0, k);
            assert!(net.contact.is_some());
            w.tick += 60;
            match reason {
                0 => w.tick += 360,
                1 => w.intel[k].clear = false,
                2 => w.plan.targets[k].health = 0.0,
                _ => w.computers = [false, true],
            }
            assert_eq!(net.next(&w), None);
        }
    }

    #[test]
    fn the_crew_leave_two_players_to_talk() {
        let mut w = city_world();
        w.computers = [false; 2];
        w.events = vec![Event::Team(exfil::Say::Ready), Event::Spotted { seat: 0, target: 0 }];
        let mut n = Net::default();
        n.listen(&w);
        assert!(matches!(n.next(&w), Some(Cue::Line("t_stage", _))));
        w.tick += 120;
        assert_eq!(n.next(&w), None);
    }

    #[test]
    fn the_net_waits_for_playback_and_drops_obsolete_calls() {
        let mut w = city_world();
        let mut radio = radio();
        let (tx, mut mix) = mixer(Layout::stereo(), 8, 44_100.0);
        w.events = vec![Event::Team(exfil::Say::Ready)];
        radio.tick(&w, &tx);
        let first = radio.caption.clone().unwrap();
        assert!(first.starts_with("SHIELD:"));
        w.tick += 3 * 120;
        w.events = vec![Event::Tension(Mood::Shooting), Event::Team(exfil::Say::Cover)];
        radio.tick(&w, &tx);
        assert_eq!(radio.caption.as_ref(), Some(&first));
        w.events.clear();
        mix.render_seconds(6.0);
        radio.tick(&w, &tx);
        w.tick += 60;
        radio.tick(&w, &tx);
        assert!(radio.caption.as_ref().unwrap().contains("CONTACT FRONT"));
        radio.restart();
        assert!(radio.caption.is_none() && radio.net.pending.is_empty());
    }

    #[test]
    fn shots_then_clearance_in_the_actual_march() {
        let mut w = city_world();
        let mut radio = radio();
        let (tx, mut mix) = mixer(Layout::stereo(), 8, audio::SAMPLE_RATE);
        let mut heard = Vec::new();
        let mut fired = false;
        let mut opened = None;
        let mut cleared = None;
        for _ in 0..(110.0 * TICK_HZ) as usize {
            w.body.pos = w.plan.objective + Vec3::Y * 120.0;
            w.body.vel = Vec3::ZERO;
            w.damage = 0.0;
            let trigger = opened.is_some();
            w.tick([SeatInput { computer: true, ..Default::default() }, SeatInput {
                fire: trigger, look: Vec3::NEG_Z, ..Default::default()
            }], &Flat(0.0));
            if w.events.iter().any(|e| matches!(e, Event::Tension(Mood::Shooting))) { opened = Some(w.clock()); }
            if w.events.iter().any(|e| matches!(e, Event::Shot { .. })) {
                assert!(!w.awaiting_clearance() && cleared.is_some());
                fired = true;
            }
            let was = radio.caption.is_some();
            radio.tick(&w, &tx);
            if !was && let Some(s) = &radio.caption {
                if s.contains("FREE TO ENGAGE") { cleared = Some(w.clock()); }
                heard.push(s.clone());
            }
            mix.render(&mut [0.0; 800], 2);
            if fired { break; }
        }
        assert!(fired, "{heard:?}");
        let delta = cleared.unwrap() - opened.unwrap();
        assert!((1.8..2.9).contains(&delta), "{delta}, {heard:?}");
        assert!(heard.windows(3).any(|s| s[0].contains("WEAPONS COMING DOWN") &&
            s[1].contains("CONTACT FRONT") && s[2].contains("FREE TO ENGAGE")), "{heard:?}");
    }
}
