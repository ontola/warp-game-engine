//! The game in a window: local pads and the keyboard drive the human
//! wizards (pad.gd's buttons), bots fill the other seats, and the view
//! follows the sim. The same `Spellstorm` renders headless for shots.
// The web has no std clock, and web_time is only a dependency on the web and Android.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use web_time::Instant;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use std::time::Instant;
use crate::kits::Kits;
use crate::view::View;
use app::{Buttons, Controls, Draw, Frame};
use glam::Vec2;
use render::hud::HudDrawList;
use spellstorm::wizard::Pad;
use spellstorm::net::NetPad;
use crate::party::{Ev as PartyEv, Party};
use spellstorm::world::NAMES;
use spellstorm::{Seat, Settings, World};

pub struct Spellstorm {
    pub world: World,
    pub view: View,
    pub hud: crate::hud::Hud,
    pub menu: crate::menu::Menu,
    humans: usize,
    /// The wizard each player's controls drive, in controls order.
    drive: Vec<usize>,
    /// Under a party: its seat for each entry of `drive`.
    pub party: Option<Party>,
    party_seats: Vec<usize>,
    /// The person on each of `party_seats`: seat numbers move when someone
    /// leaves or trades controllers, people keep their wizard.
    party_ids: Vec<String>,
    /// Under a party: the host seats its keyboard plays.
    keyboard_seats: Vec<usize>,
    quit: bool,
    built: bool,
    /// The scene was built ahead ([`Spellstorm::prepare`]): the first draw
    /// only hands it to the renderer.
    prebuilt: bool,
    /// The renderer for the prebuilt scene, made on a helper thread while
    /// the host's loading card moves ([`Spellstorm::set_renderer_ahead`]).
    renderer_ahead: Option<render::Renderer>,
    /// `renderer_ahead` has the view's uploads already ([`View::upload`]).
    uploaded: bool,
    /// The next run's scene and renderer, built on a helper thread while the
    /// ending plays (never freeze: no loading screen after it).
    #[cfg(not(target_arch = "wasm32"))]
    ahead: Option<std::thread::JoinHandle<Result<(View, render::Renderer), String>>>,
    /// Prepared: tell the host ready once the run's scene is built, so the
    /// build never stalls a started game.
    ready_after_build: bool,
    interp: crate::interp::Interp,
    pub tuning: crate::live::Tuning,
    pub shader: crate::live::Shader,
    pub live: Option<Box<crate::live::SsLive>>,
    pub scan_t: u64,
    /// Playing online with other couches (net.rs, rollback).
    pub online: Option<Box<crate::net::Online>>,
    /// The speakers (sound.rs); None in shots and headless runs.
    pub sound: Option<crate::sound::Speakers>,
    /// Up Next can draw the game before anyone plays. Keep the decoded
    /// recordings with this game and open its device only on its first tick.
    #[cfg(target_arch = "wasm32")]
    pub(crate) pending_sound: Option<crate::sound::Samples>,
    /// Between two levels: the loading screen, then the build, then black
    /// until the new level draws smoothly ([`Loading`]).
    loading: Loading,
    /// The keyboard player's mouse (mouse.rs).
    pub mouse: crate::mouse::Mouse,
    /// The music everyone moves to (beat.rs).
    pub beat: crate::beat::Music,
    /// How often the shell found the content too heavy ([`Spellstorm::light`]).
    heavy: u8,
}

/// The shell's buttons as pad.gd's.
const MAP: [(u32, u32); 16] = [
    (Buttons::SOUTH, Pad::A),
    (Buttons::EAST, Pad::B),
    (Buttons::WEST, Pad::X),
    (Buttons::NORTH, Pad::Y),
    (Buttons::LEFT_SHOULDER, Pad::LB),
    (Buttons::RIGHT_SHOULDER, Pad::RB),
    (Buttons::LEFT_TRIGGER, Pad::LT),
    (Buttons::RIGHT_TRIGGER, Pad::RT),
    (Buttons::SELECT, Pad::BACK),
    (Buttons::START, Pad::START),
    (Buttons::LEFT_STICK, Pad::LS),
    (Buttons::RIGHT_STICK, Pad::RS),
    (Buttons::UP, Pad::UP),
    (Buttons::DOWN, Pad::DOWN),
    (Buttons::LEFT, Pad::LEFT),
    (Buttons::RIGHT, Pad::RIGHT),
];

/// One tick's controls as a wizard's pad (Pad._read_joypad): the shell's
/// stick y is up, the game's is down the screen (towards the camera).
pub fn pad(c: &Controls) -> Pad {
    let mut p = Pad::default();
    for (b, to) in MAP {
        if c.held.has(b) || c.pressed.has(b) {
            p.set(to, true);
        }
    }
    p.mv = Pad::dead(Vec2::new(c.mv[0], -c.mv[1]));
    p.aim = Pad::dead(Vec2::new(c.aim[0], -c.aim[1]));
    p.fire = p.aim.length() > 0.5;
    p
}

impl Spellstorm {
    /// Build the scene before the first frame (while the host's loading
    /// bar shows), so that frame only uploads it.
    /// The renderer made ahead for the scene [`Spellstorm::prepare`] built:
    /// the first frame only takes it (on a tablet it took 6.6 s in there).
    pub fn set_renderer_ahead(&mut self, renderer: render::Renderer) {
        if self.prebuilt { self.renderer_ahead = Some(renderer); }
    }

