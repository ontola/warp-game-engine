//! The start menu (the Quest's menu button, Start on a pad, Enter): the
//! sortie stands still behind it. All the explaining lives here, so that the
//! cockpit needs no key help. In a headset it hangs still in the room and the
//! right controller points at it (xr.rs); everywhere the stick and A work.
use app::{Buttons, Controls};
use render::hud::{FontFace, HudDrawList, TextAlign, TextRun};
use std::path::PathBuf;

/// The size the menu is laid out at; drawing scales it to the list's height.
pub const SIZE: [f32; 2] = [1280.0, 720.0];

/// The sorties there are, in the menu's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sortie {
    /// Before the story: the first flight in the new machine, which shows how
    /// it is flown.
    #[default] Lesson,
    /// The story: the VIP speaks to the march and our team gets them out on
    /// foot, and their car on the valley road; then the army comes up that road.
    Protest, Escort, Pass,
    /// By themselves: the guns round the town, the camp on the ridge, and the
    /// crowded town.
    Guns, Camp, City,
}

impl Sortie {
    pub const COUNT: usize = 7;
    const ALL: [(Sortie, &'static str, &'static str); Self::COUNT] = [(Sortie::Lesson, "lesson", "Learn: The New Machine"), (Sortie::Protest, "protest", "Story 1: Hold Fire"), (Sortie::Escort, "escort", "Story 2: Road Home"), (Sortie::Pass, "pass", "Story 3: The Pass"), (Sortie::Guns, "guns", "Extra: Open Sky"), (Sortie::Camp, "camp", "Extra: Ridge Watch"), (Sortie::City, "city", "Extra: Market Day")];
    pub fn all() -> impl Iterator<Item = Self> { Self::ALL.iter().map(|s| s.0) }
    pub fn index(self) -> usize { Self::ALL.iter().position(|s| s.0 == self).unwrap() }
    /// What follows it in the story, none after its end.
    pub fn next(self) -> Option<Self> { match self { Sortie::Lesson => Some(Sortie::Protest), Sortie::Protest => Some(Sortie::Escort), Sortie::Escort => Some(Sortie::Pass), _ => None } }
    /// The one below it in the menu, round and round.
    fn below(self) -> Self { Self::ALL[(self.index() + 1) % Self::ALL.len()].0 }
    pub fn in_town(self) -> bool { matches!(self, Sortie::Guns | Sortie::Protest | Sortie::City) }
}

/// What the player chose for every sortie from now on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Begin with the engines running, on the pad.
    pub skip_start_up: bool,
    /// The amber ring round the checklist's next switch.
    pub rings: bool,
    pub sortie: Sortie,
}
impl Default for Settings { fn default() -> Self { Self { skip_start_up: false, rings: true, sortie: Sortie::default() } } }

/// Which version of the story the file is from.
const STORY: u32 = 2;

static WRITER: std::sync::Mutex<Option<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(None);

