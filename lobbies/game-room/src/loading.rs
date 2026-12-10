//! The host's loading screen, until the room's first frame: the icon and
//! the wordmark, the progress bar and its step, the controller card and
//! the room's QR code to join with a phone, over the room's poster and the
//! brand's two glows.
//!
//! One screen, two implementations that may not drift apart:
//! - the browser page draws it in HTML (host/web/index.html
//!   `#warp-progress`), because it shows before the engine has loaded;
//! - every native host draws it here, with the room's own components (the
//!   controller card is [`crate::card`], the bar [`paint::progress`], the
//!   panel [`paint::panel`]): the Android host (app::android's loading
//!   screen calls the painter game-room-host hands it).
//!
//! The layout follows index.html's CSS in CSS pixels ([`Screen::css`]: device
//! pixels per CSS pixel), including its short-screen rule (a phone on its
//! side: two columns). tests/loading.rs holds the page to [`PARTS`], to the
//! card's words ([`card::loading`]) and to [`JOIN_TITLE`] / [`JOIN_LINE`]:
//! a part or a word changed on one side fails until the other follows.

use crate::card;
use crate::godot::Color;
use crate::paint::{self, Canvas};
use crate::room::{AMBER, BG, DIM, NIGHT_LILAC, TEXT};
use render::hud::{HudDrawList, HudImage, TextAlign};
use render::picture::Picture;
use std::cell::RefCell;
use std::sync::{Arc, OnceLock};

/// The parts both loading screens show, as index.html marks them. Add a
/// part to both, or to neither.
pub const PARTS: &[&str] = &[
    // The icon and the Bungee wordmark.
    "class=\"brand\"",
    // The progress bar and the step under it.
    "id=\"warp-track\"",
    "id=\"warp-step\"",
    // The controller card (crate::card::loading).
    "id=\"pad-hint\" class=\"pad-card\"",
    // The room's QR code, its address and code.
    "id=\"warp-join\"",
    "id=\"warp-qr\"",
    // The soft picture of the room behind it all.
    "room-poster.jpg",
];

/// "Join with your phone", next to the room's QR code.
pub const JOIN_TITLE: &str = "Join with your phone";
/// "Scan the code, or open {host} and enter {code}".
pub const JOIN_LINE: [&str; 2] = ["Scan the code, or open", "and enter"];

/// The room a phone joins: from the cloud room's registration.
#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    /// "splitscreen.club"
    pub host: String,
    /// The room code ("K7MQ2X").
    pub code: String,
    /// The join link's QR code as the hosts render it (crate::qr reads it).
    pub qr_svg: String,
}

/// What the loading screen shows now.
#[derive(Clone, Debug)]
pub struct Screen<'a> {
    /// The screen in device pixels.
    pub size: [u32; 2],
    /// Device pixels per CSS pixel (Android's density): the page's sizes
    /// and its short-screen rule apply in CSS pixels.
    pub css: f32,
    /// The bar (None: done) and the step under it.
    pub fraction: Option<f32>,
    pub step: &'a str,
    /// Controllers connected, and players who pressed A already.
    pub pads: usize,
    pub ready: usize,
    /// This host takes a keyboard player (the card offers Enter).
    pub keyboard: bool,
    /// The room's code, once registered.
    pub join: Option<&'a Join>,
    /// The room's poster behind it (index.html: not when opened on a game).
    pub poster: bool,
    /// 0..1 through the card's nod (a tap on the screen), None: still.
    pub nod: Option<f32>,
    /// Seconds since the screen came up (the icon's bob).
    pub time: f32,
}

const ICON: HudImage = HudImage(0x10AD_0001);
const POSTER: HudImage = HudImage(0x10AD_0002);
const GLOWS: HudImage = HudImage(0x10AD_0003);