    pub fn prepare(&mut self) -> Result<(), String> { kern::slowly::at_once(self.prepare_slowly()) }

    /// [`Spellstorm::prepare`] with pauses (`kern::slowly`).
    pub async fn prepare_slowly(&mut self) -> Result<(), String> {
        if !self.built && !self.prebuilt {
            self.view.build_slowly(&self.world).await?;
            self.prebuilt = true;
        }
        Ok(())
    }

    /// `humans` seats for local players first, then `bots`.
    pub fn new(kits: Kits, humans: usize, bots: usize, seed: u64) -> Spellstorm {
        Self::with_party(kits, humans, bots, seed, None)
    }

    /// Sound through the device's speakers (a game someone plays; not shots).
    pub fn start_sound(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        let opened = {
            if std::env::var_os("SPELLSTORM_SOUND").is_none() { return; }
            crate::sound::Sounds::speakers()
        };
        #[cfg(target_arch = "wasm32")]
        let opened = {
            if !app::web::in_game() { return; }
            let Some(bank) = self.pending_sound.take() else { return };
            crate::sound::Sounds::speakers_with(Some(bank))
        };
        match opened {
            Ok(s) => self.sound = Some(s),
            #[cfg(target_arch = "wasm32")]
            Err(e) => app::web::log(&format!("Spellstorm sound: {e} (playing silent)")),
            #[cfg(not(target_arch = "wasm32"))]
            Err(e) => eprintln!("sound: {e} (playing silent)"),
        }
    }

    /// Under a party the host seats everyone (`prepare`); until then the
    /// bots play hidden.
    pub fn with_party(kits: Kits, humans: usize, bots: usize, seed: u64, party: Option<Party>) -> Spellstorm {
        kern::slowly::at_once(Self::slowly(kits, humans, bots, seed, party))
    }

    /// [`Spellstorm::with_party`] with pauses (`kern::slowly`).
    pub async fn slowly(kits: Kits, humans: usize, bots: usize, seed: u64, party: Option<Party>) -> Spellstorm {
        let humans = if party.is_some() { 0 } else { humans };
        let bots = if party.is_some() { bots.max(1) } else { bots };
        let mut seats: Vec<Seat> = (0..humans).map(|i| Seat::player(i, NAMES[i % NAMES.len()])).collect();
        seats.extend((humans..humans + bots).map(Seat::bot));
        // The balance knobs and the surface shader from the repository.
        let dir = crate::live::game_dir();
        let tuning = crate::live::Tuning::new(dir.as_deref());
        let shader = crate::live::Shader::new(dir.as_deref());
        render::set_game_surface(&crate::live::surface(&shader.good));
        crate::live::install_mask();
        crate::effects::watch(dir.as_deref());
        // The spell rules in Luau, from the repository's mods (watched) or
        // the copy built in.
        match spellstorm::rules::install(spellstorm::rules::find_dir().as_deref()) {
            Ok(_) => {}
            Err(e) => eprintln!("mods: {e} (the built-in Rust rules play)"),
        }
        kern::slowly::pause().await;
        let world = World::new(&seats, seed, Settings::default());
        kern::slowly::pause().await;
        let mut hud = crate::hud::Hud::default();
        hud.level(&world);
        let mut menu = crate::menu::Menu::new(party.is_none());
        // Straight into the first level, no title screen (Joep); Start
        // opens the menu.
        let _ = humans;
        Spellstorm { world, view: View::new(kits), hud, menu, humans, drive: (0..humans).collect(), party, party_seats: vec![], party_ids: vec![], keyboard_seats: vec![], quit: false, built: false, prebuilt: false, renderer_ahead: None, uploaded: false, #[cfg(not(target_arch = "wasm32"))] ahead: None, ready_after_build: false, interp: Default::default(), tuning, shader, live: None, scan_t: 0, online: None, sound: None,
            #[cfg(target_arch = "wasm32")] pending_sound: None,
            loading: Loading::Idle, mouse: Default::default(), beat: Default::default(), heavy: 0 }
    }

    /// The party's seats (main.gd _on_prepared): a wizard for each, couch
    /// seats as players, AI seats as bots, and a fresh run.
    fn seat(&mut self, list: Vec<crate::party::Seated>) {
        let mut seats = vec![];
        self.drive.clear();
        self.party_seats.clear();
        self.party_ids.clear();
        self.keyboard_seats = list.iter().filter(|s| s.keyboard).map(|s| s.seat).collect();
        for s in &list {
            let i = seats.len();
            if s.bot {
                seats.push(Seat::bot(i));
                continue;
            }
            let mut seat = Seat::player(i, if s.name.is_empty() { NAMES[i % NAMES.len()] } else { &s.name });
            if let Some(c) = s.color {
                seat.robe = [c[0], c[1], c[2], 1.0];
            }
            seat.player_id = s.player_id.clone();
            self.drive.push(i);
            self.party_seats.push(s.seat);
            self.party_ids.push(s.player_id.clone());
            seats.push(seat);
        }
        if seats.is_empty() {
            seats.push(Seat::bot(0));
        }
        let settings = self.world.settings.clone();
        let seed = self.world.seed.wrapping_add(1);
        self.world = World::new(&seats, seed, settings);
        self.humans = self.drive.len();
        self.hud = crate::hud::Hud::default();
        self.hud.level(&self.world);
        self.view.fx = crate::fx::Fx::default();
        self.menu.open = false;
        self.built = false;
    }

