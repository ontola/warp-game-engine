//! The Luau game API: the `world`, `fx`, `players`, `camera`, `sound`, `hud`,
//! `sky`, `light`, `random` and `game` tables every module sees. Documented for
//! game authors in `starter/types.d.luau` and engine/docs/warp-cli.md.
//!
//! The functions share one [`Core`] (the world, sounds, cameras, HUD and
//! random generator) behind a mutex. The game never holds the lock while
//! Luau runs, so a hook can call any function.
//!
//! Determinism: everything that changes the game (spawning, moving,
//! removing, random numbers, sounds) is refused inside `draw`, which runs a
//! variable number of times per tick (never, in a headless script, unless
//! a frame is captured). Cameras, the HUD, the sky and the light may be set
//! anywhere.
use crate::sky::SkyChoice;
use crate::sounds::SoundOut;
use crate::world::{Burst, Entity, Filter, Look, RingFx, Shape, Spawn, Wire, World};
use glam::Vec3;
use render::hud::{FontFace, TextAlign};
use script::mlua::{self, Lua, Table, Value, Vector};
use std::sync::{Arc, Mutex, MutexGuard};

/// A HUD font by name: "body", "title" or one of the game's own (game.toml `fonts`).
fn font_named(c: &Core, name: &str) -> mlua::Result<FontFace> {
    match name {
        "body" => Ok(FontFace::Body),
        "title" => Ok(FontFace::Title),
        _ => c.fonts.get(name).copied().ok_or_else(|| rt(format!("font {name:?}: body, title or a name from game.toml fonts"))),
    }
}

/// A local player's camera. `fov` is vertical, in degrees; `near` is the
/// near clip plane in metres (default 0.05).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam { pub pos: Vec3, pub target: Vec3, pub fov: f32, pub near: f32 }

impl Cam {
    /// `self` drawn `alpha` (0..1) of the way to `to`; a jump snaps.
    pub fn towards(&self, to: &Cam, alpha: f32) -> Cam {
        if self.pos.distance(to.pos) > 4.0 { return *to; }
        // Interpolate the displacement so a fixed eye or target stays bit-exact.
        Cam { pos: self.pos + (to.pos - self.pos) * alpha,
            target: self.target + (to.target - self.target) * alpha,
            fov: self.fov + (to.fov - self.fov) * alpha, near: to.near }
    }
}

impl Default for Cam {
    fn default() -> Self { Cam { pos: Vec3::new(0.0, 6.0, 12.0), target: Vec3::new(0.0, 1.0, 0.0), fov: 60.0, near: 0.05 } }
}

/// A view's optional thin-lens depth of field, set with `camera.set`
/// (`f_stop`, `focus`, `film`). `f_stop` 0 (the default) keeps it off.
/// Kept apart from `Cam` so online camera packets stay unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens { pub f_stop: f32, pub focus: f32, pub film: f32 }

impl Default for Lens {
    fn default() -> Self { Lens { f_stop: 0.0, focus: 0.0, film: 24.0 } }
}

impl Lens {
    pub fn settings(&self) -> render::depth_of_field::Settings {
        render::depth_of_field::Settings { f_stop: self.f_stop, focus_m: self.focus, sensor_mm: self.film, ..Default::default() }
    }
}

#[derive(Clone, Debug)]
pub enum HudItem {
    /// `outline`: a stroke of that many pixels around the letters in `ink` (0: none).
    Text { text: String, pos: [f32; 2], size: f32, color: [f32; 4], align: TextAlign, width: f32, outline: f32, ink: [f32; 4], font: FontFace },
    /// `radius`: rounded corners of that many pixels (0: square). Below 0:
    /// one tile of a mosaic (a face), drawn without soft edges when turned
    /// so neighbours leave no seams.
    Box { rect: [f32; 4], color: [f32; 4], radius: f32 },
    Circle { center: [f32; 2], radius: f32, color: [f32; 4] },
    /// A convex outline or a star whose vertex average sees the whole boundary.
    Polygon { points: Vec<[f32; 2]>, color: [f32; 4] },
    /// Everything after this is turned `angle` radians (clockwise) and
    /// scaled around `pivot`, until the next one (`hud.tilt`).
    Tilt { pivot: [f32; 2], angle: f32, scale: f32 },
}

/// The device player `i` plays on, when a host seated them on one
/// ([`app::seat_device`]); None: a pad, or unknown (draw pad glyphs).
fn player_device(c: &Core, i: usize) -> Option<app::Device> { c.roster.get(i)?.seat.and_then(app::seat_device) }

/// A player argument: an id, a player table, or nil (the first player).
fn player_arg(c: &Core, p: &Value) -> mlua::Result<usize> {
    match p {
        Value::Nil => player(c, None),
        Value::Table(t) => player(c, Some(t.raw_get::<i64>("id")?)),
        v => player(c, Some(number(v, "player")? as i64)),
    }
}

/// Pad glyph colours (lobbies/game-room/DESIGN.md "Controller and key glyphs").
fn glyph_fill(button: &str) -> Option<[f32; 4]> {
    let hex = |h: u32| [((h >> 16) & 255) as f32 / 255.0, ((h >> 8) & 255) as f32 / 255.0, (h & 255) as f32 / 255.0, 1.0];
    Some(match button.to_ascii_lowercase().as_str() {
        "a" | "south" | "jump" => hex(0x3ddc97), "b" | "east" => hex(0xe2574c), "x" | "west" => hex(0x4a8fe7), "y" | "north" => hex(0xf2c14e),
        _ => return None,
    })
}

/// The letter on a pad glyph.
fn pad_letter(button: &str) -> String {
    match button.to_ascii_lowercase().as_str() {
        "south" | "jump" => "A".into(), "east" => "B".into(), "west" => "X".into(), "north" => "Y".into(),
        "left_shoulder" => "LB".into(), "right_shoulder" => "RB".into(), "left_trigger" | "aim" => "LT".into(), "right_trigger" | "fire" => "RT".into(),
        "select" => "Back".into(), "move" => "Stick".into(), other => other.to_ascii_uppercase(),
    }
}

/// A rounded box.
fn rounded(hud: &mut Vec<HudItem>, r: [f32; 4], radius: f32, color: [f32; 4]) {
    hud.push(HudItem::Box { rect: r, color, radius: radius.min(r[2] / 2.0).min(r[3] / 2.0).max(0.0) });
}

/// Pad button `button` as player `i` presses it, `size` pixels high with
/// its top left at `x, y`: a coloured disc (A B X Y), a grey pill, or on a
/// keyboard the key's light cap. Returns its width.
fn draw_button(c: &mut Core, i: usize, button: &str, x: f32, y: f32, size: f32, alpha: f32) -> f32 {
    const INK: [f32; 4] = [0.051, 0.063, 0.125, 1.0];
    let key = player_device(c, i).and_then(|d| app::key_label(d, button));
    let (label, fill, round) = match key {
        Some(k) => (k.to_string(), [0.949, 0.945, 0.973, 1.0], size * 0.22),
        None => match glyph_fill(button) {
            Some(f) => (pad_letter(button), f, size / 2.0),
            None => (pad_letter(button), [0.188, 0.188, 0.247, 1.0], size / 2.0),
        },
    };
    let fs = (size * if label.chars().count() > 2 { 0.42 } else { 0.56 }).max(4.0);
    let text_w = render::hud::measure(&label, render::hud::FontFace::Body, fs)[0];
    let w = if key.is_none() && glyph_fill(button).is_some() { size } else { (text_w + size * 0.6).max(size) };
    let ink = if key.is_some() || glyph_fill(button).is_some() { INK } else { [0.933, 0.941, 0.988, 1.0] };
    let a = |mut col: [f32; 4]| { col[3] *= alpha; col };
    let (fill, ink) = (a(fill), a(ink));
    if key.is_some() { rounded(&mut c.hud, [x, y + size * 0.1, w, size], round, a([0.0, 0.0, 0.0, 0.55])); }
    if w <= size + 0.5 && round >= size / 2.0 - 0.01 { c.hud.push(HudItem::Circle { center: [x + w / 2.0, y + size / 2.0], radius: size / 2.0, color: fill }); }
    else { rounded(&mut c.hud, [x, y, w, size], round, fill); }
    c.hud.push(HudItem::Text { text: label, pos: [x, y + (size - fs * 1.25) / 2.0], size: fs, color: ink, align: TextAlign::Center, width: w, outline: 0.0, ink: [0.0; 4], font: FontFace::Body });
    w
}

/// The start menu's controls panel (a game's `controls` export): under
/// the menu from `top`, one column per person by couch, their name, then a
/// row per (button, what it does) with that person's own glyph or key.
/// Returns where the free space under the list starts.
pub fn draw_controls(c: &mut Core, rows: &[(String, String)], top: f32, size: [u32; 2]) -> f32 {
    let people: Vec<usize> = couch_order(&c.roster).into_iter().filter(|&i| !c.roster[i].bot).collect();
    if people.is_empty() || rows.is_empty() { return top; }
    let k = (size[1] as f32 / 720.0).max(0.5) * crate::ui_scale();
    let w = size[0] as f32;
    const AMBER: [f32; 4] = [1.0, 0.706, 0.329, 1.0];
    const TEXT: [f32; 4] = [0.933, 0.941, 0.988, 1.0];
    let y0 = top + 30.0 * k;
    c.hud.push(HudItem::Text { text: "CONTROLS".into(), pos: [0.0, y0], size: 16.0 * k, color: AMBER, align: TextAlign::Center, width: w, outline: 0.0, ink: [0.0; 4], font: FontFace::Body });
    let colw = (260.0 * k).min(w / people.len() as f32);
    let left = w / 2.0 - colw * people.len() as f32 / 2.0;
    for (n, &i) in people.iter().enumerate() {
        let x = left + n as f32 * colw + 30.0 * k;
        let mut y = y0 + 34.0 * k;
        let p = &c.roster[i];
        let (name, col) = (p.name.clone(), [p.color[0], p.color[1], p.color[2], 1.0]);
        c.hud.push(HudItem::Text { text: name, pos: [x, y], size: 20.0 * k, color: col, align: TextAlign::Left, width: -1.0, outline: 0.0, ink: [0.0; 4], font: FontFace::Body });
        y += 36.0 * k;
        for (button, label) in rows {
            let bw = draw_button(c, i, button, x, y, 30.0 * k, 1.0);
            c.hud.push(HudItem::Text { text: label.clone(), pos: [x + bw + 12.0 * k, y + 4.0 * k], size: 19.0 * k, color: TEXT, align: TextAlign::Left, width: -1.0, outline: 0.0, ink: [0.0; 4], font: FontFace::Body });
            y += 40.0 * k;
        }
    }
    y0 + (70.0 + 40.0 * rows.len() as f32 + 10.0) * k
}

/// Colours for players without one (Splitscreen Club gives its own).
pub const PLAYER_COLORS: [[f32; 3]; 4] = [[0.91, 0.33, 0.25], [0.25, 0.56, 0.91], [0.95, 0.76, 0.19], [0.31, 0.75, 0.35]];

/// One player of the game: a person on a controller or a bot the scripts
/// drive. Ids are stable for the session and never reused, so a player
/// who leaves does not renumber the others.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub id: u32,
    pub name: String,
    /// sRGB 0..1.
    pub color: [f32; 3],
    pub bot: bool,
    /// The Splitscreen Club seat, when a party host seated this player.
    pub seat: Option<usize>,
    /// Couch position from the lobby (0 is leftmost), when known.
    pub couch: Option<i64>,
    pub cam: Cam,
    /// The camera at the start of the current tick: frames between ticks
    /// are drawn from here towards `cam` (smooth at 120 Hz on a 60 Hz tick).
    pub cam_prev: Cam,
    /// Depth of field for this player's view (cutscenes, photo modes).
    pub lens: Lens,
    /// The split-screen view this player looks through (people only).
    pub view: Option<usize>,
    /// The Splitscreen Club face (`hud.face`): its sources and the composed art.
    pub face_src: (String, String, [f32; 3]),
    pub face: Option<std::sync::Arc<crate::face::Face>>,
    /// The online couch (follower) this person sits on; None: this couch.
    pub remote: Option<u64>,
    /// The Splitscreen Club profile on the seat: where its phone screen's
    /// messages come from and go to. Empty for bots and without a host.
    pub profile: String,
    /// Phone screens of this player open now (a phone can open the page twice).
    pub phones: u32,
}

impl Player {
    pub fn new(id: u32, name: String, color: Option<[f32; 3]>, bot: bool) -> Self {
        Player { id, name, color: color.unwrap_or(PLAYER_COLORS[(id as usize - 1) % 4]), bot, seat: None, couch: None, cam: Cam::default(), cam_prev: Cam::default(), lens: Lens::default(), view: None, face_src: Default::default(), face: None, remote: None, profile: String::new(), phones: 0 }
    }

    /// Notify the game even if only the artwork or the rim changed.
    pub fn set_face(&mut self, skin: &str, art: &str) -> bool {
        let (old_skin, old_art, rim) = &self.face_src;
        if self.face.is_some() && old_skin == skin && old_art == art && *rim == self.color { return false; }
        self.face = Some(std::sync::Arc::new(crate::face::compose(art, skin, self.color)));
        self.face_src = (skin.to_owned(), art.to_owned(), self.color);
        true
    }

    /// The picture on things in the world: a bot has one too.
    pub(crate) fn picture(&mut self) -> Option<std::sync::Arc<crate::face::Face>> {
        if !self.bot { return self.portrait(); }
        if self.face.is_none() || self.face_src.2 != self.color {
            self.face = Some(std::sync::Arc::new(crate::face::bot(self.color)));
            self.face_src.2 = self.color;
        }
        self.face.clone()
    }

    fn portrait(&mut self) -> Option<std::sync::Arc<crate::face::Face>> {
        if self.bot { return None; }
        if self.face.is_none() { self.set_face("", ""); }
        self.face.clone()
    }
}

/// What the scripts asked of the party host this tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Requests {
    pub finish: bool,
    pub logs: Vec<String>,
    /// (player id, weak, strong, seconds)
    pub rumble: Vec<(u32, f64, f64, f64)>,
}

/// What `light.set` overrides on top of the sky's light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LightOverride {
    pub sun: Option<Vec3>,
    pub sun_lux: Option<f32>,
    pub sky_lux: Option<f32>,
    /// Metres of sun shadow on the low tier.
    pub low_shadows: Option<f32>,
    /// Centre and radius where sun shadows stay the same wherever the cameras are.
    pub shadow_area: Option<(Vec3, f32)>,
    pub reflections: Option<bool>,
    pub ev100: Option<f32>,
    /// `exposure = "auto"` and its tuning: the camera adapts like an eye.
    pub auto: Option<render::AutoExposure>,
    pub fog: [Option<f32>; 3],
    /// Native aerial perspective and clouds, shared by every camera (`sky.clouds`).
    pub sky_volume: Option<render::sky_volume::SkyVolume>,
}

/// The look after the scene is lit (`post.set`): bloom and the tone pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Post {
    /// Glow strength, 0 (the renderer's faint default) to 2.
    pub bloom: Option<f32>,
    /// Blur rounds, 1 (a tight halo) to 6 (a wide soft glow).
    pub bloom_radius: u32,
    /// Exposed brightness where the glow starts.
    pub bloom_threshold: f32,
    /// Wide (Godot-style screen glow, from the far blur rounds) or tight
    /// (an added halo hugging what glows: neon lines).
    pub bloom_wide: bool,
    pub contrast: f32,
    pub saturation: f32,
    pub vignette: f32,
    pub grain: f32,
    pub aberration: f32,
}

impl Default for Post {
    fn default() -> Self { Post { bloom: None, bloom_radius: 4, bloom_threshold: 1.0, bloom_wide: true, contrast: 1.0, saturation: 1.0, vignette: 0.0, grain: 0.0, aberration: 0.0 } }
}

/// A coloured point light (`lights.set`): no shadows, it lights what is near.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp { pub pos: Vec3, pub color: [f32; 3], pub intensity: f32, pub range: f32 }

pub const MAX_LAMPS: usize = render::headlights::MAX_LOCAL_LIGHTS;

/// A spotlight that casts shadows (`lights.spots`): torches, headlights,
/// a lamp over a door. `angle` is the outer half-angle in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot { pub parent: Option<u32>, pub pos: Vec3, pub dir: Vec3, pub color: [f32; 3], pub intensity: f32, pub range: f32, pub angle: f32, pub inner: f32 }

pub const MAX_SPOTS: usize = render::headlights::MAX_LIGHTS;

/// Which hook is running: `draw` may not change the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase { Sim, Draw }

/// A small seeded generator (SplitMix64): the same seed gives the same
/// numbers on every machine.
#[derive(Clone, Copy, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in [0, 1).
    pub fn float(&mut self) -> f64 { (self.next() >> 11) as f64 / (1u64 << 53) as f64 }
}

pub struct Core {
    /// How far the frame being drawn is between the last two ticks (0..1).
    pub(crate) draw_alpha: f32,
    pub(crate) storage: Option<crate::storage::Storage>,
    pub world: World,
    /// Grown plants (`plants.grow`), attached to the scene on the next frame.
    pub plants: crate::plants::Plants,
    /// Falling-sand cells (`cells`), when the game sets them up.
    pub cells: crate::cells::Cells,
    pub sounds: SoundOut,
    /// Every player, people first in view order, then bots.
    pub roster: Vec<Player>,
    /// The HUD of the frame being drawn (cleared before `draw`).
    pub hud: Vec<HudItem>,
    /// Output size and each player's view rectangle (x, y, w, h), in pixels.
    pub screen: [u32; 2],
    pub views: Vec<[f32; 4]>,
    pub rng: Rng,
    /// True for a live round using a host-generated seed.
    pub(crate) fresh: bool,
    pub sky: SkyChoice,
    pub light: LightOverride,
    pub post: Post,
    pub lamps: Vec<Lamp>,
    pub(crate) rooms: crate::room_scene::RoomScene,
    pub spots: Vec<Spot>,
    /// Rigid poses for lamp owners that may be drawn from a slotless pivot.
    pub(crate) prev_spot_parents: Vec<(u32, (glam::Quat, Vec3), bool)>,
    /// Warp Humans (game.toml `[humans.NAME]` pools).
    pub humans: crate::humans::Humans,
    pub tick: u64,
    pub tick_rate: f32,
    pub title: String,
    pub requests: Requests,
    /// One shared view (game.toml `split = false`): every camera call is the viewer's.
    pub shared_view: bool,
    pub phase: Phase,
    /// The game's start-menu options as chosen: (id, value). They outlive a
    /// restart, like the computer players.
    pub options: Vec<(String, String)>,
    /// The mouse pointer in HUD pixels (None: off the window or never
    /// seen), how often it has moved, and whether the game wants the
    /// system pointer drawn as a crosshair (`hud.pointer`, `hud.crosshair`).
    pub pointer: Option<[f32; 2]>,
    pub pointer_moves: u64,
    pub crosshair: bool,
    /// `phone.send` this tick: (player id or every phone, data), for the party host.
    pub phone_out: Vec<(Option<u32>, serde_json::Value)>,
    /// Messages sent to phones since the game loaded (for tests and `state`).
    pub phone_sent: u64,
    /// The last few messages per phone (`None` = every phone), newest last.
    pub phone_last: Vec<(Option<u32>, serde_json::Value)>,
    /// The host's values for the game's declared `settings` (`game.setting`).
    pub settings: Vec<(String, serde_json::Value)>,
    /// The game's own HUD fonts by name (game.toml `fonts`).
    pub fonts: std::collections::BTreeMap<String, FontFace>,
    /// The beat of the host's music this tick or frame (`music.beat`).
    pub beat: Option<beat::Beat>,
    /// The dance to it (`music.groove`).
    pub groove: beat::Groove,
}

