//! The cockpits' glass, drawn as HUD lists into screen texture layers: the
//! four multifunction displays (engine, map, flight and checklist pages),
//! the up-front display with the standby gauges, and the gunner's sight
//! page. One layer is redrawn per frame, so each updates at a sixth of the
//! frame rate (enough for gauges, and cheap).
//!
//! Pages are laid out on 512 units. A display covers about 14 degrees of
//! the view, 270 pixels in a Quest 2: nothing to read is under 24 units.
use glam::{Vec2, Vec3};
use render::hud::{FontFace, HudDrawList, HudImage, ImageFilter, TextAlign, TextRun};
use render::picture::Picture;
use crate::art;
use crate::wake::{Waiting, Wake};
use rotorwash::glass::{Touch, TABS};
use rotorwash::hydra::Weapon;
use rotorwash::mission::{Phase, TargetKind};
use rotorwash::cockpit::{Kind, Seat};
use rotorwash::systems::{EngineState, Lever};
use rotorwash::{Page, Sight, World};
use std::sync::Arc;

const MAP: HudImage = HudImage(0x524f_544f_0001);
const S: f32 = 512.0;
const SMALLER: f32 = TABS / S;
const GREEN: [f32; 4] = [0.30, 1.0, 0.42, 1.0];
const DIM: [f32; 4] = [0.16, 0.62, 0.26, 1.0];
const FAINT: [f32; 4] = [0.05, 0.20, 0.09, 1.0];
const SKY: [f32; 4] = [0.06, 0.25, 0.50, 1.0];
const EARTH: [f32; 4] = [0.27, 0.15, 0.05, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const AMBER: [f32; 4] = [1.0, 0.72, 0.2, 1.0];
const RED: [f32; 4] = [1.0, 0.25, 0.2, 1.0];
const WHITE: [f32; 4] = [0.9, 0.95, 0.9, 1.0];
/// Under a hand that points at it.
const LIT: [f32; 4] = [0.07, 0.24, 0.11, 1.0];
const TIP: [f32; 4] = [0.012, 0.020, 0.016, 1.0];
const CYAN: [f32; 4] = [0.4, 0.85, 1.0, 1.0];
const MAGENTA: [f32; 4] = [1.0, 0.4, 0.9, 1.0];

/// A shaded relief of the area round the base, for the map page.
pub struct Relief { pub picture: Arc<Picture>, pub centre: Vec2, pub half: f32 }

impl Relief {
    /// `n` by `n` pixels over `2 * half` metres round `centre`; `sample`
    /// gives (height, water depth, rock 0..1, snow 0..1, forest 0..1).
    pub fn build(centre: Vec2, half: f32, n: u32, sample: impl Fn(f32, f32) -> (f32, f32, f32, f32, f32)) -> Self {
        let step = 2.0 * half / n as f32;
        let at = |i: u32, j: u32| centre + Vec2::new(-half + (i as f32 + 0.5) * step, -half + (j as f32 + 0.5) * step);
        let samples: Vec<(f32, f32, f32, f32, f32)> = (0..n * n).map(|k| { let p = at(k % n, k / n); sample(p.x, p.y) }).collect();
        let h = |i: u32, j: u32| samples[(j.min(n - 1) * n + i.min(n - 1)) as usize].0;
        let mut rgba = Vec::with_capacity((n * n * 4) as usize);
        let light = Vec3::new(-0.6, 0.7, -0.4).normalize();
        for j in 0..n {
            for i in 0..n {
                let (height, water, rock, snow, forest) = samples[(j * n + i) as usize];
                let dx = h(i + 1, j) - h(i.saturating_sub(1), j);
                let dz = h(i, j + 1) - h(i, j.saturating_sub(1));
                let normal = Vec3::new(-dx, 4.0 * step, -dz).normalize();
                let shade = (normal.dot(light) * 0.75 + 0.35).clamp(0.15, 1.2);
                let band = ((height / 100.0).fract() < 0.06) as u8 as f32 * 0.12;
                let mut c = Vec3::new(0.36, 0.45, 0.25).lerp(Vec3::new(0.2, 0.32, 0.18), forest).lerp(Vec3::new(0.48, 0.45, 0.42), rock).lerp(Vec3::new(0.9, 0.92, 0.95), snow);
                c = c * shade - Vec3::splat(band);
                if water > 0.05 { c = Vec3::new(0.12, 0.25, 0.45); }
                for v in c.to_array() { rgba.push((v.clamp(0.0, 1.0) * 255.0) as u8); }
                rgba.push(255);
            }
        }
        Relief { picture: Arc::new(Picture::new(n, n, rgba).expect("relief size")), centre, half }
    }
}

struct Pen<'a> { list: &'a mut HudDrawList, k: f32, o: Vec2, clip: [f32; 4], id: u64 }
impl<'a> Pen<'a> {
    /// `page`: which display this is. Its texts keep their own ids, so the
    /// screen they take turns on need not shape them again.
    fn new(list: &'a mut HudDrawList, page: u64) -> Self {
        let size = list.size[0] as f32;
        Self { k: size / S, o: Vec2::ZERO, clip: [0.0, 0.0, size, size], id: page << 16, list }
    }
    /// The whole page a little smaller, for a row of names to fit below it.
    fn smaller(&mut self) { (self.k, self.o) = (self.k * SMALLER, Vec2::new(S * self.k * (1.0 - SMALLER) * 0.5, 0.0)); }
    fn to(&self, p: Vec2) -> [f32; 2] { (p * self.k + self.o).to_array() }
    fn boxes(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] { let [x, y] = self.to(Vec2::new(x, y)); [x, y, w * self.k, h * self.k] }
    /// Draw only inside `[x, y, w, h]` until the next call.
    fn within(&mut self, r: [f32; 4]) { self.clip = self.boxes(r); }
    fn all(&mut self) { self.within([0.0, 0.0, S, S]); }
    fn line(&mut self, a: Vec2, b: Vec2, w: f32, c: [f32; 4]) { self.list.line(self.to(a), self.to(b), w * self.k, c, self.clip); }
    fn rect(&mut self, r: [f32; 4], c: [f32; 4]) { self.list.rect(self.boxes(r), c, self.clip); }
    fn frame(&mut self, r: [f32; 4], w: f32, c: [f32; 4]) {
        let [x, y, rw, h] = r;
        for q in [[x, y, rw, w], [x, y + h - w, rw, w], [x, y, w, h], [x + rw - w, y, w, h]] { self.rect(q, c); }
    }
    fn fill(&mut self, p: &[Vec2], c: [f32; 4]) { let p: Vec<[f32; 2]> = p.iter().map(|q| self.to(*q)).collect(); self.list.smooth_polygon(&p, c, self.clip); }
    fn ring(&mut self, at: Vec2, r: f32, w: f32, c: [f32; 4]) { self.list.ring(self.to(at), r * self.k, w * self.k, c, self.clip); }
    fn arc(&mut self, at: Vec2, r: f32, from: f32, to: f32, w: f32, c: [f32; 4]) { self.list.arc(self.to(at), r * self.k, from, to, w * self.k, c, self.clip); }
    /// Text with its capitals centred on `at`'s height. On whole pixels: the
    /// glyph atlas keeps a picture of a letter for every quarter of a pixel
    /// it is drawn at, and names that glide over the map would fill it.
    fn text(&mut self, s: impl Into<String>, at: [f32; 2], size: f32, c: [f32; 4], align: TextAlign) {
        self.id += 1;
        let c = c.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8);
        let x = match align { TextAlign::Left => at[0], TextAlign::Center => at[0] - 300.0, TextAlign::Right => at[0] - 600.0 };
        let b = self.clip;
        self.list.text.push(TextRun { id: self.id, text: s.into(), position: self.to(Vec2::new(x, at[1] - size * 0.62)).map(f32::round), bounds: [b[0], b[1], b[0] + b[2], b[1] + b[3]],
            font_size: size * self.k, color: c, font: FontFace::Body, align, width: 600.0 * self.k });
    }
    /// A framed value on black.
    fn boxed(&mut self, s: impl Into<String>, at: [f32; 2], w: f32, size: f32, c: [f32; 4]) {
        let h = size * 1.25;
        self.rect([at[0] - w * 0.5, at[1] - h * 0.5, w, h], BLACK);
        self.frame([at[0] - w * 0.5, at[1] - h * 0.5, w, h], 2.0, c);
        self.text(s, at, size, c, TextAlign::Center);
    }
    /// A vertical tape gauge with coloured bands and a pointer; `red` and up
    /// is out of limits.
    fn tape(&mut self, x: f32, y: f32, h: f32, value: f32, max: f32, red: f32) {
        let w = 26.0;
        self.rect([x, y, w, h], FAINT);
        let at = |v: f32| y + h * (1.0 - (v / max).clamp(0.0, 1.0));
        let c = if value >= red { RED } else { GREEN };
        self.rect([x, at(value), w, y + h - at(value)], c);
        for k in 0..=5 { let v = max * k as f32 / 5.0; self.line(Vec2::new(x - 7.0, at(v)), Vec2::new(x, at(v)), 2.0, DIM); }
        self.rect([x - 7.0, y, 4.0, at(red) - y], RED);
        self.line(Vec2::new(x - 7.0, at(red)), Vec2::new(x + w, at(red)), 3.0, RED);
    }
    /// The horizon: ground and sky turned by bank and moved by pitch, a
    /// ladder every ten degrees, inside a circle or box the caller clips to.
    fn attitude(&mut self, c: Vec2, r: f32, pitch: f32, bank: f32, per_degree: f32, label: f32) {
        let (s, co) = bank.sin_cos();
        let (along, down) = (Vec2::new(co, -s), Vec2::new(s, co));
        let mid = c + down * (pitch.to_degrees() * per_degree);
        let far = r * 4.0;
        self.fill(&[mid - along * far, mid + along * far, mid + along * far + down * far, mid - along * far + down * far], EARTH);
        self.line(mid - along * far, mid + along * far, 3.0, WHITE);
        for step in 1..=4 {
            for sign in [-1.0f32, 1.0] {
                let deg = step as f32 * 10.0 * sign;
                let m = mid - down * deg * per_degree;
                if (m - c).length() > r { continue; }
                let half = if step % 2 == 0 { r * 0.30 } else { r * 0.19 };
                self.line(m - along * half, m + along * half, 2.0, WHITE);
                if label > 0.0 && step % 2 == 1 { let p = m + along * (half + label); self.text(format!("{:.0}", deg.abs()), p.to_array(), label, WHITE, TextAlign::Center); }
            }
        }
    }
}