impl Settings {
    /// `$XDG_CONFIG_HOME`, `%APPDATA%` or `~/.config`, then `rotorwash/settings.json`.
    fn path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
            .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("rotorwash").join("settings.json"))
    }
    fn from_json(v: &serde_json::Value) -> Self {
        let d = Self::default();
        let flag = |k: &str, or: bool| v[k].as_bool().unwrap_or(or);
        Self { skip_start_up: flag("skip_start_up", d.skip_start_up), rings: flag("rings", d.rings), 
            // An older file says whether it was the escort, or is from before
            // there was a story: that one starts at its beginning.
            sortie: v["sortie"].as_str().filter(|_| v["story"] == STORY).and_then(|s| Sortie::ALL.iter().find(|k| k.1 == s)).map_or(if flag("escort", false) { Sortie::Escort } else if v.is_object() { Sortie::Protest } else { d.sortie }, |k| k.0) }
    }
    fn to_json(self) -> serde_json::Value { serde_json::json!({ "skip_start_up": self.skip_start_up, "rings": self.rings, "sortie": Sortie::ALL[self.sortie.index()].1, "story": STORY }) }
    /// The saved settings; the defaults if there are none.
    pub fn load() -> Self {
        Self::path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).map_or_else(Self::default, |v| Self::from_json(&v))
    }
    /// Written on another thread: a disk can take a fifth of a second.
    pub fn save(self) {
        let mut writer = WRITER.lock().unwrap_or_else(|e| e.into_inner());
        let before = writer.take();
        *writer = Some(std::thread::spawn(move || {
            // One after another, so the newest is the one that stays.
            if let Some(b) = before { let _ = b.join(); }
            self.write();
        }));
    }
    /// Waits for what is being saved, before the game ends.
    pub fn saved() {
        let writer = WRITER.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(w) = writer { let _ = w.join(); }
    }
    fn write(self) {
        let Some(path) = Self::path() else { return };
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&path, self.to_json().to_string()));
        if let Err(e) = written { eprintln!("settings not saved, {}: {e}", path.display()); }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page { Main, Controls, Basics, /// They died or crashed: once more, large.
    Lost }

/// What a row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row { Again, Base, Menu, Resume, Mission, Restart, Seat, SkipStartUp, Rings, Controls, Basics, Quit, Back }

/// What the game has to do for the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice { /// Once more, in the air where it happens.
    Again, Restart, Mission, Seat, Settings, Quit }

/// Which controls the pages explain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hands { Headset, Pad, Keyboard }

pub struct Menu {
    open: bool,
    page: Page,
    row: usize,
    /// The stick has to come back before it moves another row.
    held: bool,
    /// Where the controller points, menu pixels.
    point: Option<[f32; 2]>,
}

const ROW: f32 = 44.0;
const LEFT: f32 = 370.0;
const WIDE: f32 = 540.0;

impl Menu {
    pub fn new() -> Self { Self { open: false, page: Page::Main, row: 0, held: false, point: None } }
    pub fn is_open(&self) -> bool { self.open }
    pub fn open(&mut self) { *self = Self { open: true, held: true, ..Self::new() }; }
    /// After a crash: a large button for another try.
    pub fn open_lost(&mut self) { self.open(); self.page = Page::Lost; }
    pub fn close(&mut self) { self.open = false; }