impl Core {
    pub(crate) fn tick_start(&mut self) {
        self.world.tick_start();
        // Headless runs can advance for many ticks without a draw.
        if self.world.water_active {
            let now = self.render_time(1.0);
            self.world.water_wakes.expire(now);
        }
        self.prev_spot_parents.clear();
        for id in self.spots.iter().filter_map(|spot| spot.parent) {
            if let Some(entity) = self.world.get(id) {
                self.prev_spot_parents.push((id, entity.world_pose(), entity.mount_has_rigid_axes()));
            }
        }
    }

    /// Resolve mounted lights once per render frame. A removed owner takes
    /// its light out of the list, even when another entity reuses its slot.
    pub fn render_spots(&self, alpha: f32) -> impl Iterator<Item = Spot> + '_ {
        self.spots.iter().copied().filter_map(move |mut spot| {
            if let Some(id) = spot.parent {
                let previous = self.prev_spot_parents.iter().find(|(p, ..)| *p == id).map(|(_, pose, rigid_axes)| (*pose, *rigid_axes));
                let (rotation, position) = self.world.mount_pose(id, alpha, previous)?;
                spot.pos = position + rotation * spot.pos;
                spot.dir = rotation * spot.dir;
            }
            Some(spot)
        })
    }

    /// Interpolated simulation time for rendering between the last two fixed ticks.
    pub(crate) fn render_time(&self, alpha: f32) -> f64 {
        (self.tick as f64 - 1.0 + f64::from(alpha)).max(0.0) / f64::from(self.tick_rate)
    }
}

pub type Shared = Arc<Mutex<Core>>;

pub fn lock(core: &Shared) -> MutexGuard<'_, Core> { core.lock().unwrap_or_else(|p| p.into_inner()) }

fn rt(msg: impl std::fmt::Display) -> mlua::Error { mlua::Error::runtime(msg) }

fn num(v: &Value) -> Option<f32> {
    match v { Value::Integer(i) => Some(*i as f32), Value::Number(x) => Some(*x as f32), _ => None }
}

/// A vector, `{x=, y=, z=}` or `{1, 2, 3}`.
pub fn vec3(v: &Value, what: &str) -> mlua::Result<Vec3> {
    match v {
        Value::Vector(v) => Ok(Vec3::new(v.x(), v.y(), v.z())),
        Value::Table(t) => {
            let get = |k: &str, i: i64| -> mlua::Result<f32> {
                let a: Value = t.raw_get(k)?;
                let a = if a.is_nil() { t.raw_get(i)? } else { a };
                num(&a).ok_or_else(|| rt(format!("{what}: needs numbers x, y and z")))
            };
            Ok(Vec3::new(get("x", 1)?, get("y", 2)?, get("z", 3)?))
        }
        _ => Err(rt(format!("{what}: expected a vector (vector.create(x, y, z)), got a {}", v.type_name()))),
    }
}

fn vector(v: Vec3) -> Value { Value::Vector(Vector::new(v.x, v.y, v.z)) }

/// A size: a number (every axis) or a vector.
fn size(v: &Value, what: &str) -> mlua::Result<Vec3> {
    match num(v) { Some(s) => Ok(Vec3::splat(s)), None => vec3(v, what) }
}

/// sRGB colour 0..1 with alpha: `"#rrggbb"`/`"#rrggbbaa"`, a vector (rgb),
/// `{r, g, b, a}` (named or listed) or a number (grey).
pub fn color(v: &Value, what: &str) -> mlua::Result<[f32; 4]> {
    let bad = || rt(format!("{what}: a colour is \"#rrggbb\", \"#rrggbbaa\", a vector or {{r, g, b, a}} with values 0 to 1"));
    match v {
        Value::String(s) => {
            let s = s.to_string_lossy();
            let hex = s.trim_start_matches('#');
            if !(hex.len() == 6 || hex.len() == 8) { return Err(bad()); }
            let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map(|b| b as f32 / 255.0).map_err(|_| bad());
            Ok([byte(0)?, byte(2)?, byte(4)?, if hex.len() == 8 { byte(6)? } else { 1.0 }])
        }
        Value::Vector(c) => Ok([c.x(), c.y(), c.z(), 1.0]),
        Value::Table(t) => {
            let get = |k: &str, i: i64, d: Option<f32>| -> mlua::Result<f32> {
                let a: Value = t.raw_get(k)?;
                let a = if a.is_nil() { t.raw_get(i)? } else { a };
                if a.is_nil() { return d.ok_or_else(bad); }
                num(&a).ok_or_else(bad)
            };
            Ok([get("r", 1, None)?, get("g", 2, None)?, get("b", 3, None)?, get("a", 4, Some(1.0))?])
        }
        _ => num(v).map(|g| [g, g, g, 1.0]).ok_or_else(bad),
    }
}

