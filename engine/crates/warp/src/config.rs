//! `game.toml`: what a game folder declares about itself.
use serde::Deserialize;
use std::path::Path;

/// Every key is optional; a folder with only `main.luau` runs.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct GameToml {
    /// Window title and the name in `state`.
    pub title: String,
    /// The Splitscreen Club game id (lowercase letters, digits and dashes). Default:
    /// the folder name. A party host's GAMENIGHT_GAME_ID wins.
    pub id: String,
    pub storage: bool,
    /// Reserve four independent streamed room-light volumes for lights.room.
    pub room_lighting: bool,
    /// Simulation ticks per second; `tick(dt, input)` gets `dt = 1 / tick_rate`.
    pub tick_rate: f32,
    /// People playing without a party host (split screen), 1 to 4.
    /// `--players` overrides it. Under Splitscreen Club the host's seats decide.
    pub players: usize,
    /// One view per person (split screen, the default), or false for one
    /// shared view: every `camera.set` then moves the same camera.
    pub split: bool,
    /// Bots without a party host. `--bots` overrides it.
    pub bots: usize,
    /// Bots fill up to this many players, with or without a party host
    /// (a versus game that needs two, say). 1 to 8.
    pub min_players: usize,
    /// Seed of the `random` generator. `--seed` overrides it.
    pub seed: u64,
    /// A new seed for every round played (`warp run` and New round in the
    /// start menu); `--seed`, scripts and tests keep `seed`.
    pub fresh_seed: bool,
    /// Entities alive at once (render slots reserved up front).
    pub max_entities: usize,
    /// Window size in pixels.
    pub size: [u32; 2],
    /// Sky at start: `gradient` or a preset such as `noon`, `sunset:haze`.
    pub sky: String,
    /// Luau step budget per hook call (VM interrupts; see engine/docs/scripting.md).
    pub steps: u32,
    /// Luau memory cap in MiB.
    pub memory_mb: usize,
    /// Warp Humans reserved up front, by pool name (`[humans.zombie]`):
    /// `humans.spawn("zombie", ...)` takes one from that pool.
    pub humans: std::collections::BTreeMap<String, HumanPool>,
    /// Optional GPU-only walkers on a horizontal plane, independent of world entities.
    pub motion_swarm: Option<MotionSwarm>,
    /// HDR output on an HDR screen: true asks for it, false refuses it;
    /// unset follows `WARP_HDR`. F10 overrides it. See engine/docs/hdr-and-exposure.md.
    pub hdr: Option<bool>,
    /// Two views: "stacked" (top and bottom, the default) or "side" (left
    /// and right).
    pub split_layout: Option<String>,
    /// Standalone native multiplayer assigns connected pads to individual seats.
    pub gamepad_seats: bool,
    /// The most people who play at once, 1 to 8 (default 4, one per
    /// split-screen view). Above 4 needs `split = false`: a card table
    /// where everyone looks at the same picture.
    pub max_people: usize,
    /// The game's phone screen, a page in the game folder such as
    /// `"phone/index.html"`: a party host serves its folder to the phones of
    /// seated players while the game runs (see `phone` in the Luau API).
    pub companion: Option<String>,
    /// HUD fonts of the game's own, by name: `fonts = { serif =
    /// "fonts/Alegreya.ttf" }`, then `hud.text(t, x, y, {font = "serif"})`.
    /// TrueType or OpenType files in the game folder.
    pub fonts: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MotionSwarm {
    pub count: u32,
    pub origin: [f32; 3],
    pub scale: f32,
}

/// Optional tailoring on the same anatomical body, in sRGB hex colours.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct TailoringProfile {
    pub suit: Option<String>,
    pub shirt: Option<String>,
    pub tie: Option<String>,
    pub belly: f32,
    pub caricature: f32,
    pub shades: Option<String>,
    pub moustache: bool,
    pub beard: Option<assets::skinned::Beard>,
    pub makeup: bool,
    pub haircut: Option<assets::skinned::Haircut>,
    /// The game puts a helmet on these heads: grow no hair under it.
    pub helmet: bool,
    pub riding: Option<RidingProfile>,
}

/// Colours of a cyclist's kit (`tailoring = { riding = { ... } }`), sRGB hex.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct RidingProfile {
    pub gloves: String,
    pub sleeves: String,
    pub trousers: String,
    pub pads: String,
    pub shoes: String,
}