    fn rows(&self) -> &'static [Row] {
        match self.page {
            Page::Main => &[Row::Resume, Row::Mission, Row::Restart, Row::Seat, Row::SkipStartUp, Row::Rings, Row::Controls, Row::Basics, Row::Quit],
            Page::Lost => &[Row::Again, Row::Base, Row::Menu],
            _ => &[Row::Back],
        }
    }
    fn rect(&self, i: usize) -> [f32; 4] {
        if self.page == Page::Lost { return [[290.0, 250.0, 700.0, 190.0], [290.0, 462.0, 342.0, 84.0], [648.0, 462.0, 342.0, 84.0]][i]; }
        let top = if self.page == Page::Main { 204.0 } else { 614.0 };
        [LEFT, top + i as f32 * (ROW + 5.0), WIDE, ROW]
    }

    /// One tick of the player's hands; `point` is where the controller's ray
    /// meets the menu, in menu pixels.
    pub fn step(&mut self, c: &Controls, point: Option<[f32; 2]>, settings: &mut Settings) -> Option<Choice> {
        self.point = point;
        let rows = self.rows();
        let under = point.and_then(|p| (0..rows.len()).find(|i| { let [x, y, w, h] = self.rect(*i); p[0] >= x && p[0] <= x + w && p[1] >= y - 4.0 && p[1] < y + h + 4.0 }));
        // Dead, any pull of the trigger that is not on something else is another try.
        let under = if self.page == Page::Lost { under.or(Some(0)) } else { under };
        if let Some(i) = under { self.row = i; }
        let push = if c.held.has(Buttons::UP) { 1.0 } else if c.held.has(Buttons::DOWN) { -1.0 } else { c.mv[1] };
        if push.abs() < 0.35 { self.held = false; }
        if push.abs() > 0.6 && !self.held {
            self.held = true;
            self.row = (self.row + if push > 0.0 { rows.len() - 1 } else { 1 }) % rows.len();
        }
        if self.page == Page::Lost && (c.pressed.has(Buttons::START) || c.pressed.has(Buttons::EAST)) { self.turn_to(Page::Main); return None; }
        if c.pressed.has(Buttons::START) { self.close(); return None; }
        if c.pressed.has(Buttons::EAST) { if self.page == Page::Main { self.close(); } else { self.turn_to(Page::Main); } return None; }
        if !(c.pressed.has(Buttons::SOUTH) || c.pressed.has(Buttons::RIGHT_TRIGGER) && under.is_some()) { return None; }
        match rows[self.row] {
            Row::Again => { self.close(); Some(Choice::Again) }
            Row::Base => { self.close(); Some(Choice::Restart) }
            Row::Menu => { self.turn_to(Page::Main); None }
            Row::Resume => { self.close(); None }
            Row::Mission => { settings.sortie = settings.sortie.below(); Some(Choice::Mission) }
            Row::Restart => { self.close(); Some(Choice::Restart) }
            Row::Seat => { self.close(); Some(Choice::Seat) }
            Row::SkipStartUp => { settings.skip_start_up ^= true; Some(Choice::Settings) }
            Row::Rings => { settings.rings ^= true; Some(Choice::Settings) }
            Row::Controls => { self.turn_to(Page::Controls); None }
            Row::Basics => { self.turn_to(Page::Basics); None }
            Row::Quit => Some(Choice::Quit),
            Row::Back => { self.turn_to(Page::Main); None }
        }
    }
    fn turn_to(&mut self, page: Page) {
        // Back on the first page, the row it came from.
        let from = match self.page { Page::Controls => 6, Page::Basics => 7, Page::Main | Page::Lost => 0 };
        self.page = page;
        self.row = if page == Page::Main { from } else { 0 };
    }

    /// Draw it over the whole of `list`. `note` stands under the title (why
    /// the menu opened by itself).
    pub fn draw(&self, list: &mut HudDrawList, settings: &Settings, hands: Hands, note: &str) {
        let [w, h] = list.size.map(|v| v as f32);
        let k = h / SIZE[1];
        let x0 = (w - SIZE[0] * k) * 0.5;
        let clip = [0.0, 0.0, w, h];
        list.begin_overlay();
        if self.page == Page::Lost { list.rect(clip, [0.0, 0.0, 0.0, 1.0], clip); }
        let at = |r: [f32; 4]| [x0 + r[0] * k, r[1] * k, r[2] * k, r[3] * k];
        let (ink, dim, amber) = ([238u8, 242, 236, 255], [168u8, 180, 170, 255], [255u8, 180, 84, 255]);
        let text = |list: &mut HudDrawList, s: &str, p: [f32; 2], size: f32, color: [u8; 4], font: FontFace, align: TextAlign, wide: f32| {
            let id = 0x4d45_0000 + list.text.len() as u64;
            let x = match align { TextAlign::Left => p[0], TextAlign::Center => p[0] - wide * 0.5, TextAlign::Right => p[0] - wide };
            list.text.push(TextRun { id, text: s.into(), position: [x0 + x * k, p[1] * k], bounds: clip, font_size: size * k, color, font, align, width: wide * k });
        };
        let panel = if self.page == Page::Main { [330.0, 60.0, 620.0, 600.0] } else if self.page == Page::Lost { [250.0, 90.0, 780.0, 500.0] } else { [230.0, 60.0, 820.0, 620.0] };
        list.rect(at(panel), [0.012, 0.018, 0.014, 1.0], clip);
        list.rect(at([panel[0], panel[1], panel[2], 4.0]), [1.0, 0.46, 0.09, 1.0], clip);
        let left = panel[0] + 40.0;
        let title = match self.page { Page::Main => "CHOPPER DUO", Page::Lost => "YOU ARE DOWN", Page::Controls => "CONTROLS", Page::Basics => "FLYING IN SIX STEPS" };
        text(list, title, [left, panel[1] + 28.0], 46.0, ink, FontFace::Title, TextAlign::Left, 700.0);
        match self.page {
            Page::Lost => text(list, note, [left, 184.0], 28.0, amber, FontFace::Body, TextAlign::Left, 700.0),
            Page::Main => text(list, if note.is_empty() { "The sortie waits for you" } else { note }, [left, 150.0], 24.0, amber, FontFace::Body, TextAlign::Left, 540.0),
            Page::Controls => for (i, (button, what)) in controls(hands).iter().enumerate() {
                let y = 156.0 + i as f32 * 34.0;
                text(list, button, [left, y], 25.0, amber, FontFace::Body, TextAlign::Left, 270.0);
                text(list, what, [left + 270.0, y], 25.0, ink, FontFace::Body, TextAlign::Left, 490.0);
            },
            Page::Basics => for (i, [head, more]) in basics(hands).iter().enumerate() {
                let y = 158.0 + i as f32 * 73.0;
                text(list, &format!("{}", i + 1), [left, y - 2.0], 40.0, amber, FontFace::Title, TextAlign::Left, 50.0);
                text(list, head, [left + 50.0, y - 2.0], 26.0, ink, FontFace::Body, TextAlign::Left, 700.0);
                text(list, more, [left + 50.0, y + 27.0], 22.0, dim, FontFace::Body, TextAlign::Left, 700.0);
            },
        }
        for (i, row) in self.rows().iter().enumerate() {
            let r = self.rect(i);
            let chosen = i == self.row;
            list.rect(at(r), if chosen { [0.16, 0.30, 0.18, 1.0] } else { [0.030, 0.042, 0.034, 1.0] }, clip);
            if chosen { list.rect(at([r[0], r[1], 5.0, r[3]]), [0.36, 0.90, 0.50, 1.0], clip); }
            let name = match row {
                Row::Again => "TRY AGAIN", Row::Base => "From the base", Row::Menu => "Menu",
                Row::Resume => "Resume", Row::Mission => Sortie::ALL[settings.sortie.index()].2, Row::Restart => "Restart the mission", Row::Seat => "Change seats", Row::SkipStartUp => "Skip the start-up",
                Row::Rings => "Ring round the next switch", Row::Controls => "Controls", Row::Basics => "Flying in six steps", Row::Quit => "Quit the game", Row::Back => "Back",
            };
            if self.page == Page::Lost {
                let (size, font) = if *row == Row::Again { (92.0, FontFace::Title) } else { (34.0, FontFace::Body) };
                text(list, name, [r[0] + r[2] * 0.5, r[1] + (r[3] - size * 1.2) * 0.5], size, if chosen { ink } else { dim }, font, TextAlign::Center, r[2]);
                continue;
            }
            text(list, name, [r[0] + 24.0, r[1] + 7.0], 28.0, if chosen { ink } else { dim }, FontFace::Body, TextAlign::Left, 460.0);
            let ticked = match row { Row::SkipStartUp => Some(settings.skip_start_up), Row::Rings => Some(settings.rings), _ => None };
            if let Some(on) = ticked {
                let b = [r[0] + r[2] - 50.0, r[1] + 9.0, 28.0, 28.0];
                list.rect(at(b), [0.55, 0.62, 0.56, 1.0], clip);
                list.rect(at([b[0] + 2.5, b[1] + 2.5, 23.0, 23.0]), [0.012, 0.018, 0.014, 1.0], clip);
                if on {
                    let p = |x: f32, y: f32| [x0 + (b[0] + x) * k, (b[1] + y) * k];
                    list.line(p(6.0, 14.0), p(12.0, 21.0), 4.0 * k, [0.36, 0.90, 0.50, 1.0], clip);
                    list.line(p(12.0, 21.0), p(23.0, 6.0), 4.0 * k, [0.36, 0.90, 0.50, 1.0], clip);
                }
            }
        }
        if let Some([x, y]) = self.point {
            let p = [x0 + x * k, y * k];
            list.circle(p, 7.0 * k, [0.0, 0.0, 0.0, 0.7], clip);
            list.circle(p, 5.0 * k, [1.0, 0.85, 0.35, 1.0], clip);
        }
    }
}