    /// A player picks up a controller mid-run (Joep): their wizard joins
    /// the run in progress, driven by the next controls. Without a party
    /// host only; under one the host seats people.
    pub fn try_join_player(&mut self, name: Option<&str>, color: Option<[f32; 3]>) -> bool {
        if self.party.is_some() {
            return false;
        }
        self.add_wizard(name, color, "").is_some()
    }

    /// A wizard for someone new in the run in progress (random tomes equal
    /// to the others'), driven by the next controls; None when four play.
    fn add_wizard(&mut self, name: Option<&str>, color: Option<[f32; 3]>, player_id: &str) -> Option<usize> {
        if self.drive.len() >= 4 {
            return None;
        }
        let k = self.drive.len();
        let mut seat = Seat::player(k, name.filter(|n| !n.is_empty()).unwrap_or(NAMES[k % NAMES.len()]));
        if let Some(c) = color {
            seat.robe = [c[0], c[1], c[2], 1.0];
        }
        seat.player_id = player_id.to_string();
        let i = self.world.join(&seat);
        self.drive.push(i);
        self.humans = self.drive.len();
        Some(i)
    }

    /// The player driving `drive[k]` left: the AI takes their wizard over
    /// and the players after them move one place up in controls order.
    fn leave(&mut self, k: usize) -> bool {
        if k >= self.drive.len() {
            return false;
        }
        let i = self.drive.remove(k);
        if k < self.party_seats.len() {
            self.party_seats.remove(k);
            self.party_ids.remove(k);
        }
        self.world.hand_to_bot(i);
        self.humans = self.drive.len();
        true
    }

    /// The party's seats changed mid-run: whoever left (kicked, phone gone)
    /// hands their wizard to the AI, whoever came back gets theirs again,
    /// and people whose seat number moved keep the wizard they had.
    fn seats_changed(&mut self, list: Vec<crate::party::Seated>) {
        self.keyboard_seats = list.iter().filter(|s| s.keyboard).map(|s| s.seat).collect();
        let mut new: Vec<_> = list.into_iter().filter(|s| !s.bot).collect();
        for k in (0..self.party_seats.len()).rev() {
            let (id, seat) = (&self.party_ids[k], self.party_seats[k]);
            let here = new.iter().position(|s| if id.is_empty() { s.seat == seat } else { s.player_id == *id });
            match here {
                Some(n) => self.party_seats[k] = new.remove(n).seat,
                None => {
                    self.leave(k);
                }
            }
        }
        // Those surest of a wizard first, so nobody takes another's.
        new.sort_by_key(|s| {
            let mut seat = Seat::player(0, &s.name);
            seat.player_id = s.player_id.clone();
            self.world.waiting_for(&seat).map_or(usize::MAX, |(rank, _)| rank)
        });
        for s in new {
            if self.add_wizard(Some(&s.name), s.color, &s.player_id).is_some() {
                self.party_seats.push(s.seat);
                self.party_ids.push(s.player_id);
            }
        }
    }

    /// The party's news, then its controllers for this tick.
    fn party_tick(&mut self) -> Option<Vec<Controls>> {
        let evs = self.party.as_mut()?.poll();
        for ev in evs {
            match ev {
                PartyEv::Prepare(list) => {
                    self.seat(list);
                    self.ready_after_build = true;
                }
                PartyEv::Names(names) => {
                    for id in self.world.wizards.clone() {
                        let mut w = self.world.wiz_mut(id);
                        if let Some((_, n)) = names.iter().find(|(pid, n)| !pid.is_empty() && *pid == w.player_id && !n.is_empty()) {
                            w.name = n.clone();
                        }
                    }
                }
                // Someone picked up a spare controller and pressed A (a
                // desktop host): their wizard joins the run in progress.
                PartyEv::Seats(list) => self.seats_changed(list),
                PartyEv::Setting(k, v) => if !self.beat.set(&k, &v) { self.world.set_option(&k, &v) },
                PartyEv::NewRun => self.world.new_run(),
                PartyEv::Dispose => self.menu.open = false,
            }
        }
        // Each player's device, from the host (a pad unless its keyboard
        // plays the seat): the mouse, cursor and key glyphs follow it, not
        // a cursor that happens to move over the window (Joep, 10 December:
        // a lone controller player got the crosshair and keyboard menu).
        app::set_seat_devices(self.party_seats.iter().map(|s| Some(if self.keyboard_seats.contains(s) { app::Device::Keyboard } else { app::Device::Pad(0) })).collect());
        let takes = self.drive.len() < 4;
        let p = self.party.as_mut()?;
        p.watch_joins(takes);
        Some(p.controls(&self.party_seats, spellstorm::world::DT as f32, self.menu.open))
    }

    /// A fresh online run (net.rs): a wizard per person on each couch, this
    /// couch's controllers driving `mine`.
    fn start_online(&mut self, seed: u64, wizards: usize, mine: Vec<usize>) {
        let seats: Vec<Seat> = (0..wizards).map(|i| Seat::player(i, NAMES[i % NAMES.len()])).collect();
        self.world = World::new(&seats, seed, Settings::default());
        self.drive = mine;
        self.humans = self.drive.len();
        self.hud = crate::hud::Hud::default();
        self.hud.level(&self.world);
        self.view.fx = crate::fx::Fx::default();
        self.menu.open = false;
        self.built = false;
    }