/// Draw the loading screen into `list` (its size is `screen.size`).
pub fn draw(list: &mut HudDrawList, screen: &Screen) {
    let [w, h] = screen.size;
    let mut c = Canvas::new(list, [0, 0, w, h]);
    let (wf, hf) = (w as f32, h as f32);
    let u = screen.css.max(0.5);
    // index.html's CSS, in CSS pixels.
    let (vw, vh) = (wf / u, hf / u);
    let short = vh <= 560.0 && vw / vh >= 4.0 / 3.0;

    // #warp-progress's background, then its ::before: the room, blurred, at 62 %.
    let glows = glows([w, h]);
    c.provide(GLOWS, &glows);
    c.image([0.0, 0.0, wf, hf], GLOWS, [0.0, 0.0, 1.0, 1.0], Color::WHITE);
    if screen.poster && let Some(poster) = poster() {
        c.provide(POSTER, poster);
        let r = [-24.0 * u, -24.0 * u, wf + 48.0 * u, hf + 48.0 * u];
        c.image(r, POSTER, paint::fill_uv([poster.width, poster.height], r), Color::WHITE.with_alpha(0.62));
    }

    // The parts, measured: brand, loader, card, join.
    let icon = if short { 64.0 } else { 112.0 } * u;
    let brand_gap = if short { 10.0 } else { 18.0 } * u;
    let wordmark = if short { (vw * 0.046).clamp(24.0, 44.0) } else { (vw * 0.07).clamp(34.0, 72.0) } * u;
    let brand_h = icon + brand_gap + wordmark;
    let loader_w = if short { 360.0f32.min(vw * 0.42) } else { 440.0f32.min(vw * 0.82) } * u;
    let loader_h = (10.0 + 12.0 + 15.0 * 1.5) * u;
    let column_w = if short { 380.0f32.min(vw * 0.44) } else { 440.0f32.min(vw * 0.82) } * u;
    // The card: as index.html's `.pad-card` (13/22/16 px, a 56 px icon), a
    // little smaller in the short layout.
    let card = card::loading(screen.pads, screen.ready, screen.keyboard);
    let card_scale = if short { 0.85 } else { 1.0 } * u / 1.5;
    let card_max = if short { column_w } else { 560.0f32.min(vw - 32.0) * u };
    let card_line = card_max / (card_scale * 1.5) - 116.0;
    let [card_w, card_h] = card::measure(&card, card_scale, card_line, card_max);
    let join = screen.join.map(|j| join_layout(j, column_w, u));
    // The card goes to the top-centre hint zone on a big screen (where
    // the room's card shows next), else in the column.
    let card_on_top = !short && vw > 700.0 && vh > 700.0;

    let gap = 28.0 * u;
    if short {
        // Two columns: brand over the loader left; the QR code over the card right.
        let col_gap = (vw * 0.05).clamp(24.0, 56.0) * u;
        let row = 14.0 * u;
        let left_w = loader_w.max(brand_width(wordmark));
        let right_w = column_w.max(card_w);
        let x0 = (wf - left_w - col_gap - right_w) * 0.5;
        let left_h = brand_h + row + loader_h;
        let mut y = (hf - left_h) * 0.5;
        brand(&mut c, x0 + left_w * 0.5, y, icon, brand_gap, wordmark, screen.time, u);
        y += brand_h + row;
        loader(&mut c, [x0 + (left_w - loader_w) * 0.5, y, loader_w], screen, u);
        let rx = x0 + left_w + col_gap;
        let right_h = join.as_ref().map_or(0.0, |j| j.height + row) + card_h;
        let mut y = (hf - right_h) * 0.5;
        if let Some(j) = &join { draw_join(&mut c, j, [rx, y], u); y += j.height + row; }
        card::paint(&mut c, &card, [rx, y, card_w, card_h], None, card_scale, card_line, false, screen.nod);
    } else {
        // One column, centred; the card on top or in it.
        let mut blocks = brand_h + gap + loader_h;
        if !card_on_top { blocks += gap + card_h; }
        if let Some(j) = &join { blocks += gap + j.height; }
        let mut y = (hf - blocks) * 0.5;
        brand(&mut c, wf * 0.5, y, icon, brand_gap, wordmark, screen.time, u);
        y += brand_h + gap;
        loader(&mut c, [(wf - loader_w) * 0.5, y, loader_w], screen, u);
        y += loader_h + gap;
        if card_on_top {
            card::paint(&mut c, &card, [(wf - card_w) * 0.5, 28.0 * u, card_w, card_h], None, card_scale, card_line, false, screen.nod);
        } else {
            card::paint(&mut c, &card, [(wf - card_w) * 0.5, y, card_w, card_h], None, card_scale, card_line, false, screen.nod);
            y += card_h + gap;
        }
        if let Some(j) = &join { draw_join(&mut c, j, [(wf - j.width) * 0.5, y], u); }
    }
}