fn degrees(heading: f32) -> i32 { heading.to_degrees().rem_euclid(360.0).round() as i32 % 360 }

/// Draw display `side` of `seat`'s cockpit; `hot` is what somebody points at.
pub fn draw(list: &mut HudDrawList, world: &World, seat: Seat, side: usize, relief: Option<&Relief>, hot: Option<Touch>) {
    let mut pen = Pen::new(list, (seat.index() * 2 + side) as u64);
    let sys = &world.systems;
    let mfd = world.mfd[seat.index()][side];
    if !sys.mfd_on(seat.index(), side) {
        if sys.ac() && sys.mfd[seat.index()][side] {
            pen.text("SELF TEST", [256.0, 226.0], 40.0, GREEN, TextAlign::Center);
            pen.frame([136.0, 266.0, 240.0, 22.0], 2.0, DIM);
            pen.rect([140.0, 270.0, 232.0 * (sys.avionics / 3.0).clamp(0.0, 1.0), 14.0], GREEN);
            // Its tests tick off one by one.
            for (k, name) in ["MEMORY", "GRAPHICS", "NAVIGATION", "SENSORS"].into_iter().enumerate() {
                let y = 322.0 + k as f32 * 30.0;
                if sys.avionics > 0.35 + k as f32 * 0.6 { pen.text(name, [140.0, y], 24.0, DIM, TextAlign::Left); }
                if sys.avionics > 0.8 + k as f32 * 0.6 { pen.text("OK", [372.0, y], 24.0, GREEN, TextAlign::Right); }
            }
        }
        return;
    }
    if matches!(mfd.page, Page::Eng | Page::Flt | Page::Chk) { pen.smaller(); }
    match mfd.page {
        Page::Eng => engine_page(&mut pen, world),
        Page::Tsd => map_page(&mut pen, world, mfd.range, relief),
        Page::Flt => flight_page(&mut pen, world),
        Page::Chk => checklist_page(&mut pen, world),
        Page::Cam => camera_page(&mut pen, world),
        Page::Wpn => weapons_page(&mut pen, world, seat, hot),
    }
    pen.all();
    let name = match mfd.page { Page::Eng => "ENG", Page::Tsd => "MAP", Page::Flt => "FLT", Page::Chk => "CHK", Page::Cam => "CAM", Page::Wpn => "WPN" };
    pen.boxed(name, [44.0, 30.0], 76.0, 30.0, WHITE);
    (pen.k, pen.o) = (pen.list.size[0] as f32 / S, Vec2::ZERO);
    pen.all();
    // Cautions above the row of pages; the camera's picture leaves room at the top only.
    let camera = mfd.page == Page::Cam;
    let shown: Vec<_> = sys.cautions.iter().rev().take(if camera { 1 } else { 2 }).collect();
    for (k, c) in shown.iter().enumerate() {
        let y = if camera { 30.0 } else { TABS - 20.0 - k as f32 * 36.0 };
        let colour = if c.warning() { RED } else { AMBER };
        let x = if camera { 90.0 } else { 0.0 };
        pen.rect([x, y - 18.0, S - x, 36.0], [0.0, 0.0, 0.0, 0.86]);
        pen.text(c.text(), [(x + S) * 0.5, y], 26.0, colour, TextAlign::Center);
    }
    // What can be touched, and what a hand points at.
    pen.rect([0.0, TABS, S, S - TABS], [0.0, 0.0, 0.0, 0.9]);
    for a in world.areas(seat, side) {
        let [x, y, w, h] = a.at;
        let (r, over) = ([x + 3.0, y + 3.0, w - 6.0, h - 6.0], hot == Some(a.does));
        let middle = [x + w * 0.5, y + h * 0.5];
        match a.does {
            Touch::Show(page) => {
                let on = page == mfd.page;
                pen.rect(r, if on { [0.10, 0.42, 0.17, 1.0] } else if over { LIT } else { [0.03, 0.10, 0.05, 1.0] });
                let name = rotorwash::glass::PAGES.iter().find(|p| p.0 == page).map_or("", |p| p.1);
                pen.text(name, middle, 28.0, if on || over { WHITE } else { GREEN }, TextAlign::Center);
            }
            Touch::Range(by) => {
                pen.rect(r, if over { LIT } else { [0.0, 0.0, 0.0, 0.7] });
                pen.frame(r, 2.0, if over { WHITE } else { DIM });
                pen.text(if by < 1.0 { "+" } else { "-" }, middle, 52.0, WHITE, TextAlign::Center);
            }
            Touch::Waypoint | Touch::Arm(_) => {}
        }
        if over { pen.frame(r, 4.0, WHITE); }
    }
}