    /// One online tick: the wire, this couch's pads, a frame of the run
    /// (with any rollback). The menu is this couch's own and never pauses
    /// the run, which goes on for the others.
    fn step_online(&mut self, controls: &[Controls]) {
        let Some(mut on) = self.online.take() else { return };
        if let crate::net::Do::Start { seed, owners, mine } = on.poll() {
            #[cfg(any(target_arch = "wasm32", target_os = "android"))]
            app::web::log(&format!("spellstorm online: a run with {} wizards, this couch plays {mine:?}", owners.len()));
            self.start_online(seed, owners.len(), mine);
        }
        let was_open = self.menu.open;
        let before = self.world.save_frame();
        let settings = self.world.settings.clone();
        if let crate::menu::Action::Quit = self.menu.update(&mut self.world, &mut self.beat, controls, spellstorm::world::DT as f32) { self.quit = true; }
        // A setting changed on one couch only would split the runs.
        if self.world.settings != settings { self.world.load_frame(&before); }
        let idle = self.menu.open || was_open;
        let kb = crate::mouse::Mouse::slot(controls.len());
        let mut pads: Vec<NetPad> = Vec::with_capacity(self.drive.len());
        for k in 0..self.drive.len() {
            pads.push(match controls.get(k) {
                Some(c) if !idle => {
                    let mut p = pad(c);
                    if kb == Some(k) && let Some(&id) = self.drive.get(k).and_then(|&i| self.world.wizards.get(i)) {
                        p = self.mouse.apply(p, c, self.world.pos(id), &self.view.camera);
                        self.mouse.who = Some(id);
                    }
                    NetPad::from_pad(&p)
                }
                _ => NetPad::default(),
            });
        }
        self.interp.keep(&mut self.world);
        if on.advance(&mut self.world, &pads) {
            self.view.fx.absorb(&self.world);
            self.hud.absorb(&self.world);
            if let Some(s) = &mut self.sound { s.sounds.hear(&self.world); }
            self.hud.update(spellstorm::world::DT as f32);
        }
        if let Some(line) = on.check(&mut self.world) {
            #[cfg(any(target_arch = "wasm32", target_os = "android"))]
            app::web::log(&line);
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            eprintln!("{line}");
        }
        self.online = Some(on);
    }

    /// After a level's build: keep the loading screen until frames come
    /// smoothly again (the browser's first frame of a new scene can take
    /// seconds), then fade in and log where the time went.
    fn settle_loading(&mut self) {
        let Loading::Settling { at, built, last, smooth, first } = &mut self.loading else { return };
        let now = Instant::now();
        let gap = (now - *last).as_secs_f32() * 1000.0;
        *last = now;
        let first = *first.get_or_insert(gap);
        *smooth = if gap < 200.0 { *smooth + 1 } else { 0 };
        let waited = (now - *built).as_secs_f32();
        if *smooth < 2 && waited < 8.0 { return; }
        let ms = |a: Instant, b: Instant| (b - a).as_secs_f32() * 1000.0;
        let line = format!("spellstorm: next level in {:.0} ms (build {:.0} ms, then {:.0} ms until frames came smoothly, the first after {:.0} ms)", ms(*at, now), ms(*at, *built), ms(*built, now), first);
        self.loading = Loading::Idle;
        self.hud.release();
        #[cfg(target_arch = "wasm32")]
        app::web::game_loading(None);
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        app::web::log(&line);
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        eprintln!("{line}");
    }

    /// The level's lighting as drawn. The lite scene (live::lite: a phone,
    /// or a browser on an Apple or integrated GPU) leaves out what the
    /// host's phone preset leaves out, at any resolution: contact and
    /// reflection occlusion, traced reflections, bloom and lens flare (an
    /// M1 Pro in Zen still took 28 ms at 964 lines without it). Each time
    /// the shell finds the content too heavy, one more thing goes: the
    /// lamps' haze, then GI.
    fn light(&self) -> render::Lighting {
        let mut l = self.view.light.clone();
        if crate::live::lite() {
            l.contact_occlusion = 0.0;
            l.reflection_occlusion = 0.0;
            l.traced_reflections = 0.0;
            l.bloom_boost = 0.0;
            l.lens_flare = 0.0;
        }
        if self.heavy >= 1 { l.volumetric = None; }
        if self.heavy >= 2 { l.gi = 0.0; }
        l
    }