fn controls(hands: Hands) -> &'static [(&'static str, &'static str)] {
    match hands {
        Hands::Headset => &[
            ("Finger", "Push a key, throw a switch"),
            ("Hold a grip", "Take hold: power levers, checklist"),
            ("Point, trigger", "Press a switch out of reach (B: back)"),
            ("A", "Take the flying controls"),
            ("Left stick", "Up and down: climb and sink. Sideways: turn"),
            ("Right stick", "Tilt the helicopter; it stays tilted"),
            ("Right grip, flying", "Hold the stick: steer finely by hand"),
            ("Left grip, flying", "Hold the power: raise or lower your hand"),
            ("Press left stick", "Change seats"),
            ("Head, right stick", "Gunner: aim, both at once"),
            ("Right grip + trigger", "Gunner: hold the grip to arm, trigger fires"),
            ("Right trigger, flying", "Holding the stick: fire Hellfire or rockets"),
            ("X, flying", "Change between Hellfires and rockets"),
            ("X / Y", "Gunner: eyes or camera / head aiming on or off"),
            ("A", "Gunner: lock on what the cross is on"),
            ("Left stick, up / down", "Gunner: zoom the camera in and out"),
        ],
        Hands::Pad => &[
            ("Left stick", "Up and down: climb and sink. Sideways: turn"),
            ("Right stick", "Tilt the helicopter; it stays tilted"),
            ("Hold LT", "Right stick looks round while you fly"),
            ("A", "Press the switch you look at; camera: lock"),
            ("B", "Move that switch back"),
            ("Y", "Take the flying controls"),
            ("Back", "Change seats"),
            ("X", "Gunner: camera on or off. Pilot: Hellfires or rockets"),
            ("RT", "Fire"),
            ("LB", "Gunner: vision"),
            ("Left stick, up / down", "Gunner: zoom the camera in and out"),
            ("Press right stick", "Look from outside"),
        ],
        Hands::Keyboard => &[
            ("Mouse", "Look round, aim the camera"),
            ("Left click", "Press the switch you look at; fire"),
            ("X", "Move that switch back"),
            ("F", "Take the flying controls"),
            ("W A S D", "Tilt the helicopter; it stays tilted"),
            ("Space / Ctrl", "Climb / sink"),
            ("Q / E", "Turn left / right"),
            ("Tab", "Change seats"),
            ("T", "Gunner: camera on or off. Pilot: Hellfires or rockets"),
            ("Right click", "Gunner: lock on target or ground"),
            ("N", "Vision"),
            ("W / S, or G", "Gunner: zoom the camera in and out"),
            ("V", "Look from outside"),
        ],
    }
}

