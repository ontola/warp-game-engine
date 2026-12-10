use app::{Device, key_label};
use render::hud::{FontFace, HudDrawList, TextAlign, TextRun};

pub(crate) const LIGHT: [u8; 4] = [248, 249, 246, 255];
const MUTED: [u8; 4] = [206, 214, 221, 255];
pub(crate) const AMBER: [u8; 4] = [255, 203, 114, 255];
pub(crate) const PANEL: [f32; 4] = [0.025, 0.032, 0.045, 0.92];

pub(crate) fn label(
    draw: &mut HudDrawList,
    id: u64,
    text: impl Into<String>,
    rect: [f32; 4],
    size: f32,
    color: [u8; 4],
    align: TextAlign,
) {
    draw.text.push(TextRun {
        id,
        text: text.into(),
        position: [rect[0], rect[1]],
        bounds: rect,
        width: rect[2],
        font: FontFace::Body,
        font_size: size,
        color,
        align,
    });
}

pub(crate) struct Guide {
    title: String,
    /// Pad glyphs (discs, bumpers, stick) instead of keycaps.
    pad: bool,
    pedals: &'static str,
    steer: &'static str,
    handbrake: &'static str,
    recover: &'static str,
    pub(crate) camera: &'static str,
    pub(crate) shift: &'static str,
    pub(crate) menu: &'static str,
}

impl Guide {
    fn keys(&self) -> [&'static str; 7] {
        [
            self.pedals,
            self.steer,
            self.handbrake,
            self.recover,
            self.camera,
            self.shift,
            self.menu,
        ]
    }
}

const ACTIONS: [&str; 7] = [
    "Gas / brake",
    "Steer",
    "Handbrake",
    "Recover",
    "Camera",
    "Shift down / up",
    "Menu",
];

pub(crate) fn guide(device: Device, seat: Option<usize>) -> Guide {
    let (name, pedals, steer, shift) = match device {
        Device::KeyHalf(0) => ("Left keys", "W / S", "A / D", "Automatic"),
        Device::KeyHalf(_) => ("Right keys", "Up / Down", "Left / Right", "Automatic"),
        Device::Keyboard => (
            "Keyboard",
            "W / S or Up / Down",
            "A / D or Left / Right",
            "Q / E",
        ),
        Device::Pad(_) => ("Gamepad", "RT / LT", "Left stick", "LB / RB"),
    };
    let title = seat.map_or_else(|| name.to_owned(), |i| format!("P{} · {name}", i + 1));
    Guide {
        title,
        pad: matches!(device, Device::Pad(_)),
        pedals,
        steer,
        handbrake: key_label(device, "a").unwrap_or("A"),
        recover: key_label(device, "x").unwrap_or("X"),
        camera: key_label(device, "y").unwrap_or("Y"),
        shift,
        menu: key_label(device, "start").unwrap_or("Start"),
    }
}

pub(crate) fn table_height() -> f32 {
    70.0 + ACTIONS.len() as f32 * 35.0
}

pub(crate) fn table(draw: &mut HudDrawList, x: f32, y: f32, s: f32, guides: &[Guide]) {
    let [w, h] = draw.size.map(|v| v as f32);
    let width = 560.0 * s;
    let guide_height = table_height() * s;
    let rect = [x, y, width, guide_height];
    draw.rect(rect, PANEL, [0.0, 0.0, w, h]);
    let paint = |draw: &mut HudDrawList, id, text: &str, dx, dy, cell_w, color| {
        label(
            draw,
            1000 + id,
            text,
            [x + dx * s, y + dy * s, cell_w * s, 34.0 * s],
            23.0 * s,
            color,
            TextAlign::Left,
        );
    };
    paint(draw, 0, "Controls", 18.0, 12.0, 160.0, AMBER);
    let column_width = 370.0 / guides.len() as f32;
    for (i, guide) in guides.iter().enumerate() {
        let dx = 182.0 + i as f32 * column_width;
        paint(
            draw,
            1 + i as u64,
            &guide.title,
            dx,
            12.0,
            column_width,
            LIGHT,
        );
        for (row, key) in guide.keys().iter().enumerate() {
            let mut keys = Keys {
                draw,
                id: 2000 + (8 * i as u64 + row as u64) * 16,
                clip: [0.0, 0.0, w, h],
            };
            keys.row(
                key,
                guide.pad,
                [x + dx * s, y + (55.0 + row as f32 * 35.0 + 15.0) * s],
                19.0 * s,
                (column_width - 6.0) * s,
            );
        }
    }
    for (row, action) in ACTIONS.iter().enumerate() {
        paint(
            draw,
            10 + row as u64,
            action,
            18.0,
            55.0 + row as f32 * 35.0,
            155.0,
            MUTED,
        );
    }
}

