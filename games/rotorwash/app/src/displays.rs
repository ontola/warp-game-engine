//! The four multifunction displays: engine, map (TSD), flight and
//! checklist pages, drawn as HUD lists into screen texture layers. One
//! display is redrawn per frame, so each updates at a quarter of the frame
//! rate (enough for gauges, and cheap).
use glam::{Vec2, Vec3};
use render::hud::{FontFace, HudDrawList, HudImage, ImageFilter, TextAlign, TextRun};
use render::picture::Picture;
use rotorwash::cockpit::Seat;
use rotorwash::systems::{EngineState, Lever};
use rotorwash::{Page, World};
use std::sync::Arc;

const MAP: HudImage = HudImage(0x524f_544f_0001);
const S: f32 = 512.0;
const GREEN: [f32; 4] = [0.35, 1.0, 0.45, 1.0];
const DIM: [f32; 4] = [0.2, 0.55, 0.25, 1.0];
const AMBER: [f32; 4] = [1.0, 0.72, 0.2, 1.0];
const RED: [f32; 4] = [1.0, 0.25, 0.2, 1.0];
const WHITE: [f32; 4] = [0.9, 0.95, 0.9, 1.0];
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

fn text(list: &mut HudDrawList, id: &mut u64, s: impl Into<String>, at: [f32; 2], size: f32, colour: [f32; 4], align: TextAlign) {
    *id += 1;
    let k = list.size[0] as f32 / S;
    let c = colour.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8);
    let x = match align { TextAlign::Left => at[0], TextAlign::Center => at[0] - 250.0, TextAlign::Right => at[0] - 500.0 };
    list.text.push(TextRun { id: *id, text: s.into(), position: [x * k, at[1] * k], bounds: [0.0, 0.0, list.size[0] as f32, list.size[1] as f32],
        font_size: size * k, color: c, font: FontFace::Body, align, width: 500.0 * k });
}

struct Pen<'a> { list: &'a mut HudDrawList, k: f32, clip: [f32; 4], id: u64 }
impl Pen<'_> {
    fn line(&mut self, a: Vec2, b: Vec2, w: f32, c: [f32; 4]) { self.list.line((a * self.k).to_array(), (b * self.k).to_array(), w * self.k, c, self.clip); }
    fn rect(&mut self, r: [f32; 4], c: [f32; 4]) { self.list.rect(r.map(|v| v * self.k), c, self.clip); }
    fn ring(&mut self, at: Vec2, r: f32, w: f32, c: [f32; 4]) { self.list.ring((at * self.k).to_array(), r * self.k, w * self.k, c, self.clip); }
    fn circle(&mut self, at: Vec2, r: f32, c: [f32; 4]) { self.list.circle((at * self.k).to_array(), r * self.k, c, self.clip); }
    fn text(&mut self, s: impl Into<String>, at: [f32; 2], size: f32, c: [f32; 4], align: TextAlign) { text(self.list, &mut self.id, s, at, size, c, align); }
    /// A vertical bar gauge.
    fn bar(&mut self, x: f32, y: f32, h: f32, value: f32, max: f32, red: f32, label: &str, reading: String) {
        self.rect([x, y, 30.0, h], [0.05, 0.12, 0.06, 1.0]);
        let f = (value / max).clamp(0.0, 1.0);
        let c = if value >= red { RED } else { GREEN };
        self.rect([x + 3.0, y + h * (1.0 - f), 24.0, h * f], c);
        let ry = y + h * (1.0 - red / max);
        self.line(Vec2::new(x - 4.0, ry), Vec2::new(x + 34.0, ry), 2.0, RED);
        self.text(label, [x + 15.0, y + h + 6.0], 18.0, DIM, TextAlign::Center);
        self.text(reading, [x + 15.0, y - 26.0], 20.0, c, TextAlign::Center);
    }
}

/// Draw display `side` of `seat`'s cockpit.
pub fn draw(list: &mut HudDrawList, world: &World, seat: Seat, side: usize, relief: Option<&Relief>) {
    let k = list.size[0] as f32 / S;
    let mut pen = Pen { list, k, clip: [0.0, 0.0, S * k, S * k], id: 0 };
    let sys = &world.systems;
    let mfd = world.mfd[seat.index()][side];
    if !sys.mfd_on(seat.index(), side) {
        if sys.ac() && sys.mfd[seat.index()][side] {
            pen.text("SELF TEST", [256.0, 230.0], 30.0, DIM, TextAlign::Center);
            let f = (sys.avionics / 3.0).clamp(0.0, 1.0);
            pen.rect([156.0, 280.0, 200.0 * f, 10.0], DIM);
        }
        return;
    }
    // Bezel legends beside the keys.
    let name = match mfd.page { Page::Eng => "ENG", Page::Tsd => "TSD", Page::Flt => "FLT", Page::Chk => "CHK" };
    pen.text(format!("{name} >"), [8.0, 8.0], 20.0, WHITE, TextAlign::Left);
    match mfd.page {
        Page::Eng => engine_page(&mut pen, world),
        Page::Tsd => map_page(&mut pen, world, mfd.range, relief),
        Page::Flt => flight_page(&mut pen, world),
        Page::Chk => checklist_page(&mut pen, world),
    }
    // Cautions along the bottom of every page.
    let mut y = 512.0 - 26.0;
    for c in sys.cautions.iter().rev().take(4) {
        pen.text(c.text(), [256.0, y], 18.0, if c.warning() { RED } else { AMBER }, TextAlign::Center);
        y -= 22.0;
    }
}