/// Options tables reject unknown keys, so a typo is an error, not a no-op.
fn options(t: &Table, allowed: &[&str], what: &str) -> mlua::Result<Vec<(String, Value)>> {
    let mut out = Vec::new();
    for pair in t.pairs::<Value, Value>() {
        let (k, v) = pair?;
        let Value::String(k) = k else { return Err(rt(format!("{what}: option names are strings"))) };
        let k = k.to_string_lossy();
        if !allowed.is_empty() && !allowed.contains(&k.as_str()) { return Err(rt(format!("{what}: unknown option {k:?} (options: {})", allowed.join(", ")))); }
        out.push((k, v));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

pub fn shape(name: &str) -> mlua::Result<Shape> {
    Ok(match name {
        "cube" | "box" => Shape::Cube,
        "pane" => Shape::Pane,
        "sphere" | "ball" => Shape::Sphere,
        "capsule" => Shape::Capsule,
        "wire" => Shape::Wire,
        p if p.starts_with("outline") => {
            let bad = || rt(format!("{p:?}: outline<sides>[:<width>], such as \"outline6\" or \"outline4:0.05\" (3 to 64 sides, width 0.005 to 0.5)"));
            let (sides, width) = p["outline".len()..].split_once(':').map_or((&p["outline".len()..], None), |(a, b)| (a, Some(b)));
            let sides: u32 = sides.parse().map_err(|_| bad())?;
            let width: f32 = match width { Some(w) => w.parse().map_err(|_| bad())?, None => 0.06 };
            if !(3..=64).contains(&sides) || !(0.005..=0.5).contains(&width) { return Err(bad()); }
            Shape::Outline { sides, width: (width * 1000.0).round() as u32 }
        }
        p if p.split_once("#part-").is_some_and(|(file,name)| (file.ends_with(".glb") || file.ends_with(".gltf")) && !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')) => Shape::Model(p.to_string()),
        p if p.ends_with(".glb") || p.ends_with(".gltf") || p.rsplit_once("#crush").is_some_and(|(file, n)|
            (file.ends_with(".glb") || file.ends_with(".gltf")) && matches!(n.as_bytes(), [b'0'..=b'8'])) => Shape::Model(p.to_string()),
        other => return Err(rt(format!("unknown shape {other:?}: cube, pane, sphere, capsule, outline6 or a model path such as \"assets/crate.glb\""))),
    })
}

const ENTITY_KEYS: &[&str] = &["shape", "pos", "rot", "size", "color", "emissive", "roughness", "metal", "surface", "glass", "coverage", "solid", "visible", "shadow_only", "hide_views", "tag", "points", "edges", "width"];

fn boolean(v: &Value, what: &str) -> mlua::Result<bool> {
    match v { Value::Boolean(b) => Ok(*b), _ => Err(rt(format!("{what}: expected true or false"))) }
}

fn number(v: &Value, what: &str) -> mlua::Result<f32> { num(v).ok_or_else(|| rt(format!("{what}: expected a number"))) }

/// A complete weather declaration. Start with the native fair-weather defaults.
fn cloud_volume(value: Value) -> mlua::Result<Option<render::sky_volume::SkyVolume>> {
    use render::sky_volume::{Clouds, SkyVolume};
    match value {
        Value::Boolean(false) => Ok(None),
        Value::Boolean(true) => Ok(Some(SkyVolume::default())),
        Value::Table(t) => {
            let mut volume = SkyVolume::default();
            let mut wind = Clouds::default().wind;
            for (key, value) in options(&t, &["coverage", "base", "thickness", "density", "wind_x", "wind_z", "shadow", "steps", "light_steps", "far", "aerial"], "sky.clouds")? {
                match key.as_str() {
                    "aerial" => volume.aerial = boolean(&value, &key)?,
                    "wind_x" => wind.x = number(&value, &key)?,
                    "wind_z" => wind.y = number(&value, &key)?,
                    _ => volume.set(&format!("cloud_{key}"), number(&value, &key)?).map_err(rt)?,
                }
            }
            // Validate the two wind components together (the limit is on speed).
            volume.clouds.as_mut().unwrap().wind = wind;
            Ok(Some(volume.validated().map_err(rt)?))
        }
        _ => Err(rt("sky.clouds expects true, false or a cloud settings table")),
    }
}

/// Apply `world.spawn`/`world.set` options to an entity's fields.
#[allow(clippy::too_many_arguments)]
/// `hide_views`: a mask, bit i hides the entity from camera view i (it
/// still casts shadows and shows in the other views).
fn hide_views(opts: &[(String, Value)]) -> mlua::Result<Option<u8>> {
    for (k, v) in opts {
        if k == "hide_views" {
            let m = number(v, "hide_views")?;
            if !(0.0..=255.0).contains(&m) || m.fract() != 0.0 { return Err(rt("hide_views: a whole number 0 to 255 (bit i hides view i)")); }
            return Ok(Some(m as u8));
        }
    }
    Ok(None)
}

fn apply(opts: &[(String, Value)], shape_: &mut Shape, look: &mut Look, pos: &mut Vec3, rot: &mut Vec3, sz: &mut Vec3, solid: &mut bool, visible: &mut bool, shadow_only: &mut bool, tag: &mut String) -> mlua::Result<()> {
    for (k, v) in opts {
        match k.as_str() {
            "shape" => *shape_ = shape(&v.to_string()?)?,
            "pos" => *pos = vec3(v, "pos")?,
            "rot" => *rot = vec3(v, "rot")?,
            "size" => *sz = size(v, "size")?,
            "color" | "emissive" | "roughness" | "metal" | "surface" | "glass" | "coverage" => { look_key(look, k, v)?; }
            "solid" => *solid = boolean(v, "solid")?,
            "visible" => *visible = boolean(v, "visible")?,
            "shadow_only" => *shadow_only = boolean(v, "shadow_only")?,
            "tag" => *tag = v.to_string()?,
            "points" | "edges" | "width" | "hide_views" => {}
            _ => unreachable!("checked by options"),
        }
    }
    Ok(())
}

/// A wire's keys: `points` (vectors in the entity's own space), `edges`
/// (pairs of 1-based point numbers, as `{ {1, 2}, {2, 3} }` or flat
/// `{ 1, 2, 2, 3 }`) and `width` (metres at size 1).
fn apply_wire(opts: &[(String, Value)], wire: &mut Option<Wire>) -> mlua::Result<()> {
    let wants = opts.iter().any(|(k, _)| matches!(k.as_str(), "points" | "edges" | "width"));
    if !wants { return Ok(()); }
    let Some(w) = wire else { return Err(rt("points, edges and width are for shape \"wire\"")) };
    for (k, v) in opts {
        match k.as_str() {
            "points" => {
                let Value::Table(t) = v else { return Err(rt("points: a list of vectors")) };
                w.points = t.sequence_values::<Value>().map(|p| p.and_then(|p| vec3(&p, "points"))).collect::<mlua::Result<_>>()?;
            }
            "edges" => {
                let Value::Table(t) = v else { return Err(rt("edges: a list of point pairs")) };
                let mut flat = Vec::new();
                for item in t.sequence_values::<Value>() {
                    match item? {
                        Value::Table(pair) => for n in pair.sequence_values::<f64>() { flat.push(n?); },
                        Value::Integer(n) => flat.push(n as f64),
                        Value::Number(n) => flat.push(n),
                        _ => return Err(rt("edges: pairs of point numbers")),
                    }
                }
                if flat.len() % 2 != 0 { return Err(rt("edges: an even number of point numbers (pairs)")) }
                w.edges = flat.chunks(2).map(|c| [c[0] as i64 - 1, c[1] as i64 - 1]).map(|[a, b]| [a.clamp(0, u16::MAX as i64) as u16, b.clamp(0, u16::MAX as i64) as u16]).collect();
            }
            "width" => w.width = number(v, "width")?.max(0.0),
            _ => {}
        }
    }
    if let Some(bad) = w.edges.iter().flatten().find(|&&i| i as usize >= w.points.len()) {
        return Err(rt(format!("edges: point {} does not exist ({} points)", bad + 1, w.points.len())));
    }
    Ok(())
}

/// Vertices packed in a Luau buffer: 32 bytes each, eight little-endian
/// f32 (position, normal, UV). Normals are normalised here; a zero normal
/// points up.
fn packed_vertices(data: &mlua::Buffer, what: &str) -> mlua::Result<Vec<render::cluster::Vertex>> {
    let bytes = data.to_vec();
    if bytes.is_empty() || bytes.len() % 32 != 0 { return Err(rt(format!("{what}: the buffer holds 32 bytes per vertex (x y z, nx ny nz, u v as f32)"))); }
    let mut out = Vec::with_capacity(bytes.len() / 32);
    for v in bytes.chunks_exact(32) {
        let f = |i: usize| f32::from_le_bytes([v[i * 4], v[i * 4 + 1], v[i * 4 + 2], v[i * 4 + 3]]);
        let pos = Vec3::new(f(0), f(1), f(2));
        let normal = Vec3::new(f(3), f(4), f(5)).try_normalize().unwrap_or(Vec3::Y);
        let uv = [f(6), f(7)];
        if !pos.is_finite() || pos.abs().max_element() > 1_000_000. || !uv.iter().all(|u| u.is_finite()) {
            return Err(rt(format!("{what}: invalid position or UV")));
        }
        out.push(render::cluster::Vertex { pos: pos.to_array(), normal: normal.to_array(), uv });
    }
    Ok(out)
}

/// Read and validate the entire geometry before touching scene storage.
/// `reshape`: triangles may be degenerate (spare room for later shapes).
fn mesh_parts(parts: Table, reshape: bool) -> mlua::Result<Vec<crate::world::geometry::MeshPart>> {
    use crate::world::geometry::{MeshPart, MAX_VERTICES, MAX_INDICES};
    use render::cluster::Vertex;
    if !(1..=32).contains(&parts.raw_len()) { return Err(rt("world.mesh expects 1..32 parts")); }
    let mut result=Vec::new();
    let (mut nv,mut ni)=(0,0);
    for n in 1..=parts.raw_len() {
        let part:Table=parts.raw_get(n)?;
        let mut look=Look::default();
        for (k,v) in options(&part, &["positions","normals","uvs","indices","data","color","roughness","metal","surface","face"], "mesh part")? {
            if k=="face" {
                let slot=number(&v,"face")?;
                if slot.fract()!=0. || !(1.0..=crate::world::faces::SLOTS as f32).contains(&slot) { return Err(rt("face: a picture slot from 1 to 16 (players.show_face)")); }
                look.face=Some(slot as u8-1);
                continue;
            }
            look_key(&mut look,&k,&v)?;
        }
        // A picture keeps its own colours unless the part tints it.
        if look.face.is_some() && !part.contains_key("color")? { look.color=[1.0;3]; }
        if !look.color.iter().all(|v|v.is_finite()) || !look.roughness.is_finite() || !look.metal.is_finite() {
            return Err(rt("mesh material must be finite"));
        }
        // Packed vertices; without indices every three vertices are a triangle.
        if let Some(data) = part.raw_get::<Option<mlua::Buffer>>("data")? {
            if part.contains_key("positions")? || part.contains_key("normals")? || part.contains_key("uvs")? {
                return Err(rt("mesh part: give data, or positions and normals, not both"));
            }
            let vertices = packed_vertices(&data, "mesh part data")?;
            let count = vertices.len();
            let triangles: Vec<u32> = match part.raw_get::<Option<Table>>("indices")? {
                None => {
                    if count % 3 != 0 { return Err(rt("mesh part data without indices needs three vertices per triangle")); }
                    (0..count as u32).collect()
                }
                Some(indices) => {
                    let faces = indices.raw_len();
                    if faces < 3 || faces % 3 != 0 { return Err(rt("mesh indices come in triples")); }
                    let mut triangles = Vec::with_capacity(faces);
                    for i in 1..=faces {
                        let v: f64 = indices.raw_get(i)?;
                        if !(1.0..=count as f64).contains(&v) || v.fract() != 0. { return Err(rt("mesh indices must reference 1-based vertices")); }
                        triangles.push(v as u32 - 1);
                    }
                    triangles
                }
            };
            nv += count; ni += triangles.len();
            if count < 3 || nv > MAX_VERTICES || ni > MAX_INDICES { return Err(rt("world.mesh geometry budget exceeded")); }
            if !reshape {
                for face in triangles.chunks_exact(3) {
                    let point = |i: u32| Vec3::from(vertices[i as usize].pos);
                    if (point(face[1]) - point(face[0])).cross(point(face[2]) - point(face[0])).length_squared() == 0. {
                        return Err(rt("degenerate mesh triangle"));
                    }
                }
            }
            result.push(MeshPart { vertices, indices: triangles, look });
            continue;
        }
        let positions:Table=part.raw_get("positions")?;
        let normals:Table=part.raw_get("normals")?;
        let uvs:Option<Table>=part.raw_get("uvs")?;
        let indices:Table=part.raw_get("indices")?;
        let (count,faces)=(positions.raw_len(),indices.raw_len());
        if count<3 || faces<3 || faces%3!=0 || normals.raw_len()!=count || uvs.as_ref().is_some_and(|t|t.raw_len()!=count) {
            return Err(rt("mesh needs matching positions and normals (and optional UVs), and index triples"));
        }
        nv+=count; ni+=faces;
        if nv>MAX_VERTICES || ni>MAX_INDICES { return Err(rt("world.mesh geometry budget exceeded")); }
        let mut vertices=Vec::with_capacity(count);
        for i in 1..=count {
            let pos=vec3(&positions.raw_get(i)?,"mesh position")?;
            let norm=vec3(&normals.raw_get(i)?,"mesh normal")?.try_normalize().ok_or_else(||rt("invalid mesh normal"))?;
            let uv=match &uvs {
                None => [0.,0.],
                Some(t) => {
                    let v=vec3(&t.raw_get(i)?,"mesh UV vector")?;
                    [v.x,v.y]
                }
            };
            if !pos.is_finite() || pos.abs().max_element()>1_000_000. || !uv.iter().all(|v|v.is_finite() && v.abs()<=1_000_000.) {
                return Err(rt("invalid mesh position or UV"));
            }
            vertices.push(Vertex{pos:pos.to_array(),normal:norm.to_array(),uv});
        }
        let mut triangles=Vec::with_capacity(faces);
        for i in 1..=faces {
            let v:f64=indices.raw_get(i)?;
            if !(1.0..=count as f64).contains(&v) || v.fract()!=0. { return Err(rt("mesh indices must reference 1-based vertices")); }
            triangles.push(v as u32-1);
        }
        for face in triangles.chunks_exact(3) {
            let point=|i:u32| Vec3::from(vertices[i as usize].pos);
            if !reshape && (point(face[1])-point(face[0])).cross(point(face[2])-point(face[0])).length_squared()==0. {
                return Err(rt("degenerate mesh triangle"));
            }
        }
        result.push(MeshPart{vertices,indices:triangles,look});
    }
    Ok(result)
}

/// A look's keys (color, emissive, roughness, metal, surface); false for any other key.
fn look_key(look: &mut Look, k: &str, v: &Value) -> mlua::Result<bool> {
    match k {
        "color" => { let c = color(v, "color")?; look.color = [c[0], c[1], c[2]]; }
        "emissive" => look.emissive = number(v, "emissive")?.max(0.0),
        "roughness" => look.roughness = number(v, "roughness")?,
        "metal" => look.metal = number(v, "metal")?,
        "coverage" => look.coverage = match v {
            Value::Boolean(false) => None,
            _ => {
                let coverage = number(v, "coverage")?;
                if !(0.0..=1.0).contains(&coverage) {
                    return Err(rt("coverage: a number from 0 to 1, or false"));
                }
                Some((coverage * 255.0).round() as u8)
            }
        },
        "glass" => look.glass = match v {
            Value::Nil | Value::Boolean(false) => None,
            _ => {
                let alpha = number(v, "glass")?;
                if !(0.0..=1.0).contains(&alpha) { return Err(rt("glass: scattering opacity from 0 to 1, or false")); }
                Some(alpha)
            }
        },
        "surface" => look.surface = match v {
            Value::Nil | Value::Boolean(false) => None,
            _ => {
                let n = number(v, "surface")?;
                if n.fract() != 0.0 || !(0.0..=255.0).contains(&n) { return Err(rt("surface: a whole number 0 to 255 (the kind in surface.wgsl), or false")); }
                Some(n as u8)
            }
        },
        _ => return Ok(false),
    }
    Ok(true)
}

fn burst(opts: Option<Table>) -> mlua::Result<Burst> {
    let mut b = Burst::default();
    let Some(t) = opts else { return Ok(b) };
    for (k, v) in options(&t, &["shape", "color", "emissive", "roughness", "metal", "count", "speed", "life", "size", "stretch", "gravity", "flat"], "fx.burst")? {
        if look_key(&mut b.look, &k, &v)? { continue; }
        match k.as_str() {
            "shape" => b.shape = shape(&v.to_string()?)?,
            "count" => b.count = number(&v, "count")?.clamp(0.0, 256.0) as usize,
            "speed" => b.speed = number(&v, "speed")?.max(0.0),
            "life" => b.life = number(&v, "life")?.clamp(0.01, 10.0),
            "size" => b.size = number(&v, "size")?.max(0.0),
            "stretch" => b.stretch = number(&v, "stretch")?.max(0.0),
            "gravity" => b.gravity = number(&v, "gravity")?,
            "flat" => b.flat = boolean(&v, "flat")?,
            _ => unreachable!(),
        }
    }
    Ok(b)
}

fn ring(opts: Option<Table>) -> mlua::Result<RingFx> {
    let mut r = RingFx::default();
    let Some(t) = opts else { return Ok(r) };
    for (k, v) in options(&t, &["color", "emissive", "roughness", "metal", "radius", "life", "width", "segments"], "fx.ring")? {
        if look_key(&mut r.look, &k, &v)? { continue; }
        match k.as_str() {
            "radius" => r.radius = number(&v, "radius")?.max(0.0),
            "life" => r.life = number(&v, "life")?.clamp(0.01, 10.0),
            "width" => r.width = number(&v, "width")?.max(0.0),
            "segments" => r.segments = number(&v, "segments")?.clamp(3.0, 96.0) as usize,
            _ => unreachable!(),
        }
    }
    Ok(r)
}

fn entity_table(lua: &Lua, id: u32, e: &Entity) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.raw_set("id", id)?;
    t.raw_set("shape", e.shape.name())?;
    t.raw_set("pos", vector(e.pos))?;
    t.raw_set("parent", e.parent())?;
    t.raw_set("world_pos", vector(e.world_pose().1))?;
    t.raw_set("rot", vector(e.rot))?;
    t.raw_set("size", vector(e.size))?;
    t.raw_set("color", Value::Vector(Vector::new(e.look.color[0], e.look.color[1], e.look.color[2])))?;
    t.raw_set("emissive", e.look.emissive)?;
    t.raw_set("roughness", e.look.roughness)?;
    t.raw_set("metal", e.look.metal)?;
    if let Some(byte) = e.look.coverage { t.raw_set("coverage", f32::from(byte) / 255.0)?; }
    if let Some(alpha) = e.look.glass { t.raw_set("glass", alpha)?; }
    if let Some(k) = e.look.surface { t.raw_set("surface", k)?; }
    t.raw_set("solid", e.solid)?;
    t.raw_set("visible", e.visible)?;
    t.raw_set("shadow_only", e.shadow_only)?;
    t.raw_set("hide_views", e.hide_views)?;
    t.raw_set("tag", e.tag.as_str())?;
    Ok(t)
}

/// `{tag=, ignore= id or {ids}, all=}` for queries.
fn filter(opts: Option<Table>, moving: bool) -> mlua::Result<Filter> {
    let mut f = Filter::default();
    let Some(t) = opts else { return Ok(f) };
    let keys = ["tag", "ignore", "all", "grounded", "step_height"];
    for (k, v) in options(&t, if moving { &keys } else { &keys[..3] }, "query")? {
        match k.as_str() {
            "tag" => f.tag = Some(v.to_string()?),
            "all" => f.all = boolean(&v, "all")?,
            "grounded" => f.grounded = boolean(&v, "grounded")?,
            "step_height" => {
                f.step_height = number(&v, "step_height")?;
                if f.step_height < 0. || !f.step_height.is_finite() {
                    return Err(rt("step_height: expected a finite nonnegative height"));
                }
            },
            "ignore" => match &v {
                Value::Table(ids) => for id in ids.sequence_values::<u32>() { f.ignore.push(id?); },
                other => f.ignore.push(num(other).ok_or_else(|| rt("ignore: an entity id or a list of ids"))? as u32),
            },
            _ => unreachable!(),
        }
    }
    Ok(f)
}

pub(crate) fn sim(c: &Core, what: &str) -> mlua::Result<()> {
    if c.phase == Phase::Draw { return Err(rt(format!("{what} changes the game, so it belongs in init or tick, not in draw (draw runs a varying number of times per tick)"))); }
    Ok(())
}

/// A player id (default: the first player) as an index into the roster.
fn player(c: &Core, p: Option<i64>) -> mlua::Result<usize> {
    let Some(p) = p else { return if c.roster.is_empty() { Err(rt("there are no players")) } else { Ok(0) } };
    c.roster.iter().position(|x| x.id as i64 == p).ok_or_else(|| {
        let ids: Vec<String> = c.roster.iter().map(|x| x.id.to_string()).collect();
        rt(format!("player {p}: no such player (the players are {}; use players.list())", ids.join(", ")))
    })
}

/// The player whose camera `i` looks through: the first one in the roster
/// on the same view (players can share one, `camera.views`), with one
/// shared view the first with a view; else `i`.
fn viewer(c: &Core, i: usize) -> usize {
    if let Some(v) = c.roster[i].view { return c.roster.iter().position(|p| p.view == Some(v)).unwrap_or(i); }
    if !c.shared_view { return i; }
    c.roster.iter().position(|p| p.view.is_some()).unwrap_or(i)
}

/// Where a world point shows in a view rectangle (pixels), or None behind the camera.
pub fn project(cam: &Cam, view: [f32; 4], at: Vec3) -> Option<[f32; 2]> {
    let aspect = (view[2] / view[3].max(1.0)).max(1e-3);
    let proj = glam::Mat4::perspective_rh(cam.fov.to_radians(), aspect, 0.05, 10_000.0);
    let look = glam::Mat4::look_at_rh(cam.pos, cam.target, Vec3::Y);
    let clip = proj * look * at.extend(1.0);
    if clip.w <= 1e-4 { return None; }
    let ndc = clip.truncate() / clip.w;
    Some([view[0] + (ndc.x * 0.5 + 0.5) * view[2], view[1] + (0.5 - ndc.y * 0.5) * view[3]])
}

/// Where the ray through view pixel `at` meets the level plane at
/// `height`, or None when it points away from it.
pub fn ground(cam: &Cam, view: [f32; 4], at: [f32; 2], height: f32) -> Option<Vec3> {
    let aspect = (view[2] / view[3].max(1.0)).max(1e-3);
    let proj = glam::Mat4::perspective_rh(cam.fov.to_radians(), aspect, 0.05, 10_000.0);
    let look = glam::Mat4::look_at_rh(cam.pos, cam.target, Vec3::Y);
    let inv = (proj * look).inverse();
    let nx = (at[0] - view[0]) / view[2].max(1.0) * 2.0 - 1.0;
    let ny = 1.0 - (at[1] - view[1]) / view[3].max(1.0) * 2.0;
    let a = inv.project_point3(Vec3::new(nx, ny, 0.0));
    let b = inv.project_point3(Vec3::new(nx, ny, 1.0));
    let d = b - a;
    if d.y.abs() < 1e-6 { return None; }
    let t = (height - a.y) / d.y;
    (t > 0.0).then(|| a + d * t)
}

/// The roster left to right on the couch: people by their lobby couch
/// position (unknown positions after, in roster order), then bots in roster
/// order. Split-screen views, `players.by_couch()` and `couch_changed`
/// follow it (engine/docs/warp-cli.md "Couch order").
pub fn couch_order(roster: &[Player]) -> Vec<usize> {
    let mut people: Vec<usize> = (0..roster.len()).filter(|&i| !roster[i].bot).collect();
    people.sort_by_key(|&i| (roster[i].couch.unwrap_or(i64::MAX), i));
    people.extend((0..roster.len()).filter(|&i| roster[i].bot));
    people
}

/// The ids of the people in couch order ([`couch_order`]).
pub fn couch_ids(roster: &[Player]) -> Vec<u32> {
    couch_order(roster).into_iter().filter(|&i| !roster[i].bot).map(|i| roster[i].id).collect()
}

/// A player as Luau sees it.
pub fn player_table(lua: &Lua, p: &Player) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.raw_set("id", p.id)?;
    t.raw_set("name", p.name.as_str())?;
    t.raw_set("color", Value::Vector(Vector::new(p.color[0], p.color[1], p.color[2])))?;
    t.raw_set("bot", p.bot)?;
    t.raw_set("human", !p.bot)?;
    if let Some(view) = p.view { t.raw_set("view", view)?; }
    if let Some(s) = p.seat { t.raw_set("seat", s)?; }
    if let Some(c) = p.couch { t.raw_set("couch", c)?; }
    t.raw_set("phone", p.phones > 0)?;
    Ok(t)
}

/// Add the API tables to a module base (`Host::new`'s `api`).
/// `base` with the fields a Luau table sets (unknown names are an error).
/// A struct as JSON with its f32 fields printed short (0.3, not 0.30000001).
fn short_json<T: serde::Serialize>(v: &T) -> mlua::Result<serde_json::Value> {
    serde_json::from_str(&serde_json::to_string(v).map_err(rt)?).map_err(rt)
}

/// A grown species by name (render::grown_flora), a Jeffrey pine for nil.
fn grown_kind(kind: &Value, what: &str) -> mlua::Result<(render::plant_growth::Species, render::plant_growth_assembly::Look)> {
    let name = match kind { Value::Nil => "jeffrey_pine".to_string(), Value::String(s) => s.to_str()?.to_string(), _ => return Err(rt(format!("{what}: expected a name"))) };
    render::grown_flora::named(&name).ok_or_else(|| rt(format!("{what}: unknown plant {name:?} (one of {})", render::grown_flora::NAMES.join(", "))))
}

fn merged<T: serde::Serialize + serde::de::DeserializeOwned>(base: &T, over: &Value, what: &str) -> mlua::Result<T> {
    let mut j = short_json(base)?;
    if !over.is_nil() {
        let serde_json::Value::Object(o) = crate::luajson::to_json(over) else { return Err(rt(format!("{what}: expected a table of fields"))) };
        let m = j.as_object_mut().expect("a struct");
        for (k, v) in o {
            if !m.contains_key(&k) { return Err(rt(format!("{what}: unknown field {k:?} (fields: {})", m.keys().cloned().collect::<Vec<_>>().join(", ")))); }
            m.insert(k, v);
        }
    }
    serde_json::from_value(j).map_err(|e| rt(format!("{what}: {e}")))
}

/// A data file name inside the game folder: letters, digits, `-` and `_`.
fn data_file(c: &Core, name: &str) -> mlua::Result<std::path::PathBuf> {
    if name.is_empty() || !name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') { return Err(rt(format!("{name:?}: a name of letters, digits, - and _"))); }
    Ok(c.world.dir().join(format!("{name}.json")))
}

pub fn register(lua: &Lua, api: &Table, core: Shared) -> mlua::Result<()> {
    crate::storage::register(lua, api, core.clone())?;
    crate::vehicles::register(lua, api, core.clone())?;
    crate::props::register(lua, api, core.clone())?;
    crate::motion::register(lua, api, core.clone())?;
    let define_table = |name: &str, t: Table, fns: Vec<(&str, mlua::Function)>| -> mlua::Result<()> {
        for (k, f) in fns { t.raw_set(k, f)?; }
        t.set_readonly(true);
        api.raw_set(name, t)
    };
    let table = |name: &str, fns| define_table(name, lua.create_table()?, fns);
    macro_rules! f {
        ($core:ident, $body:expr) => {{ let $core = core.clone(); lua.create_function($body)? }};
    }

    table("grass", vec![("set", f!(core, move |_, opts: Option<Table>| {
        let mut c = lock(&core);
        sim(&c, "grass.set")?;
        if let Some(opts) = opts {
            options(&opts, &["patches", "cutouts", "seed", "growth", "distance"], "grass.set")?;
            let rectangles = |key: &str| -> mlua::Result<Vec<crate::grass::Rect>> {
                let Some(list) = opts.raw_get::<Option<Table>>(key)? else { return Ok(vec![]) };
                list.sequence_values::<Table>().map(|t| {
                    let t = t?;
                    options(&t, &["pos", "width", "depth", "yaw"], "grass rectangle")?;
                    crate::grass::Rect::new(vec3(&t.raw_get("pos")?, "grass rectangle pos")?,
                        number(&t.raw_get("width")?, "grass rectangle width")?,
                        number(&t.raw_get("depth")?, "grass rectangle depth")?,
                        t.raw_get::<Option<f32>>("yaw")?.unwrap_or(0.)).map_err(rt)
                }).collect()
            };
            let lawns = crate::grass::Lawns { patches: rectangles("patches")?, cutouts: rectangles("cutouts")?,
                seed: opts.raw_get::<Option<u32>>("seed")?.unwrap_or(1),
                growth: opts.raw_get::<Option<f32>>("growth")?.unwrap_or(0.3),
                distance: opts.raw_get::<Option<f32>>("distance")?.unwrap_or(24.) };
            let (field, footprints) = lawns.build().map_err(rt)?;
            c.world.scene.meadow = Some(field);
            c.world.scene.meadow_footprints = footprints;
            c.world.rebuild = true;
        } else if c.world.scene.meadow.take().is_some() {
            c.world.scene.meadow_footprints.clear();
            c.world.rebuild = true;
        }
        Ok(())
    }))])?;

    table("plants", vec![
        ("grow", f!(core, move |_, opts: Table| {
            let o = options(&opts, &["kind", "age", "seed", "pos", "yaw", "scale", "full", "species", "look"], "plants.grow")?;
            let get = |k: &str| o.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or(Value::Nil);
            let age = num(&get("age")).ok_or_else(|| rt("plants.grow: needs age (years)"))?;
            if !(0.0..=2000.0).contains(&age) { return Err(rt("plants.grow: age 0 to 2000 years")); }
            let pos = match get("pos") { Value::Nil => Vec3::ZERO, v => vec3(&v, "plants.grow pos")? };
            let scale = match get("scale") { Value::Nil => 1.0, v => number(&v, "plants.grow scale")? };
            if !scale.is_finite() || scale <= 0.0 { return Err(rt("plants.grow scale: expected a positive finite number")); }
            let (species, look) = grown_kind(&get("kind"), "plants.grow kind")?;
            let p = crate::plants::Plant {
                species: merged(&species, &get("species"), "plants.grow species")?,
                look: merged(&look, &get("look"), "plants.grow look")?,
                age: age.round() as u32,
                seed: num(&get("seed")).map_or(1, |s| s.max(0.0) as u64),
                pos,
                yaw: num(&get("yaw")).unwrap_or(0.0),
                scale,
                full: matches!(get("full"), Value::Boolean(true)),
            };
            let mut c = lock(&core);
            sim(&c, "plants.grow")?;
            Ok(c.plants.grow(p))
        })),
        ("remove", f!(core, move |_, id: u32| { let mut c = lock(&core); sim(&c, "plants.remove")?; Ok(c.plants.remove(id)) })),
        ("clear", f!(core, move |_, ()| { let mut c = lock(&core); sim(&c, "plants.clear")?; c.plants.clear(); Ok(()) })),
        ("status", f!(core, move |lua, ()| {
            let mut c = lock(&core);
            c.plants.poll();
            let (placed, shown, cooking, failed) = c.plants.status();
            let t = lua.create_table()?;
            t.raw_set("placed", placed)?; t.raw_set("shown", shown)?; t.raw_set("cooking", cooking)?; t.raw_set("failed", failed)?;
            t.raw_set("upgrading", c.plants.upgrading())?;
            if let Some(e) = c.plants.error() { t.raw_set("error", e)?; }
            Ok(t)
        })),
        ("defaults", f!(core, move |lua, kind: Value| {
            let _ = &core;
            let (species, look) = grown_kind(&kind, "plants.defaults")?;
            let t = lua.create_table()?;
            t.raw_set("species", crate::luajson::from_json(lua, &short_json(&species)?)?)?;
            t.raw_set("look", crate::luajson::from_json(lua, &short_json(&look)?)?)?;
            Ok(t)
        })),
        ("kinds", f!(core, move |_, ()| { let _ = &core; Ok(render::grown_flora::NAMES.to_vec()) })),
        ("flora", f!(core, move |lua, biome: String| {
            let _ = &core;
            let b = render::biome::Biome::named(&biome).ok_or_else(|| rt(format!("plants.flora: unknown biome {biome:?} (one of {})", render::biome::NAMES.join(", "))))?;
            let Some(g) = b.flora.grown else { return Ok(Value::Nil) };
            let t = lua.create_table()?;
            for (name, layer) in [("trees", g.trees), ("shrubs", g.shrubs)] {
                let list = lua.create_table()?;
                for p in layer {
                    let e = lua.create_table()?;
                    e.raw_set("kind", p.species)?; e.raw_set("age", p.age)?; e.raw_set("share", p.share)?;
                    list.push(e)?;
                }
                t.raw_set(name, list)?;
            }
            Ok(Value::Table(t))
        })),
        ("save", f!(core, move |_, (name, value): (String, Value)| {
            let file = data_file(&lock(&core), &name)?;
            let text = serde_json::to_string_pretty(&crate::luajson::to_json(&value)).map_err(rt)?;
            vfs::write(&file, text + "\n").map_err(|e| rt(format!("{}: {e}", file.display())))
        })),
        ("load", f!(core, move |lua, name: String| {
            let file = data_file(&lock(&core), &name)?;
            let Ok(text) = vfs::read_to_string(&file) else { return Ok(Value::Nil) };
            let j: serde_json::Value = serde_json::from_str(&text).map_err(|e| rt(format!("{}: {e}", file.display())))?;
            crate::luajson::from_json(lua, &j)
        })),
    ])?;

    table("cells", vec![
        ("setup", f!(core, move |_, opts: Table| {
            options(&opts, &["width", "height", "size", "paper_scraps"], "cells.setup")?;
            let w: i32 = opts.raw_get::<Option<i32>>("width")?.ok_or_else(|| rt("cells.setup: needs width (cells)"))?;
            let h: i32 = opts.raw_get::<Option<i32>>("height")?.ok_or_else(|| rt("cells.setup: needs height (cells)"))?;
            let size = opts.raw_get::<Option<f32>>("size")?.unwrap_or(0.125);
            if !(1..=65536).contains(&w) || !(1..=16384).contains(&h) || !(0.01..=4.0).contains(&size) { return Err(rt("cells.setup: width 1..65536, height 1..16384, size 0.01..4 m")); }
            let mut c = lock(&core);
            sim(&c, "cells.setup")?;
            let paper_scraps = opts.raw_get::<Option<bool>>("paper_scraps")?.unwrap_or(false);
            c.cells = crate::cells::Cells::new(w, h, size);
            c.cells.paper_scraps = paper_scraps;
            Ok(())
        })),
        ("material", f!(core, move |_, (id, opts): (u8, Table)| {
            use crate::cells::*;
            options(&opts, &["kind", "density", "hard", "flow", "emit", "life", "to", "burns", "fire", "walk", "hurt", "front", "skin", "crisp", "bevel", "paper_stream", "debris"], "cells.material")?;
            let kind = match opts.raw_get::<Option<String>>("kind")?.as_deref().unwrap_or("solid") {
                "air" => Kind::Air, "solid" => Kind::Solid, "powder" => Kind::Powder, "liquid" => Kind::Liquid, "gas" => Kind::Gas, "fire" => Kind::Fire,
                k => return Err(rt(format!("cells.material: kind {k}? (air, solid, powder, liquid, gas, fire)"))),
            };
            let mut walk = match kind { Kind::Solid | Kind::Powder => WALK_SOLID, Kind::Liquid => WALK_LIQUID, _ => 0 };
            if let Some(w) = opts.raw_get::<Option<String>>("walk")? {
                walk = match w.as_str() { "solid" => WALK_SOLID, "platform" => WALK_PLATFORM, "ladder" => WALK_LADDER, "door" => WALK_DOOR, "liquid" => WALK_LIQUID, "none" => 0,
                    k => return Err(rt(format!("cells.material: walk {k}? (solid, platform, ladder, door, liquid, none)"))) };
            }
            if opts.raw_get::<Option<bool>>("hurt")?.unwrap_or(false) { walk |= WALK_HURT; }
            let life = match opts.raw_get::<Value>("life")? {
                Value::Nil => (0, 0),
                Value::Table(t) => (t.raw_get::<u8>(1)?, t.raw_get::<u8>(2)?),
                v => { let n = number(&v, "cells.material life")?.clamp(0.0, 255.0) as u8; (n, n) }
            };
            let skin = match opts.raw_get::<Option<Table>>("skin")? { Some(t) => Some((t.raw_get::<u8>(1)?, t.raw_get::<u8>(2)?)), None => None };
            let m = Material { kind,
                density: opts.raw_get::<Option<f32>>("density")?.unwrap_or(match kind { Kind::Air => 0.0, Kind::Gas => 0.1, Kind::Liquid => 1.0, _ => 10.0 }),
                hard: opts.raw_get::<Option<u8>>("hard")?.unwrap_or(1),
                flow: opts.raw_get::<Option<u8>>("flow")?.unwrap_or(4),
                emit: opts.raw_get::<Option<f32>>("emit")?.unwrap_or(0.0).clamp(0.0, 1.0),
                life, to: opts.raw_get::<Option<u8>>("to")?.unwrap_or(0),
                burns: opts.raw_get::<Option<f32>>("burns")?.unwrap_or(0.0),
                fire: opts.raw_get::<Option<u8>>("fire")?.unwrap_or(0),
                walk,
                front: opts.raw_get::<Option<f32>>("front")?.unwrap_or(if kind == Kind::Air { -0.5 } else { 0.5 }).clamp(-0.5, 0.5),
                skin, crisp: opts.raw_get::<Option<bool>>("crisp")?.unwrap_or(false),
                bevel: opts.raw_get::<Option<bool>>("bevel")?.unwrap_or(false),
                paper_stream: opts.raw_get::<Option<bool>>("paper_stream")?.unwrap_or(false) && kind == Kind::Liquid,
                debris: opts.raw_get::<Option<u8>>("debris")?.unwrap_or(0) };
            let mut c = lock(&core);
            sim(&c, "cells.material")?;
            c.cells.define(id, m);
            Ok(())
        })),
        ("react", f!(core, move |_, (a, b, opts): (u8, u8, Table)| {
            options(&opts, &["to", "other_to", "chance"], "cells.react")?;
            let r = crate::cells::React { other: b, to: opts.raw_get::<Option<u8>>("to")?.unwrap_or(a), other_to: opts.raw_get::<Option<u8>>("other_to")?.unwrap_or(b),
                chance: opts.raw_get::<Option<f32>>("chance")?.unwrap_or(1.0) };
            let mut c = lock(&core);
            sim(&c, "cells.react")?;
            c.cells.react(a, r);
            Ok(())
        })),
        ("hint", f!(core, move |_, heights: Table| {
            let v: Vec<f32> = heights.sequence_values::<f32>().collect::<mlua::Result<_>>()?;
            let mut c = lock(&core);
            sim(&c, "cells.hint")?;
            c.cells.set_hint(&v);
            Ok(())
        })),
        ("fill", f!(core, move |_, (cx, cy, coarse, opts): (i32, i32, mlua::Buffer, Option<Table>)| {
            let (mut scale, mut jitter, mut walls) = (8, 0.45, None);
            if let Some(o) = opts {
                options(&o, &["scale", "jitter", "walls"], "cells.fill")?;
                scale = o.raw_get::<Option<i32>>("scale")?.unwrap_or(8);
                jitter = o.raw_get::<Option<f32>>("jitter")?.unwrap_or(0.45);
                walls = o.raw_get::<Option<mlua::Buffer>>("walls")?.map(|b| b.to_vec());
            }
            let mut c = lock(&core);
            sim(&c, "cells.fill")?;
            c.cells.fill(cx, cy, &coarse.to_vec(), scale, jitter, walls.as_deref()).map_err(rt)
        })),
        ("wanted", f!(core, move |lua, (observers, rx, ry, max): (Table, f32, f32, Option<usize>)| {
            let mut o = Vec::new();
            for v in observers.sequence_values::<Value>() { let p = vec3(&v?, "cells.wanted observer")?; o.push([p.x, p.y]); }
            let list = lock(&core).cells.wanted(&o, rx, ry, max.unwrap_or(64));
            let t = lua.create_table()?;
            for (cx, cy) in list { t.raw_push(cx)?; t.raw_push(cy)?; }
            Ok(t)
        })),
        ("dirty", f!(core, move |lua, ()| {
            let t = lua.create_table()?;
            for (cx, cy) in lock(&core).cells.dirty() { t.raw_push(cx)?; t.raw_push(cy)?; }
            Ok(t)
        })),
        ("mesh", f!(core, move |_, (cx, cy, id): (i32, i32, u32)| {
            let mut c = lock(&core);
            sim(&c, "cells.mesh")?;
            let cap = c.world.reshape_capacity(id, 0).ok_or_else(|| rt("cells.mesh: make the mesh with world.mesh(parts, {reshape = 6})"))?;
            let (verts, quads) = c.cells.mesh(cx, cy, cap / 4);
            if verts.len() != cap { return Ok(0); }
            c.world.reshape_geometry(id, 0, 0, &verts).map_err(rt)?;
            let [x, y] = c.cells.chunk_center(cx, cy);
            let e = c.world.get(id).ok_or_else(|| rt("cells.mesh: no such mesh"))?;
            let (rot, size) = (e.rot, e.size);
            c.world.set_pose(id, Vec3::new(x, y, 0.0), rot, size).map_err(rt)?;
            Ok(quads)
        })),
        ("info", f!(core, move |lua, ()| {
            let c = lock(&core);
            let t = lua.create_table()?;
            let (cw, ch) = c.cells.chunk_count();
            t.raw_set("width", c.cells.w)?; t.raw_set("height", c.cells.h)?; t.raw_set("size", c.cells.size)?;
            t.raw_set("chunk", crate::cells::CHUNK)?; t.raw_set("chunks_x", cw)?; t.raw_set("chunks_y", ch)?;
            Ok(t)
        })),
        ("get", f!(core, move |_, (x, y): (f32, f32)| { let c = lock(&core); let (a, b) = c.cells.cell_of(x, y); Ok(c.cells.get(a, b)) })),
        ("set", f!(core, move |_, (x, y, m): (f32, f32, u8)| {
            let mut c = lock(&core); sim(&c, "cells.set")?; let (a, b) = c.cells.cell_of(x, y); Ok(c.cells.set(a, b, m))
        })),
        ("circle", f!(core, move |lua, (x, y, r, m, opts): (f32, f32, f32, u8, Option<Table>)| {
            let (mut hard, mut only) = (255u8, None);
            if let Some(o) = opts { options(&o, &["hard", "only"], "cells.circle")?; hard = o.raw_get::<Option<u8>>("hard")?.unwrap_or(255); only = o.raw_get::<Option<u8>>("only")?; }
            let mut c = lock(&core);
            sim(&c, "cells.circle")?;
            let counts = c.cells.circle(x, y, r.clamp(0.0, 16.0), m, hard, only);
            let t = lua.create_table()?;
            for (k, n) in counts { t.raw_set(k, n)?; }
            Ok(t)
        })),
        ("rect", f!(core, move |_, (x0, y0, x1, y1, m, only): (f32, f32, f32, f32, u8, Option<u8>)| {
            let mut c = lock(&core); sim(&c, "cells.rect")?; Ok(c.cells.rect(x0, y0, x1, y1, m, only))
        })),
        ("count", f!(core, move |_, (x0, y0, x1, y1, m): (f32, f32, f32, f32, Option<u8>)| Ok(lock(&core).cells.count(x0, y0, x1, y1, m)))),
        ("walk", f!(core, move |_, (x0, y0, x1, y1): (f32, f32, f32, f32)| Ok(lock(&core).cells.walk(x0, y0, x1, y1)))),
        ("major", f!(core, move |_, (x0, y0, x1, y1): (f32, f32, f32, f32)| {
            Ok(match lock(&core).cells.major(x0, y0, x1, y1) { Some((m, n, t)) => (Some(m), Some(n), Some(t)), None => (None, None, None) })
        })),
        ("ray", f!(core, move |_, (x0, y0, x1, y1, mask): (f32, f32, f32, f32, Option<u8>)| {
            let c = lock(&core);
            let s = c.cells.size;
            Ok(match c.cells.ray(x0, y0, x1, y1, mask.unwrap_or(0)) { Some((a, b, m)) => (Some((a as f32 + 0.5) * s), Some((b as f32 + 0.5) * s), Some(m)), None => (None, None, None) })
        })),
        ("top", f!(core, move |_, x: f32| {
            let c = lock(&core);
            let t = c.cells.top((x / c.cells.size).floor() as i32);
            Ok(if t < 0 { None } else { Some((t + 1) as f32 * c.cells.size) })
        })),
        ("light", f!(core, move |_, (x, y): (f32, f32)| Ok(lock(&core).cells.light(x, y)))),
        ("wall", f!(core, move |_, (x, y): (f32, f32)| Ok(lock(&core).cells.wall(x, y)))),
        ("set_wall", f!(core, move |_, (x, y, w): (f32, f32, u8)| { let mut c = lock(&core); sim(&c, "cells.set_wall")?; Ok(c.cells.set_wall(x, y, w)) })),
        ("step", f!(core, move |_, ()| { let mut c = lock(&core); sim(&c, "cells.step")?; c.cells.step(); Ok(()) })),
        ("explode", f!(core, move |lua, (x, y, r, opts): (f32, f32, f32, Option<Table>)| {
            let (mut hard, mut debris, mut speed, mut fire, mut fire_chance) = (255u8, 0.3f32, 9.0f32, 0u8, 0.0f32);
            if let Some(o) = opts {
                options(&o, &["hard", "debris", "speed", "fire", "fire_chance"], "cells.explode")?;
                hard = o.raw_get::<Option<u8>>("hard")?.unwrap_or(255);
                debris = o.raw_get::<Option<f32>>("debris")?.unwrap_or(0.3);
                speed = o.raw_get::<Option<f32>>("speed")?.unwrap_or(9.0);
                fire = o.raw_get::<Option<u8>>("fire")?.unwrap_or(0);
                fire_chance = o.raw_get::<Option<f32>>("fire_chance")?.unwrap_or(0.0);
            }
            let mut c = lock(&core);
            sim(&c, "cells.explode")?;
            let counts = c.cells.explode(x, y, r.clamp(0.0, 12.0), hard, debris, speed, fire, fire_chance);
            let t = lua.create_table()?;
            for (k, n) in counts { t.raw_set(k, n)?; }
            Ok(t)
        })),
        ("spray", f!(core, move |_, (x, y, vx, vy, m, n, spread): (f32, f32, f32, f32, u8, u32, Option<f32>)| {
            let mut c = lock(&core);
            sim(&c, "cells.spray")?;
            c.cells.spray(x, y, vx, vy, m, n, spread.unwrap_or(0.2));
            Ok(())
        })),
        ("grains", f!(core, move |_, (id, x, y, paper, views): (u32, f32, f32, Option<bool>, Option<Table>)| {
            let mut c = lock(&core);
            sim(&c, "cells.grains")?;
            let (cap, radius) = c.world.reshape_room(id, 0).ok_or_else(|| rt("cells.grains: make the mesh with world.mesh(parts, {reshape = R})"))?;
            let e = c.world.get(id).ok_or_else(|| rt("cells.grains: no such mesh"))?;
            let rot = e.rot;
            let (verts, quads, size) = if let Some(views) = views {
                let mut cameras = [[0.0; 2]; 4];
                let count = views.raw_len();
                if count > cameras.len() { return Err(rt("cells.grains: at most four views")); }
                for (i, dst) in cameras[..count].iter_mut().enumerate() {
                    let point = vec3(&views.raw_get(i + 1)?, "cells.grains view")?;
                    if !point.is_finite() { return Err(rt("cells.grains: view must be finite")); }
                    *dst = [point.x, point.y];
                }
                let (verts, quads, scale) = c.cells.grains_mesh_for_views([x, y], radius, cap / 4, paper.unwrap_or(false), &cameras[..count]);
                (verts, quads, Vec3::splat(scale))
            } else {
                let (verts, quads) = c.cells.grains_mesh([x, y], radius, cap / 4, paper.unwrap_or(false));
                (verts, quads, e.size)
            };
            c.world.reshape_geometry(id, 0, 0, &verts).map_err(rt)?;
            c.world.set_pose(id, Vec3::new(x, y, 0.0), rot, size).map_err(rt)?;
            Ok(quads)
        })),
        ("sheets", f!(core, move |_, (id, material, views): (u32, u8, Table)| {
            let count = views.raw_len();
            if !(1..=4).contains(&count) { return Err(rt("cells.sheets: supply one to four view centres")); }
            let mut cameras = [[0.0; 2]; 4];
            let mut center = [0.0; 2];
            for (i, dst) in cameras[..count].iter_mut().enumerate() {
                let Value::Vector(view) = views.raw_get(i + 1)? else { return Err(rt("cells.sheets: each view must be a vector")); };
                if ![view.x(), view.y(), view.z()].iter().all(|n| n.is_finite()) { return Err(rt("cells.sheets: view must be finite")); }
                *dst = [view.x(), view.y()];
                center[0] += view.x() / count as f32;
                center[1] += view.y() / count as f32;
            }
            let mut c = lock(&core);
            sim(&c, "cells.sheets")?;
            let (cap, radius) = c.world.reshape_room(id, 0).ok_or_else(|| rt("cells.sheets: make the mesh with world.mesh(parts, {reshape = R})"))?;
            let (verts, quads, scale) = c.cells.sheets(material, center, radius, cap / 4, &cameras[..count]);
            let e = c.world.get(id).ok_or_else(|| rt("cells.sheets: no such mesh"))?;
            if quads == 0 {
                if e.visible { c.world.update(id, |e| e.visible = false).map_err(rt)?; }
                return Ok(0);
            }
            let pos = Vec3::new(center[0], center[1], 0.0);
            let size = Vec3::splat(scale);
            let (visible, moved) = (e.visible, e.pos != pos || e.size != size);
            c.world.reshape_geometry(id, 0, 0, &verts).map_err(rt)?;
            // These vertices already use the new frame. Reacquiring the
            // instance slot keeps it from blending with the previous frame.
            if visible && moved { c.world.update(id, |e| e.visible = false).map_err(rt)?; }
            if !visible || moved {
                c.world.update(id, |e| { e.pos = pos; e.size = size; e.visible = true; }).map_err(rt)?;
            }
            Ok(quads)
        })),
        ("stats", f!(core, move |lua, ()| {
            let s = lock(&core).cells.stats;
            let t = lua.create_table()?;
            t.raw_set("chunks", s.chunks)?; t.raw_set("active", s.active)?; t.raw_set("moved", s.moved)?; t.raw_set("meshed", s.meshed)?;
            t.raw_set("quads", s.quads)?; t.raw_set("dropped", s.dropped)?; t.raw_set("step_ms", s.step_us as f64 / 1000.0)?;
            t.raw_set("grains", s.grains)?; t.raw_set("landed", s.landed)?;
            Ok(t)
        })),
    ])?;

    table("world", vec![
        ("mesh", f!(core, move |_, (parts,opts): (Value,Value)| {
            let mut c=lock(&core);
            let spawn = || -> mlua::Result<u32> {
                sim(&c,"world.mesh")?;
                let Value::Table(parts)=parts else {return Err(rt("world.mesh expects a list of parts"));};
                let mut s=Spawn { solid:false,..Default::default() };
                let mut reshape=None;
                if let Value::Table(t)=opts {
                    let mut opts=options(&t,&["pos","rot","size","solid","visible","tag","reshape"],"world.mesh")?;
                    if let Some(i)=opts.iter().position(|(k,_)|k=="reshape") {
                        let radius=number(&opts.remove(i).1,"reshape")?;
                        if !(radius>0. && radius<=1000.) { return Err(rt("world.mesh: reshape is a radius in metres, up to 1000")); }
                        reshape=Some(radius);
                    }
                    apply(&opts,&mut s.shape,&mut s.look,&mut s.pos,&mut s.rot,&mut s.size,&mut s.solid,&mut s.visible,&mut s.shadow_only,&mut s.tag)?;
                    if !s.pos.is_finite() || !s.rot.is_finite() || !s.size.is_finite() { return Err(rt("mesh transform must be finite")); }
                } else if !opts.is_nil() {
                    return Err(rt("world.mesh expects an options table"));
                }
                let parts=mesh_parts(parts,reshape.is_some())?;
                if let Some(radius)=reshape && parts.iter().flat_map(|p|&p.vertices).any(|v|Vec3::from(v.pos).length()>radius) {
                    return Err(rt("world.mesh: a vertex lies outside the reshape radius"));
                }
                c.world.add_geometry_with(parts,s,reshape).map_err(rt)
            };
            Ok(match spawn() {
                Ok(id) => (Some(id),None),
                Err(err) => (None,Some(err.to_string())),
            })
        })),
        ("spawn", f!(core, move |_, (name, opts, parent): (String, Option<Table>, Option<u32>)| {
            let mut s = Spawn { parent, shape: shape(&name)?, ..Default::default() };
            if let Some(t) = opts {
                let o = options(&t, &ENTITY_KEYS[1..], "world.spawn")?;
                apply(&o, &mut s.shape, &mut s.look, &mut s.pos, &mut s.rot, &mut s.size, &mut s.solid, &mut s.visible, &mut s.shadow_only, &mut s.tag)?;
                if let Some(m) = hide_views(&o)? { s.hide_views = m; }
                if s.shape == Shape::Wire { s.wire = Some(Wire { points: Vec::new(), edges: Vec::new(), width: 0.05 }); }
                apply_wire(&o, &mut s.wire)?;
            }
            let mut c = lock(&core);
            sim(&c, "world.spawn")?;
            c.world.spawn(s).map_err(rt)
        })),
        ("set", f!(core, move |_, (id, opts): (u32, Table)| {
            let o = options(&opts, ENTITY_KEYS, "world.set")?;
            let mut c = lock(&core);
            sim(&c, "world.set")?;
            c.world.try_update(id, |e| {
                apply(&o, &mut e.shape, &mut e.look, &mut e.pos, &mut e.rot, &mut e.size, &mut e.solid, &mut e.visible, &mut e.shadow_only, &mut e.tag)
                    .and_then(|_| apply_wire(&o, &mut e.wire))
                    .and_then(|_| { if let Some(m) = hide_views(&o)? { e.hide_views = m; } Ok(()) })
                    .map_err(|err| err.to_string())
            }).map_err(rt)
        })),
        ("set_parent", f!(core, move |_, (id, parent): (u32, Option<u32>)| {
            let mut c = lock(&core);
            sim(&c, "world.set_parent")?;
            c.world.set_parent(id, parent).map_err(rt)
        })),
        ("reshape", f!(core, move |_, (id, part, data, first): (u32, u32, mlua::Buffer, Option<u32>)| {
            let vertices = packed_vertices(&data, "world.reshape")?;
            let (Some(part), Some(first)) = (part.checked_sub(1), first.unwrap_or(1).checked_sub(1)) else { return Err(rt("world.reshape: part and first count from 1")) };
            let mut c = lock(&core);
            sim(&c, "world.reshape")?;
            c.world.reshape_geometry(id, part as usize, first as usize, &vertices).map_err(rt)
        })),
        ("place", f!(core, move |_, (id, pos, yaw): (u32, Value, Option<f32>)| {
            let p = vec3(&pos, "world.place position")?;
            let mut c = lock(&core);
            sim(&c, "world.place")?;
            c.world.place(id, p, yaw).map_err(rt)
        })),
        ("warm", f!(core, move |_, (name, opts): (String, Option<Table>)| {
            let s = shape(&name)?;
            let mut look = Look::default();
            if let Some(t) = opts {
                for (k, v) in options(&t, &["color", "emissive", "roughness", "metal", "surface", "glass", "coverage"], "world.warm")? { look_key(&mut look, &k, &v)?; }
            }
            lock(&core).world.warm(&s, &look).map_err(rt)
        })),
        ("get", f!(core, move |lua, id: u32| {
            let c = lock(&core);
            match c.world.get(id) { Some(e) => Ok(Value::Table(entity_table(lua, id, e)?)), None => Ok(Value::Nil) }
        })),
        ("solid_box", f!(core, move |_, id: u32| {
            let c = lock(&core);
            let Some(e) = c.world.get(id).filter(|e| e.solid && e.terrain().is_none()) else {
                return Ok((None, None, None, None));
            };
            let b = e.bounds();
            Ok((Some(vector(b.center)), Some(vector(b.half)), Some(b.yaw), Some(e.tag.clone())))
        })),
        ("exists", f!(core, move |_, id: u32| Ok(lock(&core).world.get(id).is_some()))),
        ("remove", f!(core, move |_, id: u32| {
            let mut c = lock(&core);
            sim(&c, "world.remove")?;
            let removed = c.world.remove(id);
            if removed { c.rooms.check_geometry = true; }
            Ok(removed)
        })),
        ("clear", f!(core, move |_, ()| {
            let mut c = lock(&core);
            sim(&c, "world.clear")?;
            c.world.clear();
            c.rooms.clear();
            Ok(())
        })),
        ("find", f!(core, move |lua, tag: String| lua.create_sequence_from(lock(&core).world.find(&tag)))),
        ("count", f!(core, move |_, ()| Ok(lock(&core).world.entities.len()))),
        ("capacity", f!(core, move |_, ()| Ok(lock(&core).world.capacity()))),
        ("part_center", f!(core, move |_, path:String| Ok(lock(&core).world.part_center(&path).map(vector)))),
        ("warm_dents", f!(core, move |_, (list,count): (Table,usize)| {
            let mut paths=Vec::new();
            let mut path_bytes=0;
            for item in list.sequence_values::<String>() {
                let path=item?;
                path_bytes+=std::mem::size_of::<String>()+path.len();
                if path_bytes>64*1024 { return Err(rt("dent model path list exceeds 64 KiB")); }
                paths.push(path);
            }
            let mut c=lock(&core);sim(&c,"world.warm_dents")?;
            c.world.warm_dents(paths,count).map_err(rt)
        })),
        ("dent", f!(core, move |_, (id,fields,mask): (u32,Option<Table>,Option<u32>)| {
            let fields=fields.map(crate::vehicles::read_dents).transpose()?;
            let mut c=lock(&core);sim(&c,"world.dent")?;
            c.world.dent(id,fields,mask.unwrap_or(0)).map_err(rt)
        })),
        ("heightfield", f!(core, move |_, opts: Table| {
            let origin = vec3(&opts.raw_get("origin")?, "heightfield origin")?;
            let columns = opts.raw_get("columns")?;
            let spacing = opts.raw_get("spacing")?;
            let samples: Table = opts.raw_get("heights")?;
            use physics::terrain::{HeightGrid, RoadStrip};
            use physics::vehicle::surfaces::Surface;
            if samples.raw_len() > HeightGrid::MAX_SAMPLES { return Err(rt("heightfield sample budget exceeded")); }
            let heights = samples.sequence_values::<f32>().collect::<mlua::Result<Vec<_>>>()?;
            let grip = |name: Option<String>| {
                let name = name.as_deref().unwrap_or("grass");
                Surface::ALL.into_iter().find(|s| s.name()==name).ok_or_else(|| rt(format!("unknown terrain grip {name}")))
            };
            let base = grip(opts.raw_get("grip")?)?;
            let mut roads = Vec::new();
            let mut count = 0;
            if let Some(routes) = opts.raw_get::<Option<Table>>("roads")? {
                for route in routes.sequence_values::<Table>() {
                    let route = route?;
                    let points: Table = route.raw_get("points")?;
                    count += points.raw_len();
                    if count > HeightGrid::MAX_ROAD_POINTS || points.raw_len()<2 { return Err(rt("invalid heightfield road point count")); }
                    let points = points.sequence_values::<Table>().map(|p| {
                        let p = p?;
                        Ok(glam::Vec2::new(p.raw_get::<f32>(1)?-origin.x,p.raw_get::<f32>(2)?-origin.z))
                    }).collect::<mlua::Result<Vec<_>>>()?;
                    roads.push(RoadStrip { points, width: route.raw_get("width")?, surface: grip(route.raw_get("grip")?)? });
                }
            }
            let tag = opts.raw_get::<Option<String>>("tag")?.unwrap_or_default();
            let grid = HeightGrid::new(columns,spacing,&heights,base,&roads).map_err(rt)?;
            let mut c = lock(&core);
            sim(&c,"world.heightfield")?;
            c.world.add_heightfield(grid,origin,tag).map_err(rt)
        })),
        ("raycast", f!(core, move |lua, (origin, dir, max, opts): (Value, Value, Option<f32>, Option<Table>)| {
            let (o, d) = (vec3(&origin, "raycast origin")?, vec3(&dir, "raycast direction")?);
            let f = filter(opts, false)?;
            let c = lock(&core);
            let Some(h) = c.world.raycast(o, d, max.unwrap_or(1000.0), &f) else { return Ok(Value::Nil) };
            let t = lua.create_table()?;
            t.raw_set("id", h.id)?;
            t.raw_set("distance", h.distance)?;
            t.raw_set("point", vector(h.point))?;
            t.raw_set("normal", vector(h.normal))?;
            Ok(Value::Table(t))
        })),
        ("separate", f!(core, move |lua, (rows, opts): (Table, Option<Table>)| {
            let f = filter(opts, false)?;
            let mut walkers = Vec::with_capacity(rows.raw_len());
            // One key string each, not one per row.
            let [k_pos, k_base, k_vel, k_radius, k_dt] = ["pos", "base", "vel", "radius", "dt"].map(|k| lua.create_string(k));
            let (k_pos, k_base, k_vel, k_radius, k_dt) = (k_pos?, k_base?, k_vel?, k_radius?, k_dt?);
            for row in rows.sequence_values::<Table>() {
                let row = row?;
                let pos = vec3(&row.raw_get(&k_pos)?, "separate pos")?;
                let base: Value = row.raw_get(&k_base)?;
                let vel: Value = row.raw_get(&k_vel)?;
                let walker = crate::world::Walker {
                    base: if base.is_nil() { pos } else { vec3(&base, "separate base")? },
                    pos,
                    radius: row.raw_get::<Option<f32>>(&k_radius)?.unwrap_or(0.3),
                    dt: row.raw_get(&k_dt)?,
                    vel: if vel.is_nil() { Vec3::ZERO } else { vec3(&vel, "separate vel")? },
                };
                if !(walker.base.is_finite() && walker.pos.is_finite() && walker.vel.is_finite() && walker.radius.is_finite() && walker.dt.is_finite()) || walker.radius < 0. || walker.dt < 0. {
                    return Err(rt("world.separate: rows need finite base, pos, vel, radius >= 0 and dt >= 0"));
                }
                walkers.push(walker);
            }
            lock(&core).world.separate(&mut walkers, &f);
            lua.create_sequence_from(walkers.iter().map(|w| vector(w.pos)))
        })),
        ("overlap", f!(core, move |lua, (center, radius, opts): (Value, f32, Option<Table>)| {
            let p = vec3(&center, "overlap centre")?;
            let f = filter(opts, false)?;
            lua.create_sequence_from(lock(&core).world.overlap(p, radius, &f))
        })),
        ("move", f!(core, move |_, (id, vel, dt, opts): (u32, Value, f32, Option<Table>)| {
            let v = vec3(&vel, "move velocity")?;
            let mut f = filter(opts, true)?;
            f.ignore.push(id);
            let mut c = lock(&core);
            sim(&c, "world.move")?;
            let e = c.world.get(id).ok_or_else(|| rt(format!("world.move: no entity {id}")))?;
            let b = e.bounds();
            let (radius, height) = (b.half.x.min(b.half.z), b.half.y * 2.0);
            let (center, vel, grounded) = c.world.move_body(b.center, v, dt, radius, height, &f);
            let pos = e.pos + e.local_delta(center - b.center);
            c.world.place(id, pos, None).map_err(rt)?;
            Ok((vector(vel), grounded))
        })),
    ])?;

    table("fx", vec![
        ("water", f!(core, move |_, (source, at, strength): (f64, Value, Value)| {
            let at = vec3(&at, "fx.water position")?;
            let strength = number(&strength, "fx.water strength")?;
            if source.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&source) {
                return Err(rt("fx.water source must be a whole number from 0 to 4294967295"));
            }
            if !at.is_finite() || !(0.0..=1.0).contains(&strength) {
                return Err(rt("fx.water needs a finite position and a strength in [0, 1]"));
            }
            let mut c = lock(&core);
            sim(&c, "fx.water")?;
            if strength == 0.0 { return Ok(()); }
            let time = c.render_time(1.0);
            c.world.water_active = true;
            c.world.water_wakes.disturb(source as u32, at, time, strength);
            Ok(())
        })),
        ("warm_explosions", f!(core, move |_, ()| {
            let mut c = lock(&core);
            sim(&c, "fx.warm_explosions")?;
            c.world.explosions_prepared.get_or_insert(false);
            Ok(())
        })),
        ("explosion", f!(core, move |_, (pos, radius, light_range, opts): (Value, Value, Option<f32>, Option<Table>)| {
            let pos = vec3(&pos, "fx.explosion position")?;
            let radius = number(&radius, "fx.explosion radius")?;
            if !pos.is_finite() || !radius.is_finite() || radius <= 0.0 || radius > 200.0 {
                return Err(rt("fx.explosion needs a finite position and a radius in (0, 200] metres"));
            }
            if light_range.is_some_and(|reach| !(1.0..=500.0).contains(&reach)) {
                return Err(rt("fx.explosion light range must be 1 to 500 metres"));
            }
            let (mut merge, mut smoke, mut heat) = (true, 1.0, 1.0);
            if let Some(opts) = opts {
                for (k, v) in options(&opts, &["merge", "smoke", "heat"], "fx.explosion")? {
                    if k == "merge" { merge = v.as_boolean().ok_or_else(|| rt("fx.explosion merge must be true or false"))?; }
                    if k == "smoke" {
                        smoke = num(&v).filter(|s| (0.0..=1.0).contains(s)).ok_or_else(|| rt("fx.explosion smoke must be a number from 0 to 1"))?;
                    }
                    if k == "heat" {
                        heat = num(&v).filter(|h| (0.05..=1.0).contains(h)).ok_or_else(|| rt("fx.explosion heat must be a number from 0.05 to 1"))?;
                    }
                }
            }
            let mut c = lock(&core);
            sim(&c, "fx.explosion")?;
            let time = c.tick as f32 / c.tick_rate;
            c.world.explode(time, pos, radius, Vec3::new(1.0, 0.70, 0.20), light_range, merge, smoke, heat);
            Ok(())
        })),
        ("flame", f!(core, move |_, (pos, width, height, life): (Value, f32, f32, f32)| {
            let pos = vec3(&pos, "fx.flame position")?;
            if !pos.is_finite() || !(0.05..=4.).contains(&width) || !(0.1..=8.).contains(&height) || !(0.1..=4.).contains(&life) {
                return Err(rt("fx.flame needs a finite position, width 0.05..4 m, height 0.1..8 m and lifetime 0.1..4 s"));
            }
            let mut c = lock(&core);
            sim(&c, "fx.flame")?;
            let time = c.tick as f32 / c.tick_rate;
            c.world.render_effects().flame(time, pos, width, height, life);
            Ok(())
        })),
        ("exhaust_smoke", f!(core, move |_, (pos, radius): (Value, f32)| {
            let pos = vec3(&pos, "fx.exhaust_smoke position")?;
            if !pos.is_finite() || !(0.1..=8.).contains(&radius) {
                return Err(rt("fx.exhaust_smoke needs a finite position and a radius in [0.1, 8] metres"));
            }
            let mut c = lock(&core);
            sim(&c, "fx.exhaust_smoke")?;
            let time = c.tick as f32 / c.tick_rate;
            c.world.render_effects().exhaust_smoke(time, pos, radius);
            Ok(())
        })),
        ("gib_mist", f!(core, move |_, (pos, intensity): (Value, Value)| {
            let pos = vec3(&pos, "fx.gib_mist position")?;
            let intensity = number(&intensity, "fx.gib_mist intensity")?;
            if !pos.is_finite() || !intensity.is_finite() || !(0.35..=2.8).contains(&intensity) {
                return Err(rt("fx.gib_mist needs a finite position and an intensity in [0.35, 2.8]"));
            }
            let mut c = lock(&core);
            sim(&c, "fx.gib_mist")?;
            let time = c.tick as f32 / c.tick_rate;
            c.world.render_effects().gib_mist(time, pos, intensity);
            Ok(())
        })),
        ("particles", f!(core, move |_, (pos, opts): (Value, Option<Table>)| {
            use render::gpu_particles::{Emitter, Shape as PShape};
            let p = vec3(&pos, "fx.particles position")?;
            let o = match opts { Some(t) => options(&t, &["preset", "count", "speed", "direction", "spread", "velocity", "radius", "life", "size", "color", "color_end", "glow", "additive", "gravity", "drag", "turbulence", "bounce", "stretch", "shape", "duration"], "fx.particles")?, None => Vec::new() };
            let get = |k: &str| o.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
            let mut e = match get("preset").and_then(|v| v.as_string().map(|s| s.to_string_lossy())).as_deref().unwrap_or("sparks") {
                "sparks" => Emitter::sparks(), "embers" => Emitter::embers(), "burning" => Emitter::burning(), "dust" => Emitter::dust(),
                other => return Err(rt(format!("fx.particles: preset {other}? (sparks, embers, burning, dust)"))),
            };
            e.position = p;
            let pair = |v: &Value, what: &str| -> mlua::Result<[f32; 2]> {
                match v { Value::Table(t) => Ok([t.raw_get::<f32>(1)?, t.raw_get::<f32>(2)?]), v => { let n = number(v, what)?; Ok([n, n]) } }
            };
            if let Some(v) = get("count") { e.count = number(&v, "fx.particles count")?.clamp(0.0, 20000.0) as u32; }
            if let Some(v) = get("speed") { e.speed = pair(&v, "fx.particles speed")?; }
            if let Some(v) = get("life") { e.life = pair(&v, "fx.particles life")?; }
            if let Some(v) = get("size") { e.size = pair(&v, "fx.particles size")?; }
            if let Some(v) = get("direction") { e.direction = vec3(&v, "fx.particles direction")?; }
            if let Some(v) = get("velocity") { e.velocity = vec3(&v, "fx.particles velocity")?; }
            if let Some(v) = get("spread") { e.spread = number(&v, "fx.particles spread")?; }
            if let Some(v) = get("radius") { e.radius = number(&v, "fx.particles radius")?; }
            if let Some(v) = get("glow") { e.glow = number(&v, "fx.particles glow")?; }
            if let Some(v) = get("additive") { e.additive = number(&v, "fx.particles additive")?; }
            if let Some(v) = get("gravity") { e.gravity = number(&v, "fx.particles gravity")?; }
            if let Some(v) = get("drag") { e.drag = number(&v, "fx.particles drag")?; }
            if let Some(v) = get("turbulence") { e.turbulence = number(&v, "fx.particles turbulence")?; }
            if let Some(v) = get("bounce") { e.bounce = number(&v, "fx.particles bounce")?; }
            if let Some(v) = get("stretch") { e.stretch = number(&v, "fx.particles stretch")?; }
            if let Some(v) = get("duration") { e.duration = number(&v, "fx.particles duration")?; }
            if let Some(v) = get("color") { e.color[0] = glam::Vec4::from(color(&v, "fx.particles color")?); }
            if let Some(v) = get("color_end") { e.color[1] = glam::Vec4::from(color(&v, "fx.particles color_end")?); }
            if let Some(v) = get("shape") {
                e.shape = match v.as_string().map(|s| s.to_string_lossy()).as_deref() {
                    Some("soft") => PShape::Soft, Some("spark") => PShape::Spark, Some("ember") => PShape::Ember, Some("trail") => PShape::Trail,
                    _ => return Err(rt("fx.particles: shape is soft, spark, ember or trail")),
                };
            }
            let mut c = lock(&core);
            let time = c.tick as f32 / c.tick_rate;
            if let Some(pool) = c.world.gpu_particles() { pool.emit(time, &e); }
            Ok(())
        })),
        ("burst", f!(core, move |_, (pos, opts): (Value, Option<Table>)| {
            let (p, b) = (vec3(&pos, "fx.burst position")?, burst(opts)?);
            let mut c = lock(&core);
            sim(&c, "fx.burst")?;
            c.world.burst(p, &b).map_err(rt)
        })),
        ("ring", f!(core, move |_, (pos, opts): (Value, Option<Table>)| {
            let (p, r) = (vec3(&pos, "fx.ring position")?, ring(opts)?);
            let mut c = lock(&core);
            sim(&c, "fx.ring")?;
            c.world.ring(p, &r).map_err(rt)
        })),
        ("count", f!(core, move |_, ()| { let (p, r) = lock(&core).world.fx_count(); Ok((p, r)) })),
    ])?;

    table("camera", vec![
        ("set", f!(core, move |_, (p, opts): (i64, Table)| {
            let mut c = lock(&core);
            let i = player(&c, Some(p))?;
            let i = viewer(&c, i);
            let (mut cam, mut lens) = (c.roster[i].cam, c.roster[i].lens);
            for (k, v) in options(&opts, &["pos", "target", "fov", "near", "f_stop", "focus", "film"], "camera.set")? {
                match k.as_str() {
                    "pos" => cam.pos = vec3(&v, "camera pos")?,
                    "target" => cam.target = vec3(&v, "camera target")?,
                    "fov" => cam.fov = number(&v, "fov")?.clamp(5.0, 170.0),
                    "near" => cam.near = number(&v, "near")?.clamp(0.01, 50.0),
                    // Depth of field: f-number (0 turns it off), focus
                    // distance in metres (0: autofocus on the view centre)
                    // and film height in millimetres (24 is full frame).
                    "f_stop" => lens.f_stop = number(&v, "f_stop")?.clamp(0.0, 64.0),
                    "focus" => lens.focus = number(&v, "focus")?.clamp(0.0, 10000.0),
                    "film" => lens.film = number(&v, "film")?.clamp(8.0, 120.0),
                    _ => unreachable!(),
                }
            }
            c.roster[i].cam = cam;
            c.roster[i].lens = lens;
            Ok(())
        })),
        // A deliberate cut starts interpolation at the new shot. The
        // current camera and every other viewport stay untouched.
        ("cut", f!(core, move |_, p: i64| {
            let mut c = lock(&core);
            sim(&c, "camera.cut")?;
            let i = viewer(&c, player(&c, Some(p))?);
            let seat = &mut c.roster[i];
            seat.cam_prev = seat.cam;
            Ok(())
        })),
        // Who looks through which part of the screen: {[player id] = view},
        // views numbered from 1. Players on the same view share its camera
        // (the first of them in players.list() is the one camera.set moves);
        // the screen splits into as many parts as there are views. Players
        // left out keep theirs. A game splits the screen when its players
        // walk apart and joins it again when they come together.
        ("views", f!(core, move |_, t: Table| {
            let mut c = lock(&core);
            for pair in t.pairs::<i64, i64>() {
                let (id, n) = pair?;
                let i = player(&c, Some(id))?;
                if n < 1 || n > 8 { return Err(rt(format!("camera.views: view {n} for player {id} (1 to 8)"))); }
                c.roster[i].view = Some(n as usize - 1);
            }
            // Number the views 0.. in order, without gaps.
            let mut used: Vec<usize> = c.roster.iter().filter_map(|p| p.view).collect();
            used.sort_unstable();
            used.dedup();
            for p in &mut c.roster { if let Some(v) = p.view { p.view = used.iter().position(|u| *u == v); } }
            Ok(())
        })),
        // Compile the depth of field passes now, so the first shot that
        // opens a lens (`f_stop`) never stalls a frame.
        ("warm_lens", f!(core, move |_, ()| {
            lock(&core).world.lens_prepared.get_or_insert(false);
            Ok(())
        })),
        ("get", f!(core, move |lua, p: Option<i64>| {
            let c = lock(&core);
            let cam = c.roster[viewer(&c, player(&c, p)?)].cam;
            let t = lua.create_table()?;
            t.raw_set("pos", vector(cam.pos))?;
            t.raw_set("target", vector(cam.target))?;
            t.raw_set("fov", cam.fov)?;
            t.raw_set("near", cam.near)?;
            let lens = c.roster[viewer(&c, player(&c, p)?)].lens;
            t.raw_set("f_stop", lens.f_stop)?;
            t.raw_set("focus", lens.focus)?;
            t.raw_set("film", lens.film)?;
            Ok(t)
        })),
    ])?;

    table("sound", vec![
        ("play", f!(core, move |_, (name, opts): (String, Option<Table>)| {
            let (mut params, mut at, mut db, mut pitch) = (Vec::new(), None, 0.0, 1.0);
            if let Some(t) = opts {
                for (k, v) in options(&t, &[], "sound.play")? {
                    match k.as_str() {
                        "at" => at = Some(vec3(&v, "at")?.to_array()),
                        "db" => db = number(&v, "db")?,
                        "pitch" => pitch = number(&v, "pitch")?,
                        _ => { let x = number(&v, &k)?; params.push((k, x)); }
                    }
                }
            }
            let mut c = lock(&core);
            sim(&c, "sound.play")?;
            let tick = c.tick;
            c.sounds.play(&name, &params, at, db, pitch, tick).map_err(rt)
        })),
        ("set_param", f!(core, move |_, (h, param, value): (u32, String, f32)| { lock(&core).sounds.set(h, &param, value); Ok(()) })),
        ("move_to", f!(core, move |_, (h, at): (u32, Value)| {
            let pos = vec3(&at, "sound.move_to position")?;
            let c = lock(&core);
            sim(&c, "sound.move_to")?;
            c.sounds.move_to(h, pos.to_array());
            Ok(())
        })),
        ("stop", f!(core, move |_, h: u32| { lock(&core).sounds.stop(h); Ok(()) })),
        ("list", f!(core, move |lua, ()| { let c = lock(&core); let b = &c.sounds.bank; let mut names: Vec<String> = b.patches.keys().chain(b.sampled.keys()).cloned().collect(); names.sort(); names.dedup(); lua.create_sequence_from(names) })),
        ("has", f!(core, move |_, name: String| { let c = lock(&core); Ok(c.sounds.bank.has(&name)) })),
        ("recorded", f!(core, move |_, name: String| { let c = lock(&core); Ok(c.sounds.bank.is_sampled(&name)) })),
    ])?;

    table("hud", vec![
        ("text", f!(core, move |_, (text, x, y, opts): (Value, f32, f32, Option<Table>)| {
            let text = match &text { Value::String(s) => s.to_string_lossy(), other => other.to_string()? };
            let (mut size, mut col, mut align, mut width) = (24.0, [1.0; 4], TextAlign::Left, 0.0);
            let (mut outline, mut ink, mut font) = (0.0, [0.0, 0.0, 0.0, 1.0], FontFace::Body);
            if let Some(t) = opts {
                for (k, v) in options(&t, &["size", "color", "align", "width", "outline", "outline_color", "font"], "hud.text")? {
                    match k.as_str() {
                        "size" => size = number(&v, "size")?.clamp(4.0, 400.0),
                        "color" => col = color(&v, "color")?,
                        "width" => width = number(&v, "width")?,
                        "outline" => outline = number(&v, "outline")?.clamp(0.0, 64.0),
                        "outline_color" => ink = color(&v, "outline_color")?,
                        "font" => font = font_named(&lock(&core), &v.to_string()?)?,
                        "align" => align = match v.to_string()?.as_str() {
                            "left" => TextAlign::Left, "center" => TextAlign::Center, "right" => TextAlign::Right,
                            a => return Err(rt(format!("align {a:?}: left, center or right"))),
                        },
                        _ => unreachable!(),
                    }
                }
            }
            lock(&core).hud.push(HudItem::Text { text, pos: [x, y], size, color: col, align, width, outline, ink, font });
            Ok(())
        })),
        // Pad button `button` as player `p` presses it (`p` nil: the first
        // player): a coloured disc or pill on a pad, the key's cap on a
        // keyboard (or keyboard half). Returns its width.
        ("button", f!(core, move |_, (p, button, x, y, size, alpha): (Value, String, f32, f32, Option<f32>, Option<f32>)| {
            let mut c = lock(&core);
            let i = player_arg(&c, &p)?;
            Ok(draw_button(&mut c, i, &button, x, y, size.unwrap_or(32.0).clamp(4.0, 400.0), alpha.unwrap_or(1.0).clamp(0.0, 1.0)))
        })),
        // The key that presses `button` for player `p` ("Space", ",",
        // "WASD" for `move`), or nil on a pad.
        ("key", f!(core, move |_, (p, button): (Value, String)| {
            let c = lock(&core);
            let i = player_arg(&c, &p)?;
            Ok(player_device(&c, i).and_then(|d| app::key_label(d, &button)).map(String::from))
        })),
        // A box, with rounded corners when `radius` (pixels) is given.
        ("box", f!(core, move |_, (x, y, w, h, col, radius): (f32, f32, f32, f32, Option<Value>, Option<f32>)| {
            let col = match col { Some(v) => color(&v, "hud.box colour")?, None => [0.0, 0.0, 0.0, 0.5] };
            let mut c = lock(&core);
            match radius {
                Some(r) if r > 0.5 && w > 0.0 && h > 0.0 => rounded(&mut c.hud, [x, y, w, h], r, col),
                _ => c.hud.push(HudItem::Box { rect: [x, y, w, h], color: col, radius: 0.0 }),
            }
            Ok(())
        })),
        ("polygon", f!(core, move |_, (xy, col): (Table, Option<Value>)| {
            let count = xy.raw_len();
            if !(6..=256).contains(&count) || count % 2 != 0 {
                return Err(rt("hud.polygon: expected 3 to 128 points as {x1, y1, x2, y2, ...}"));
            }
            let color = match col { Some(v) => color(&v, "hud.polygon colour")?, None => [0.0, 0.0, 0.0, 0.5] };
            let coord = |i| -> mlua::Result<f32> {
                num(&xy.raw_get(i)?).filter(|x| x.is_finite())
                    .ok_or_else(|| rt(format!("hud.polygon: coordinate {i} must be a finite number")))
            };
            let mut points = Vec::with_capacity(count / 2);
            for i in (1..=count).step_by(2) { points.push([coord(i)?, coord(i + 1)?]); }
            lock(&core).hud.push(HudItem::Polygon { points, color });
            Ok(())
        })),
        // Turn and scale everything drawn after this around (x, y):
        // `degrees` clockwise, `scale` times as large. No arguments: straight
        // again. Each draw starts straight.
        ("tilt", f!(core, move |_, (x, y, degrees, scale): (Option<f32>, Option<f32>, Option<f32>, Option<f32>)| {
            let (angle, scale) = (degrees.unwrap_or(0.0).to_radians(), scale.unwrap_or(1.0).clamp(0.0, 100.0));
            let pivot = [x.unwrap_or(0.0), y.unwrap_or(0.0)];
            if !(pivot[0].is_finite() && pivot[1].is_finite() && angle.is_finite() && scale.is_finite()) { return Err(rt("hud.tilt: x, y, degrees and scale must be numbers")); }
            lock(&core).hud.push(HudItem::Tilt { pivot, angle, scale });
            Ok(())
        })),
        // A filled disc around (x, y).
        ("circle", f!(core, move |_, (x, y, radius, col): (f32, f32, f32, Option<Value>)| {
            let col = match col { Some(v) => color(&v, "hud.circle colour")?, None => [0.0, 0.0, 0.0, 0.5] };
            if radius > 0.0 { lock(&core).hud.push(HudItem::Circle { center: [x, y], radius, color: col }); }
            Ok(())
        })),
        ("face", f!(core, move |_, (id, x, y, size): (u32, f32, f32, f32)| {
            let mut c = lock(&core);
            let Some(face) = c.roster.iter_mut().find(|p| p.id == id).and_then(Player::portrait) else { return Ok(false) };
            let [bx, by, bs, _] = face.bounds();
            let k = size / bs.max(1) as f32;
            for (r, col) in face.runs() {
                if r[0] + r[2] <= bx as f32 || r[0] >= (bx + bs) as f32 || r[1] < by as f32 || r[1] >= (by + bs) as f32 { continue; }
                let x0 = r[0].max(bx as f32);
                let x1 = (r[0] + r[2]).min((bx + bs) as f32);
                c.hud.push(HudItem::Box { rect: [x + (x0 - bx as f32) * k, y + (r[1] - by as f32) * k, (x1 - x0) * k + 0.5, k + 0.5], color: col, radius: -1.0 });
            }
            Ok(true)
        })),
        ("size", f!(core, move |_, ()| { let s = lock(&core).screen; Ok((s[0], s[1])) })),
        // Pixels per point of a 720-line layout: the output height / 720,
        // times the UI scale (1.4 on a phone or tablet, `WARP_UI_SCALE`).
        ("unit", f!(core, move |_, ()| { let s = lock(&core).screen; Ok(s[1] as f32 / 720.0 * crate::ui_scale()) })),
        ("measure", f!(core, move |_, (text, size, font): (Value, Option<f32>, Option<String>)| {
            let face = match font { Some(name) => font_named(&lock(&core), &name)?, None => FontFace::Body };
            let text = match &text { Value::String(s) => s.to_string_lossy(), other => other.to_string()? };
            let [w, h] = render::hud::measure(&text, face, size.unwrap_or(24.0).clamp(4.0, 400.0));
            Ok((w, h))
        })),
        ("project", f!(core, move |_, (pos, p): (Value, Option<i64>)| {
            let at = vec3(&pos, "hud.project position")?;
            let c = lock(&core);
            let i = viewer(&c, player(&c, p)?);
            let v = c.roster[i].view.and_then(|v| c.views.get(v)).copied().unwrap_or([0.0, 0.0, c.screen[0] as f32, c.screen[1] as f32]);
            // The camera this frame is drawn with, between two ticks: a label
            // must move with the picture, not at the tick rate.
            let cam = if c.phase == Phase::Draw { c.roster[i].cam_prev.towards(&c.roster[i].cam, c.draw_alpha) } else { c.roster[i].cam };
            Ok(match project(&cam, v, at) { Some([x, y]) => (Value::Number(x as f64), Value::Number(y as f64)), None => (Value::Nil, Value::Nil) })
        })),
        // The mouse for the player on the whole keyboard (or the first
        // player when no host seats anyone): x, y in HUD pixels, that
        // player's id and a count that goes up whenever it moves. Nil
        // without a keyboard player or a pointer over the window.
        ("pointer", f!(core, move |_, ()| {
            let c = lock(&core);
            let Some(at) = c.pointer else { return Ok(mlua::MultiValue::new()) };
            let kb = (0..c.roster.len()).find(|&i| !c.roster[i].bot && player_device(&c, i) == Some(app::Device::Keyboard))
                .or_else(|| (!c.roster.is_empty() && c.roster.iter().all(|p| p.bot || p.seat.and_then(app::seat_device).is_none())).then_some(0));
            let Some(i) = kb else { return Ok(mlua::MultiValue::new()) };
            Ok(mlua::MultiValue::from_vec(vec![Value::Number(at[0] as f64), Value::Number(at[1] as f64), Value::Integer(c.roster[i].id as mlua::Integer), Value::Integer(c.pointer_moves as mlua::Integer)]))
        })),
        // The point at `height` (metres) on the level floor under HUD pixel
        // x, y, as player `p` sees it: where a mouse aims. Nil when that
        // ray never comes down to it.
        ("ground", f!(core, move |_, (x, y, height, p): (f32, f32, Option<f32>, Option<i64>)| {
            let c = lock(&core);
            let i = viewer(&c, player(&c, p)?);
            let v = c.roster[i].view.and_then(|v| c.views.get(v)).copied().unwrap_or([0.0, 0.0, c.screen[0] as f32, c.screen[1] as f32]);
            Ok(match ground(&c.roster[i].cam, v, [x, y], height.unwrap_or(0.0)) { Some(at) => vector(at), None => Value::Nil })
        })),
        // The system pointer as a crosshair while `on` (a game aimed with
        // the mouse): drawn by the OS or browser, it never lags a frame.
        ("crosshair", f!(core, move |_, on: bool| { lock(&core).crosshair = on; Ok(()) })),
        ("view", f!(core, move |_, p: Option<i64>| {
            let c = lock(&core);
            let i = player(&c, p)?;
            let v = c.roster[viewer(&c, i)].view.and_then(|v| c.views.get(v)).copied().unwrap_or([0.0, 0.0, c.screen[0] as f32, c.screen[1] as f32]);
            Ok((v[0], v[1], v[2], v[3]))
        })),
    ])?;

    table("sky", vec![
        ("set", f!(core, move |_, name: String| {
            let choice = SkyChoice::parse(&name).map_err(rt)?;
            lock(&core).sky = choice;
            Ok(())
        })),
        ("get", f!(core, move |_, ()| Ok(lock(&core).sky.name()))),
        ("set_time", f!(core, move |_, (hour, look): (f32, Option<String>)| {
            let mut c = lock(&core);
            sim(&c, "sky.set_time")?;
            if !hour.is_finite() { return Err(rt("sky.set_time needs a finite hour")); }
            let hour = hour.rem_euclid(24.);
            let weather = render::sky::WeatherLook::parse(look.as_deref().unwrap_or("clear")).map_err(rt)?;
            let previous = match c.sky {
                SkyChoice::Clock { hour: old, weather: w, .. }
                    if w == weather && ((hour-old+12.).rem_euclid(24.)-12.).abs() < 0.25 => old,
                _ => hour,
            };
            c.sky = SkyChoice::Clock { previous, hour, weather };
            Ok(())
        })),
        ("clouds", f!(core, move |_, value: Value| {
            let mut c = lock(&core);
            sim(&c, "sky.clouds")?;
            c.light.sky_volume = cloud_volume(value)?;
            Ok(())
        })),
        // Bake a sky the game will switch to later, in the background, so
        // the switch does not stall a frame (a bake is a few hundred ms).
        ("warm", f!(core, move |_, name: String| {
            let _ = &core;
            crate::game::warm_sky(SkyChoice::parse(&name).map_err(rt)?);
            Ok(())
        })),
    ])?;

    table("light", vec![
        ("set", f!(core, move |_, opts: Table| {
            let mut c = lock(&core);
            for (k, v) in options(&opts, &["sun", "sun_lux", "sky_lux", "low_shadows", "shadow_area", "reflections", "exposure", "exposure_min", "exposure_max", "exposure_bias", "adapt_speed", "fog_start", "fog_end", "fog_density"], "light.set")? {
                let l = &mut c.light;
                match k.as_str() {
                    "sun" => l.sun = Some(vec3(&v, "sun")?.try_normalize().ok_or_else(|| rt("sun: a direction towards the sun, not zero"))?),
                    "sun_lux" => l.sun_lux = Some(number(&v, &k)?.max(0.0)),
                    "sky_lux" => l.sky_lux = Some(number(&v, &k)?.max(0.0)),
                    "low_shadows" => l.low_shadows = Some(number(&v, &k)?.clamp(0.0, 1000.0)),
                    "shadow_area" => l.shadow_area = match &v {
                        Value::Boolean(false) => None,
                        Value::Table(t) => {
                            let (mut at, mut radius) = (None, None);
                            for (k, v) in options(t, &["at", "radius"], "light.set shadow_area")? {
                                if k == "at" { at = Some(vec3(&v, "shadow_area.at")?); } else { radius = Some(number(&v, "shadow_area.radius")?); }
                            }
                            match (at, radius) {
                                (Some(at), Some(r)) if at.is_finite() && r > 0.0 => Some((at, r.min(1000.0))),
                                _ => return Err(rt("shadow_area: {at = vector, radius = metres above 0}, or false")),
                            }
                        }
                        _ => return Err(rt("shadow_area: {at = vector, radius = metres above 0}, or false")),
                    },
                    "reflections" => l.reflections = Some(boolean(&v, &k)?),
                    // A number fixes the exposure (EV100); "auto" meters it.
                    "exposure" => match &v {
                        Value::String(s) if s.to_string_lossy() == "auto" => { l.auto.get_or_insert_with(Default::default); }
                        _ => { l.ev100 = Some(number(&v, "exposure: a number (EV100) or \"auto\"")?); l.auto = None; }
                    },
                    "exposure_min" | "exposure_max" | "exposure_bias" | "adapt_speed" => {
                        let x = number(&v, &k)?;
                        let a = l.auto.get_or_insert_with(Default::default);
                        match k.as_str() {
                            "exposure_min" => a.min_ev100 = x,
                            "exposure_max" => a.max_ev100 = x,
                            "exposure_bias" => a.compensation = x.clamp(-8.0, 8.0),
                            // Eyes adapt to the dark about three times slower.
                            _ => { let x = x.max(0.0); a.speed_light = x; a.speed_dark = x / 3.0; }
                        }
                    }
                    "fog_start" => l.fog[0] = Some(number(&v, &k)?),
                    "fog_end" => l.fog[1] = Some(number(&v, &k)?),
                    "fog_density" => l.fog[2] = Some(number(&v, &k)?.max(0.0)),
                    _ => unreachable!(),
                }
            }
            Ok(())
        })),
        ("reset", f!(core, move |_, ()| { lock(&core).light = LightOverride::default(); Ok(()) })),
    ])?;

    table("post", vec![
        ("set", f!(core, move |_, opts: Table| {
            let mut c = lock(&core);
            for (k, v) in options(&opts, &["bloom", "bloom_radius", "bloom_threshold", "bloom_wide", "contrast", "saturation", "vignette", "grain", "aberration"], "post.set")? {
                if k == "bloom_wide" { c.post.bloom_wide = boolean(&v, "bloom_wide")?; continue; }
                let x = number(&v, &k)?;
                let p = &mut c.post;
                match k.as_str() {
                    "bloom" => p.bloom = Some(x.clamp(0.0, 2.0)),
                    "bloom_radius" => p.bloom_radius = x.round().clamp(1.0, render::bloom::MAX_ROUNDS as f32) as u32,
                    "bloom_threshold" => p.bloom_threshold = x.clamp(0.0, 16.0),
                    "contrast" => p.contrast = x.clamp(0.5, 2.0),
                    "saturation" => p.saturation = x.clamp(0.0, 2.0),
                    "vignette" => p.vignette = x.clamp(0.0, 1.0),
                    "grain" => p.grain = x.clamp(0.0, 1.0),
                    "aberration" => p.aberration = x.clamp(0.0, 16.0),
                    _ => unreachable!(),
                }
            }
            Ok(())
        })),
        ("reset", f!(core, move |_, ()| { lock(&core).post = Post::default(); Ok(()) })),
    ])?;

    let lights = lua.create_table()?;
    lights.raw_set("supports_parent", true)?;
    define_table("lights", lights, vec![
        ("room", f!(core, move |_, (id, opts): (u32, Option<Table>)| {
            let mut c = lock(&core);
            sim(&c, "lights.room")?;
            if !c.rooms.enabled { return Err(rt("lights.room needs room_lighting = true in game.toml")); }
            let Some(t) = opts else { c.rooms.remove(id); return Ok(()); };
            options(&t, &["min", "max", "entities", "panels"], "lights.room")?;
            let min = vec3(&t.get("min")?, "room min")?;
            let max = vec3(&t.get("max")?, "room max")?;
            crate::room_lighting::grid(min, max).map_err(rt)?;
            let ids = t.get::<Table>("entities")?.sequence_values::<u32>()
                .take(c.world.capacity() + 1).collect::<mlua::Result<Vec<_>>>()?;
            if ids.is_empty() || ids.len() > c.world.capacity() || ids.iter().any(|id| c.world.get(*id).is_none()) {
                return Err(rt("lights.room needs live world entity IDs"));
            }
            let mut panels = Vec::new();
            if let Some(list) = t.get::<Option<Table>>("panels")? {
                for item in list.sequence_values::<Table>() {
                    let t = item?;
                    options(&t, &["pos", "color", "intensity", "range", "width", "depth"], "room panel")?;
                    let pos = vec3(&t.get("pos")?, "panel pos")?;
                    let rgb = color(&t.get("color")?, "room panel color")?;
                    let linear = Vec3::new(rgb[0],rgb[1],rgb[2]).powf(2.2);
                    let panel = crate::room_scene::panel(pos, linear, t.get("intensity")?, t.get("range")?, t.get("width")?, t.get("depth")?).map_err(rt)?;
                    panels.push(panel);
                    if panels.len() > 8 { return Err(rt("lights.room accepts at most eight ceiling panels")); }
                }
            }
            c.rooms.set(id, min, max, ids, panels).map_err(rt)
        })),
        ("set", f!(core, move |_, list: Table| {
            let mut lamps = Vec::new();
            for item in list.sequence_values::<Table>() {
                let t = item?;
                let mut l = Lamp { pos: Vec3::ZERO, color: [1.0; 3], intensity: 1.0, range: 6.0 };
                for (k, v) in options(&t, &["pos", "color", "intensity", "range"], "lights.set")? {
                    match k.as_str() {
                        "pos" => l.pos = vec3(&v, "light pos")?,
                        "color" => { let c = color(&v, "light color")?; l.color = [c[0], c[1], c[2]]; }
                        "intensity" => l.intensity = number(&v, "intensity")?.clamp(0.0, 10_000.0),
                        "range" => l.range = number(&v, "range")?.clamp(0.5, 200.0),
                        _ => unreachable!(),
                    }
                }
                if lamps.len() == MAX_LAMPS { return Err(rt(format!("lights.set: at most {MAX_LAMPS} lights"))); }
                lamps.push(l);
            }
            lock(&core).lamps = lamps;
            Ok(())
        })),
        ("spots", f!(core, move |_, list: Table| {
            let mut spots = Vec::new();
            for item in list.sequence_values::<Table>() {
                let t = item?;
                let mut l = Spot { parent: None, pos: Vec3::ZERO, dir: Vec3::NEG_Y, color: [1.0; 3], intensity: 1000.0, range: 15.0, angle: 30f32.to_radians(), inner: -1.0 };
                for (k, v) in options(&t, &["pos", "dir", "color", "intensity", "range", "angle", "inner", "parent"], "lights.spots")? {
                    match k.as_str() {
                        "parent" => l.parent = Some(t.raw_get::<u32>("parent")?),
                        "pos" => l.pos = vec3(&v, "spot pos")?,
                        "dir" => l.dir = vec3(&v, "spot dir")?,
                        "color" => { let c = color(&v, "spot color")?; l.color = [c[0], c[1], c[2]]; }
                        "intensity" => l.intensity = number(&v, "intensity")?.clamp(0.0, 1_000_000.0),
                        "range" => l.range = number(&v, "range")?.clamp(1.0, 500.0),
                        "angle" => l.angle = number(&v, "angle")?.clamp(2.0, 74.0).to_radians(),
                        "inner" => l.inner = number(&v, "inner")?.max(0.0).to_radians(),
                        _ => unreachable!(),
                    }
                }
                if l.dir.length_squared() < 1e-8 { return Err(rt("lights.spots: dir must not be zero".to_string())); }
                l.dir = l.dir.normalize();
                l.inner = if l.inner < 0.0 { l.angle * 0.6 } else { l.inner.min(l.angle * 0.98) };
                if spots.len() == MAX_SPOTS { return Err(rt(format!("lights.spots: at most {MAX_SPOTS} spots"))); }
                spots.push(l);
            }
            let mut c = lock(&core);
            if spots.iter().filter_map(|s| s.parent).any(|id| c.world.get(id).is_none()) {
                return Err(rt("lights.spots: parent must be a live world entity"));
            }
            c.spots = spots;
            Ok(())
        })),
        ("clear", f!(core, move |_, ()| { let mut c = lock(&core); c.lamps.clear(); c.spots.clear(); Ok(()) })),
    ])?;

    table("humans", vec![
        ("pointing_arm", f!(core, move |_, (pool, look): (String, usize)| {
            let mut c = lock(&core);
            sim(&c, "humans.pointing_arm")?;
            let (person, skin) = c.humans.fitted_profile(&pool, look).map_err(rt)?;
            crate::pointing_arm::spawn(&mut c.world, &person, skin).map_err(rt)
        })),
        ("spawn", f!(core, move |_, (pool, opts): (String, Option<Table>)| {
            let mut c = lock(&core);
            sim(&c, "humans.spawn")?;
            let (mut pos, mut yaw, mut look, mut resident, mut scale) = (Vec3::ZERO, 0.0, None, None, 1.0);
            if let Some(t) = opts {
                for (k, v) in options(&t, &["pos", "yaw", "look", "resident", "scale"], "humans.spawn")? {
                    match k.as_str() {
                        "pos" => pos = vec3(&v, "humans.spawn pos")?,
                        "yaw" => yaw = number(&v, "humans.spawn yaw")?,
                        "look" => look = Some(t.raw_get::<usize>("look")?),
                        "resident" => resident = Some(t.raw_get::<usize>("resident")?),
                        "scale" => scale = number(&v, "humans.spawn scale")?,
                        _ => unreachable!(),
                    }
                }
            }
            if !(0.25..=4.0).contains(&scale) { return Err(rt("humans.spawn scale must be 0.25 to 4".to_string())); }
            let id = c.humans.spawn_with_look(&pool, pos, yaw, look, resident).map_err(rt)?;
            if let Some(id) = id { c.humans.scale(id, scale); }
            Ok(id)
        })),
        ("set", f!(core, move |_, (id, opts): (u32, Table)| {
            let mut c = lock(&core);
            sim(&c, "humans.set")?;
            let o = options(&opts, &["pos", "yaw", "pose", "t", "tired", "coil", "visible", "grip", "support", "pitch", "motion", "grounded", "floor", "shirt", "skin", "ride", "look_at"], "humans.set")?;
            let Some(p) = c.humans.people.get_mut(&id) else { return Ok(false) };
            let mut up = false;
            let mut reset_phase = false;
            for (k, v) in o {
                match k.as_str() {
                    "pos" => p.pos = vec3(&v, "humans.set pos")?,
                    "visible" => p.set_visible(boolean(&v, "humans.set visible")?),
                    "motion" => p.motion = boolean(&v, "humans.set motion")?,
                    "grounded" => p.grounded = boolean(&v, "humans.set grounded")?,
                    "floor" => {
                        let floor = vec3(&v, "humans.set floor")?;
                        if !floor.is_finite() { return Err(rt("humans.set floor: a finite velocity in m/s")); }
                        p.floor = floor;
                    }
                    "yaw" => p.yaw = number(&v, "humans.set yaw")?,
                    "t" => p.t = number(&v, "humans.set t")?.clamp(0.0, 1.0),
                    "grip" => p.hold.grip = vec3(&v, "humans.set grip")?,
                    "support" => p.hold.support = vec3(&v, "humans.set support")?,
                    "ride" => {
                        let Value::Table(t) = &v else { return Err(rt("humans.set ride: expected a table".to_string())) };
                        let mut r = p.ride;
                        for (key, value) in options(t, &["pelvis", "chest", "hand_l", "hand_r", "foot_l", "foot_r", "loose"], "humans.set ride")? {
                            if key == "loose" { r.loose = boolean(&value, "humans.set ride loose")?; continue; }
                            let at = vec3(&value, "humans.set ride")?;
                            match key.as_str() {
                                "pelvis" => r.pelvis = at, "chest" => r.chest = at,
                                "hand_l" => r.hand_l = at, "hand_r" => r.hand_r = at,
                                "foot_l" => r.foot_l = at, "foot_r" => r.foot_r = at,
                                _ => unreachable!(),
                            }
                        }
                        if !r.is_finite() { return Err(rt("humans.set ride needs finite points".to_string())); }
                        p.ride = r;
                    }
                    "pitch" => p.hold.pitch = number(&v, "humans.set pitch")?.clamp(-1.45, 1.45),
                    // They watch it until told otherwise; false lets them look about again.
                    "look_at" => p.gaze.wanted = if matches!(v, Value::Boolean(false) | Value::Nil) { None } else { Some(vec3(&v, "humans.set look_at")?) },
                    "tired" => p.tired = number(&v, "humans.set tired")?.clamp(0.0, 1.0),
                    "coil" => p.coil = number(&v, "humans.set coil")?.clamp(-1.0, 1.0),
                    // A pool with `dye = true` wears these; false goes back to the look's own.
                    "shirt" | "skin" => {
                        let dye = if matches!(v, Value::Boolean(false) | Value::Nil) { None } else { let [r, g, b, _] = color(&v, "humans.set colour")?; Some([r, g, b]) };
                        p.dye[usize::from(k == "skin")] = dye;
                    }
                    "pose" => {
                        let name = match &v { Value::String(s) => s.to_str()?.to_string(), _ => return Err(rt("humans.set pose: expected a string".to_string())) };
                        if !crate::humans::POSES.contains(&name.as_str()) { return Err(rt(format!("humans.set: pose {name:?} (one of {})", crate::humans::POSES.join(", ")))); }
                        up |= !matches!(name.as_str(), "dead" | "down");
                        reset_phase = p.pose != name && crate::humans::is_traversal(&name);
                        p.set_pose(name);
                    }
                    _ => unreachable!(),
                }
            }
            if reset_phase { p.start_traversal(); }
            if up { c.humans.stand(id); }
            Ok(true)
        })),
        ("seated", f!(core, move |_, (id, mode, seconds, yaw, speaking, height): (u32, String, f32, f32, f32, f32)| {
            let mut c = lock(&core);
            sim(&c, "humans.seated")?;
            let Some(p) = c.humans.people.get_mut(&id) else { return Ok(false) };
            p.seated(&mode, seconds, yaw, speaking, height).map_err(rt)
        })),
        ("at_table", f!(core, move |_, (id, seconds, height, opts): (u32, f32, f32, Table)| {
            let mut a = crate::humans::TablePose::default();
            for (key, value) in options(&opts, &["head", "eyes", "lean", "lift", "reach", "push", "pinch", "curve", "chin", "stroke", "smile", "brow", "lids", "smirk", "tension"], "humans.at_table")? {
                match key.as_str() {
                    "head" => a.head = vec3(&value, "head")?,
                    "eyes" => a.eyes = vec3(&value, "eyes")?,
                    "lean" => a.lean = number(&value, "lean")?,
                    "lift" => a.lift = number(&value, "lift")?,
                    "reach" => a.reach = number(&value, "reach")?,
                    "push" => a.push = number(&value, "push")?,
                    "pinch" => a.pinch = number(&value, "pinch")?,
                    "curve" => a.curve = number(&value, "curve")?,
                    "chin" => a.chin = number(&value, "chin")?,
                    "stroke" => a.stroke = number(&value, "stroke")?,
                    "smile" => a.smile = number(&value, "smile")?,
                    "brow" => a.brow = number(&value, "brow")?,
                    "lids" => a.lids = number(&value, "lids")?,
                    "smirk" => a.smirk = number(&value, "smirk")?,
                    "tension" => a.tension = number(&value, "tension")?,
                    _ => unreachable!(),
                }
            }
            let mut c = lock(&core);
            sim(&c, "humans.at_table")?;
            let Some(p) = c.humans.people.get_mut(&id) else { return Ok(false) };
            p.at_table(seconds, height, a).map_err(rt)
        })),
        ("voice", f!(core, move |_, (id, level): (u32, f32)| {
            let mut c = lock(&core);
            sim(&c, "humans.voice")?;
            if !level.is_finite() { return Err(rt("humans.voice needs a finite level")); }
            let Some(p) = c.humans.people.get_mut(&id) else { return Ok(false) };
            p.voice = Some(level.clamp(0., 1.));
            Ok(true)
        })),
        ("obstacles", f!(core, move |_, list: Table| {
            let mut c = lock(&core);
            sim(&c, "humans.obstacles")?;
            let mut boxes = std::collections::BTreeMap::new();
            for item in list.sequence_values::<Table>() {
                let t = item?;
                let id = t.raw_get::<u32>("id")?;
                let pos = vec3(&t.raw_get("pos")?, "obstacle pos")?;
                let size = vec3(&t.raw_get("size")?, "obstacle size")?;
                let yaw = t.raw_get::<Option<f32>>("yaw")?.unwrap_or(0.);
                let previous = t.raw_get::<Option<Value>>("prevPos")?.map(|v| vec3(&v, "obstacle prevPos")).transpose()?.unwrap_or(pos);
                let previous_yaw = t.raw_get::<Option<f32>>("prevYaw")?.unwrap_or(yaw);
                if !pos.is_finite() || !previous.is_finite() || !size.is_finite() || size.min_element() <= 0.
                    || !yaw.is_finite() || !previous_yaw.is_finite() { return Err(rt("humans.obstacles needs finite poses and positive box sizes")); }
                let shape = kern::collide::YawBox::new(pos, size, yaw);
                let vehicle = t.raw_get::<Option<u32>>("vehicle")?;
                let profile = t.raw_get::<Option<String>>("profile")?;
                if vehicle.is_none() && profile.is_some() { return Err(rt("humans.obstacles profile needs a vehicle")); }
                let chassis = vehicle.map(|car| {
                    c.world.fleet.as_ref().and_then(|fleet| fleet.chassis_contact(car, profile.as_deref()))
                        .ok_or_else(|| rt(format!("humans.obstacles: unknown vehicle {car} or contact profile")))
                }).transpose()?;
                if boxes.insert(id, crate::ragdoll::Obstacle { shape, previous, previous_yaw, chassis }).is_some() {
                    return Err(rt("humans.obstacles needs a distinct id for each box"));
                }
                if boxes.len() > crate::ragdoll::MAX_OBSTACLES { return Err(rt("humans.obstacles takes up to 64 nearby boxes")); }
            }
            c.humans.set_obstacles(boxes);
            Ok(())
        })),
        ("recover", f!(core, move |_, id: u32| {
            let mut c = lock(&core);
            sim(&c, "humans.recover")?;
            Ok(c.humans.recover(id).map(vector).unwrap_or(Value::Nil))
        })),
        ("ragdoll_raycast", f!(core, move |_, (id, origin, dir, limit): (u32, Value, Value, f32)| {
            let origin = vec3(&origin, "ragdoll ray origin")?;
            let dir = vec3(&dir, "ragdoll ray direction")?;
            if !origin.is_finite() || !dir.is_finite() || !limit.is_finite() || limit < 0. {
                return Err(rt("humans.ragdoll_raycast needs a finite ray and nonnegative range"));
            }
            Ok(lock(&core).humans.ragdoll_raycast(id, origin, dir, limit))
        })),
        ("ragdoll_closest", f!(core, move |_, (id, point): (u32, Value)| {
            let point = vec3(&point, "ragdoll query position")?;
            if !point.is_finite() { return Err(rt("humans.ragdoll_closest needs a finite position")); }
            Ok(lock(&core).humans.ragdoll_closest(id, point).map(vector).unwrap_or(Value::Nil))
        })),
        ("ragdoll_hit", f!(core, move |_, (id, point, velocity): (u32, Value, Value)| {
            let point = vec3(&point, "ragdoll hit position")?;
            let velocity = vec3(&velocity, "ragdoll hit velocity")?;
            if !point.is_finite() || !velocity.length_squared().is_finite() { return Err(rt("humans.ragdoll_hit needs finite position and velocity")); }
            let mut c = lock(&core);
            sim(&c, "humans.ragdoll_hit")?;
            c.humans.ragdoll_hit(id, point, velocity).map_err(rt)
        })),
        ("ragdoll_impact", f!(core, move |_, (id, point, kick, carried): (u32, Value, Value, Option<Value>)| {
            let point = vec3(&point, "ragdoll contact")?;
            let kick = vec3(&kick, "ragdoll impact velocity")?;
            let carried = carried.map(|v| vec3(&v, "ragdoll carried velocity")).transpose()?;
            let mut c = lock(&core);
            sim(&c, "humans.ragdoll_impact")?;
            let rate = c.tick_rate;
            c.humans.ragdoll_impact(id, point, kick, carried, rate).map_err(rt)
        })),
        ("ragdoll", f!(core, move |_, (id, push, spin): (u32, Option<Value>, Option<Value>)| {
            let mut c = lock(&core);
            sim(&c, "humans.ragdoll")?;
            let push = match push { Some(v) => vec3(&v, "humans.ragdoll push")?, None => Vec3::ZERO };
            let spin = spin.map(|v| vec3(&v, "humans.ragdoll spin")).transpose()?;
            c.humans.ragdoll_with_motion(id, push, spin).map_err(rt)
        })),
        ("remove", f!(core, move |_, id: u32| { let mut c = lock(&core); sim(&c, "humans.remove")?; Ok(c.humans.remove(id)) })),
        ("hit", f!(core, move |_, (id, dir): (u32, Value)| {
            let mut c = lock(&core);
            sim(&c, "humans.hit")?;
            let d = vec3(&dir, "humans.hit dir")?;
            Ok(c.humans.hit(id, d))
        })),
        ("head", f!(core, move |_, id: u32| Ok(lock(&core).humans.head(id).map(vector).unwrap_or(Value::Nil)))),
        ("joint", f!(core, move |_, (id, name): (u32, String)| {
            if !crate::humans::JOINT_NAMES.iter().any(|(n, _)| *n == name) {
                return Err(rt(format!("humans.joint: {name:?} (one of {})", crate::humans::JOINT_NAMES.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", "))));
            }
            Ok(lock(&core).humans.joint(id, &name).map(vector).unwrap_or(Value::Nil))
        })),
        ("measure", f!(core, move |lua, (pool, look): (String, usize)| {
            let [height, breadth, age, muscle] = lock(&core).humans.measure(&pool, look).map_err(rt)?;
            let t = lua.create_table()?;
            t.set("height", height)?;
            t.set("breadth", breadth)?;
            t.set("age", age)?;
            t.set("muscle", muscle)?;
            Ok(t)
        })),
        ("room", f!(core, move |_, (pool, body): (String, Option<usize>)| {
            let c = lock(&core);
            let (free, all) = match body { Some(body) => c.humans.body_room(&pool, body), None => c.humans.room(&pool) }
                .ok_or_else(|| rt(format!("humans.room: unknown pool or body {pool:?} {body:?}")))?;
            let (_, bodies, looks) = c.humans.distant_limits(&pool).unwrap();
            Ok((free, all, bodies, looks))
        })),
        ("hide_distant", f!(core, move |_, (pool, id): (String, usize)| {
            let mut c = lock(&core);
            sim(&c, "humans.hide_distant")?;
            Ok(c.humans.hide_distant(&pool, id))
        })),
        ("distant", f!(core, move |lua, (pool, rows, fitted, seconds): (String, Table, Table, f32)| {
            let mut c = lock(&core);
            sim(&c, "humans.distant")?;
            let (limit, _, variety) = c.humans.distant_limits(&pool).ok_or_else(|| rt(format!("humans.distant: no pool {pool:?}")))?;
            let count = rows.raw_len();
            if count > limit { return Err(rt(format!("humans.distant: {count} exceeds the {limit} reserved slots"))); }
            if !seconds.is_finite() || seconds <= 0. { return Err(rt("humans.distant: expected a positive interval".to_string())); }
            let mut samples = Vec::with_capacity(count);
            // One key string each, not one per row (hundreds of rows a call).
            let keys = ["pos", "yaw", "nextPos", "look", "nextYaw", "active"].map(|k| lua.create_string(k));
            let [k_pos, k_yaw, k_next, k_look, k_next_yaw, k_active] = keys;
            let (k_pos, k_yaw, k_next, k_look, k_next_yaw, k_active) = (k_pos?, k_yaw?, k_next?, k_look?, k_next_yaw?, k_active?);
            for id in 1..=count {
                let row: Table = rows.raw_get(id)?;
                let pos = vec3(&row.raw_get(&k_pos)?, "humans.distant pos")?;
                let yaw = row.raw_get::<Option<f32>>(&k_yaw)?.unwrap_or(0.);
                let next = match row.raw_get::<Value>(&k_next)? {
                    Value::Nil => pos, v => vec3(&v, "humans.distant nextPos")?,
                };
                let look = row.raw_get::<Option<usize>>(&k_look)?.unwrap_or((id - 1) % variety);
                if look >= variety { return Err(rt(format!("humans.distant: look outside 0..{variety}"))); }
                let next_yaw = row.raw_get::<Option<f32>>(&k_next_yaw)?.unwrap_or(yaw);
                if !pos.is_finite() || !next.is_finite() || !yaw.is_finite() || !next_yaw.is_finite() {
                    return Err(rt(format!("humans.distant: resident {id} needs finite positions and headings")));
                }
                samples.push(crate::distant_humans::Sample {
                    pos, yaw, next, look, next_yaw,
                    active: row.raw_get::<Option<bool>>(&k_active)?.unwrap_or(true),
                    fitted: fitted.raw_get::<Option<u32>>(id)?.is_some(),
                });
            }
            c.humans.set_distant(&pool, samples, seconds);
            Ok(())
        })),
    ])?;

    table("random", vec![
        ("float", f!(core, move |_, ()| { let mut c = lock(&core); sim(&c, "random")?; Ok(c.rng.float()) })),
        ("range", f!(core, move |_, (lo, hi): (f64, f64)| { let mut c = lock(&core); sim(&c, "random")?; Ok(lo + (hi - lo) * c.rng.float()) })),
        ("int", f!(core, move |_, (lo, hi): (i64, i64)| {
            if hi < lo { return Err(rt(format!("random.int({lo}, {hi}): the second bound is below the first"))); }
            let mut c = lock(&core);
            sim(&c, "random")?;
            Ok(lo + (c.rng.next() % ((hi - lo) as u64 + 1)) as i64)
        })),
        ("chance", f!(core, move |_, p: f64| { let mut c = lock(&core); sim(&c, "random")?; Ok(c.rng.float() < p) })),
        ("seed", f!(core, move |_, s: i64| { let mut c = lock(&core); sim(&c, "random")?; c.rng = Rng(s as u64); Ok(()) })),
    ])?;

    table("game", vec![
        ("tick", f!(core, move |_, ()| Ok(lock(&core).tick))),
        ("time", f!(core, move |_, ()| { let c = lock(&core); Ok(c.tick as f64 / c.tick_rate as f64) })),
        ("dt", f!(core, move |_, ()| Ok(1.0 / lock(&core).tick_rate))),
        ("players", f!(core, move |_, ()| Ok(lock(&core).roster.len()))),
        ("fresh", f!(core, move |_, ()| Ok(lock(&core).fresh))),
        ("title", f!(core, move |_, ()| Ok(lock(&core).title.clone()))),
        ("phone", lua.create_function(|_, ()| Ok(crate::phone()))?),
        // Read the host's decision while the game is being built. A game's
        // visual budget must never select a different graphics profile.
        ("graphics_level", lua.create_function(|_, ()| {
            #[cfg(any(target_arch = "wasm32", target_os = "android"))]
            let level = app::web::device_level();
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            let level = app::graphics::chosen().unwrap_or(if crate::phone() {
                app::graphics::Level::Medium
            } else {
                app::graphics::Level::High
            });
            Ok(level as u8)
        })?),
        // What the people chose for one of the game's `options` in the
        // start menu; nil until someone changes it (the game's default).
        ("option", f!(core, move |_, id: String| Ok(lock(&core).options.iter().find(|(k, _)| *k == id).map(|(_, v)| v.clone())))),
        // The host's value for one of the game's declared `settings`; nil
        // until the host sends one (then the game uses its own default).
        ("setting", f!(core, move |lua, key: String| {
            let c = lock(&core);
            match c.settings.iter().find(|(k, _)| *k == key) { Some((_, v)) => crate::luajson::from_json(lua, v), None => Ok(Value::Nil) }
        })),
        ("finish", f!(core, move |_, ()| { let mut c = lock(&core); sim(&c, "game.finish")?; c.requests.finish = true; Ok(()) })),
        ("log", f!(core, move |_, text: Value| {
            let text = match &text { Value::String(s) => s.to_string_lossy(), other => other.to_string()? };
            let mut c = lock(&core);
            sim(&c, "game.log")?;
            if c.requests.logs.len() < 8 { c.requests.logs.push(text.chars().take(120).collect()); }
            Ok(())
        })),
    ])?;

    table("music", vec![
        ("beat", f!(core, move |lua, ()| {
            let Some(b) = lock(&core).beat else { return Ok(Value::Nil) };
            let t = lua.create_table()?;
            for (k, v) in [("bpm", b.bpm), ("beats", b.beats), ("phase", b.phase()), ("period", b.period())] { t.raw_set(k, v)?; }
            Ok(Value::Table(t))
        })),
        ("groove", f!(core, move |lua, ()| {
            let g = lock(&core).groove;
            let t = lua.create_table()?;
            for (k, v) in [("amount", g.amount), ("beats", g.beats), ("phase", g.phase()), ("period", g.period)] { t.raw_set(k, v)?; }
            Ok(t)
        })),
    ])?;

    table("players", vec![
        ("list", f!(core, move |lua, ()| {
            let c = lock(&core);
            let all = lua.create_table()?;
            for (i, p) in c.roster.iter().enumerate() { all.raw_set(i + 1, player_table(lua, p)?)?; }
            Ok(all)
        })),
        ("by_couch", f!(core, move |lua, ()| {
            let c = lock(&core);
            let all = lua.create_table()?;
            for (n, i) in couch_order(&c.roster).into_iter().enumerate() { all.raw_set(n + 1, player_table(lua, &c.roster[i])?)?; }
            Ok(all)
        })),
        ("get", f!(core, move |lua, id: i64| {
            let c = lock(&core);
            match c.roster.iter().find(|p| p.id as i64 == id) { Some(p) => Ok(Value::Table(player_table(lua, p)?)), None => Ok(Value::Nil) }
        })),
        ("face_png", f!(core, move |_, id: i64| {
            let face = lock(&core).roster.iter_mut().find(|p| i64::from(p.id) == id).and_then(Player::portrait);
            face.map(|f| f.png_url()).transpose().map_err(|e| rt(e.to_string()))
        })),
        // Whose portrait picture slot 1..16 shows on `face = slot` mesh parts.
        ("show_face", f!(core, move |lua, (slot, who): (i64, Value)| {
            let mut c = lock(&core);
            sim(&c, "players.show_face")?;
            if !(1..=crate::world::faces::SLOTS as i64).contains(&slot) { return Err(rt("players.show_face: a picture slot from 1 to 16".to_string())); }
            use crate::world::faces::Slot;
            let slot = slot as usize - 1;
            match who {
                Value::Nil => c.world.faces.slots[slot] = Slot::Empty,
                Value::Integer(_) | Value::Number(_) => {
                    let id = <i64 as mlua::FromLua>::from_lua(who, lua)?;
                    let id = c.roster[player(&c, Some(id))?].id;
                    c.world.faces.slots[slot] = Slot::Player(id);
                }
                // Nobody's seat: a bot's head in this colour.
                house => { let [r, g, b, _] = color(&house, "players.show_face")?; c.world.faces.show_house(slot, [r, g, b]); }
            }
            Ok(())
        })),
        ("count", f!(core, move |_, ()| Ok(lock(&core).roster.len()))),
        ("rumble", f!(core, move |_, (id, strength, seconds): (i64, f64, Option<f64>)| {
            let mut c = lock(&core);
            sim(&c, "players.rumble")?;
            let i = player(&c, Some(id))?;
            let id = c.roster[i].id;
            let s = strength.clamp(0.0, 1.0);
            if c.requests.rumble.len() < 16 { c.requests.rumble.push((id, s, s, seconds.unwrap_or(0.2).clamp(0.0, 5.0))); }
            Ok(())
        })),
    ])?;

    // The game's phone screen (game.toml `companion`): JSON to and from
    // each player's phone, through the party host.
    table("phone", vec![
        ("send", f!(core, move |_, (id, data): (Value, Value)| {
            let mut c = lock(&core);
            let to = match id {
                Value::Nil => None,
                v => { let id = num(&v).ok_or_else(|| rt("phone.send: a player id, or nil for every phone".to_string()))? as i64; Some(c.roster[player(&c, Some(id))?].id) }
            };
            let data = crate::luajson::to_json(&data);
            if c.phone_out.len() >= 256 { return Err(rt("phone.send: more than 256 messages in one tick".to_string())); }
            c.phone_last.retain(|(t, _)| *t != to);
            c.phone_last.push((to, data.clone()));
            if c.phone_last.len() > 16 { c.phone_last.remove(0); }
            c.phone_out.push((to, data));
            c.phone_sent += 1;
            Ok(())
        })),
        ("connected", f!(core, move |_, id: i64| { let c = lock(&core); Ok(c.roster.iter().any(|p| p.id as i64 == id && p.phones > 0)) })),
    ])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stationary_camera_components_stay_exact_between_ticks() {
        let cam = Cam { pos: Vec3::new(168.27, 8.31, 21.45),
            target: Vec3::new(168.27, 8.288, 20.45), fov: 51.0, near: 0.05 };
        let moving = Cam { pos: cam.pos + Vec3::Y, target: cam.target + Vec3::Y, ..cam };
        for step in 0..=180 {
            let alpha = step as f32 / 180.0;
            assert_eq!(cam.towards(&cam, alpha), cam);
            let sample = cam.towards(&moving, alpha);
            assert_eq!(sample.pos.x, cam.pos.x);
            assert_eq!(sample.target.z, cam.target.z);
            assert_eq!(sample.pos.y, cam.pos.y + alpha);
        }
    }

    #[test]
    fn colours_vectors_and_random() {
        let lua = Lua::new();
        let v = |s: &str| -> Value { lua.load(s).eval().unwrap() };
        assert_eq!(color(&v("'#ff8000'"), "c").unwrap(), [1.0, 128.0 / 255.0, 0.0, 1.0]);
        assert_eq!(color(&v("{0.5, 0.25, 1, 0.5}"), "c").unwrap(), [0.5, 0.25, 1.0, 0.5]);
        assert_eq!(color(&v("{r = 1, g = 0, b = 0}"), "c").unwrap(), [1.0, 0.0, 0.0, 1.0]);
        assert!(color(&v("'#ff80'"), "c").is_err());
        assert_eq!(vec3(&v("vector.create(1, 2, 3)"), "p").unwrap(), Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(vec3(&v("{x = 1, y = 2, z = 3}"), "p").unwrap(), Vec3::new(1.0, 2.0, 3.0));
        assert!(vec3(&v("'up'"), "p").is_err());
        let (mut a, mut b) = (Rng(7), Rng(7));
        let xs: Vec<f64> = (0..100).map(|_| a.float()).collect();
        assert!(xs.iter().all(|x| (0.0..1.0).contains(x)));
        assert_eq!(xs, (0..100).map(|_| b.float()).collect::<Vec<_>>(), "the same seed, the same numbers");
        let cam = Cam { pos: Vec3::new(0.0, 10.0, 0.01), target: Vec3::ZERO, fov: 60.0, near: 0.05 };
        let mid = project(&cam, [0.0, 0.0, 200.0, 100.0], Vec3::ZERO).unwrap();
        assert!((mid[0] - 100.0).abs() < 0.01 && (mid[1] - 50.0).abs() < 0.01, "{mid:?}");
        let right = project(&cam, [0.0, 0.0, 200.0, 100.0], Vec3::X).unwrap();
        assert!(right[0] > 100.0, "+X is to the right looking down with -Z up the screen");
        assert!(project(&cam, [0.0, 0.0, 200.0, 100.0], Vec3::new(0.0, 20.0, 0.0)).is_none(), "behind the camera");
    }
}