impl Default for RidingProfile {
    fn default() -> Self {
        let [gloves, sleeves, trousers, pads, shoes] = ["#1b1c1f", "#2a2c31", "#33363c", "#17181a", "#26272b"].map(String::from);
        RidingProfile { gloves, sleeves, trousers, pads, shoes }
    }
}

impl TailoringProfile {
    pub(crate) fn resolve(&self) -> Result<assets::skinned::Tailoring, String> {
        let rgb = |value: &Option<String>| value.as_deref().map(|text|
            crate::humans::parse_rgb(text).ok_or_else(|| format!("colour {text:?} (\"#rrggbb\")"))
        ).transpose();
        if !(0.0..=1.0).contains(&self.belly) { return Err("belly must be in 0..1".into()); }
        if !(0.0..=1.0).contains(&self.caricature) { return Err("caricature must be in 0..1".into()); }
        Ok(assets::skinned::Tailoring {
            anatomy: None, look: None, features: None,
            caricature: (255. * self.caricature).round() as u8,
            suit: rgb(&self.suit)?, shirt: rgb(&self.shirt)?, tie: rgb(&self.tie)?,
            belly: self.belly, shades: rgb(&self.shades)?, moustache: self.moustache, beard: self.beard,
            makeup: self.makeup,
            haircut: self.haircut,
            helmet: self.helmet,
            riding: self.riding.as_ref().map(|kit| {
                let hex = |text: &String| crate::humans::parse_rgb(text).ok_or_else(|| format!("colour {text:?} (\"#rrggbb\")"));
                Ok::<_, String>(assets::skinned::Riding {
                    gloves: hex(&kit.gloves)?, sleeves: hex(&kit.sleeves)?, trousers: hex(&kit.trousers)?, pads: hex(&kit.pads)?, shoes: hex(&kit.shoes)?,
                })
            }).transpose()?,
        })
    }
}

/// A pool of Warp Humans (`[humans.NAME]` in game.toml).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct HumanPool {
    /// How many can be alive at once.
    pub count: usize,
    /// Minimum slots retained on devices with a smaller skinning budget.
    pub reserved: usize,
    /// Cheap unskinned street silhouettes reserved independently of fitted actors.
    pub distant: usize,
    /// How many different people (faces, builds, clothes) the pool cycles
    /// through. Each is fitted once at load.
    pub variety: usize,
    /// "person", or "zombie": a stooped shamble with the arms reaching.
    pub style: String,
    /// sRGB skin and shirt colours ("#7d8f6a"); default: seeded.
    pub skin: Option<String>,
    pub shirt: Option<String>,
    /// Fit the fingers curled around a held prop.
    pub gripping: bool,
    /// Give close-up hands articulated digits instead of a fixed grip.
    pub fingers: bool,
    /// Standing height range in metres.
    pub height: [f32; 2],
    /// Optional adult DNA ranges (kg, muscularity, hip-to-shoulder balance).
    pub weight: Option<[f32; 2]>,
    pub muscle: Option<[f32; 2]>,
    pub shape: Option<[f32; 2]>,
    pub androgen: Option<[f32; 2]>,
    pub frame: Option<[f32; 2]>,
    pub fat_distribution: Option<[f32; 2]>,
    pub angularity: Option<[f32; 2]>,
    pub hair: Option<render::humans::HairStyle>,
    pub garment: Option<render::humans::Garment>,
    pub tailoring: Option<TailoringProfile>,
    /// Correlated face and silhouette factors. An empty table draws all eight.
    pub anatomy: Option<render::humans::Anatomy>,
    /// Eye and hair colour, redness, freckles and so on of a close-up face;
    /// what it leaves out is seeded.
    pub look: Option<assets::skinned::Look>,
    /// The shape of a close-up face: nose, jaw, chin, cheeks, lips, eyes and
    /// brows; what it leaves out is seeded.
    pub features: Option<assets::skinned::Features>,
    /// Age range in years (adults); default: seeded, 18 to 78 with the
    /// young the most.
    pub age: Option<[f32; 2]>,
    pub seed: u64,
    /// Give every person their own shirt and skin colour at runtime
    /// (`humans.set(id, {shirt = ..., skin = ...})`): a player's lobby colour.
    pub dye: bool,
}