    /// One tick with these players' controls.
    pub fn step(&mut self, controls: &[Controls]) {
        if self.online.is_some() { return self.step_online(controls); }
        self.live_tick();
        let from_party = self.party_tick();
        let controls = from_party.as_deref().unwrap_or(controls);
        let host_paused = self.party.as_ref().is_some_and(|p| !p.running());
        let was_open = self.menu.open;
        match self.menu.update(&mut self.world, &mut self.beat, controls, spellstorm::world::DT as f32) {
            crate::menu::Action::StartAt(b) => self.world.start_at(b),
            crate::menu::Action::Quit => self.quit = true,
            crate::menu::Action::Lobby => {
                if let Some(p) = &self.party {
                    p.overlay();
                }
            }
            _ => {}
        }
        // The game stands still under the menu; the press that closed it
        // does not reach the wizards.
        // Behind the loading screen nothing moves either (offline only:
        // online every couch steps the same frames).
        self.world.paused = self.menu.open || host_paused || !matches!(self.loading, Loading::Idle);
        let idle = self.menu.open || was_open;
        let kb = crate::mouse::Mouse::slot(controls.len());
        for (k, c) in controls.iter().enumerate() {
            let c = if idle { &Controls::default() } else { c };
            if let Some(&id) = self.drive.get(k).and_then(|&i| self.world.wizards.get(i)) {
                let mut p = pad(c);
                if kb == Some(k) && !idle {
                    p = self.mouse.apply(p, c, self.world.pos(id), &self.view.camera);
                    self.mouse.who = Some(id);
                }
                self.world.wiz_mut(id).input = p;
            }
        }
        self.interp.keep(&mut self.world);
        let playing = !self.world.paused;
        let host = self.party.as_ref().and_then(|p| p.music_beat());
        self.world.beat = self.beat.tick(spellstorm::world::DT, host).filter(|_| playing);
        self.world.step();
        if let Some(p) = &mut self.party {
            for e in &self.world.events {
                match e {
                    spellstorm::fx::Ev::RunOver { .. } => p.finished(),
                    spellstorm::fx::Ev::Level { depth: 0, .. } => p.room_log("New run"),
                    _ => {}
                }
            }
        }
        self.view.fx.absorb(&self.world);
        self.hud.absorb(&self.world);
        if let Some(s) = &mut self.sound { s.sounds.hear(&self.world); }
        if !self.world.paused {
            self.hud.update(spellstorm::world::DT as f32);
        }
    }
}

impl app::Game for Spellstorm {
    fn takes_joins(&self) -> bool { self.party.is_none() && self.drive.len() < 4 }
    fn notice(&mut self) -> Option<String> { self.party.as_mut()?.take_notice() }
    /// The page host's player `seat` (controls order) left: the AI takes
    /// their wizard, the run goes on.
    fn player_leaves(&mut self, seat: usize) -> bool {
        if self.online.is_some() {
            return false;
        }
        self.leave(seat)
    }

    fn join_player(&mut self, name: Option<&str>, color: Option<[f32; 3]>) -> app::session::JoinResult {
        self.try_join_player(name, color).into()
    }
    /// A profile picked up or changed at the page host: the wizard those
    /// controls drive takes its name and colour, live, the run going on
    /// (players-updated-live). The colour shows at once on the name tags
    /// and arrows; the robe in 3D follows at the next level, as rebuilding
    /// the scene now would freeze the game.
    fn players_named(&mut self, players: &[(String, Option<[f32; 3]>)]) {
        for (k, (name, color)) in players.iter().enumerate() {
            let Some(&id) = self.drive.get(k).and_then(|&i| self.world.wizards.get(i)) else { continue };
            let mut w = self.world.wiz_mut(id);
            if !name.is_empty() {
                w.name = name.clone();
            }
            if let Some(c) = color {
                w.robe = [c[0], c[1], c[2], 1.0];
            }
        }
    }

    fn scene_tuning(&self)->Option<&app::editor::SceneTuning>{Some(&self.view.spell_effects)}
    fn scene_tuning_mut(&mut self)->Option<&mut app::editor::SceneTuning>{Some(&mut self.view.spell_effects)}
    fn local_players(&self) -> usize {
        if self.party.is_some() { 0 } else { self.humans }
    }

    fn loading(&mut self, percent: u32, step: &str) { if let Some(p) = self.party.as_mut() { p.loading(percent, step); } }

    #[cfg(target_arch = "wasm32")]
    fn first_scene(&self) -> Option<(&render::Scene, render::Lighting)> {
        (self.prebuilt && !self.built && self.renderer_ahead.is_none() && !self.view.stale(&self.world)).then(|| (&self.view.scene, self.view.light.clone()))
    }
    fn gpu_reset(&mut self) {
        // The stand-in renderer is gone. Keep the arena and the recordings
        // so the real draw only uploads the scene (draw_inner checks stale).
        self.renderer_ahead = None;
        self.prebuilt |= self.built;
        self.built = false;
    }

    fn screen(&self) -> app::Screen {
        self.party.as_ref().map_or(app::Screen::Normal, |p| p.screen())
    }

    fn tick(&mut self, controls: &[Controls]) {
        let t0 = Instant::now();
        #[cfg(target_arch = "wasm32")]
        if self.pending_sound.is_some() { self.start_sound(); }
        self.step(controls);
        let ms = t0.elapsed().as_secs_f32() * 1000.0;
        if ms > 30.0 { slow(&format!("tick {ms:.0} ms; events: {}", events_of(&self.world))); }
    }

    fn go_online(&mut self, wire: Box<dyn app::net::Wire>) -> bool {
        if self.party.is_some() { return false; }
        let me = self.world.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        self.online = Some(Box::new(crate::net::Online::new(wire, self.humans, me)));
        true
    }

    fn draw(&mut self, frame: &mut Frame) -> Result<Draw, String> {
        let t0 = Instant::now();
        // A frame that builds the scene is a loading frame, not a hitch.
        let was_built = self.built;
        let r = self.draw_inner(frame);
        let ms = t0.elapsed().as_secs_f32() * 1000.0;
        // A hitch while playing (Joep: a freeze as he died): what the frame
        // held, so the next playtest's log names the cause.
        if ms > 30.0 && matches!(self.loading, Loading::Idle) && was_built && self.built {
            slow(&format!("draw {ms:.0} ms; events: {}", events_of(&self.world)));
        }
        r
    }