/// The wordmark's width at `size`.
fn brand_width(size: f32) -> f32 {
    let face = crate::fonts::faces().wordmark;
    render::hud::measure("Splitscreen", face, size)[0] + render::hud::measure(".Club", face, size)[0]
}

/// `.brand`: the icon (bobbing, as index.html's `bob`, 2.4 s) over the
/// wordmark, "Splitscreen" amber and ".Club" lilac, centred on `cx`.
#[allow(clippy::too_many_arguments)]
fn brand(c: &mut Canvas, cx: f32, y: f32, icon: f32, gap: f32, size: f32, time: f32, u: f32) {
    let bob = (time / 2.4 * std::f32::consts::TAU).cos() * -0.5 + 0.5;
    if let Some(pic) = icon_picture() {
        c.provide(ICON, pic);
        c.image([cx - icon * 0.5, y - bob * 6.0 * u, icon, icon], ICON, [0.0, 0.0, 1.0, 1.0], Color::WHITE);
    }
    let face = crate::fonts::faces().wordmark;
    let (a, b) = ("Splitscreen", ".Club");
    let aw = render::hud::measure(a, face, size)[0];
    let x = cx - brand_width(size) * 0.5;
    // Bungee's cap height sits about 0.86 of the size under the top.
    let base = y + icon + gap + size * 0.86;
    c.text(face, [x, base], a, TextAlign::Left, -1.0, size, AMBER);
    c.text(face, [x + aw, base], b, TextAlign::Left, -1.0, size, NIGHT_LILAC);
}

/// `.loader` at `[x, y, width]`: the bar (the one progress bar) and the step.
fn loader(c: &mut Canvas, [x, y, w]: [f32; 3], screen: &Screen, u: f32) {
    paint::progress(c, [x, y, w, 10.0 * u], screen.fraction.unwrap_or(1.0), 1.0);
    let size = 15.0 * u;
    c.text(crate::fonts::faces().regular, [x, y + 22.0 * u + size * 1.1], screen.step, TextAlign::Center, w, size, DIM);
}

/// `#warp-join` laid out: the QR code's modules and the text's lines.
struct JoinLayout {
    modules: Vec<[f32; 4]>,
    lines: Vec<Vec<(String, Color)>>,
    width: f32,
    height: f32,
}

fn join_layout(join: &Join, max_w: f32, u: f32) -> JoinLayout {
    let body = crate::fonts::faces().regular;
    let text_max = max_w - 128.0 * u;
    // The muted line with the host and code in amber, wrapped by words.
    let mut words: Vec<(String, Color)> = vec![];
    words.extend(JOIN_LINE[0].split(' ').map(|w| (w.to_string(), DIM)));
    words.push((join.host.clone(), AMBER));
    words.extend(JOIN_LINE[1].split(' ').map(|w| (w.to_string(), DIM)));
    words.push((join.code.clone(), AMBER));
    let size = 14.0 * u;
    let mut lines: Vec<Vec<(String, Color)>> = vec![vec![]];
    let mut line_w = 0.0;
    for (word, color) in words {
        let ww = render::hud::measure(&format!("{word} "), body, size)[0];
        if line_w > 0.0 && line_w + ww > text_max { lines.push(vec![]); line_w = 0.0; }
        lines.last_mut().unwrap().push((word, color));
        line_w += ww;
    }
    let widest = lines.iter().map(|l| l.iter().map(|(w, _)| render::hud::measure(&format!("{w} "), body, size)[0]).sum::<f32>())
        .fold(render::hud::measure(JOIN_TITLE, crate::fonts::faces().bold, 17.0 * u)[0], f32::max);
    let text_h = 17.0 * 1.5 * u + lines.len() as f32 * 14.0 * 1.5 * u;
    JoinLayout { modules: crate::qr::modules(&join.qr_svg), lines, width: 128.0 * u + widest.min(text_max), height: (112.0 * u).max(text_h) }
}