impl Default for HumanPool {
    fn default() -> Self { HumanPool { count: 8, reserved: 0, distant: 0, variety: 4, style: "person".into(), skin: None, shirt: None, gripping: false, fingers: false, height: [1.6, 1.9], weight: None, muscle: None, shape: None, androgen: None, frame: None, fat_distribution: None, angularity: None, hair: None, garment: None, tailoring: None, anatomy: None, look: None, features: None, age: None, seed: 1, dye: false } }
}

impl Default for GameToml {
    fn default() -> Self {
        GameToml { title: "Warp game".into(), id: String::new(), storage: false, room_lighting: false, tick_rate: 60.0, players: 1, split: true, bots: 0, min_players: 1, seed: 1, fresh_seed: false, max_entities: 1024, size: [1280, 720], sky: "gradient".into(), steps: 200_000, memory_mb: 64, humans: Default::default(), motion_swarm: None, hdr: None, split_layout: None, gamepad_seats: false, max_people: 4, companion: None, fonts: Default::default() }
    }
}

/// A folder's one-file game: no `main.luau` and exactly one other `.luau`
/// file at the top (type files `*.d.luau` aside), such as
/// `my-game/my-game.luau`. A packaged copy keeps working.
pub fn one_file_in(dir: &Path) -> Option<std::path::PathBuf> {
    if vfs::exists(dir.join("main.luau")) { return None; }
    let mut files = vfs::list(dir).ok()?.into_iter()
        .filter(|p| vfs::is_file(p) && p.extension().is_some_and(|e| e == "luau") && !p.to_string_lossy().ends_with(".d.luau"));
    let one = files.next()?;
    files.next().is_none().then_some(one)
}

/// A game: a folder with `main.luau`, a folder holding one `.luau` game, or
/// a `.luau` file.
pub fn is_game(p: &Path) -> bool {
    vfs::is_file(p.join("main.luau")) || (vfs::is_file(p) && p.extension().is_some_and(|e| e == "luau")) || (vfs::is_dir(p) && one_file_in(p).is_some())
}

impl GameToml {
    pub fn parse(text: &str) -> Result<Self, String> {
        let cfg: GameToml = match toml::from_str(text) {
            Ok(cfg) => cfg,
            Err(e) if cfg!(any(target_os = "android", target_arch = "wasm32")) => Self::parse_newer(text).ok_or_else(|| format!("game.toml: {e}"))?,
            Err(e) => return Err(format!("game.toml: {e}")),
        };
        cfg.check()?;
        Ok(cfg)
    }

    /// A host (phone, browser) may meet a game written for a newer engine:
    /// the phone app's engine and the games on splitscreen.club/play/ ship
    /// separately. Its settings this engine doesn't know are dropped with a
    /// warning instead of refusing the game; desktop `warp` stays strict, so
    /// authors still hear about typos.
    fn parse_newer(text: &str) -> Option<Self> {
        let mut table: toml::Table = toml::from_str(text).ok()?;
        for _ in 0..16 {
            match toml::from_str::<GameToml>(&toml::to_string(&table).ok()?) {
                Ok(cfg) => return Some(cfg),
                Err(e) => {
                    let msg = e.to_string();
                    let field = msg.split("unknown field `").nth(1)?.split('`').next()?.to_string();
                    if table.remove(&field).is_none() { return None; }
                    eprintln!("game.toml: `{field}` is newer than this engine; ignored");
                }
            }
        }
        None
    }

    /// A one-file game's settings: the `--!` lines of its leading comment
    /// block are `game.toml` (`--! title = "Orbs"`). Without a title, the
    /// file's name.
    pub fn parse_header(source: &str, stem: &str) -> Result<Self, String> {
        let toml: Vec<&str> = source.lines().map(str::trim_start).take_while(|l| l.is_empty() || l.starts_with("--"))
            .filter_map(|l| l.strip_prefix("--!")).collect();
        let text = toml.join("\n");
        let titled = toml.iter().any(|l| l.trim_start().starts_with("title"));
        let mut cfg: GameToml = toml::from_str(&text).map_err(|e| format!("--! header: {e}"))?;
        if !titled { cfg.title = stem.to_string(); }
        cfg.check()?;
        Ok(cfg)
    }