/// What the crew calls them.
pub fn called(kind: TargetKind) -> &'static str {
    match kind { TargetKind::Man => "RIFLEMEN", TargetKind::Rocket => "ROCKET TRUCK", TargetKind::Aa => "ANTI-AIRCRAFT GUN", TargetKind::Pickup => "GUN TRUCK", TargetKind::Armour => "ARMOURED CAR", _ => "TRUCK" }
}

/// What the aircraft carries: the two weapons the pilot chooses from, large
/// enough to touch, and below them the aircraft with its load and what the
/// chosen one would hit.
fn weapons_page(pen: &mut Pen, world: &World, seat: Seat, hot: Option<Touch>) {
    let flies = world.flying == Some(Seat::Pilot);
    let ready = flies && world.systems.ac() && !world.on_ground;
    pen.text(if ready { "READY TO FIRE" } else if world.on_ground { "SAFE ON THE GROUND" } else { "YOU DON'T FLY" }, [498.0, 30.0], 28.0, if ready { AMBER } else { DIM }, TextAlign::Right);
    for (x, w, name, left, all) in [(12.0, Weapon::Hellfire, "HELLFIRE", world.missiles_left, rotorwash::MISSILES), (262.0, Weapon::Hydra, "ROCKETS", world.hydras_left, rotorwash::hydra::HYDRAS)] {
        let (chosen, over) = (world.weapon == w, hot == Some(Touch::Arm(w)));
        let c = if left == 0 { RED } else if chosen { WHITE } else { GREEN };
        let r = [x, 58.0, 238.0, 164.0];
        pen.rect(r, if chosen { [0.10, 0.42, 0.17, 1.0] } else if over { LIT } else { [0.02, 0.07, 0.035, 1.0] });
        pen.frame(r, if chosen { 5.0 } else { 2.0 }, if chosen { WHITE } else { DIM });
        pen.text(name, [x + 119.0, 86.0], 32.0, c, TextAlign::Center);
        pen.text(left.to_string(), [x + 119.0, 138.0], 66.0, c, TextAlign::Center);
        // How many of all of them.
        pen.rect([x + 24.0, 172.0, 190.0, 10.0], FAINT);
        pen.rect([x + 24.0, 172.0, 190.0 * left as f32 / all as f32, 10.0], c);
        let note = if left == 0 { "EMPTY" } else if chosen { "SELECTED" } else if seat == Seat::Pilot { "TOUCH TO SELECT" } else { "" };
        pen.text(note, [x + 119.0, 202.0], 22.0, if chosen { AMBER } else { DIM }, TextAlign::Center);
    }
    // The aircraft from above, nose up: rails outside, pods inside.
    let c = Vec2::new(126.0, 336.0);
    pen.fill(&[c + Vec2::new(-15.0, -46.0), c + Vec2::new(0.0, -80.0), c + Vec2::new(15.0, -46.0), c + Vec2::new(14.0, 22.0), c + Vec2::new(4.0, 92.0), c + Vec2::new(-4.0, 92.0), c + Vec2::new(-14.0, 22.0)], FAINT);
    pen.rect([c.x - 96.0, c.y - 10.0, 192.0, 14.0], FAINT);
    pen.rect([c.x - 26.0, c.y + 82.0, 52.0, 8.0], FAINT);
    pen.line(c - Vec2::Y * 74.0, c - Vec2::Y * 98.0, 5.0, if world.rounds_left > 0 { GREEN } else { RED });
    for k in 0..rotorwash::MISSILES {
        // They leave from the last one back, right and left in turn.
        let (side, n) = (if k % 2 == 0 { 1.0 } else { -1.0 }, k / 2);
        let p = c + Vec2::new(side * (68.0 + (n % 4) as f32 * 10.0), -22.0 + (n / 4) as f32 * 40.0);
        let there = k < world.missiles_left;
        pen.line(p - Vec2::Y * 13.0, p + Vec2::Y * 13.0, if there { 6.0 } else { 1.5 }, if !there { DIM } else if world.weapon == Weapon::Hellfire { WHITE } else { GREEN });
    }
    for side in [-1.0f32, 1.0] {
        let full = world.hydras_left as f32 / rotorwash::hydra::HYDRAS as f32;
        let r = [c.x + side * 42.0 - 11.0, c.y - 34.0, 22.0, 64.0];
        pen.rect([r[0], r[1] + r[3] * (1.0 - full), r[2], r[3] * full], if world.weapon == Weapon::Hydra { WHITE } else { GREEN });
        pen.frame(r, 2.0, DIM);
    }
    // What it would hit now.
    let aim = match world.weapon { Weapon::Hellfire => world.missile_target(), Weapon::Hydra => world.hydra_aim.map(|p| (None, p)) };
    let what = match (aim.and_then(|a| a.0), world.weapon) {
        (Some(k), _) => called(world.plan.targets[k].kind).into(),
        (None, Weapon::Hellfire) if aim.is_some() => "MARKED SPOT".into(),
        (None, Weapon::Hydra) if aim.is_some() => "WHERE THE NOSE IS".into(),
        _ => "NO TARGET".into(),
    };
    let range = aim.map_or("--".into(), |a| format!("{:.0} M", a.1.distance(world.body.pos)));
    let good = match world.weapon { Weapon::Hellfire => ["ARMOUR", "BUILDINGS"], Weapon::Hydra => ["CARS, GUNS", "MEN"] };
    for (y, head, text, colour) in [(248.0, "TARGET", what, if aim.is_some() { AMBER } else { DIM }), (302.0, "RANGE", range, GREEN), (356.0, "GOOD AGAINST", good.join(", "), GREEN), (410.0, "GUNNER'S 30 MM", world.rounds_left.to_string(), if world.rounds_left > 0 { GREEN } else { RED })] {
        pen.text(head, [262.0, y - 12.0], 21.0, [0.22, 0.80, 0.34, 1.0], TextAlign::Left);
        pen.text(text, [262.0, y + 13.0], 27.0, colour, TextAlign::Left);
    }
}