/// `#warp-join` at `at`: the QR code on white, then the title and the line.
fn draw_join(c: &mut Canvas, j: &JoinLayout, at: [f32; 2], u: f32) {
    let qr = [at[0], at[1] + (j.height - 112.0 * u) * 0.5, 112.0 * u, 112.0 * u];
    c.style_box(qr, [12.0 * u; 4], Color::WHITE, None);
    qr_code(c, &j.modules, [qr[0] + 6.0 * u, qr[1] + 6.0 * u, 100.0 * u]);
    let (bold, body) = (crate::fonts::faces().bold, crate::fonts::faces().regular);
    let tx = at[0] + 128.0 * u;
    let text_h = 17.0 * 1.5 * u + j.lines.len() as f32 * 14.0 * 1.5 * u;
    let mut y = at[1] + (j.height - text_h) * 0.5;
    c.text(bold, [tx, y + 17.0 * 1.1 * u], JOIN_TITLE, TextAlign::Left, -1.0, 17.0 * u, TEXT);
    y += 17.0 * 1.5 * u;
    for line in &j.lines {
        let mut x = tx;
        for (word, color) in line {
            let piece = format!("{word} ");
            c.text(body, [x, y + 14.0 * 1.1 * u], &piece, TextAlign::Left, -1.0, 14.0 * u, *color);
            x += render::hud::measure(&piece, body, 14.0 * u)[0];
        }
        y += 14.0 * 1.5 * u;
    }
}

/// The QR code's dark `modules` (crate::qr, 0..1 of the SVG with its wide
/// quiet zone) in a `[x, y, side]` square, with a two-module margin as the
/// page's, each module on whole pixels so no seams show between them.
fn qr_code(c: &mut Canvas, modules: &[[f32; 4]], [x, y, side]: [f32; 3]) {
    let Some(m) = modules.iter().map(|r| r[2].min(r[3])).filter(|v| *v > 0.0).reduce(f32::min) else { return };
    let x0 = modules.iter().map(|r| r[0]).fold(f32::MAX, f32::min);
    let y0 = modules.iter().map(|r| r[1]).fold(f32::MAX, f32::min);
    let x1 = modules.iter().map(|r| r[0] + r[2]).fold(0.0, f32::max);
    let count = ((x1 - x0) / m).round() + 4.0;
    let px = side / count;
    let snap = |v: f32| v.round();
    for r in modules {
        let (i, j) = (((r[0] - x0) / m).round() + 2.0, ((r[1] - y0) / m).round() + 2.0);
        let (iw, jh) = ((r[2] / m).round(), (r[3] / m).round());
        let (l, t) = (snap(x + i * px), snap(y + j * px));
        let (rr, b) = (snap(x + (i + iw) * px), snap(y + (j + jh) * px));
        c.rect([l, t, rr - l, b - t], BG);
    }
}

/// The app icon (assets/splitscreen-club-icon.png).
fn icon_picture() -> Option<&'static Arc<Picture>> {
    static ICON: OnceLock<Option<Arc<Picture>>> = OnceLock::new();
    ICON.get_or_init(|| render::picture::decode(include_bytes!("../assets/splitscreen-club-icon.png"), 1.0).ok().map(Arc::new)).as_ref()
}

