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
        Device::Keyboard => ("Keyboard", "W/S or Up/Down", "A/D or Left/Right", "Q / E"),
        Device::Pad(_) => ("Gamepad", "RT / LT", "Left stick", "LB / RB"),
    };
    let title = seat.map_or_else(|| name.to_owned(), |i| format!("P{} · {name}", i + 1));
    Guide {
        title,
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
            paint(
                draw,
                30 + 8 * i as u64 + row as u64,
                key,
                dx,
                55.0 + row as f32 * 35.0,
                column_width,
                LIGHT,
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