    // Since 11 December (50ae4277) the methods below sat in the inherent
    // impl, unseen by the shell: Esc, the mouse, the window title, the 60 fps
    // target and the lighter content when frames stay too slow.
    /// Esc: the host's overlay in a party, else the menu.
    fn escape(&mut self) -> bool {
        // Esc is Start: the game's own menu, which pauses (Joep: in the
        // browser room it opened the host's panel and the run went on).
        // Tab is Back, for the host.
        self.menu.escape(&self.world);
        true
    }

    fn command(&mut self, line: &str) -> Result<String, String> {
        self.console(line)
    }

    fn wants_capture(&self) -> bool {
        self.live_wants_capture()
    }

    fn captured(&mut self, size: [u32; 2], rgba: Vec<u8>) {
        self.live_captured(size, rgba)
    }

    fn wants_costs(&self) -> Option<u32> { self.live.as_ref().and_then(|l| l.live.wants_costs()) }
    fn costs_progress(&mut self, status: String) { if let Some(l) = &mut self.live { l.live.costs_progress(status); } }
    fn costs(&mut self, report: Result<app::costs::Report, String>) { if let Some(l) = &mut self.live { l.live.costs(report.map(|r| r.table())); } }

    fn quit(&self) -> bool {
        self.quit
    }

    fn title(&self) -> Option<String> {
        Some("Spellstorm".into())
    }

    fn state(&self) -> Option<String> {
        Some(self.world.snapshot().to_string())
    }

    /// Twin-stick aiming reads the raw sticks; Pad::dead shapes them.
    /// Pads and keys only: the mouse is never captured, nor asked for.
    fn mouse_capture(&self) -> Option<bool> {
        Some(false)
    }

    /// The mouse aims at the floor (mouse.rs): the cursor and its buttons.
    /// Only for a keyboard player (mouse::Mouse::slot): with pads alone the
    /// cursor stays an ordinary one and never aims.
    fn pointer(&mut self, pointer: app::Pointer, size: [u32; 2]) {
        if crate::mouse::Mouse::slot(self.drive.len()).is_none() {
            self.mouse.active = false;
            self.mouse.used = false;
            return;
        }
        self.mouse.pointer(pointer, size);
    }

    /// Spellstorm's keys (mouse.rs): playing, or in a menu.
    fn key_layout(&self) -> Option<&'static [(app::KeyCode, u32)]> {
        Some(if self.menu.open { crate::mouse::MENU } else { crate::mouse::PLAY })
    }

    /// The pointer is a crosshair while the mouse aims.
    fn crosshair(&self) -> bool {
        self.mouse.active && !self.menu.open
    }

    /// A browser on the medium level (Apple, integrated GPUs) chases a
    /// steady 60 at full resolution rather than 120 at a blur: an M1 Pro
    /// in Zen fell to 964 lines chasing 120 and still stuttered. On the low
    /// tier (live::forward) too: chasing 120 it fell to 964 lines and drew
    /// ~80 fps alternating 8 and 16 ms; at 60 a steady 17 ms at 1152 lines.
    fn quality_policy(&self) -> app::QualityPolicy {
        #[cfg(target_arch = "wasm32")]
        let target_fps = (crate::live::lite() && !app::web::mobile()).then_some(60.0);
        #[cfg(not(target_arch = "wasm32"))]
        let target_fps = crate::live::lite().then_some(60.0);
        app::QualityPolicy { target_fps, ..Default::default() }
    }

    fn content_too_heavy(&mut self) {
        if self.heavy >= 2 { return; }
        self.heavy += 1;
        let line = format!("spellstorm: content too heavy, now without {}", if self.heavy == 1 { "the lamps' haze" } else { "GI" });
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        app::web::log(&line);
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        eprintln!("{line}");
    }

    fn tuning(&self, t: &mut app::Tuning) {
        t.deadzone = 0.0;
        t.curve = 1.0;
    }
}

/// A frame that took too long, in the log (browser console or stderr).
fn slow(what: &str) {
    let line = format!("spellstorm: slow frame: {what}");
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    app::web::log(&line);
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    eprintln!("{line}");
}

/// The kinds of this tick's sim events, for a slow frame's line.
fn events_of(w: &World) -> String {
    let mut kinds: Vec<String> = w.events.iter().map(|e| format!("{e:?}").split([' ', '{', '(']).next().unwrap_or("").to_string()).collect();
    kinds.sort();
    kinds.dedup();
    kinds.join(",")
}