/// The gunner's camera for the pilot. The live picture (`rig`) covers the
/// middle while the pilot looks this way; without it, where the gunner looks.
fn camera_page(pen: &mut Pen, world: &World) {
    let armed = world.systems.master_arm && world.systems.gun;
    pen.text("GUNNER", [96.0, 30.0], 30.0, GREEN, TextAlign::Left);
    pen.text(if armed { format!("GUN {}", world.rounds_left) } else { "SAFE".into() }, [498.0, 30.0], 30.0, if armed { AMBER } else { DIM }, TextAlign::Right);
    regard(pen, world, Vec2::new(256.0, 256.0), Vec2::new(210.0, 115.0), world.gunner_line(1.0).0);
}

/// Half the height of the frame that stands for the gunner's picture, as a
/// share of half the width of all they can reach: a clear step for each zoom.
/// To scale the two closest would vanish.
pub fn footprint(zoom: f32) -> f32 {
    const SHARE: [f32; 4] = [0.235, 0.13, 0.076, 0.045];
    let (i, t) = ((zoom.max(0.0) as usize).min(2), zoom.clamp(0.0, 3.0));
    SHARE[i] + (SHARE[i + 1] - SHARE[i]) * (t - i as f32)
}

/// How much closer than the widest a zoom looks.
pub fn magnified(zoom: f32) -> f32 { rotorwash::field_of_view(0.0) / rotorwash::field_of_view(zoom) }

/// The nose sight's field of regard: the camera's footprint and the gun's cross.
fn regard(pen: &mut Pen, world: &World, c: Vec2, r: Vec2, line: Vec2) {
    let (rx, ry) = (r.x, r.y);
    pen.frame([c.x - rx, c.y - ry, rx * 2.0, ry * 2.0], 2.0, DIM);
    let (lo, hi) = rotorwash::ELEVATION_LIMITS;
    let place = |a: Vec2| c + Vec2::new(a.x / rotorwash::AZIMUTH_LIMIT * rx, (0.5 - (a.y - lo) / (hi - lo)) * 2.0 * ry);
    let zero = place(Vec2::ZERO);
    pen.line(Vec2::new(c.x - rx, zero.y), Vec2::new(c.x + rx, zero.y), 1.5, FAINT);
    pen.line(Vec2::new(c.x, c.y - ry), Vec2::new(c.x, c.y + ry), 1.5, FAINT);
    let eye = place(line);
    let half = footprint(world.zoom) * rx;
    pen.frame([eye.x - half * 1.33, eye.y - half, half * 2.66, half * 2.0], 3.0, GREEN);
    let g = place(world.turret);
    let gun = if world.systems.master_arm && world.systems.gun { AMBER } else { DIM };
    pen.line(g - Vec2::X * 14.0, g + Vec2::X * 14.0, 3.0, gun);
    pen.line(g - Vec2::Y * 14.0, g + Vec2::Y * 14.0, 3.0, gun);
}