fn basics(hands: Hands) -> [[&'static str; 2]; 6] {
    let vr = hands == Hands::Headset;
    [
        ["Bring it to life", if vr { "Work down the paper checklist beside you. The amber ring marks the next switch." } else { "Work down the paper checklist beside you: look at a switch and press it." }],
        ["Take the controls", match hands { Hands::Headset => "Press A. The rotor must be up to speed: both power levers on FLY.", Hands::Pad => "Press Y. The rotor must be up to speed: both power levers on FLY.", Hands::Keyboard => "Press F. The rotor must be up to speed: both power levers on FLY." }],
        ["Lift off", if hands == Hands::Keyboard { "Hold Space to climb. Let go and it holds its height." } else { "Push the left stick up to climb. Let go and it holds its height." }],
        ["Fly", "Tilt forward to go, back to slow down. It keeps the tilt you leave it in."],
        ["Find the way", "Follow the pink mark ahead, or the route on the map display."],
        ["Attack", "Change to the gunner's seat for the camera: aim, lock on, fire."],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(b: u32) -> Controls { let mut c = Controls::default(); c.pressed.0 = b; c }
    fn row(menu: &Menu, row: Row) -> [f32; 2] { let i = menu.rows().iter().position(|r| *r == row).unwrap(); let [x, y, w, h] = menu.rect(i); [x + w * 0.5, y + h * 0.5] }

    #[test]
    fn the_controller_points_and_picks() {
        let (mut m, mut s) = (Menu::new(), Settings::default());
        m.open();
        let p = row(&m, Row::SkipStartUp);
        assert_eq!(m.step(&press(Buttons::RIGHT_TRIGGER), Some(p), &mut s), Some(Choice::Settings));
        assert!(s.skip_start_up && m.is_open());
        // The trigger beside the menu picks nothing.
        assert_eq!(m.step(&press(Buttons::RIGHT_TRIGGER), Some([20.0, 20.0]), &mut s), None);
        assert!(s.skip_start_up);
        let p = row(&m, Row::Restart);
        assert_eq!(m.step(&press(Buttons::RIGHT_TRIGGER), Some(p), &mut s), Some(Choice::Restart));
        assert!(!m.is_open());
    }

    /// Down, the trigger is another try wherever it points, but for the rest there is.
    #[test]
    fn another_try_is_one_pull_away() {
        let (mut m, mut s) = (Menu::new(), Settings::default());
        m.open_lost();
        assert_eq!(m.step(&press(Buttons::RIGHT_TRIGGER), None, &mut s), Some(Choice::Again));
        m.open_lost();
        let p = row(&m, Row::Base);
        assert_eq!(m.step(&press(Buttons::RIGHT_TRIGGER), Some(p), &mut s), Some(Choice::Restart));
        m.open_lost();
        let p = row(&m, Row::Menu);
        assert_eq!(m.step(&press(Buttons::RIGHT_TRIGGER), Some(p), &mut s), None);
        assert_eq!((m.is_open(), m.page), (true, Page::Main));
    }

    #[test]
    fn the_stick_steps_once_a_push_and_pages_go_back() {
        let (mut m, mut s) = (Menu::new(), Settings::default());
        m.open();
        let down = Controls { mv: [0.0, -1.0], ..Default::default() };
        // Still climbing or sinking when the menu opened: that push does not count.
        m.step(&down, None, &mut s);
        assert_eq!(m.row, 0);
        for _ in 0..6 { m.step(&Controls::default(), None, &mut s); m.step(&down, None, &mut s); m.step(&down, None, &mut s); }
        assert_eq!(m.rows()[m.row], Row::Controls);
        m.step(&press(Buttons::SOUTH), None, &mut s);
        assert_eq!(m.page, Page::Controls);
        m.step(&press(Buttons::EAST), None, &mut s);
        assert_eq!((m.page, m.rows()[m.row]), (Page::Main, Row::Controls));
        m.step(&press(Buttons::START), None, &mut s);
        assert!(!m.is_open());
    }

    #[test]
    fn settings_survive_a_file_and_an_older_file() {
        let s = Settings { skip_start_up: true, rings: false, sortie: Sortie::City };
        assert_eq!(Settings::from_json(&s.to_json()), s);
        assert_eq!(Settings::from_json(&serde_json::json!({ "skip_start_up": true })), Settings { skip_start_up: true, rings: true, sortie: Sortie::Protest });
        assert_eq!(Settings::from_json(&serde_json::json!({ "escort": true })).sortie, Sortie::Escort);
        assert_eq!(Settings::from_json(&serde_json::json!({ "sortie": "city" })).sortie, Sortie::Protest);
    }
}