fn engine_page(pen: &mut Pen, world: &World) {
    let sys = &world.systems;
    for (i, e) in sys.engines.iter().enumerate() {
        let x = 40.0 + i as f32 * 250.0;
        let state = match e.state { EngineState::Off => "OFF", EngineState::Cranking => "START", EngineState::Lighting => "LIGHT", EngineState::Running => "RUN", EngineState::Failed => "FAIL" };
        let lever = match sys.levers[i] { Lever::Off => "OFF", Lever::Idle => "IDLE", Lever::Fly => "FLY" };
        pen.text(format!("ENG {}  {state}  {lever}", i + 1), [x, 44.0], 20.0, if e.state == EngineState::Failed { RED } else { GREEN }, TextAlign::Left);
        pen.bar(x + 10.0, 110.0, 200.0, e.ng * 100.0, 110.0, 103.0, "NG", format!("{:.0}", e.ng * 100.0));
        pen.bar(x + 70.0, 110.0, 200.0, e.tgt, 1000.0, 870.0, "TGT", format!("{:.0}", e.tgt));
        pen.bar(x + 130.0, 110.0, 200.0, e.torque * 100.0, 125.0, 110.0, "TQ", format!("{:.0}", e.torque * 100.0));
    }
    let nr = sys.nr * 100.0;
    let colour = if (96.0..=104.0).contains(&nr) { GREEN } else if nr > 0.5 { AMBER } else { DIM };
    pen.text(format!("NR {nr:.0} %"), [256.0, 352.0], 30.0, colour, TextAlign::Center);
    let apu = if sys.apu_running() { "APU ON".to_string() } else if sys.apu > 0.01 { format!("APU {:.0} %", sys.apu * 100.0) } else { "APU OFF".into() };
    pen.text(format!("{apu}   BATT {}   AC {}", if sys.battery { "ON" } else { "OFF" }, if sys.ac() { "ON" } else { "OFF" }), [256.0, 392.0], 18.0, DIM, TextAlign::Center);
}

fn map_page(pen: &mut Pen, world: &World, range: f32, relief: Option<&Relief>) {
    let b = &world.body;
    let heading = b.heading();
    let me = Vec2::new(b.pos.x, b.pos.z);
    // Heading up, ownship two thirds down the display.
    let centre = Vec2::new(256.0, 330.0);
    let px = 250.0 / range;
    let to_screen = |p: Vec2| -> Vec2 {
        let d = p - me;
        let (s, c) = heading.sin_cos();
        // Rotate world (x east, z south) so the heading points up.
        let right = d.x * c + d.y * s;
        let ahead = d.x * s - d.y * c;
        centre + Vec2::new(right, -ahead) * px
    };
    if let Some(r) = relief {
        let corners = [Vec2::new(-r.half, -r.half), Vec2::new(r.half, -r.half), Vec2::new(r.half, r.half), Vec2::new(-r.half, r.half)]
            .map(|c| (to_screen(r.centre + c) * pen.k).to_array());
        pen.list.provide_image(MAP, &r.picture, ImageFilter::Linear);
        pen.list.image_quad(corners, MAP, [0.0, 0.0, 1.0, 1.0], [0.7, 0.75, 0.7, 1.0], pen.clip);
    }
    // Route.
    let base = to_screen(Vec2::new(world.plan.base.x, world.plan.base.z));
    pen.ring(base, 9.0, 2.0, CYAN);
    let mut last = base;
    for (i, w) in world.plan.waypoints.iter().enumerate() {
        let p = to_screen(Vec2::new(w.pos.x, w.pos.z));
        let active = i == world.progress.waypoint;
        pen.line(last, p, 2.0, if active { MAGENTA } else { CYAN });
        pen.ring(p, if i + 1 == world.plan.waypoints.len() { world.plan.objective_radius * px } else { 7.0 }, 2.0, if active { MAGENTA } else { CYAN });
        pen.text(&w.name, [p.x + 10.0, p.y - 24.0], 16.0, if active { MAGENTA } else { CYAN }, TextAlign::Left);
        last = p;
    }
    // Known targets near the objective, once within 3 km.
    let obj = Vec2::new(world.plan.objective.x, world.plan.objective.z);
    if me.distance(obj) < 3000.0 {
        for t in &world.plan.targets {
            let p = to_screen(Vec2::new(t.pos.x, t.pos.z));
            pen.rect([p.x - 4.0, p.y - 4.0, 8.0, 8.0], if t.alive() { RED } else { DIM });
        }
    }
    // Ownship.
    pen.line(centre + Vec2::new(0.0, -14.0), centre + Vec2::new(0.0, 12.0), 3.0, WHITE);
    pen.line(centre + Vec2::new(-11.0, 0.0), centre + Vec2::new(11.0, 0.0), 3.0, WHITE);
    pen.line(centre + Vec2::new(-5.0, 10.0), centre + Vec2::new(5.0, 10.0), 3.0, WHITE);
    // Heading and steering to the active waypoint.
    let hdg = (heading.to_degrees().rem_euclid(360.0)).round() as i32 % 360;
    pen.rect([206.0, 6.0, 100.0, 34.0], [0.0, 0.0, 0.0, 0.7]);
    pen.text(format!("{hdg:03}"), [256.0, 8.0], 26.0, WHITE, TextAlign::Center);
    if let Some(w) = world.plan.waypoints.get(world.progress.waypoint) {
        let d = Vec2::new(w.pos.x, w.pos.z) - me;
        let brg = d.x.atan2(-d.y).to_degrees().rem_euclid(360.0);
        let eta = if b.vel.length() > 5.0 { format!("  {:.0}:{:02.0}", (d.length() / b.vel.length() / 60.0).floor(), (d.length() / b.vel.length()) % 60.0) } else { String::new() };
        pen.text(format!("{}  {:03.0}  {:.1} KM{eta}", w.name, brg, d.length() / 1000.0), [504.0, 44.0], 18.0, MAGENTA, TextAlign::Right);
    }
    pen.text(format!("{:.1} KM", range / 1000.0), [504.0, 8.0], 18.0, WHITE, TextAlign::Right);
}