/// Buttons as the house glyphs (lobbies/game-room/DESIGN.md "Controller
/// and key glyphs") in the HUD: keycaps for keyboards; discs, bumpers,
/// pills and sticks for pads. Never a button as a word (Joep: the menu
/// should show the physical key or button of the device you play with).
pub(crate) struct Keys<'a> {
    pub(crate) draw: &'a mut HudDrawList,
    /// The first text id; each glyph label takes the next one.
    pub(crate) id: u64,
    pub(crate) clip: [f32; 4],
}

fn hex(v: u32, alpha: f32) -> [f32; 4] {
    [
        (v >> 16) as f32 / 255.0,
        ((v >> 8) & 255) as f32 / 255.0,
        (v & 255) as f32 / 255.0,
        alpha,
    ]
}

const INK: [u8; 4] = [11, 11, 18, 255];
/// Glyphs stay a touch translucent: the pause menu leaves the world visible.
const SOLID: f32 = 0.97;

/// A pad's face button disc colour (Xbox layout).
fn face(key: &str) -> Option<u32> {
    Some(match key {
        "A" => 0x3ddc97,
        "B" => 0xe2574c,
        "X" => 0x4a8fe7,
        "Y" => 0xf2c14e,
        _ => return None,
    })
}

fn rounded(r: [f32; 4], radius: f32) -> Vec<[f32; 2]> {
    let radius = radius.min(r[2] * 0.5).min(r[3] * 0.5);
    let corners = [
        [r[0] + r[2] - radius, r[1] + r[3] - radius, 0.0],
        [r[0] + radius, r[1] + r[3] - radius, 0.5],
        [r[0] + radius, r[1] + radius, 1.0],
        [r[0] + r[2] - radius, r[1] + radius, 1.5],
    ];
    let mut points = Vec::with_capacity(28);
    for [cx, cy, start] in corners {
        for k in 0..=6 {
            let a = (start + k as f32 / 12.0) * std::f32::consts::PI;
            points.push([cx + a.cos() * radius, cy + a.sin() * radius]);
        }
    }
    points
}