    /// A one-file game (`warp run game.luau`): its `--!` header.
    pub fn load_file(file: &Path) -> Result<Self, String> {
        let source = vfs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Warp game".into());
        Self::parse_header(&source, &stem)
    }

    /// `DIR/game.toml`, or the defaults (titled after the folder) without one.
    pub fn load(dir: &Path) -> Result<Self, String> {
        if !vfs::exists(dir.join("main.luau")) { return Err(format!("{}: not a game folder (no main.luau); `warp new {}` makes one", dir.display(), dir.display())); }
        match vfs::read_to_string(dir.join("game.toml")) {
            Ok(text) => Self::parse(&text),
            Err(_) => {
                let title = dir.canonicalize().ok().and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "Warp game".into());
                Ok(GameToml { title, ..Default::default() })
            }
        }
    }

    fn check(&self) -> Result<(), String> {
        if let Some(s) = &self.motion_swarm {
            if !(1..=1000).contains(&s.count) || !(0.01..=100.).contains(&s.scale) || !s.origin.iter().all(|v| v.is_finite()) {
                return Err("game.toml: motion_swarm needs count 1 to 1000, scale 0.01 to 100 and a finite origin".into());
            }
        }
        if !(1.0..=1000.0).contains(&self.tick_rate) { return Err(format!("game.toml: tick_rate {} (1 to 1000)", self.tick_rate)); }
        if !(1..=8).contains(&self.max_people) { return Err(format!("game.toml: max_people {} (1 to 8)", self.max_people)); }
        if self.max_people > 4 && self.split { return Err(format!("game.toml: max_people {} needs split = false (at most four views)", self.max_people)); }
        let most = self.max_people.max(4);
        if !(1..=most).contains(&self.players) { return Err(format!("game.toml: players {} (1 to {most})", self.players)); }
        if let Some(page) = &self.companion {
            let path = Path::new(page);
            if page.is_empty() || path.is_absolute() || path.components().any(|c| !matches!(c, std::path::Component::Normal(_))) || path.parent().is_none_or(|p| p.as_os_str().is_empty()) {
                return Err(format!("game.toml: companion {page:?}: a page in a folder of the game, such as \"phone/index.html\""));
            }
        }
        for (name, file) in &self.fonts {
            let path = Path::new(file);
            let font_file = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"));
            if name.is_empty() || name == "body" || name == "title" || !font_file || path.is_absolute() || path.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
                return Err(format!("game.toml: fonts.{name} = {file:?}: a name other than body or title, and a .ttf or .otf file in the game folder"));
            }
        }
        if self.bots > 7 { return Err(format!("game.toml: bots {} (0 to 7)", self.bots)); }
        if !(1..=8).contains(&self.min_players) { return Err(format!("game.toml: min_players {} (1 to 8)", self.min_players)); }
        if !self.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') { return Err(format!("game.toml: id {:?}: lowercase letters, digits and dashes", self.id)); }
        if !(1..=65536).contains(&self.max_entities) { return Err(format!("game.toml: max_entities {} (1 to 65536)", self.max_entities)); }
        if self.size[0] < 64 || self.size[1] < 64 { return Err("game.toml: size is at least [64, 64]".into()); }
        crate::sky::SkyChoice::parse(&self.sky).map_err(|e| format!("game.toml: {e}"))?;
        let mut total = 0;
        for (name, p) in &self.humans {
            if let Some(style) = &p.tailoring {
                style.resolve().map_err(|why| format!("game.toml: humans.{name}.tailoring: {why}"))?;
            }
            if !(1..=256).contains(&p.count) { return Err(format!("game.toml: humans.{name}.count {} (1 to 256)", p.count)); }
            if p.distant > 8192 { return Err(format!("game.toml: humans.{name}.distant exceeds 8192")); }
            if p.reserved > p.count { return Err(format!("game.toml: humans.{name}.reserved exceeds count")); }
            if !(1..=16).contains(&p.variety) { return Err(format!("game.toml: humans.{name}.variety {} (1 to 16)", p.variety)); }
            for (field, range, min, max) in [
                ("weight", p.weight, 25., 250.),
                ("muscle", p.muscle, 0., 1.),
                ("shape", p.shape, -1., 1.),
                ("androgen", p.androgen, 0., 1.),
                ("frame", p.frame, 0., 1.),
                ("fat_distribution", p.fat_distribution, 0., 1.),
                ("angularity", p.angularity, 0., 1.),
            ] {
                if let Some([lo, hi]) = range {
                    if !(min..=max).contains(&lo) || !(lo..=max).contains(&hi) {
                        return Err(format!("game.toml: humans.{name}.{field} [{lo}, {hi}] ({min} to {max}, low first)"));
                    }
                }
            }
            if let Some([lo, hi]) = p.age { if !(18.0..=100.0).contains(&lo) || !(lo..=100.0).contains(&hi) { return Err(format!("game.toml: humans.{name}.age [{lo}, {hi}] (years, 18 to 100, low first)")); } }
            if p.style != "person" && p.style != "zombie" { return Err(format!("game.toml: humans.{name}.style {:?} (\"person\" or \"zombie\")", p.style)); }
            if !(p.height[0] >= 1.0 && p.height[0] <= p.height[1] && p.height[1] <= 2.3) { return Err(format!("game.toml: humans.{name}.height {:?} (1 to 2.3 m, low first)", p.height)); }
            for c in [&p.skin, &p.shirt].into_iter().flatten() {
                crate::humans::parse_rgb(c).ok_or_else(|| format!("game.toml: humans.{name}: colour {c:?} (\"#rrggbb\")"))?;
            }
            total += p.count;
        }
        if total > 256 { return Err(format!("game.toml: {total} humans in all (at most 256)")); }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_settings_dropped_on_hosts() {
        let c = GameToml::parse_newer("title = \"WTA\"\ngamepad_seats = true\nfuture_thing = 3\nplayers = 4\n").unwrap();
        assert_eq!((c.title.as_str(), c.players), ("WTA", 4));
        assert!(GameToml::parse_newer("players = \"four\"").is_none());
    }

    #[test]
    fn one_file_header() {
        let c = GameToml::parse_header("-- Orbs: collect them.\n--! tick_rate = 30\n--! sky = \"night\"\n\nlocal x = 1\n--! players = 4", "orbs").unwrap();
        assert_eq!((c.title.as_str(), c.tick_rate, c.sky.as_str(), c.players), ("orbs", 30.0, "night", 1));
        assert_eq!(GameToml::parse_header("--! title = \"Orb Hunt\"", "orbs").unwrap().title, "Orb Hunt");
        assert!(GameToml::parse_header("--! nonsense = 1", "x").is_err());
        assert!(GameToml::parse_header("--! players = 9", "x").is_err());
    }

    #[test]
    fn anatomy_draws_only_unpinned_factors_and_rejects_invalid_values() {
        let parse = |fields: &str| GameToml::parse(&format!("[humans.actor]\nanatomy={{ {fields} }}"));
        let word = parse("structure=-1, fullness=0, asymmetry=1").unwrap().humans["actor"].anatomy.unwrap();
        assert_eq!(word.bits(), 0xf0008001);
        for bad in ["structure=-1.05", "eyes=1.001", "breadth=nan", "wrong=0"] {
            assert!(parse(bad).is_err());
        }
    }

    #[test]
    fn look_takes_amounts_and_colours_and_rejects_the_rest() {
        let parse = |fields: &str| GameToml::parse(&format!("[humans.actor]\nlook={{ {fields} }}"));
        let look = parse("eyes='#ff0000', pupil=0.5").unwrap().humans["actor"].look.unwrap();
        assert_eq!((look.eyes, look.pupil, look.veins), (Some([1., 0., 0.]), Some(0.5), None));
        for bad in ["redness=1.1", "veins=-0.1", "shine=nan", "eyes='blue'", "hair='#12'", "wrong=0"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let shape = |fields: &str| GameToml::parse(&format!("[humans.actor]\nfeatures={{ {fields} }}"));
        assert_eq!(shape("lips=-1, nose_tip=0.5").unwrap().humans["actor"].features.unwrap().nose_tip, Some(0.5));
        for bad in ["lips=1.1", "jaw_width=nan", "ears=-1.2", "horns=0"] {
            assert!(shape(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn tailoring_is_opt_in_and_keeps_profiles_independent() {
        let cfg = GameToml::parse("[humans.plain]\n[humans.a]\ntailoring={suit='#273854', belly=0.9, moustache=true, caricature=0.5}\n[humans.b]\ntailoring={suit='#503f28', tie='#c20a07', shades='#633724'}").unwrap();
        assert!(cfg.humans["plain"].tailoring.is_none());
        let a = cfg.humans["a"].tailoring.as_ref().unwrap().resolve().unwrap();
        let b = cfg.humans["b"].tailoring.as_ref().unwrap().resolve().unwrap();
        assert_ne!(a.suit, b.suit);
        assert!(a.belly > 0.8 && a.moustache && a.shades.is_none());
        assert!(b.belly == 0.0 && !b.moustache && b.shades.is_some());
        assert_eq!((a.caricature, b.caricature), (128, 0));
        for invalid in ["suit='red'", "shades='22'", "belly=-1", "belly=1.1", "caricature=-0.1", "caricature=nan", "caricature=1.01"] {
            assert!(GameToml::parse(&format!("[humans.person]\ntailoring={{ {invalid} }}")).is_err());
        }
    }

    #[test]
    fn human_dna_ranges() {
        let parse = |settings: &str| GameToml::parse(&format!("[humans.person]\n{settings}"));
        use render::humans::{Fabric, Fit, Garment, HairStyle, Top};
        let pool = parse("garment = { top = 'jacket', fit = 'loose', fabric = 'denim' }").unwrap();
        assert_eq!(pool.humans["person"].garment, Some(Garment {
            top: Top::Jacket, fit: Fit::Loose, fabric: Fabric::Denim,
        }));
        assert!(parse("garment = { top = 'tshirt', fit = 'unknown' }").is_err());
        for (name, cut) in [("afro", HairStyle::Afro), ("locs", HairStyle::Locs), ("dreads", HairStyle::Locs), ("straight", HairStyle::Straight)] {
            let game = parse(&format!("hair = '{name}'")).unwrap();
            assert_eq!(game.humans["person"].hair, Some(cut));
        }
        assert!(parse("hair = 'unknown'").is_err());
        let game = parse("weight = [64, 92]\nmuscle = [0.2, 0.9]\nshape = [-1, 1]\nandrogen = [0, 1]\nangularity = [0.2, 0.6]\nframe = [0, 1]\nfat_distribution = [0.5, 0.5]").unwrap();
        assert_eq!(game.humans["person"].weight, Some([64., 92.]));
        for invalid in ["weight = [90, 50]", "muscle = [0, 1.1]", "shape = [-2, 0]", "androgen = [0, 2]", "frame = [1, 0]", "angularity = [-1, 0]", "fat_distribution = [0, 1.1]"] {
            assert!(parse(invalid).is_err());
        }
    }

    #[test]
    fn defaults_and_errors() {
        let c = GameToml::parse("title = \"Orbs\"\ntick_rate = 30").unwrap();
        assert_eq!((c.title.as_str(), c.tick_rate, c.players), ("Orbs", 30.0, 1));
        assert!(GameToml::parse("titel = \"typo\"").unwrap_err().contains("titel"), "typos are errors");
        assert!(GameToml::parse("players = 9").is_err());
        assert!(GameToml::parse("sky = \"dusk\"").is_err());
        assert!(GameToml::parse("max_people = 6").unwrap_err().contains("split = false"));
        let fonts = GameToml::parse("fonts = { serif = \"fonts/Alegreya.ttf\" }").unwrap();
        assert_eq!(fonts.fonts["serif"], "fonts/Alegreya.ttf");
        for bad in ["fonts = { body = \"a.ttf\" }", "fonts = { x = \"../a.ttf\" }", "fonts = { x = \"a.woff2\" }"] {
            assert!(GameToml::parse(bad).is_err(), "{bad}");
        }
        let table = GameToml::parse("max_people = 6\nsplit = false\nplayers = 6\ncompanion = \"phone/index.html\"").unwrap();
        assert_eq!((table.max_people, table.players, table.companion.as_deref()), (6, 6, Some("phone/index.html")));
        for page in ["index.html", "../phone/index.html", "/tmp/x.html", "phone/../../x.html"] {
            assert!(GameToml::parse(&format!("companion = {page:?}")).is_err(), "{page}");
        }
    }
}
