//! Compact source-style start/pause panel with the retained SpaceRacer logo.
use render::{
    hud::{HudDrawList, HudImage, ImageFilter, TextAlign},
    picture::Picture,
};
use std::sync::{Arc, OnceLock};

/// Keep the full pause menu, including its last setting and caption, on screen.
pub fn scale([w, h]: [u32; 2]) -> f32 {
    let h = h.max(1) as f32;
    (h / 900.).max(1.).min(h / 700.).min(w.max(1) as f32 / 480.)
}

/// The menu row under `at` (menu units, as `draw` lays out) and which side of
/// it: -1 the left third, +1 the right third, 0 the middle.
pub fn hit(size: [f32; 2], race_started: bool, lobby: bool, at: [f32; 2]) -> Option<(usize, i32)> {
    let x = (size[0] * 0.065).max(36.);
    let width = 480_f32.min(size[0] - x * 2.);
    let rows = order(race_started, lobby);
    let step = row_step(size[1], rows.len());
    let rh = (step - 5.).min(54.);
    rows.into_iter().enumerate().find_map(|(k, i)| {
        let y = 180. + k as f32 * step;
        let inside = at[0] >= x && at[0] <= x + width && at[1] >= y && at[1] <= y + rh;
        let side = if at[0] < x + width / 3. { -1 } else if at[0] > x + width * 2. / 3. { 1 } else { 0 };
        inside.then_some((i, side))
    })
}
/// Row 6, Back to lobby: under a Splitscreen Club host only.
pub const LOBBY: usize = 6;
/// Row 7, Restart race: the same track for the same people, directly under
/// Resume (house menu rule) once a race runs.
pub const RESTART: usize = 7;
/// The rows top to bottom (rules/game.luau `menu_order`): Resume once a race
/// runs, Start new race, Back to lobby under a host, then the settings.
pub fn order(race_started: bool, lobby: bool) -> Vec<usize> {
    let mut rows = if race_started { vec![0, RESTART, 1] } else { vec![1] };
    if lobby { rows.push(LOBBY); }
    rows.extend(2..6);
    rows.extend(8..=10);
    rows
}
fn row_step(height: f32, count: usize) -> f32 {
    ((height - 216.) / count as f32).clamp(34., 66.)
}
/// The loading screen while a new race builds: the logo panel and a bar.
pub fn loading(hud: &mut HudDrawList, size: [f32; 2], done: f32) {
    let [w, h] = size;
    let clip = [0., 0., w, h];
    hud.rect(clip, [0.015, 0.025, 0.045, 0.96], clip);
    let width = 480_f32.min(w * 0.8);
    let x = (w - width) * 0.5;
    let y = h * 0.5;
    super::text(hud, 95, "Loading race", [x, y - 52.], 26., clip, [220, 246, 245, 245]);
    let t = hud.text.last_mut().unwrap();
    t.width = width;
    t.align = TextAlign::Center;
    hud.rect([x, y, width, 14.], [1., 1., 1., 0.08], clip);
    hud.rect([x, y, width * done.clamp(0., 1.), 14.], [0.49, 0.91, 0.84, 0.9], clip);
    super::text(hud, 96, &format!("{}%", (done.clamp(0., 1.) * 100.).round()), [x, y + 26.], 18., clip, [125, 233, 214, 235]);
    let t = hud.text.last_mut().unwrap();
    t.width = width;
    t.align = TextAlign::Center;
}
pub fn draw(hud: &mut HudDrawList, size: [f32; 2], row: usize, r: &super::Racer) {
    let [w, h] = size;
    let clip = [0., 0., w, h];
    let first = hud.vertices.len();
    hud.rect(clip, [0.015, 0.025, 0.045, 1.], clip);
    for vertex in &mut hud.vertices[first..] {
        vertex.color[3] = 0.93 - 0.85 * (vertex.position[0] / w);
    }
    let x = (w * 0.065).max(36.);
    let width = 480_f32.min(w - x * 2.);
    static LOGO: OnceLock<Arc<Picture>> = OnceLock::new();
    let logo = LOGO.get_or_init(|| {
        Arc::new(
            render::picture::decode(
                include_bytes!("../../assets/source/assets/branding/logo.png"),
                1.,
            )
            .expect("bundled logo"),
        )
    });
    let id = HudImage(0x53524c4f474f);
    hud.provide_image(id, logo, ImageFilter::Linear);
    hud.image(
        [
            x,
            55.,
            width,
            width * logo.height as f32 / logo.width as f32,
        ],
        id,
        [0., 0., 1., 1.],
        [1.; 4],
        clip,
    );
    let labels = [
        if r.race_started {
            "Resume race"
        } else {
            "Race"
        },
        "Start new race",
        "Players",
        "World",
        "Difficulty",
        "Track seed",
        "Back to lobby",
        "Restart race",
        "Race mode",
        "Edit pilot",
        "Ship",
    ];
    let ship = r.selected_ship(r.ship_seat);
    let mode = r.preferences.values["race_mode"].as_str().unwrap_or("Party");
    let values = [
        String::new(),
        String::new(),
        r.players.to_string(),
        if r.random_biome {"RANDOM".into()} else {super::BIOMES[r.biome].to_uppercase()},
        if r.random_difficulty {"RANDOM".into()} else {super::DIFFICULTIES[r.difficulty].to_uppercase()},
        if r.random_seed {"RANDOM".into()} else {format!("{:05}", r.seed)},
        String::new(),
        String::new(),
        mode.to_uppercase(),
        format!("P{}", r.ship_seat + 1),
        ship.name().to_uppercase(),
    ];
    let rows = order(r.race_started, r.lobby());
    let step = row_step(h, rows.len());
    let rh = (step - 5.).min(54.);
    for (k, &i) in rows.iter().enumerate() {
        let y = 180. + k as f32 * step;
        let selected = i == row;
        let color = if selected {
            [0.49, 0.91, 0.84, 0.22]
        } else {
            [1., 1., 1., 0.045]
        };
        hud.rect([x, y, width, rh], color, clip);
        let border = if selected {
            [0.49, 0.91, 0.84, 0.85]
        } else {
            [1., 1., 1., 0.12]
        };
        for (a, b) in [
            ([x, y], [x + width, y]),
            ([x + width, y], [x + width, y + rh]),
            ([x + width, y + rh], [x, y + rh]),
            ([x, y + rh], [x, y]),
        ] {
            hud.line(a, b, 1., border, clip);
        }
        let y = y + (rh - 54.) * 0.5;
        if i < 2 || i == LOBBY || i == RESTART {
            super::text(
                hud,
                10 + i as u64,
                labels[i],
                [x, y + 10.],
                24.,
                clip,
                [220, 246, 245, 245],
            );
            let t = hud.text.last_mut().unwrap();
            t.width = width;
            t.align = TextAlign::Center;
        } else {
            super::text(
                hud,
                10 + i as u64,
                labels[i],
                [x + 48., y + 12.],
                20.,
                clip,
                [145, 175, 190, 230],
            );
            super::text(
                hud,
                40 + i as u64,
                &values[i],
                [x + 180., y + 10.],
                24.,
                clip,
                [215, 237, 243, 245],
            );
            for (id, glyph, at) in [
                (60 + i as u64, "‹", x + 14.),
                (70 + i as u64, "›", x + width - 30.),
            ] {
                super::text(
                    hud,
                    id,
                    glyph,
                    [at, y + 8.],
                    26.,
                    clip,
                    [125, 233, 214, 230],
                );
            }
        }
    }
    super::text(
        hud,
        90,
        match row {
            8 if mode == "Grand Prix" => "Repair strips only - No weapons or respawns",
            8 => "Custom boost, pickups and respawns",
            9 | 10 => ship.hint(),
            _ if r.random_seed => "Random track type",
            _ => spaceracer::generation::Recipe::name_for_seed(r.seed),
        },
        [x, 180. + rows.len() as f32 * step + 3.],
        18.,
        clip,
        [125, 233, 214, 235],
    );
    // Only the columns for what people here play with (both before anyone joins).
    let pads = r.devices.iter().any(|d| d.is_pad());
    let keys = r.devices.iter().any(|d| d.is_keys());
    controls(hud, [x + width + 48., 180.], w, clip, pads || !keys, keys || !pads);
}