impl Keys<'_> {
    fn plate(&mut self, r: [f32; 4], radius: f32, color: [f32; 4]) {
        let points = rounded(r, radius);
        self.draw.smooth_polygon(&points, color, self.clip);
    }

    fn word(&mut self, text: &str, left: f32, mid: f32, width: f32, size: f32, color: [u8; 4]) {
        let id = self.id;
        self.id += 1;
        self.draw.text.push(TextRun {
            id,
            text: text.into(),
            position: [left, mid - 0.62 * size],
            bounds: self.clip,
            width,
            font: FontFace::Body,
            font_size: size,
            color,
            align: TextAlign::Center,
        });
    }

    /// How wide [`Self::glyph`] draws `key` for text `size`.
    pub(crate) fn width(key: &str, pad: bool, size: f32) -> f32 {
        let h = 1.4 * size;
        if pad {
            return match key {
                "A" | "B" | "X" | "Y" => h,
                "Left stick" | "Right stick" => h * 1.5,
                _ => render::hud::measure(key, FontFace::Body, 0.62 * h)[0] + 0.8 * h,
            };
        }
        if arrow(key).is_some() {
            return h;
        }
        (render::hud::measure(key, FontFace::Body, 0.62 * h)[0] + 0.55 * h).max(h)
    }

    /// One glyph with its left edge at `left`, centred on `mid`.
    pub(crate) fn glyph(&mut self, key: &str, pad: bool, left: f32, mid: f32, size: f32) -> f32 {
        let h = 1.4 * size;
        let w = Self::width(key, pad, size);
        let top = mid - h * 0.5;
        let edge = hex(0xb4b2c8, SOLID);
        let body = hex(0x30303f, SOLID);
        let light = [242, 241, 248, 255];
        if pad {
            if let Some(fill) = face(key) {
                let c = [left + h * 0.5, mid];
                self.draw
                    .circle(c, h * 0.5 + 1.0, [0.01, 0.03, 0.06, 0.6], self.clip);
                self.draw.circle(c, h * 0.5, hex(fill, SOLID), self.clip);
                self.word(key, left, mid, h, 0.72 * h, INK);
            } else if key.ends_with("stick") {
                // A top view of the stick: rim, cap ring, letter, and the
                // two ways it steers.
                let r = h * 0.5;
                let c = [left + w * 0.5, mid];
                self.draw.circle(c, r + 1.5, edge, self.clip);
                self.draw.circle(c, r, body, self.clip);
                self.draw
                    .ring(c, r * 0.62, (r * 0.08).max(1.0), edge, self.clip);
                self.word(&key[..1], c[0] - r, mid, 2.0 * r, 0.55 * h, light);
                for side in [-1.0f32, 1.0] {
                    let tip = c[0] + side * (w * 0.5);
                    let base = c[0] + side * (r + 0.12 * h);
                    self.draw.triangle(
                        [[tip, mid], [base, mid - 0.16 * h], [base, mid + 0.16 * h]],
                        edge,
                        self.clip,
                    );
                }
            } else {
                // Bumpers and triggers: a rounded block; Start and Back: a pill.
                let radius = if matches!(key, "Start" | "Back") {
                    h * 0.5
                } else {
                    h * 0.28
                };
                self.plate(
                    [left - 1.5, top - 1.5, w + 3.0, h + 3.0],
                    radius + 1.5,
                    edge,
                );
                self.plate([left, top, w, h], radius, body);
                self.word(key, left, mid, w, 0.62 * h, light);
            }
            return w;
        }
        // A keycap: a light key on a dark shadow.
        let radius = h * 0.22;
        self.plate([left, top + h * 0.1, w, h], radius, hex(0x0b0b12, SOLID));
        self.plate([left, top, w, h], radius, hex(0xf2f1f8, SOLID));
        if let Some(angle) = arrow(key) {
            let c = [left + w * 0.5, mid];
            let (sin, cos) = angle.sin_cos();
            let at = |x: f32, y: f32| [c[0] + x * cos - y * sin, c[1] + x * sin + y * cos];
            let k = h * 0.22;
            self.draw.triangle(
                [at(k, 0.0), at(-k * 0.7, -k), at(-k * 0.7, k)],
                hex(0x0b0b12, SOLID),
                self.clip,
            );
        } else {
            self.word(key, left, mid, w, 0.62 * h, INK);
        }
        w
    }

    /// A cell such as "W / S or Up / Down" or "RT / LT": the keys as
    /// glyphs side by side, alternatives a little further apart. Words
    /// that are no button ("Automatic") stay text. Returns the width.
    pub(crate) fn row(
        &mut self,
        cell: &str,
        pad: bool,
        at: [f32; 2],
        size: f32,
        max_width: f32,
    ) -> f32 {
        let mut x = at[0];
        for (n, alternative) in cell.split(" or ").enumerate() {
            if n > 0 {
                x += 0.55 * size;
            }
            for (k, key) in alternative.split(" / ").enumerate() {
                let key = key.trim();
                if k > 0 {
                    x += 0.22 * size;
                }
                if !is_button(key) {
                    let width = render::hud::measure(key, FontFace::Body, size * 1.2)[0];
                    let id = self.id;
                    self.id += 1;
                    self.draw.text.push(TextRun {
                        id,
                        text: key.into(),
                        position: [x, at[1] - 0.62 * size * 1.2],
                        bounds: self.clip,
                        width: width.max(1.0),
                        font: FontFace::Body,
                        font_size: size * 1.2,
                        color: LIGHT,
                        align: TextAlign::Left,
                    });
                    x += width;
                    continue;
                }
                if x + Self::width(key, pad, size) > at[0] + max_width + 0.5 {
                    return x - at[0];
                }
                x += self.glyph(key, pad, x, at[1], size);
            }
        }
        x - at[0]
    }
}

fn arrow(key: &str) -> Option<f32> {
    use std::f32::consts::FRAC_PI_2;
    Some(match key {
        "Right" => 0.0,
        "Down" => FRAC_PI_2,
        "Left" => 2.0 * FRAC_PI_2,
        "Up" => 3.0 * FRAC_PI_2,
        _ => return None,
    })
}

fn is_button(key: &str) -> bool {
    !key.is_empty() && key != "Automatic"
}