impl Spellstorm {
    /// The ending after the last boss runs 15 s before a new run starts:
    /// its first level's scene and renderer are made meanwhile on a helper
    /// thread, from a copy of the world taken on to that run, and swapped in
    /// as the run begins (behind the ending's white).
    #[cfg(not(target_arch = "wasm32"))]
    fn build_ahead(&mut self, frame: &mut Frame) {
        use spellstorm::run::State;
        let r = &self.world.run;
        let ending = r.ending_t();
        // What comes next, built on a helper thread while the party is
        // still here, so going on never freezes the picture (Joep's rule):
        // the next run during the ending, the next level once its portal
        // is up (a level is its biome and the run's seed, nothing else).
        let next_run = ending.is_some_and(|t| t > 1.0);
        let next_level = r.state == State::Cleared && r.portal.is_some() && r.biome_index + 1 < spellstorm::biome::biomes().len();
        if (next_run || next_level) && self.ahead.is_none() && self.built {
            let snap = self.world.save_frame();
            let gpu = frame.gpu.clone();
            self.ahead = Some(std::thread::spawn(move || {
                let mut w = World::new(&[], 0, Settings::default());
                w.load_frame(&snap);
                if next_run {
                    w.new_run();
                } else {
                    w.run.biome_index += 1;
                    w.enter_level();
                }
                let mut v = View::new(Kits::load(None)?);
                v.build(&w)?;
                let r = render::Renderer::with_generated_streaming(&gpu, &v.scene, &v.light, false);
                // Its pictures, blast smoke and effect pipelines too: done at
                // the swap they held one frame 82-132 ms (Mancave, 22
                // December 2026).
                v.upload(&gpu, &r)?;
                // And one small picture nobody sees: a renderer's first draw
                // makes what it still lacks, also for a larger one later.
                let (pw, ph) = (320, 180);
                r.render_texture(&gpu, &[render::ViewRect { cam: v.camera, x: 0, y: 0, w: pw, h: ph }], &v.light, pw, ph);
                Ok((v, r))
            }));
        }
        // Used once the world is on the new level and the build is done; if
        // it isn't done yet the loading screen builds it as before.
        if !self.view.new_level(&self.world) {
            return;
        }
        let Some(h) = self.ahead.take() else { return };
        if !h.is_finished() {
            eprintln!("spellstorm: the scene built ahead was not ready in time");
            return;
        }
        match h.join() {
            Ok(Ok((v, r))) if !v.stale(&self.world) => {
                let old = std::mem::replace(&mut self.view, v);
                self.renderer_ahead = Some(r);
                self.uploaded = true;
                self.built = false;
                self.prebuilt = true;
                // Freeing a whole level takes time as well: off the frame.
                std::thread::spawn(move || drop(old));
                eprintln!("spellstorm: the next scene was built ahead");
            }
            Ok(Ok(_)) => eprintln!("spellstorm: the scene built ahead was for another level"),
            Ok(Err(e)) => eprintln!("spellstorm: building ahead failed: {e}"),
            Err(_) => eprintln!("spellstorm: building ahead panicked"),
        }
    }

    fn draw_inner(&mut self, frame: &mut Frame) -> Result<Draw, String> {
        self.live_frame(frame);
        #[cfg(not(target_arch = "wasm32"))]
        self.build_ahead(frame);
        // Through a portal: the new level's scene takes a second to build
        // and the browser seconds more to draw it first (Firefox, 4.5 s,
        // Joep, 2 December 2026). Show the loading screen first, one frame
        // over the old scene (no posing: the world is the new level's).
        if self.built && frame.renderer().is_some() && matches!(self.loading, Loading::Idle) && self.view.new_level(&self.world) {
            self.hud.hold();
            let line = format!("Spellstorm: loading level {}", self.world.run.biome_index + 1);
            #[cfg(target_arch = "wasm32")]
            app::web::game_loading(Some(&line));
            let _ = line;
            self.loading = Loading::Shown(Instant::now());
            let mut hud = HudDrawList::new(frame.size);
            self.hud.draw(&mut hud, &self.world, &self.view.camera, frame.size);
            self.menu.draw(&mut hud, &self.world, &self.beat, frame.size);
            return Ok(Draw { cameras: vec![self.view.camera], light: self.light(), hud });
        }
        // Built, yet no renderer: the host drew a stand-in frame and dropped
        // what it made (the page's first game prewarms that way: Spellstorm
        // from a ?game= link stopped at "no renderer", Zen, 8 December
        // 2026). The scene is still here: only the renderer is made again.
        let lost = self.built && frame.renderer().is_none() && !self.view.stale(&self.world);
        if !self.built || lost || self.view.stale(&self.world) {
            let t0 = Instant::now();
            if lost {
                self.prebuilt = false;
            } else if !std::mem::take(&mut self.prebuilt) || self.view.stale(&self.world) {
                self.renderer_ahead = None;
                self.uploaded = false;
                self.view.build(&self.world)?;
            }
            let t1 = Instant::now();
            let uploaded = std::mem::take(&mut self.uploaded) && self.renderer_ahead.is_some();
            match self.renderer_ahead.take() {
                Some(r) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(now) = frame.renderer_mut() {
                        let old = std::mem::replace(now, r);
                        std::thread::spawn(move || drop(old));
                    } else {
                        frame.set_renderer(r);
                    }
                    #[cfg(target_arch = "wasm32")]
                    frame.set_renderer(r);
                }
                None => frame.set_scene(&self.view.scene, &self.view.light),
            }
            let t2 = Instant::now();
            let r = frame.renderer().ok_or("no renderer")?;
            if !uploaded {
                self.view.upload(frame.gpu, r)?;
            }
            self.built = true;
            let ms = |a: Instant, b: Instant| (b - a).as_secs_f32() * 1000.0;
            let line = format!("spellstorm: scene {:.0} ms, renderer {:.0} ms, upload {:.0} ms", ms(t0, t1), ms(t1, t2), ms(t2, Instant::now()));
            #[cfg(any(target_arch = "wasm32", target_os = "android"))]
            app::web::log(&line);
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            eprintln!("{line}");
            if let Loading::Shown(at) = self.loading {
                let now = Instant::now();
                self.loading = Loading::Settling { at, built: now, last: now, smooth: 0, first: None };
            }
        } else {
            self.settle_loading();
        }
        if self.ready_after_build {
            self.ready_after_build = false;
            if let Some(p) = &mut self.party {
                p.ready();
            }
        }
        let r = frame.renderer().ok_or("no renderer")?;
        // Drawn between the last two ticks, so a fast screen moves smoothly.
        self.interp.ease(&mut self.world, frame.alpha);
        // Paused, nothing moves: no animation, particle or effect clock runs.
        let dt = if self.world.paused { 0.0 } else { frame.dt };
        if !self.world.paused { self.view.dance = self.beat.dance(frame.alpha); }
        let posed = self.view.pose(frame.gpu, r, &self.world, dt, frame.size);
        let mut hud = HudDrawList::new(frame.size);
        // SPELLSTORM_NO_HUD=1: the picture alone (store videos), no HUD,
        // names, hints, banners or level cards.
        if std::env::var_os("SPELLSTORM_NO_HUD").is_none() {
            self.hud.draw(&mut hud, &self.world, &self.view.camera, frame.size);
        }
        // While the middle button is held: the cross of elements round it.
        if let Some(flick) = self.mouse.flick.zip(self.mouse.at) && !self.menu.open {
            let second = self.mouse.who.and_then(|id| self.world.ecs.get::<&spellstorm::wizard::Wizard>(id).ok().map(|wz| wz.input.down(Pad::LB) && wz.lb_open())).unwrap_or(false);
            crate::hud::flick_cross(&mut hud, frame.size, flick, second);
        }
        self.interp.restore(&mut self.world);
        posed?;
        self.menu.keyboard = self.mouse.used || (0..self.drive.len()).any(|i| app::seat_device(i) == Some(app::Device::Keyboard));
        self.menu.draw(&mut hud, &self.world, &self.beat, frame.size);
        Ok(Draw { cameras: vec![self.view.camera], light: self.light(), hud })
    }
}