/// One button in the controls list, drawn as the DESIGN.md glyph.
#[derive(Clone, Copy)]
enum Glyph {
    /// A face button disc: letter and fill.
    Disc(&'static str, [f32; 4]),
    /// LB / RB / LT / RT.
    Bumper(&'static str),
    /// Start / Back.
    Pill(&'static str),
    /// Left stick, moved along: (left, right, up, down).
    Stick([bool; 4]),
    /// A keyboard key.
    Key(&'static str),
    /// The word "or" between two choices.
    Or,
}
use Glyph::*;
const fn rgb(v: u32) -> [f32; 4] {
    [((v >> 16) & 255) as f32 / 255., ((v >> 8) & 255) as f32 / 255., (v & 255) as f32 / 255., 1.]
}
const RED: [f32; 4] = rgb(0xe2574c);
const BLUE: [f32; 4] = rgb(0x4a8fe7);
const YELLOW: [f32; 4] = rgb(0xf2c14e);
const BODY: [f32; 4] = rgb(0x30303f);
const EDGE: [f32; 4] = rgb(0xb4b2c8);
const KEY: [f32; 4] = rgb(0xf2f1f8);
const INK: [f32; 4] = rgb(0x0d1020);
const TEXT_SIZE: f32 = 19.;
/// Glyphs are as tall as the line they sit in: 1.4 x the text size.
const GLYPH: f32 = TEXT_SIZE * 1.4;
const ROW: f32 = 37.;
const ROWS: [(&str, &[Glyph], &[Glyph]); 8] = [
    ("Steer", &[Stick([true, true, false, false])], &[Key("A"), Key("D")]),
    ("Throttle", &[Bumper("RT"), Or, Stick([false, false, true, false])], &[Key("W")]),
    ("Brake", &[Bumper("LT"), Or, Stick([false, false, false, true])], &[Key("S")]),
    ("Boost", &[Disc("B", RED)], &[Key("Space")]),
    ("Fire", &[Disc("X", BLUE)], &[Key("R")]),
    ("Reset", &[Disc("Y", YELLOW)], &[Key("F")]),
    ("Bump", &[Bumper("LB"), Bumper("RB")], &[Key("Q"), Key("E")]),
    ("Pause", &[Pill("Start")], &[Key("Enter")]),
];
/// Centred text with no outline, for ink on a glyph or a label beside one.
fn label(hud: &mut HudDrawList, id: u64, s: &str, centre: [f32; 2], size: f32, clip: [f32; 4], color: [f32; 4], align: TextAlign) {
    let face = super::race_hud::font();
    let [width, height] = render::hud::measure(s, face, size);
    let x = match align {
        TextAlign::Center => centre[0] - width * 0.5,
        _ => centre[0],
    };
    hud.text.push(render::hud::TextRun {
        id,
        text: s.into(),
        position: [x, centre[1] - height * 0.5],
        bounds: clip,
        font_size: size,
        color: color.map(|c| (c * 255.).round() as u8),
        font: face,
        align: TextAlign::Left,
        width: width + 4.,
    });
}
/// A filled rounded rectangle (opaque colours: the corner discs overlap).
fn rounded(hud: &mut HudDrawList, [x, y, w, h]: [f32; 4], r: f32, color: [f32; 4], clip: [f32; 4]) {
    let r = r.min(w * 0.5).min(h * 0.5);
    hud.rect([x + r, y, w - 2. * r, h], color, clip);
    hud.rect([x, y + r, r, h - 2. * r], color, clip);
    hud.rect([x + w - r, y + r, r, h - 2. * r], color, clip);
    for c in [[x + r, y + r], [x + w - r, y + r], [x + r, y + h - r], [x + w - r, y + h - r]] {
        hud.circle(c, r, color, clip);
    }
}
/// Width of a glyph at the controls' size.
fn glyph_width(g: Glyph) -> f32 {
    let face = super::race_hud::font();
    match g {
        Disc(..) | Stick(_) => GLYPH,
        Bumper(t) | Pill(t) => (render::hud::measure(t, face, TEXT_SIZE * 0.72)[0] + 20.).max(GLYPH * 1.35),
        Key(t) => (render::hud::measure(t, face, TEXT_SIZE * 0.8)[0] + 18.).max(GLYPH),
        Or => render::hud::measure("or", face, TEXT_SIZE * 0.85)[0],
    }
}
/// Draws `g` with its left edge at `x`, centred on line `cy`; returns its width.
fn glyph(hud: &mut HudDrawList, id: u64, g: Glyph, x: f32, cy: f32, clip: [f32; 4]) -> f32 {
    let w = glyph_width(g);
    let top = cy - GLYPH * 0.5;
    let small = TEXT_SIZE * 0.72;
    match g {
        Disc(t, fill) => {
            hud.circle([x + w * 0.5, cy], GLYPH * 0.5, fill, clip);
            label(hud, id, t, [x + w * 0.5, cy], TEXT_SIZE * 0.78, clip, INK, TextAlign::Center);
        }
        Bumper(t) => {
            // Rounder on top, like the shoulder of the pad.
            rounded(hud, [x, top, w, GLYPH], 9., EDGE, clip);
            rounded(hud, [x + 1.5, top + 1.5, w - 3., GLYPH - 3.], 7.5, BODY, clip);
            label(hud, id, t, [x + w * 0.5, cy], small, clip, KEY, TextAlign::Center);
        }
        Pill(t) => {
            rounded(hud, [x, top + 2., w, GLYPH - 4.], GLYPH, EDGE, clip);
            rounded(hud, [x + 1.5, top + 3.5, w - 3., GLYPH - 7.], GLYPH, BODY, clip);
            label(hud, id, t, [x + w * 0.5, cy], small, clip, KEY, TextAlign::Center);
        }
        Stick(dirs) => {
            let c = [x + w * 0.5, cy];
            let r = GLYPH * 0.5 - 3.;
            hud.circle(c, r + 1.5, EDGE, clip);
            hud.circle(c, r, BODY, clip);
            hud.ring(c, r * 0.62, 1.2, EDGE, clip);
            label(hud, id, "L", c, TEXT_SIZE * 0.62, clip, KEY, TextAlign::Center);
            // A small triangle on each side the stick moves to.
            let (near, far, half) = (r + 2.5, r + 7.5, 4.);
            for (k, [dx, dy]) in [[-1., 0.], [1., 0.], [0., -1.], [0., 1.]].into_iter().enumerate() {
                if !dirs[k] {
                    continue;
                }
                let p = |along: f32, side: f32| [c[0] + dx * along - dy * side, c[1] + dy * along + dx * side];
                hud.triangle([p(far, 0.), p(near, -half), p(near, half)], KEY, clip);
            }
        }
        Key(t) => {
            rounded(hud, [x, top + 3., w, GLYPH - 3.], 6., INK, clip);
            rounded(hud, [x, top, w, GLYPH - 3.], 6., KEY, clip);
            label(hud, id, t, [x + w * 0.5, cy - 1.5], TEXT_SIZE * 0.8, clip, INK, TextAlign::Center);
        }
        Or => label(hud, id, "or", [x, cy], TEXT_SIZE * 0.85, clip, [0.57, 0.69, 0.75, 0.9], TextAlign::Left),
    }
    w
}
/// The glyphs of one binding side by side, 8 apart.
fn glyphs(hud: &mut HudDrawList, id: u64, list: &[Glyph], mut x: f32, cy: f32, clip: [f32; 4]) {
    for (k, &g) in list.iter().enumerate() {
        x += glyph(hud, id + k as u64, g, x, cy, clip) + 8.;
    }
}
fn glyphs_width(list: &[Glyph]) -> f32 {
    list.iter().map(|&g| glyph_width(g) + 8.).sum::<f32>() - 8.
}

/// The controls beside the menu, controller and keyboard, when the screen
/// is wide enough (start menus show the layout: Joep, 2026-11-25). The panel
/// top lines up with the first menu row (Joep, 2026-12-05).
fn controls(hud: &mut HudDrawList, at: [f32; 2], w: f32, clip: [f32; 4], pads: bool, keys: bool) {
    let [x, y] = at;
    let both = pads && keys;
    let (pad_w, key_w) = ROWS.iter().fold((0_f32, 0_f32), |(p, k), (_, pad, key)| (p.max(glyphs_width(pad)), k.max(glyphs_width(key))));
    let px = x + 24.;
    let heading = |t: &str| render::hud::measure(t, super::race_hud::font(), 18.)[0];
    let (pad_w, key_w) = if both { (pad_w.max(heading("Controller")), key_w.max(heading("Keyboard"))) } else { (pad_w, key_w) };
    let pad_x = px + 120.;
    let key_x = if pads { pad_x + pad_w + 32. } else { pad_x };
    let pw = key_x + if keys { key_w } else { pad_w - (key_x - pad_x) } + 24. - x;
    if w - x < pw + 20. {
        return;
    }
    // On the menu's own dark glass, edged like its rows, so it reads over the city.
    let ph = 16. + 30. + ROWS.len() as f32 * ROW + 8.;
    hud.rect([x, y, pw, ph], [0.015, 0.025, 0.045, 0.82], clip);
    let edge = [1., 1., 1., 0.12];
    for (a, b) in [([x, y], [x + pw, y]), ([x + pw, y], [x + pw, y + ph]), ([x + pw, y + ph], [x, y + ph]), ([x, y + ph], [x, y])] {
        hud.line(a, b, 1., edge, clip);
    }
    let head = [125, 233, 214, 235];
    let ty = y + 16.;
    super::text(hud, 9120, "CONTROLS", [px, ty], 18., clip, head);
    if both {
        super::text(hud, 9121, "Controller", [pad_x, ty], 18., clip, [145, 175, 190, 230]);
        super::text(hud, 9122, "Keyboard", [key_x, ty], 18., clip, [145, 175, 190, 230]);
    }
    for (i, (action, pad, key)) in ROWS.iter().enumerate() {
        let cy = y + 16. + 30. + (i as f32 + 0.5) * ROW;
        label(hud, 9130 + i as u64 * 10, action, [px, cy], TEXT_SIZE, clip, [0.6, 0.72, 0.78, 0.92], TextAlign::Left);
        if pads {
            glyphs(hud, 9131 + i as u64 * 10, pad, pad_x, cy, clip);
        }
        if keys {
            glyphs(hud, 9135 + i as u64 * 10, key, key_x, cy, clip);
        }
    }
}