/// The room's poster (host/web/room-poster.jpg, engine/tools/room-poster.cjs),
/// an eighth of its size: drawn big with linear filtering it is as soft as
/// the page's `blur(6px)`.
fn poster() -> Option<&'static Arc<Picture>> {
    static POSTER: OnceLock<Option<Arc<Picture>>> = OnceLock::new();
    POSTER.get_or_init(|| {
        let full = render::picture::decode(include_bytes!("../host/web/room-poster.jpg"), 1.0).ok()?;
        let k = 8;
        let (w, h) = (full.width / k, full.height / k);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 4];
                for dy in 0..k {
                    for dx in 0..k {
                        let i = (((y * k + dy) * full.width + x * k + dx) * 4) as usize;
                        for ch in 0..4 { sum[ch] += full.rgba[i + ch] as u32; }
                    }
                }
                let o = ((y * w + x) * 4) as usize;
                for ch in 0..4 { rgba[o + ch] = (sum[ch] / (k * k)) as u8; }
            }
        }
        // A touch more colour, as the page's `saturate(1.1)`.
        for p in rgba.chunks_mut(4) {
            let grey = (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0;
            for ch in p.iter_mut().take(3) { *ch = (grey + (*ch as f32 - grey) * 1.1).round().clamp(0.0, 255.0) as u8; }
        }
        Picture::new(w, h, rgba).ok().map(Arc::new)
    }).as_ref()
}

thread_local! {
    static GLOWS_AT: RefCell<Option<([u32; 2], Arc<Picture>)>> = const { RefCell::new(None) };
}

/// The page's background at `[w, h]`, made once per size:
/// `radial-gradient(60% 50% at 30% 35%, rgba(255,180,84,.16), transparent 70%)`
/// over `radial-gradient(55% 50% at 72% 65%, rgba(167,139,250,.18), transparent 70%)`
/// over #0d1020, in sRGB like a browser, dithered by a pixel hash so the
/// 8-bit steps of so dark a gradient don't show as rings.
fn glows([w, h]: [u32; 2]) -> Arc<Picture> {
    if let Some(p) = GLOWS_AT.with(|g| g.borrow().as_ref().filter(|(s, _)| *s == [w, h]).map(|(_, p)| p.clone())) { return p; }
    let (wf, hf) = (w as f32, h as f32);
    let glows = [([0.30, 0.35], [0.60, 0.50], [255.0, 180.0, 84.0], 0.16), ([0.72, 0.65], [0.55, 0.50], [167.0, 139.0, 250.0], 0.18)];
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut c = [13.0f32, 16.0, 32.0];
            // The violet first: CSS paints the first gradient on top.
            for (at, radius, col, alpha) in glows.iter().rev() {
                let dx = (x as f32 + 0.5 - at[0] * wf) / (radius[0] * wf);
                let dy = (y as f32 + 0.5 - at[1] * hf) / (radius[1] * hf);
                let a = alpha * (1.0 - (dx * dx + dy * dy).sqrt() / 0.7).max(0.0);
                for k in 0..3 { c[k] += (col[k] - c[k]) * a; }
            }
            // Triangular noise of one step, from a hash of the pixel.
            let mut n = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
            n ^= n >> 15; n = n.wrapping_mul(0x2C1B_3C6D); n ^= n >> 12;
            let dither = ((n & 0xffff) as f32 + ((n >> 16) & 0xffff) as f32) / 65535.0 - 1.0;
            let i = ((y * w + x) * 4) as usize;
            for k in 0..3 { rgba[i + k] = (c[k] + dither).round().clamp(0.0, 255.0) as u8; }
            rgba[i + 3] = 255;
        }
    }
    let p = Arc::new(Picture { width: w.max(1), height: h.max(1), rgba });
    GLOWS_AT.with(|g| *g.borrow_mut() = Some(([w, h], p.clone())));
    p
}