/// Between two levels (see [`Spellstorm::draw`]).
enum Loading {
    Idle,
    /// The loading screen is on screen; the next draw builds.
    Shown(Instant),
    /// Built: black until two frames in a row come within 200 ms (a slow
    /// phone's frames are 70 ms; the stall after a new scene is seconds).
    Settling { at: Instant, built: Instant, last: Instant, smooth: u8, first: Option<f32> },
}

#[cfg(test)]
mod slices {
    use super::*;

    /// A page builds the arena in slices while the room draws.
    #[test]
    fn an_arena_built_in_slices_is_the_same_arena() {
        let mut plain = Spellstorm::with_party(Kits::load(None).unwrap(), 2, 0, 7, None);
        plain.prepare().unwrap();
        let (sliced, slices) = kern::slowly::in_slices(async {
            let mut game = Spellstorm::slowly(Kits::load_slowly(None).await.unwrap(), 2, 0, 7, None).await;
            game.prepare_slowly().await.unwrap();
            game
        });
        assert!(slices > 100, "{slices} slices");
        let (a, b) = (plain.view.scene.contents(), sliced.view.scene.contents());
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(&b) { assert!(a == b, "{} differs", a.0); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::party::Seated;

    fn person(seat: usize, id: &str) -> Seated {
        Seated { seat, name: id.to_uppercase(), color: None, player_id: id.into(), bot: false, keyboard: false }
    }

    /// The wizard each person drives.
    fn driven(g: &Spellstorm) -> Vec<(String, usize)> {
        let mut v: Vec<_> = g.party_ids.iter().cloned().zip(g.drive.iter().copied()).collect();
        v.sort();
        v
    }

    /// Joep (29 Dec): people who left and came back stood there two and
    /// three times. Everyone gets their own wizard back, also when the
    /// seat numbers moved up meanwhile.
    #[test]
    fn leaving_and_coming_back_makes_no_copies() {
        let mut g = Spellstorm::new(crate::kits::Kits::load(None).unwrap(), 0, 1, 7);
        g.seat(vec![person(0, "a"), person(1, "b"), person(2, "c")]);
        let start = driven(&g);
        for _ in 0..3 {
            // A leaves: B and C move up a seat and keep their wizards.
            g.seats_changed(vec![person(0, "b"), person(1, "c")]);
            assert_eq!(driven(&g), start[1..]);
            assert_eq!(g.party_seats.len(), 2);
            g.seats_changed(vec![person(0, "b"), person(1, "c"), person(2, "a")]);
            assert_eq!(driven(&g), start);
            assert_eq!(g.world.wizards.len(), 3);
        }
        // Two leave, one comes back together with someone new: the new one
        // gets the wizard nobody is coming back for.
        g.seats_changed(vec![person(0, "b")]);
        g.seats_changed(vec![person(0, "b"), person(1, "d"), person(2, "a")]);
        assert_eq!(driven(&g), [("a".into(), start[0].1), ("b".into(), start[1].1), ("d".into(), start[2].1)]);
        assert_eq!(g.world.wizards.len(), 3);
        let names: Vec<String> = g.world.wizards.iter().map(|&id| g.world.wiz(id).name.clone()).collect();
        assert_eq!(names, ["A", "B", "D"]);
        // A fourth person who never played here is a new wizard.
        g.seats_changed(vec![person(0, "b"), person(1, "d"), person(2, "a"), person(3, "e")]);
        assert_eq!(g.world.wizards.len(), 4);
    }
}