fn engine_page(pen: &mut Pen, world: &World) {
    let sys = &world.systems;
    let (top, h) = (106.0, 214.0);
    let nr = sys.nr * 100.0;
    let nr_colour = if (96.0..=104.0).contains(&nr) { GREEN } else if nr > 0.5 { AMBER } else { DIM };
    for (i, e) in sys.engines.iter().enumerate() {
        let side = i as f32 * 2.0 - 1.0;
        let x = 256.0 + side * 142.0;
        let torque = e.torque * 100.0;
        // Outside torque, inside turbine temperature, either side of the rotor.
        for (dx, value, max, red, name, reading) in [(side * 62.0, torque, 125.0, 110.0, "TQ", format!("{torque:.0}")), (side * -26.0, e.tgt, 1000.0, 870.0, "TGT", format!("{:.0}", e.tgt))] {
            pen.tape(x + dx - 13.0, top, h, value, max, red);
            pen.text(name, [x + dx, top - 20.0], 24.0, DIM, TextAlign::Center);
            pen.text(reading, [x + dx, top + h + 22.0], 30.0, if value >= red { RED } else { GREEN }, TextAlign::Center);
        }
        let state = match e.state { EngineState::Off => "OFF", EngineState::Cranking => "START", EngineState::Lighting => "LIGHT", EngineState::Running => "RUN", EngineState::Failed => "FAIL" };
        let lever = match sys.levers[i] { Lever::Off => "OFF", Lever::Idle => "IDLE", Lever::Fly => "FLY" };
        let c = match e.state { EngineState::Failed => RED, EngineState::Running => GREEN, EngineState::Off => DIM, _ => AMBER };
        pen.boxed(format!("NG {:.0}", e.ng * 100.0), [x + side * 18.0, 382.0], 128.0, 32.0, c);
        pen.text(format!("{} {state} / {lever}", i + 1), [x + side * 18.0, 420.0], 24.0, c, TextAlign::Center);
    }
    pen.text("NR", [256.0, top - 20.0], 24.0, DIM, TextAlign::Center);
    pen.tape(243.0, top, h, nr, 125.0, 106.0);
    pen.text(format!("{nr:.0}"), [256.0, top + h + 22.0], 34.0, nr_colour, TextAlign::Center);
    let on = |b: bool| if b { GREEN } else { DIM };
    let apu = if sys.apu > 0.01 && !sys.apu_running() { format!("APU {:.0}", sys.apu * 100.0) } else { "APU".into() };
    for (k, (s, lit)) in [("BATT".to_string(), sys.battery), (apu, sys.apu_running()), ("AC".into(), sys.ac()), ("SAS".into(), sys.sas)].into_iter().enumerate() {
        pen.text(s, [150.0 + k as f32 * 92.0, 30.0], 26.0, on(lit), TextAlign::Center);
    }
}

fn map_page(pen: &mut Pen, world: &World, range: f32, relief: Option<&Relief>) {
    pen.within([0.0, 0.0, S, TABS]);
    let b = &world.body;
    let heading = b.heading();
    let me = Vec2::new(b.pos.x, b.pos.z);
    // Heading up, ownship two thirds down the display.
    let centre = Vec2::new(256.0, 300.0);
    let px = 250.0 / range;
    let (s, c) = heading.sin_cos();
    let to_screen = |p: Vec2| -> Vec2 {
        let d = p - me;
        // Rotate world (x east, z south) so the heading points up.
        centre + Vec2::new(d.x * c + d.y * s, -(d.x * s - d.y * c)) * px
    };
    if let Some(r) = relief {
        let corners = [Vec2::new(-r.half, -r.half), Vec2::new(r.half, -r.half), Vec2::new(r.half, r.half), Vec2::new(-r.half, r.half)]
            .map(|c| pen.to(to_screen(r.centre + c)));
        pen.list.provide_image(MAP, &r.picture, ImageFilter::Linear);
        pen.list.image_quad(corners, MAP, [0.0, 0.0, 1.0, 1.0], [0.62, 0.68, 0.62, 1.0], pen.clip);
    }
    // Range ring with the compass on it.
    let r = 220.0;
    pen.ring(centre, r, 2.0, [0.9, 0.95, 0.9, 0.55]);
    pen.ring(centre, r * 0.5, 1.5, [0.9, 0.95, 0.9, 0.35]);
    for k in 0..12 {
        let a = k as f32 * 30f32.to_radians() - heading;
        let dir = Vec2::new(a.sin(), -a.cos());
        pen.line(centre + dir * r, centre + dir * (r - 12.0), 2.5, WHITE);
        if k % 3 == 0 { pen.text(["N", "E", "S", "W"][k / 3], (centre + dir * (r - 30.0)).to_array(), 28.0, WHITE, TextAlign::Center); }
    }
    // Route.
    let base = to_screen(Vec2::new(world.plan.base.x, world.plan.base.z));
    pen.ring(base, 11.0, 3.0, CYAN);
    // The road the car, or the column, drives.
    if let Some(road) = world.plan.escort.as_ref().map(|e| &e.road).or(world.plan.column.as_ref().map(|c| &c.road)) {
        let steps = (road.length() / 120.0).ceil().max(1.0) as usize;
        let on = |k: usize| { let p = road.at(road.length() * k as f32 / steps as f32).0; to_screen(Vec2::new(p.x, p.z)) };
        for k in 0..steps { pen.line(on(k), on(k + 1), 3.0, WHITE); }
    }
    let mut last = base;
    for (i, w) in world.plan.waypoints.iter().enumerate() {
        let p = to_screen(Vec2::new(w.pos.x, w.pos.z));
        let active = i == world.progress.waypoint;
        // The car they escort is a friend, not a place on the route.
        let colour = if active && world.plan.escort.is_none() { MAGENTA } else { CYAN };
        pen.line(last, p, 3.5, colour);
        if i + 1 == world.plan.waypoints.len() { pen.ring(p, (world.plan.objective_radius * px).max(12.0), 3.0, colour); }
        else { for k in 0..4 { let q = |k: i32| p + [Vec2::Y, Vec2::X, -Vec2::Y, -Vec2::X][k as usize % 4] * 12.0; pen.line(q(k), q(k + 1), 3.0, colour); } }
        // Only where to now and where it ends, and not under the block at the
        // top right that names the active one.
        let named = active || i + 1 == world.plan.waypoints.len();
        if named && (p.x < 330.0 || p.y > 110.0) { pen.text(w.name.as_str(), [p.x + 18.0, p.y - 14.0], 26.0, colour, TextAlign::Left); }
        last = p;
    }
    // Known targets near the objective, once within 3 km.
    let obj = Vec2::new(world.plan.objective.x, world.plan.objective.z);
    if me.distance(obj) < 3000.0 {
        // Somewhere in there, says command.
        for a in world.plan.areas.iter().filter(|a| a.told) {
            let p = to_screen(Vec2::new(a.at.x, a.at.z));
            let r = p.distance(to_screen(Vec2::new(a.at.x + a.radius, a.at.z)));
            for k in 0..14 { let q = |t: f32| p + Vec2::from_angle(t * std::f32::consts::TAU / 14.0) * r; pen.line(q(k as f32), q(k as f32 + 0.55), 3.0, RED); }
            pen.text("?", [p.x, p.y - 2.0], 30.0, RED, TextAlign::Center);
        }
        for (k, t) in world.plan.targets.iter().enumerate().filter(|(_, t)| t.present) {
            if t.alive() && !world.in_sight(k) { continue; }
            let p = to_screen(Vec2::new(t.pos.x, t.pos.z));
            let d = 7.0;
            if t.kind == rotorwash::mission::TargetKind::Car && t.standing() { pen.ring(p, 9.0, 4.0, CYAN); }
            else if t.alive() { pen.fill(&[p + Vec2::new(0.0, -d * 1.3), p + Vec2::new(d, d), p + Vec2::new(-d, d)], RED); }
            else { pen.line(p - Vec2::splat(d), p + Vec2::splat(d), 2.5, WHITE); pen.line(p + Vec2::new(-d, d), p + Vec2::new(d, -d), 2.5, WHITE); }
        }
    }
    // Ownship: a small helicopter.
    for (a, q, w) in [((0.0, -16.0), (0.0, 20.0), 5.0), ((-16.0, -12.0), (16.0, 8.0), 3.0), ((16.0, -12.0), (-16.0, 8.0), 3.0), ((-7.0, 20.0), (7.0, 20.0), 3.5)] {
        pen.line(centre + Vec2::new(a.0, a.1), centre + Vec2::new(q.0, q.1), w, WHITE);
    }
    pen.boxed(format!("{:03}", degrees(heading)), [256.0, 30.0], 84.0, 36.0, WHITE);
    pen.boxed(format!("{:.1}", range / 1000.0), [48.0, 250.0], 72.0, 28.0, WHITE);
    if let Some(w) = world.plan.waypoints.get(world.progress.waypoint) {
        let colour = if world.plan.escort.is_some() { CYAN } else { MAGENTA };
        let d = Vec2::new(w.pos.x, w.pos.z) - me;
        let brg = degrees(d.x.atan2(-d.y));
        pen.rect([332.0, 6.0, 176.0, 92.0], [0.0, 0.0, 0.0, 0.8]);
        pen.text(&w.name, [500.0, 24.0], 26.0, colour, TextAlign::Right);
        pen.text(format!("{brg:03}  {:.1} KM", d.length() / 1000.0), [500.0, 53.0], 26.0, colour, TextAlign::Right);
        let speed = b.vel.length();
        let eta = if speed > 5.0 { let t = d.length() / speed; format!("{:.0}:{:02.0}", (t / 60.0).floor(), t % 60.0) } else { "--:--".into() };
        pen.text(eta, [500.0, 82.0], 26.0, colour, TextAlign::Right);
    }
}