fn flight_page(pen: &mut Pen, world: &World) {
    let b = &world.body;
    let c = Vec2::new(256.0, 230.0);
    let pitch = b.pitch();
    let bank = b.bank();
    // Attitude: a horizon line turned by bank, moved by pitch.
    let (s, co) = bank.sin_cos();
    let off = pitch.to_degrees() * 4.0;
    let along = Vec2::new(co, -s);
    let normal = Vec2::new(s, co);
    let mid = c + normal * off;
    pen.line(mid - along * 170.0, mid + along * 170.0, 3.0, WHITE);
    for deg in [-20.0f32, -10.0, 10.0, 20.0] {
        let m = c + normal * (off - deg * 4.0);
        pen.line(m - along * 30.0, m + along * 30.0, 2.0, DIM);
    }
    pen.line(c + Vec2::new(-60.0, 0.0), c + Vec2::new(-20.0, 0.0), 4.0, AMBER);
    pen.line(c + Vec2::new(20.0, 0.0), c + Vec2::new(60.0, 0.0), 4.0, AMBER);
    pen.circle(c, 4.0, AMBER);
    let knots = b.vel.length() * 1.944;
    pen.text(format!("{knots:.0} KT"), [20.0, 210.0], 26.0, GREEN, TextAlign::Left);
    pen.text(format!("{:.0} FT", b.pos.y * 3.281), [492.0, 210.0], 26.0, GREEN, TextAlign::Right);
    pen.text(format!("VS {:+.0}", b.vel.y * 196.85), [492.0, 250.0], 18.0, DIM, TextAlign::Right);
    pen.text(format!("HDG {:03.0}", b.heading().to_degrees().rem_euclid(360.0)), [256.0, 420.0], 22.0, GREEN, TextAlign::Center);
    pen.text(format!("COLL {:.0} %   NR {:.0} %", world.controls.collective * 100.0, world.systems.nr * 100.0), [256.0, 60.0], 18.0, DIM, TextAlign::Center);
}

fn checklist_page(pen: &mut Pen, world: &World) {
    pen.text(world.plan.name.to_uppercase(), [256.0, 40.0], 22.0, WHITE, TextAlign::Center);
    let current = world.progress.current_step();
    let first = current.unwrap_or(world.plan.checklist.len()).saturating_sub(3);
    for (row, i) in (first..world.plan.checklist.len()).take(12).enumerate() {
        let step = &world.plan.checklist[i];
        let (colour, mark) = if world.progress.done[i] { (DIM, "x") } else if Some(i) == current { (AMBER, ">") } else { (GREEN, " ") };
        pen.text(format!("{mark} {}", step.text), [18.0, 80.0 + row as f32 * 30.0], 17.0, colour, TextAlign::Left);
    }
}