fn flight_page(pen: &mut Pen, world: &World) {
    let b = &world.body;
    let c = Vec2::new(256.0, 250.0);
    pen.within([96.0, 84.0, 320.0, 332.0]);
    pen.rect([96.0, 84.0, 320.0, 332.0], SKY);
    pen.attitude(c, 160.0, b.pitch(), b.bank(), 5.5, 24.0);
    pen.all();
    // The aircraft symbol and the bank scale.
    for s in [-1.0f32, 1.0] {
        pen.line(c + Vec2::new(s * 30.0, 0.0), c + Vec2::new(s * 84.0, 0.0), 7.0, AMBER);
        pen.line(c + Vec2::new(s * 30.0, 0.0), c + Vec2::new(s * 30.0, 14.0), 7.0, AMBER);
    }
    pen.rect([252.0, 246.0, 8.0, 8.0], AMBER);
    for deg in [-45.0f32, -30.0, -20.0, -10.0, 0.0, 10.0, 20.0, 30.0, 45.0] {
        let (s, co) = deg.to_radians().sin_cos();
        let dir = Vec2::new(s, -co);
        pen.line(c + dir * 150.0, c + dir * if deg % 30.0 == 0.0 { 164.0 } else { 158.0 }, 3.0, WHITE);
    }
    let (s, co) = (-b.bank()).sin_cos();
    let (dir, side) = (Vec2::new(s, -co), Vec2::new(co, s));
    pen.fill(&[c + dir * 149.0, c + dir * 132.0 + side * 9.0, c + dir * 132.0 - side * 9.0], WHITE);
    // Speed left, height right, heading above.
    let knots = b.vel.length() * 1.944;
    let feet = (b.pos.y - world.plan.base.y) * 3.281;
    pen.boxed(format!("{knots:.0}"), [48.0, 250.0], 88.0, 42.0, GREEN);
    pen.text("KT", [48.0, 294.0], 24.0, DIM, TextAlign::Center);
    pen.boxed(format!("{feet:.0}"), [464.0, 250.0], 94.0, 38.0, GREEN);
    pen.text("FT", [464.0, 294.0], 24.0, DIM, TextAlign::Center);
    let climb = b.vel.y * 196.85;
    pen.text(format!("{climb:+.0}"), [464.0, 330.0], 26.0, if climb < -1500.0 { AMBER } else { GREEN }, TextAlign::Center);
    pen.boxed(format!("{:03}", degrees(b.heading())), [256.0, 40.0], 96.0, 40.0, GREEN);
    let tq = world.systems.engines.iter().map(|e| e.torque).sum::<f32>() * 50.0;
    pen.text(format!("NR {:.0}", world.systems.nr * 100.0), [48.0, 380.0], 26.0, GREEN, TextAlign::Center);
    pen.text(format!("TQ {tq:.0}"), [48.0, 412.0], 26.0, if tq > 110.0 { RED } else { GREEN }, TextAlign::Center);
}

fn checklist_page(pen: &mut Pen, world: &World) {
    pen.text(world.plan.name.to_uppercase(), [290.0, 30.0], 32.0, WHITE, TextAlign::Center);
    let current = world.progress.current_step();
    let first = current.unwrap_or(world.plan.checklist.len()).saturating_sub(2);
    let mut y = 86.0;
    for i in (first..world.plan.checklist.len()).take(9) {
        let step = &world.plan.checklist[i];
        let (done, now) = (world.progress.done[i], Some(i) == current);
        let colour = if done { DIM } else if now { AMBER } else { GREEN };
        // "SWITCH - ACTION. MORE": the switch left, the action right, more below.
        let (what, more) = step.text.split_once(". ").unwrap_or((&step.text, ""));
        let (name, action) = what.split_once(" - ").unwrap_or((what, ""));
        if now { pen.rect([0.0, y - 20.0, S, if more.is_empty() { 40.0 } else { 74.0 }], [0.16, 0.10, 0.0, 1.0]); }
        pen.frame([12.0, y - 11.0, 22.0, 22.0], 2.0, colour);
        if done { pen.line(Vec2::new(15.0, y), Vec2::new(21.0, y + 7.0), 3.5, GREEN); pen.line(Vec2::new(21.0, y + 7.0), Vec2::new(33.0, y - 9.0), 3.5, GREEN); }
        pen.text(name, [48.0, y], 27.0, colour, TextAlign::Left);
        pen.text(action, [500.0, y], 27.0, colour, TextAlign::Right);
        if now && !more.is_empty() { y += 34.0; pen.text(more, [500.0, y], 24.0, colour, TextAlign::Right); }
        y += 40.0;
        if y > 440.0 { break; }
    }
}

/// What a clean sheet is painted with.
pub const PAPER: [f32; 4] = [0.93, 0.91, 0.83, 1.0];

/// How a switch stands, in a word; empty for one without a state.
pub fn state(world: &World, seat: Seat, i: usize) -> String {
    let (sw, look) = (&world.cockpit.switches[i], world.look(i));
    match sw.kind {
        Kind::Lever => ["OFF", "IDLE", "FLY"][look.position as usize].into(),
        Kind::Guarded if !look.guard_open => "GUARD CLOSED".into(),
        Kind::Toggle | Kind::Guarded => if look.position > 0.5 { "ON" } else { "OFF" }.into(),
        Kind::Grip if sw.id == "cyclic" => if world.flying == Some(seat) { "YOU FLY" } else { "FREE" }.into(),
        _ => match sw.id.as_str() {
            "sight" => if world.sight == Sight::Tads { "CAMERA" } else { "EYES" }.into(),
            "head_aim" => if world.head_aim { "ON" } else { "OFF" }.into(),
            "tads_lock" => if world.locked().is_some() { "LOCKED" } else { "FREE" }.into(),
            "vision" => world.vision[seat.index()].label().into(),
            "tads_zoom" => format!("x{:.0}", magnified(world.tads_zoom)),
            _ => String::new(),
        },
    }
}

/// `text` in lines of at most `most` letters.
pub fn wrap(text: &str, most: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().unwrap();
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > most { lines.push(word.into()); }
        else { if !line.is_empty() { line.push(' '); } line.push_str(word); }
    }
    lines
}

/// The card beside the switch a hand points at: its name and how it stands on
/// the first [`TIP_ROWS`]`[0]` units, and below that how it works.
pub const TIP_ROWS: [f32; 2] = [52.0, 176.0];
pub fn tip(list: &mut HudDrawList, world: &World, i: usize, more: bool) {
    let sw = &world.cockpit.switches[i];
    let mut pen = Pen::new(list, 7);
    pen.rect([0.0, 0.0, S, TIP_ROWS[1]], TIP);
    pen.frame([0.0, 0.0, S, TIP_ROWS[usize::from(more)]], 3.0, DIM);
    pen.text(sw.name.clone(), [18.0, 27.0], 31.0, WHITE, TextAlign::Left);
    pen.text(state(world, sw.seat, i), [S - 18.0, 27.0], 26.0, GREEN, TextAlign::Right);
    if !more { return; }
    let lines = wrap(&sw.help, 46);
    for (k, line) in lines.into_iter().enumerate() { pen.text(line, [18.0, 70.0 + k as f32 * 26.0], 23.0, WHITE, TextAlign::Left); }
}

/// The start-up checklist on paper: printed once, each finished step struck
/// through in pen. 384 by 512 units of the layer.
pub fn paper(list: &mut HudDrawList, world: &World, wake: &Wake) {
    const INK: [f32; 4] = [0.10, 0.10, 0.11, 1.0];
    const GREY: [f32; 4] = [0.42, 0.41, 0.38, 1.0];
    const PEN: [f32; 4] = [0.08, 0.14, 0.55, 1.0];
    const W: f32 = 384.0;
    let mut pen = Pen::new(list, 6);
    pen.text("START-UP", [20.0, 34.0], 28.0, INK, TextAlign::Left);
    pen.text("L / R: CONSOLE", [W - 20.0, 36.0], 15.0, GREY, TextAlign::Right);
    pen.rect([18.0, 54.0, W - 36.0, 2.5], INK);
    let steps = &world.plan.checklist;
    let extra = steps.iter().filter(|s| s.text.contains(". ")).count() as f32;
    let row = (440.0 / (steps.len() as f32 + extra * 0.72)).min(30.0);
    let mut y = 60.0 + row * 0.6;
    for (i, step) in steps.iter().enumerate() {
        let (what, more) = step.text.split_once(". ").unwrap_or((&step.text, ""));
        let (name, action) = what.split_once(" - ").unwrap_or((what, ""));
        let size = row * 0.86;
        pen.text(step.side.clone(), [24.0, y], size * 0.8, GREY, TextAlign::Center);
        pen.text(name, [40.0, y], size, INK, TextAlign::Left);
        pen.text(action, [W - 18.0, y], size, INK, TextAlign::Right);
        let top = y;
        if !more.is_empty() { y += row * 0.72; pen.text(more, [W - 18.0, y], size * 0.72, INK, TextAlign::Right); }
        if world.progress.done[i] {
            // One quick stroke by hand: never quite level, never quite straight.
            let wild = |k: usize| ((i * 7 + k * 13) as f32 * 1.7).sin();
            let (a, b) = (Vec2::new(32.0 + wild(0) * 5.0, top + wild(1) * 3.0), Vec2::new(W - 16.0 + wild(2) * 6.0, top + wild(3) * 3.5));
            let at = |t: f32| a.lerp(b, t) + Vec2::Y * ((t * 3.1 + i as f32).sin() * 1.6);
            for k in 0..(wake.stroke(i) * 12.0).ceil() as usize { pen.line(at(k as f32 / 12.0), at((k + 1) as f32 / 12.0), 2.6, PEN); }
        }
        y += row;
    }
}

/// The up-front display (the layer's top strip) and the standby gauges.
pub fn aux(list: &mut HudDrawList, world: &World, wake: &Wake) {
    let mut pen = Pen::new(list, 4);
    let sys = &world.systems;
    if sys.dc() && !wake.dip() {
        // Amber text, three columns as on the real one: warnings, cautions, advice.
        let deep = art::UFD[3] * S;
        let columns = [("WARN", true), ("CAUTION", false)];
        for (k, (title, warning)) in columns.into_iter().enumerate() {
            let x = 10.0 + k as f32 * 178.0;
            let list: Vec<_> = sys.cautions.iter().filter(|c| c.warning() == warning).collect();
            pen.text(title, [x, 14.0], 15.0, DIM, TextAlign::Left);
            if wake.lamp_test() { pen.text("LAMP TEST", [x, 40.0], 24.0, if warning { RED } else { AMBER }, TextAlign::Left); continue; }
            for (row, c) in list.iter().rev().take(3).enumerate() {
                let short = c.text().split([':', '-']).next().unwrap_or("").trim().to_string();
                pen.text(short, [x, 34.0 + row as f32 * 20.0], 19.0, if warning { RED } else { AMBER }, TextAlign::Left);
            }
            pen.line(Vec2::new(x + 168.0, 6.0), Vec2::new(x + 168.0, deep - 6.0), 1.0, DIM);
        }
        let time = { let t = world.tick as u32 / 120; ("TIME", format!("{:02}:{:02}", t / 60, t % 60), GREEN) };
        let rows = if world.progress.phase == Phase::StartUp {
            // While it wakes: the fuel, and what the crew is waiting for or
            // which lever wants moving now.
            let psi = wake.fuel * 32.0;
            let busy = match Wake::waiting(world) {
                Some(Waiting::For(name, share)) => (name, format!("{:.0} %", share * 100.0), AMBER),
                Some(Waiting::Lever(i)) => ("", format!("PWR {} IDLE", i + 1), if world.tick / 20 % 2 == 0 { GREEN } else { DIM }),
                None => ("LINK", if world.flying.is_some() { "ON CTRL" } else { "NO CTRL" }.to_string(), GREEN),
            };
            [("FUEL", format!("{psi:.0} PSI"), if psi > 28.0 { GREEN } else { AMBER }), busy, time]
        } else {
            [("LINK", if world.flying.is_some() { "ON CTRL" } else { "NO CTRL" }.to_string(), GREEN), ("ROUNDS", world.rounds_left.to_string(), GREEN), time]
        };
        for (row, (name, value, colour)) in rows.into_iter().enumerate() {
            let y = 18.0 + row as f32 * 26.0;
            pen.text(name, [366.0, y], 17.0, DIM, TextAlign::Left);
            pen.text(value, [504.0, y], 21.0, colour, TextAlign::Right);
        }
    }
    // Standby attitude: a gyro of its own, so always alive.
    let b = &world.body;
    let centre = |r: [f32; 4]| Vec2::new((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5) * S;
    let half = 0.25 * S;
    let c = centre(art::STANDBY);
    pen.within([art::STANDBY[0] * S, art::STANDBY[1] * S, 0.5 * S, 0.5 * S]);
    pen.rect([c.x - half, c.y - half, half * 2.0, half * 2.0], SKY);
    pen.attitude(c, half * 0.9, b.pitch(), b.bank(), 2.6, 0.0);
    for s in [-1.0f32, 1.0] { pen.line(c + Vec2::X * s * 22.0, c + Vec2::X * s * 66.0, 7.0, AMBER); }
    pen.ring(c, 5.0, 5.0, AMBER);
    // Airspeed: a dial with a needle.
    let c = centre(art::SPEEDO);
    pen.all();
    pen.ring(c, half - 6.0, 2.0, WHITE);
    let knots = b.vel.length() * 1.944;
    let angle = |kt: f32| (kt / 200.0 * 300.0 - 90.0 + 30.0).to_radians();
    for k in 0..=20 {
        let kt = k as f32 * 10.0;
        let (s, co) = angle(kt).sin_cos();
        let dir = Vec2::new(co, s);
        let long = k % 4 == 0;
        pen.line(c + dir * (half - 8.0), c + dir * (half - if long { 26.0 } else { 17.0 }), if long { 4.0 } else { 2.0 }, WHITE);
        if long { pen.text(format!("{kt:.0}"), (c + dir * (half - 45.0)).to_array(), 25.0, WHITE, TextAlign::Center); }
    }
    pen.arc(c, half - 12.0, angle(150.0), angle(197.0), 7.0, AMBER);
    pen.text("KNOTS", [c.x, c.y + 34.0], 20.0, WHITE, TextAlign::Center);
    let (s, co) = angle(knots.min(200.0)).sin_cos();
    let (dir, side) = (Vec2::new(co, s), Vec2::new(-s, co));
    pen.fill(&[c - dir * 16.0 + side * 5.0, c + dir * (half - 22.0), c - dir * 16.0 - side * 5.0], WHITE);
    pen.ring(c, 9.0, 9.0, DIM);
}

/// The gunner's sight page: where the sight looks, what it is set to and
/// the gun, shown while no live picture is rendered for the display.
pub fn tedac(list: &mut HudDrawList, world: &World) {
    let mut pen = Pen::new(list, 5);
    let sys = &world.systems;
    if !sys.ac() { return; }
    let (w, h) = (S, S * art::TEDAC_UV[3]);
    regard(&mut pen, world, Vec2::new(w * 0.5, h * 0.46), Vec2::new(190.0, 104.0), world.gunner_line(1.0).0);
    let armed = sys.master_arm && sys.gun;
    let gun = if armed { AMBER } else { DIM };
    let head = world.sight == rotorwash::Sight::Head;
    pen.text(if head { "SIGHT HEAD" } else { "SIGHT TADS" }, [14.0, 26.0], 32.0, GREEN, TextAlign::Left);
    pen.text(world.vision[Seat::Gunner.index()].label(), [498.0, 26.0], 32.0, GREEN, TextAlign::Right);
    pen.text(format!("x{:.0}", magnified(world.tads_zoom)), [14.0, h - 24.0], 32.0, GREEN, TextAlign::Left);
    pen.text(if armed { format!("GUN {}", world.rounds_left) } else { "SAFE".into() }, [498.0, h - 24.0], 32.0, gun, TextAlign::Right);
}
