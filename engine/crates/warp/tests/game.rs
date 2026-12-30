//! The Luau game API, hot reload and the starter, without a GPU: games are
//! loaded and ticked directly (no window, no rendering).
use app::{Buttons, Controls, Game};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use warp::{LuaGame, Overrides};

fn repo() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..") }

/// A fresh folder for one test (under the target dir; never reused).
fn folder(name: &str) -> PathBuf {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("warp-{name}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&base).unwrap();
    base
}

fn game(dir: &Path) -> LuaGame {
    let mut g = LuaGame::load(dir, &Overrides::default(), None).unwrap();
    g.echo = false;
    g
}

fn ticks(g: &mut LuaGame, n: usize, c: Controls) { for _ in 0..n { g.tick(&[c]); } }

fn state(g: &LuaGame) -> Value { g.state_json() }

/// Edits must change the file's length or a later mtime to be seen.
fn write(path: &Path, text: &str) {
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(path, text).unwrap();
}

#[test]
fn hud_polygons_validate_and_follow_the_couch_transform() {
    use warp::{api::HudItem, online};
    let dir = folder("hud-polygon");
    write(&dir.join("main.luau"), "return {}");
    let mut g = game(&dir);
    g.luau(r##"
        assert(not pcall(hud.polygon, {1, 2, 3, 4}))
        assert(not pcall(hud.polygon, {1, 2, 3, 4, 5, 6, 7}))
        assert(not pcall(hud.polygon, {1, 2, 3, 4, 5, math.huge}))
        assert(not pcall(hud.polygon, {1, 2, 3, 4, 5, "6"}))
        assert(not pcall(hud.polygon, table.create(258, 0)))
        local points = {120, 10, 140, 10, 128, 30}
        hud.polygon(points, {1,0,0})
        hud.tilt(80, 40, 180)
        hud.polygon(points, "#00ff00")
        hud.tilt()
    "##).unwrap();
    // Only the turned copy lands inside the follower's viewport.
    let items = online::on_screen_items(g.core().hud.clone(), [100, 100]);
    assert!(matches!(items.as_slice(), [HudItem::Tilt { .. }, HudItem::Polygon { .. }]));
    let wire = online::hud_out(&items[1], &Default::default());
    let bytes = postcard::to_allocvec(&wire).unwrap();
    let copy = online::hud_in(&postcard::from_bytes(&bytes).unwrap(), &Default::default());
    let HudItem::Polygon { points, color } = copy else { panic!("expected polygon") };
    assert_eq!(points, [[120., 10.], [140., 10.], [128., 30.]]);
    assert_eq!(color, [0., 1., 0., 1.]);
}

#[test]
fn a_followers_hud_font_is_its_own_copy_of_the_hosts() {
    use render::hud::FontFace;
    use warp::{api::HudItem, online};
    let table = |list: &[(&str, u16)]| list.iter().map(|(n, k)| (n.to_string(), FontFace::Custom(*k))).collect::<online::Fonts>();
    // The host loaded another game's fonts first, so its numbers differ.
    let host = table(&[("caps", 7), ("serif", 5)]);
    let follower = table(&[("caps", 0), ("serif", 1)]);
    let sent = |font: FontFace, to: &online::Fonts| {
        let item = HudItem::Text { text: "Hi".into(), pos: [0.; 2], size: 20., color: [1.; 4], align: render::hud::TextAlign::Left, width: 0., outline: 0., ink: [0.; 4], font };
        let bytes = postcard::to_allocvec(&online::hud_out(&item, &host)).unwrap();
        let HudItem::Text { font, .. } = online::hud_in(&postcard::from_bytes(&bytes).unwrap(), to) else { panic!("expected text") };
        font
    };
    assert_eq!(sent(FontFace::Body, &follower), FontFace::Body);
    assert_eq!(sent(FontFace::Title, &follower), FontFace::Title);
    assert_eq!(sent(host["caps"], &follower), follower["caps"]);
    assert_eq!(sent(host["serif"], &follower), follower["serif"]);
    // A font either side does not have is the body font, never another one.
    assert_eq!(sent(host["serif"], &online::Fonts::new()), FontFace::Body);
    assert_eq!(sent(FontFace::Custom(99), &follower), FontFace::Body);
}

#[test]
fn story_errors_leave_the_running_story_and_tick_hook_intact() {
    let dir = folder("story-editor");
    write(&dir.join("main.luau"), r#"
        return {
            init=function() state.title="Original"; state.count=0 end,
            tick=function() state.count+=1 end,
            apply_story=function(data)
                if type(data.title)~="string" then return nil,"missing title" end
                state.title=data.title
                return data.title
            end,
        }
    "#);
    let mut g = game(&dir);
    assert!(g.apply_story("return {").is_err());
    assert_eq!(g.apply_story("return {title=false}").unwrap_err(), "missing title");
    assert!(g.apply_story("world.clear(); return {title='Lost'}").is_err());
    assert!(g.apply_story_data(json!({"nested":[null]})).is_err());
    assert_eq!(state(&g)["state"]["title"], "Original");
    assert_eq!(g.command_line("story local name='Harbor'; return {title=name..' taxi'}").unwrap(), "Harbor taxi");
    ticks(&mut g, 1, Controls::default());
    assert_eq!(state(&g)["state"]["title"], "Harbor taxi");
    assert_eq!(state(&g)["state"]["count"], 1);
    assert!(g.errors().is_empty());
}

#[test]
fn luau_can_retire_one_vehicle_without_displacing_surviving_drivers() {
    let dir = folder("retire-vehicle");
    write(&dir.join("main.luau"), "return {}");
    let mut g = game(&dir);
    g.luau(r#"
        vehicles.reset()
        local a=vehicles.spawn(vector.create(0,0,0))
        local b=vehicles.spawn(vector.create(5,0,0))
        assert(vehicles.remove(a) and not vehicles.remove(a))
        assert(vehicles.get(a)==nil and vehicles.get(b)~=nil)
    "#).unwrap();
}

#[test]
fn measuring_a_look_includes_street_scale_without_claiming_a_slot() {
    let dir = folder("human-measure");
    write(&dir.join("game.toml"), r#"
[humans.solo]
count = 1
variety = 1
height = [1.75, 1.75]
weight = [73.5, 73.5]
frame = [0.5, 0.5]
[humans.street]
count = 1
variety = 1
distant = 8
age = [52, 52]
muscle = [0.6, 0.6]
"#);
    write(&dir.join("main.luau"), "return {}");
    let mut g = game(&dir);
    g.luau(r#"
        local solo = humans.measure("solo",0)
        assert(solo.height==1.75 and math.abs(solo.breadth-.94)<.001)
        local a,b = humans.measure("street",0),humans.measure("street",1)
        assert(a.height~=b.height and a.breadth~=b.breadth)
        assert(a.age==52 and b.age==52 and math.abs(b.muscle-.6)<.005)
        assert(humans.room("street")==1)
        assert(humans.spawn("street",{look=1}))
        assert(humans.room("street")==0)
        local same = humans.measure("street",1)
        assert(same.height==b.height and same.breadth==b.breadth)
        assert(not pcall(humans.measure,"street",8))
        assert(not pcall(humans.measure,"unknown",0))
    "#).unwrap();
}

#[test]
fn a_crowd_shares_its_pool_between_separated_observers() {
    let dir = folder("crowd");
    write(&dir.join("game.toml"), "[humans.ambient]\ncount = 3\nvariety = 1");
    write(&dir.join("main.luau"), r#"
local crowd = require("kit/crowd")
local v = vector.create
return { init = function()
    -- A person already using this pool belongs to a different system.
    local bystander = humans.spawn("ambient", {pos = v(0,0,0)})
    local c = crowd.new("ambient", 12)
    local residents = {{pos = v(1,0,0)}, {pos = v(2,0,0)}, {pos = v(31,0,0)}}
    c:select(residents, {v(0,0,0), v(30,0,0)})
    local first = c.active[1]
    assert(first and c.active[3] and not c.active[2])
    c:update(residents)
    c:select(residents, {v(0,0,0), v(0,0,0)})
    assert(c.active[1] == first and c.active[2] and not c.active[3])
    c:select(residents, {})
    assert(humans.room("ambient") == 2)
    assert(humans.set(bystander, {visible = false}) and humans.set(bystander, {visible = true}))
    assert(humans.head(bystander) ~= nil)
    state.passed = true
end }
"#);
    let g = game(&dir);
    let result = state(&g);
    assert_eq!(result["errors"], json!([]), "{result}");
    assert_eq!(result["state"]["passed"], true);
}

#[test]
fn a_crowd_never_fits_a_farther_person_over_a_nearer_one() {
    // Fitted slots are bound to bodies (slot i holds body i % variety). When
    // a body's slots are taken, the view stops: no nearer silhouette may stand
    // in front of a farther detailed person.
    let dir = folder("crowd-order");
    write(&dir.join("game.toml"), "[humans.street]\ncount = 6\nvariety = 3\ndistant = 40");
    write(&dir.join("main.luau"), r#"
local crowd = require("kit/crowd")
local v = vector.create
return { init = function()
    local c = crowd.new("street", 100, 7)
    local residents = {}
    for i = 1, 30 do residents[i] = {pos = v(i, 0, 0), yaw = 0} end
    c:select(residents, {v(0,0,0)})
    local nearestCoarse, farthestFitted, fitted = math.huge, 0, 0
    for i, r in residents do
        if c.active[i] then farthestFitted = math.max(farthestFitted, r.pos.x); fitted += 1
        else nearestCoarse = math.min(nearestCoarse, r.pos.x) end
    end
    assert(fitted >= 2, `only {fitted} fitted`)
    assert(farthestFitted < nearestCoarse, `fitted to {farthestFitted} m behind a silhouette at {nearestCoarse} m`)
    state.passed = true
end }
"#);
    let g = game(&dir);
    let result = state(&g);
    assert_eq!(result["errors"], json!([]), "{result}");
    assert_eq!(result["state"]["passed"], true);
}

#[test]
fn luau_clouds_use_the_native_layer_and_validate_a_whole_weather_change() {
    let dir = folder("sky-clouds");
    write(&dir.join("main.luau"), "return {}");
    let mut g = game(&dir);
    assert!(g.core().light.sky_volume.is_none());

    g.luau("sky.clouds(true)").unwrap();
    assert_eq!(g.core().light.sky_volume, Some(render::sky_volume::SkyVolume::default()));
    g.luau("sky.clouds({coverage=0.6, wind_x=200, wind_z=0, steps=32, aerial=false}); sky.set('night:haze')").unwrap();
    let weather = g.core().light.sky_volume.unwrap();
    let layer = weather.clouds.unwrap();
    assert!(!weather.aerial);
    assert_eq!((layer.coverage, layer.wind.to_array(), layer.steps), (0.6, [200.0, 0.0], 32));
    assert_eq!(layer.base_m, render::sky_volume::Clouds::default().base_m);

    for bad in ["{coverage=2}", "{steps=20.5}", "{wind_x=200,wind_z=1}", "{coverge=0.4}"] {
        assert!(g.luau(&format!("sky.clouds({bad})")).is_err());
        assert_eq!(g.core().light.sky_volume, Some(weather));
    }
    g.luau("sky.clouds(false)").unwrap();
    assert!(g.core().light.sky_volume.is_none());
    g.luau("sky.clouds({})").unwrap();
    g.restart();
    assert!(g.core().light.sky_volume.is_none());
}

#[test]
fn the_repo_copy_of_hello_warp_is_the_starter() {
    let dir = repo().join("games/hello-warp");
    for (rel, text) in warp::starter::FILES {
        let on_disk = std::fs::read_to_string(dir.join(rel)).unwrap_or_else(|e| panic!("games/hello-warp/{rel}: {e}"));
        assert_eq!(&on_disk, text, "games/hello-warp/{rel} differs from engine/crates/warp/starter/{rel}; edit both");
    }
}

#[test]
fn warp_new_writes_a_game_that_plays() {
    let dir = folder("new").join("my-game");
    let files = warp::starter::write(&dir, "My Game").unwrap();
    assert!(files.contains(&"main.luau".to_string()) && dir.join("assets").is_dir());
    assert!(warp::starter::write(&dir, "again").unwrap_err().contains("already a game"));
    let mut g = game(&dir);
    assert_eq!(g.cfg.title, "My Game");
    ticks(&mut g, 30, Controls::default());
    let s = state(&g);
    assert_eq!(s["errors"], json!([]), "{s}");
    assert_eq!((s["state"]["runners"][0]["score"].clone(), s["state"]["runners"][0]["grounded"].clone()), (json!(0), json!(true)));
    assert_eq!(s["tags"], json!({ "crate": 3, "floor": 1, "orb": 6, "player": 1 }));
    // Hold forward and jump: the player moves and leaves the ground.
    ticks(&mut g, 20, Controls { mv: [0.0, 1.0], ..Default::default() });
    g.tick(&[Controls { pressed: Buttons(Buttons::SOUTH), held: Buttons(Buttons::SOUTH), ..Default::default() }]);
    ticks(&mut g, 5, Controls::default());
    let s = state(&g);
    assert!(s["state"]["runners"][0]["vel"][1].as_f64().unwrap() > 3.0, "jumping: {s}");
    assert_eq!(s["sounds"]["recent"].as_array().unwrap().last().unwrap()["sound"], "jump");
}

#[test]
fn a_one_file_game_plays_alone_with_its_sounds_inside() {
    let dir = folder("one-file");
    let file = dir.join("orb-hunt.luau");
    warp::starter::write_file(&file, "Orb Hunt").unwrap();
    assert!(warp::starter::write_file(&file, "again").unwrap_err().contains("exists"));
    // Other scripts beside it are not part of the game.
    write(&dir.join("other.luau"), "error('not a module of orb-hunt.luau')");
    let mut g = game(&file);
    assert_eq!((g.cfg.title.as_str(), g.cfg.seed, g.cfg.sky.as_str()), ("Orb Hunt", 7, "afternoon"));
    assert_eq!(g.live_name(), "orb-hunt");
    ticks(&mut g, 30, Controls::default());
    let s = state(&g);
    assert_eq!(s["errors"], json!([]), "{s}");
    assert_eq!(s["modules"].as_array().unwrap().len(), 1, "{s}");
    assert_eq!(s["tags"], json!({ "crate": 3, "floor": 1, "orb": 6, "player": 1 }));
    g.tick(&[Controls { pressed: Buttons(Buttons::SOUTH), held: Buttons(Buttons::SOUTH), ..Default::default() }]);
    ticks(&mut g, 3, Controls::default());
    let s = state(&g);
    assert_eq!(s["sounds"]["recent"].as_array().unwrap().last().unwrap()["sound"], "jump", "the inline patch plays: {s}");
    // Editing an inline patch reloads it; a broken one keeps the last good one.
    let text = std::fs::read_to_string(&file).unwrap();
    write(&file, &text.replace("length(0.18)", "length(0.2"));
    g.reload();
    assert!(state(&g)["errors"].to_string().contains("sound jump"), "{}", state(&g));
    write(&file, &text.replace("length(0.18)", "length(0.25)"));
    g.reload();
    assert_eq!(state(&g)["errors"], json!([]));
    // A folder whose only script is the game runs it (a packaged one-file game).
    let packed = folder("one-file-packed");
    std::fs::copy(&file, packed.join("orb-hunt.luau")).unwrap();
    write(&packed.join("types.d.luau"), "-- types");
    assert!(warp::config::is_game(&packed));
    let mut g = game(&packed);
    ticks(&mut g, 5, Controls::default());
    assert_eq!((state(&g)["errors"].clone(), g.cfg.title.as_str()), (json!([]), "Orb Hunt"));
    write(&packed.join("second.luau"), "return {}");
    assert!(!warp::config::is_game(&packed), "two scripts and no main.luau: which one?");
}

#[test]
fn the_same_seed_plays_the_same() {
    let dir = repo().join("games/hello-warp");
    let run = |seed| {
        let mut g = LuaGame::load(&dir, &Overrides { seed: Some(seed), ..Default::default() }, None).unwrap();
        g.echo = false;
        ticks(&mut g, 200, Controls { mv: [0.3, 1.0], look: [0.01, 0.0], ..Default::default() });
        g.command_line("entities orb").unwrap()
    };
    assert_eq!(run(3), run(3));
    assert_ne!(run(3), run(4), "orbs are placed from the seed");
}

const API_GAME: &str = r##"
local function init()
    state.floor = world.spawn("cube", { pos = vector.create(0, -0.5, 0), size = vector.create(20, 1, 20), tag = "floor" })
    state.wall = world.spawn("box", { pos = vector.create(0, 1, -5), size = vector.create(4, 2, 1), color = "#336699", tag = "wall" })
    state.orb = world.spawn("sphere", { pos = vector.create(2, 1, 0), size = 0.5, solid = false, emissive = 2, color = {1, 0.5, 0}, tag = "orb" })
    state.body = world.spawn("capsule", { pos = vector.create(0, 3, 0), size = vector.create(0.8, 0.9, 0.8), tag = "player" })
    local hit = world.raycast(vector.create(0, 1, 0), vector.create(0, 0, -1))
    state.hit_wall = hit and hit.id == state.wall and math.abs(hit.distance - 4.5) < 1e-3
    state.ray_skips_orb = world.raycast(vector.create(0, 1, 0), vector.create(1, 0, 0), 10, { ignore = state.body }) == nil
    state.ray_all = world.raycast(vector.create(0, 1, 0), vector.create(1, 0, 0), 10, { all = true, ignore = { state.body } }).id == state.orb
    state.near_orb = #world.overlap(vector.create(1.6, 1, 0), 0.3, { tag = "orb" })
    state.r = { random.float(), random.int(1, 6), random.range(5, 6) }
    state.typo = tostring(select(2, pcall(world.spawn, "cube", { colour = "red" })))
    state.bad_shape = tostring(select(2, pcall(world.spawn, "cone")))
    state.ticks = 0
    camera.set(1, { pos = vector.create(0, 2, 8), target = vector.create(0, 1, 0), fov = 70 })
    sky.set("sunset:haze")
    light.set({ exposure = 12 })
end

local function tick(dt, input)
    state.ticks += 1
    state.dt = dt
    local vel, grounded = world.move(state.body, vector.create(0, -20 * dt * state.ticks, 0), dt)
    state.grounded = grounded
    state.y = world.get(state.body).pos.y
end

local function draw()
    hud.text("hi", 10, 10)
    state.draw_spawn = tostring(select(2, pcall(world.spawn, "cube")))
    state.draw_random = tostring(select(2, pcall(random.float)))
end

return { init = init, tick = tick, draw = draw }
"##;

#[test]
fn the_api_spawns_queries_and_moves() {
    let dir = folder("api");
    std::fs::write(dir.join("main.luau"), API_GAME).unwrap();
    std::fs::write(dir.join("game.toml"), "title = \"API\"\nseed = 11\ntick_rate = 50\n").unwrap();
    let mut g = game(&dir);
    ticks(&mut g, 60, Controls::default());
    let s = state(&g);
    let st = &s["state"];
    assert_eq!(s["errors"], json!([]), "{s}");
    for k in ["hit_wall", "ray_skips_orb", "ray_all", "grounded"] { assert_eq!(st[k], true, "{k}: {s}"); }
    assert_eq!(st["near_orb"], 1);
    assert!((st["y"].as_f64().unwrap() - 0.9).abs() < 0.02, "{s}");
    assert_eq!(st["dt"].as_f64().unwrap() as f32, 1.0 / 50.0);
    assert!(st["typo"].as_str().unwrap().contains("unknown option \"colour\""), "{s}");
    assert!(st["bad_shape"].as_str().unwrap().contains("unknown shape"), "{s}");
    assert_eq!((s["sky"].clone(), s["cameras"][0]["fov"].clone(), s["title"].clone()), (json!("sunset:haze"), json!(70.0), json!("API")));
    // Seeded: a second load draws the same numbers.
    let again = state(&game(&dir));
    assert_eq!(again["state"]["r"], st["r"]);
    // Console lines see the live game and main.luau's state.
    assert_eq!(g.command_line("lua state.ticks").unwrap(), "60");
    assert_eq!(g.command_line("lua world.count()").unwrap(), "4");
    assert!(g.command_line("lua nope()").is_err());
    assert!(g.command_line("frobnicate").unwrap_err().contains("unknown command"));
}

#[test]
fn hot_reload_keeps_state_and_the_world() {
    let dir = folder("reload");
    let main = dir.join("main.luau");
    std::fs::write(&main, "state.loads = (state.loads or 0) + 1\nreturn { init = function() state.inits = (state.inits or 0) + 1; state.box = world.spawn('cube') end, tick = function() state.n = (state.n or 0) + 1 end }").unwrap();
    let mut g = game(&dir);
    ticks(&mut g, 10, Controls::default());
    assert_eq!(state(&g)["state"], json!({ "loads": 1, "inits": 1, "box": 1, "n": 10 }));

    // An edit: the module reloads, keeps `state` and the entity, runs reload() and not init().
    write(&main, "state.loads = (state.loads or 0) + 1\nreturn { init = function() state.inits = (state.inits or 0) + 1 end, reload = function() state.reloaded = true end, tick = function() state.n += 10 end }");
    let changed = g.command_line("reload").unwrap();
    assert!(changed.contains("main.luau: reloaded"), "{changed}");
    ticks(&mut g, 1, Controls::default());
    let s = state(&g);
    assert_eq!(s["state"], json!({ "loads": 2, "inits": 1, "box": 1, "n": 20, "reloaded": true }), "{s}");
    assert_eq!(s["entities"], 1);

    // A broken edit keeps the previous version running and reports the line.
    write(&main, "return { tick = function() state.n += 1000 end,, }");
    g.reload();
    ticks(&mut g, 1, Controls::default());
    let s = state(&g);
    assert_eq!(s["state"]["n"], 30, "the last good version still runs");
    assert!(s["errors"][0].as_str().unwrap().contains("main.luau:1"), "{s}");

    // A runtime error turns the hooks off until the file changes; ticks are polled for edits.
    write(&main, "return { tick = function() error('boom') end }");
    g.reload();
    ticks(&mut g, 2, Controls::default());
    let s = state(&g);
    assert!(s["errors"][0].as_str().unwrap().contains("hooks are off"), "{s}");
    assert!(g.logs().iter().any(|l| l.contains("boom")));
    write(&main, "return { tick = function() state.n += 1 end }");
    ticks(&mut g, 16, Controls::default());
    assert!(state(&g)["errors"] == json!([]) && state(&g)["state"]["n"].as_u64().unwrap() > 30, "{}", state(&g));

    // restart: a clean world and state, and init again.
    write(&main, "return { init = function() state.inits = (state.inits or 0) + 1; world.spawn('sphere') end }");
    g.reload();
    g.restart();
    let s = state(&g);
    assert_eq!((s["state"].clone(), s["entities"].clone(), s["tick"].clone()), (json!({ "inits": 1 }), json!(1), json!(0)), "{s}");
}

#[test]
fn sound_patches_reload_and_play() {
    let dir = folder("sounds");
    std::fs::create_dir_all(dir.join("sounds")).unwrap();
    std::fs::write(dir.join("sounds/beep.luau"), "length(0.1)\nreturn sine(param('freq', 440)) * decay(0.1, 2)").unwrap();
    std::fs::write(dir.join("main.luau"), "return { tick = function() if game.tick() == 2 then state.h = sound.play('beep', { freq = 880, at = vector.create(1, 0, 0) }); state.bad = tostring(select(2, pcall(sound.play, 'beep', { frq = 1 }))) end end }").unwrap();
    let (tx, mut mix) = warp::sounds::offline();
    let mut g = LuaGame::load(&dir, &Overrides::default(), Some(tx)).unwrap();
    g.echo = false;
    ticks(&mut g, 4, Controls::default());
    let s = state(&g);
    assert_eq!((s["state"]["h"].clone(), s["sounds"]["played"].clone()), (json!(1), json!(1)), "{s}");
    assert!(s["state"]["bad"].as_str().unwrap().contains("no parameter \"frq\""), "{s}");
    let mut out = vec![0.0f32; 4800 * 2];
    audio::Source::render(&mut mix, &mut out, 2);
    assert!(out.iter().any(|x| x.abs() > 0.01), "the beep reached the mixer");
    // A broken patch keeps the last good one; a fixed one reloads.
    write(&dir.join("sounds/beep.luau"), "return sine(");
    g.reload();
    assert!(state(&g)["errors"][0].as_str().unwrap().contains("sounds/beep.luau"));
    assert_eq!(state(&g)["sounds"]["loaded"], json!(["beep"]));
    write(&dir.join("sounds/beep.luau"), "length(0.2)\nreturn saw(param('freq', 220)) * decay(0.2, 2)");
    assert!(g.reload().iter().any(|l| l.contains("beep.luau: reloaded")));
    assert_eq!(state(&g)["errors"], json!([]));
}

#[test]
fn bots_play_split_screen_and_replay_exactly() {
    let run = || {
        let mut g = LuaGame::load(&repo().join("games/hello-warp"), &Overrides { players: Some(2), bots: Some(2), ..Default::default() }, None).unwrap();
        g.echo = false;
        assert_eq!(g.local_players(), 2, "two people, two views; bots need no controls");
        for _ in 0..900 { g.tick(&[Controls::default(), Controls::default()]); }
        state(&g)
    };
    let s = run();
    assert_eq!(s["errors"], json!([]), "{s}");
    let players = s["players"].as_array().unwrap();
    assert_eq!(players.iter().map(|p| (p["id"].as_u64().unwrap(), p["bot"].as_bool().unwrap())).collect::<Vec<_>>(), vec![(1, false), (2, false), (3, true), (4, true)]);
    assert_eq!(players.iter().map(|p| p["view"].clone()).collect::<Vec<_>>(), vec![json!(0), json!(1), Value::Null, Value::Null]);
    assert_eq!(s["cameras"].as_array().unwrap().len(), 2);
    let runners = s["state"]["runners"].as_array().unwrap();
    assert_eq!(runners.len(), 4);
    assert!(runners[2..].iter().any(|r| r["score"].as_u64().unwrap() > 0), "bots collect orbs: {runners:?}");
    assert_eq!(run()["state"], s["state"], "the same seed replays exactly, bots included");
}

#[test]
fn min_players_fills_with_bots() {
    let dir = folder("min");
    std::fs::write(dir.join("game.toml"), "min_players = 3\nid = \"duel\"").unwrap();
    std::fs::write(dir.join("main.luau"), "return { init = function() state.n = players.count(); state.names = {}; for _, p in players.list() do table.insert(state.names, p.name) end; state.bad = tostring(select(2, pcall(camera.set, 9, {}))) end }").unwrap();
    let g = game(&dir);
    let s = state(&g);
    assert_eq!(s["state"]["names"], json!(["Player 1", "Bot 1", "Bot 2"]), "{s}");
    assert!(s["state"]["bad"].as_str().unwrap().contains("player 9: no such player"), "{s}");
    assert_eq!(g.game_id(), "duel");
}

#[test]
fn the_start_menu_picks_how_many_computer_players() {
    let dir = folder("menu-bots");
    std::fs::write(dir.join("game.toml"), "min_players = 2").unwrap();
    std::fs::write(dir.join("main.luau"), "return { init = function() state.bots = 0; for _, p in players.list() do if p.bot then state.bots += 1 end end end }").unwrap();
    let mut g = game(&dir);
    assert_eq!(state(&g)["state"]["bots"], json!(1), "alone, one opponent");
    assert_eq!(g.command_line("menu").unwrap(), "menu open");
    assert_eq!(state(&g)["menu"]["items"], json!(["Resume", "New round", "Computer players: 1", "Quit"]));
    // Left on the item: none, a new round with only the person.
    let pad = |b: u32| Controls { pressed: Buttons(b), ..Default::default() };
    g.tick(&[pad(Buttons::DOWN)]);
    g.tick(&[pad(Buttons::DOWN)]);
    g.tick(&[pad(Buttons::LEFT)]);
    let s = state(&g);
    assert_eq!((s["state"]["bots"].clone(), s["menu"]["items"][2].clone(), s["menu"]["selected"].clone()), (json!(0), json!("Computer players: 0"), json!(2)), "{s}");
    assert_eq!(s["players"].as_array().unwrap().len(), 1, "{s}");
    // A cycles up; the console sets a number; the choice outlasts New round.
    g.tick(&[pad(Buttons::SOUTH)]);
    assert_eq!(state(&g)["state"]["bots"], json!(1));
    assert_eq!(g.command_line("menu computer players 3").unwrap(), "Computer players: 3");
    assert_eq!(g.command_line("menu new round").unwrap(), "New round");
    assert_eq!(state(&g)["state"]["bots"], json!(3));
    // A game without bots offers none.
    let plain = game(&repo().join("games/hello-warp"));
    assert!(!plain.menu_items().contains(&warp::game::MenuItem::Bots));
}

#[test]
fn a_game_lists_its_own_options_in_the_start_menu() {
    let dir = folder("menu-options");
    std::fs::write(dir.join("main.luau"), r#"
        local function read() state.speed = game.option("speed") or "unset"; state.laps = game.option("laps") or "unset" end
        return {
            init = read, tick = read,
            options = {
                { id = "speed", label = "Speed", values = { "slow", "fast", "silly" }, default = "fast" },
                { id = "laps", label = "Laps", values = { 1, 3, 5 } },
                { id = "broken", label = "One value is no choice", values = { "only" } },
            },
        }"#).unwrap();
    let mut g = game(&dir);
    assert_eq!(g.command_line("menu").unwrap(), "menu open");
    assert_eq!(state(&g)["menu"]["items"], json!(["Resume", "New round", "Speed: fast", "Laps: 1", "Quit"]));
    // Right steps on, left wraps back, A steps on too. Nothing restarts.
    let pad = |b: u32| Controls { pressed: Buttons(b), ..Default::default() };
    g.tick(&[pad(Buttons::DOWN)]);
    g.tick(&[pad(Buttons::DOWN)]);
    g.tick(&[pad(Buttons::RIGHT)]);
    assert_eq!(state(&g)["menu"]["items"][2], json!("Speed: silly"));
    g.tick(&[pad(Buttons::RIGHT)]);
    assert_eq!(state(&g)["menu"]["items"][2], json!("Speed: slow"));
    g.tick(&[pad(Buttons::LEFT)]);
    g.tick(&[pad(Buttons::SOUTH)]);
    assert_eq!(state(&g)["menu"]["items"][2], json!("Speed: slow"));
    assert_eq!(state(&g)["menu"]["selected"], json!(2), "the menu stays open on the option");
    // The console sets one by id; a value that is not offered is refused.
    assert_eq!(g.command_line("menu laps 5").unwrap(), "Laps: 5");
    assert!(g.command_line("menu laps 4").unwrap_err().contains("one of 1, 3, 5"));
    // The game reads the choices, and they outlast New round.
    assert_eq!(g.command_line("menu new round").unwrap(), "New round");
    ticks(&mut g, 2, Controls::default());
    let s = state(&g);
    assert_eq!((s["state"]["speed"].clone(), s["state"]["laps"].clone()), (json!("slow"), json!("5")), "{s}");
}

#[test]
fn downhill_rush_builds_its_mountain_and_races() {
    let mut g = game(&repo().join("games/downhill-rush"));
    ticks(&mut g, 420, Controls::default());
    let s = state(&g);
    assert_eq!(s["errors"], json!([]), "{s}");
    assert_eq!((s["state"]["phase"].clone(), s["state"]["riders"].clone(), s["state"]["round"].clone()), (json!("race"), json!(4), json!(1)), "{s}");
    assert!(s["state"]["lead"].as_f64().unwrap() > 60.0, "the bots are riding: {s}");
    // The start menu offers the game's own choices.
    assert_eq!(g.command_line("menu landscape snow").unwrap(), "Landscape: snow");
    assert_eq!(g.command_line("menu new round").unwrap(), "New round");
    ticks(&mut g, 300, Controls::default());
    let s = state(&g);
    assert_eq!(s["errors"], json!([]), "{s}");
    assert!(["Frosty", "Glacier", "Polar", "Icicle", "Blizzard", "Yeti", "Avalanche", "Powder"].iter().any(|n| s["state"]["mountain"].as_str().unwrap().starts_with(n)), "a snow mountain: {s}");
}

#[test]
fn the_start_menu_freezes_the_game_and_starts_a_new_round() {
    let mut g = game(&repo().join("games/hello-warp"));
    ticks(&mut g, 10, Controls::default());
    let start = Controls { pressed: Buttons(Buttons::START), held: Buttons(Buttons::START), ..Default::default() };
    g.tick(&[start]);
    let s = state(&g);
    assert_eq!(s["menu"], json!({ "items": ["Resume", "New round", "Quit"], "selected": 0 }), "{s}");
    ticks(&mut g, 30, Controls::default());
    assert_eq!(state(&g)["tick"], json!(10), "the game is frozen while the menu is open");
    // Down to New round, then confirm: the game starts over.
    g.tick(&[Controls { pressed: Buttons(Buttons::DOWN), ..Default::default() }]);
    assert_eq!(state(&g)["menu"]["selected"], json!(1));
    g.tick(&[Controls { pressed: Buttons(Buttons::SOUTH), ..Default::default() }]);
    let s = state(&g);
    assert_eq!((s["menu"].clone(), s["tick"].clone()), (Value::Null, json!(0)), "{s}");
    // Scripts and agents use the console.
    assert_eq!(g.command_line("menu").unwrap(), "menu open");
    assert_eq!(g.command_line("menu resume").unwrap(), "Resume");
    assert!(!g.menu_open());
}

/// A fake party host on loopback: one couch seat and one AI seat; the game
/// starts over with them, reports ready, runs on `start`, follows the
/// seat's controller, renames live, takes a new seat mid-game and reports
/// the room log and the end of the match.
#[test]
fn a_party_host_seats_the_players() {
    use std::net::TcpListener;
    use tungstenite::Message;
    let dir = folder("party");
    std::fs::write(dir.join("main.luau"), r#"
local function init()
    state.runs = (state.runs or 0) + 1
    state.ticks = 0
    state.names = {}
    state.joined = {}
    state.face = players.face_png(1)
    for _, p in players.list() do table.insert(state.names, p.name) end
end
local function tick(dt, input)
    state.ticks += 1
    state.forward = input[1].move_y
    if state.ticks == 5 then game.log("hello room"); game.finish() end
end
local function players_changed()
    state.names = {}
    state.face = players.face_png(1)
    for _, p in players.list() do table.insert(state.names, p.name) end
end
local function player_joined(p) table.insert(state.joined, p.name) end
return { init = init, tick = tick, players_changed = players_changed, player_joined = player_joined }
"#).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (tx, got) = std::sync::mpsc::channel::<String>();
    let (go, step) = std::sync::mpsc::channel::<&str>();
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(std::time::Duration::from_millis(20))).unwrap();
        let mut ws = tungstenite::accept(stream).unwrap();
        let send = |ws: &mut tungstenite::WebSocket<std::net::TcpStream>, v: Value| ws.send(Message::Text(v.to_string().into())).unwrap();
        let seats = json!([{"index":0,"controller":"pad-a","occupant":{"kind":"local","player_id":"p1"}},{"index":1,"occupant":{"kind":"ai"}}]);
        let mut sent_welcome = false;
        loop {
            match ws.read() {
                Ok(Message::Text(t)) => {
                    let v: Value = serde_json::from_str(t.as_str()).unwrap();
                    let kind = v["type"].as_str().unwrap_or_default().to_string();
                    if kind == "hello" && !sent_welcome {
                        sent_welcome = true;
                        send(&mut ws, json!({"type":"welcome","protocol_version":1,"godot_sdk":6,"party":{}}));
                        send(&mut ws, json!({"type":"prepare","game":v["game"],"session":"s1","seats":seats,"players":[{"id":"p1","name":"Joep","color":"#ff0000","couch":0}]}));
                    }
                    if kind == "room_log" { tx.send(format!("room_log {}", v["text"].as_str().unwrap())).unwrap(); } else { tx.send(kind).unwrap(); }
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(_) => return,
            }
            match step.try_recv() {
                Ok("start") => send(&mut ws, json!({"type":"start","session":"s1"})),
                Ok("pause") => send(&mut ws, json!({"type":"pause","session":"s1"})),
                Ok("resume") => send(&mut ws, json!({"type":"resume","session":"s1"})),
                Ok("tap") => send(&mut ws, json!({"type":"controller_frame","controllers":[{"controller":"pad-a","buttons":128,"axes":[0,0,0,0,0,0]}]})),
                Ok("release") => send(&mut ws, json!({"type":"controller_frame","controllers":[{"controller":"pad-a","buttons":0,"axes":[0,0,0,0,0,0]}]})),
                Ok("drive") => send(&mut ws, json!({"type":"controller_frame","controllers":[{"controller":"pad-a","buttons":0,"axes":[0,-32767,0,0,0,0]}]})),
                Ok("rename") => send(&mut ws, json!({"type":"players_updated","session":"s1","players":[{"id":"p1","name":"Joep B","color":"#ff0000","couch":0}]})),
                Ok("recolour") => send(&mut ws, json!({"type":"players_updated","session":"s1","players":[{"id":"p1","name":"Joep B","color":"#0088ff","couch":0}]})),
                Ok("portrait") => send(&mut ws, json!({"type":"players_updated","session":"s1","players":[{"id":"p1","name":"Joep B","color":"#0088ff","couch":0,"avatar":json!({"v":1,"w":1,"h":1,"px":["#990044"]}).to_string()}]})),
                Ok("join") => send(&mut ws, json!({"type":"party_updated","session":"s1",
                    "seats":[{"index":0,"controller":"pad-a","occupant":{"kind":"local","player_id":"p1"}},{"index":1,"occupant":{"kind":"ai"}},{"index":2,"controller":"pad-b","occupant":{"kind":"local","player_id":"p2"}}],
                    "players":[{"id":"p1","name":"Joep B","couch":0},{"id":"p2","name":"Polle","couch":1}]})),
                Ok(_) => return,
                Err(_) => {}
            }
        }
    });
    let mut g = game(&dir);
    let client = splitscreen_club::Client::connect(splitscreen_club::Config { url: format!("ws://{address}"), game_id: "party-test".into(), token: String::new(), launched_by_daemon: true }).unwrap();
    g.party = Some(warp::party::Party::new(client));
    let mut seen = Vec::new();
    let mut wait = |g: &mut LuaGame, what: &str, seen: &mut Vec<String>| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            g.tick(&[Controls::default()]);
            while let Ok(m) = got.try_recv() { seen.push(m); }
            if seen.iter().any(|m| m == what) { return; }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("no {what}: {seen:?}\n{}\n{:?}", state(g), g.logs());
    };
    wait(&mut g, "ready", &mut seen);
    let s = state(&g);
    assert_eq!((s["phase"].clone(), s["state"]["names"].clone(), s["state"]["ticks"].clone()), (json!("ready"), json!(["Joep", "Player 2"]), json!(0)), "the AI seat is a bot; nothing ticks before start: {s}");
    assert_eq!(s["players"][0]["color"], json!([1.0, 0.0, 0.0]));
    assert_eq!(g.screen(), app::Screen::Hidden);
    go.send("start").unwrap();
    wait(&mut g, "room_log hello room", &mut seen);
    wait(&mut g, "finished", &mut seen);
    assert_eq!(g.screen(), app::Screen::Fullscreen);
    // A Start tapped as the game starts does not open it on its menu.
    let tap = |g: &mut LuaGame, go: &std::sync::mpsc::Sender<&str>| for step in ["release", "tap", "release"] {
        go.send(step).unwrap();
        for _ in 0..8 { g.tick(&[Controls::default()]); std::thread::sleep(std::time::Duration::from_millis(8)); }
    };
    tap(&mut g, &go);
    assert_eq!(state(&g)["menu"], Value::Null, "Start in the first second of play: {:?}", g.logs());
    for _ in 0..70 { g.tick(&[Controls::default()]); }
    tap(&mut g, &go);
    assert_eq!(state(&g)["menu"]["selected"], json!(0), "Start once the game runs opens the menu");
    tap(&mut g, &go);
    assert_eq!(state(&g)["menu"], Value::Null);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while state(&g)["state"]["forward"].as_f64().unwrap_or(0.0) < 0.9 {
        go.send("drive").unwrap();
        g.tick(&[Controls::default()]);
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(std::time::Instant::now() < deadline, "the seat's controller drives player 1: {}", state(&g));
    }
    go.send("rename").unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while state(&g)["state"]["names"][0] != json!("Joep B") { g.tick(&[Controls::default()]); std::thread::sleep(std::time::Duration::from_millis(2)); assert!(std::time::Instant::now() < deadline); }
    // The game receives an updated portrait for a rim-only change, then
    // for an art-only change, with no rename or seat movement.
    for edit in ["recolour", "portrait"] {
        let previous = state(&g)["state"]["face"].clone();
        assert!(previous.as_str().unwrap().starts_with("data:image/png;base64,"));
        go.send(edit).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while state(&g)["state"]["face"] == previous {
            g.tick(&[Controls::default()]);
            std::thread::sleep(std::time::Duration::from_millis(2));
            assert!(std::time::Instant::now() < deadline, "no update after {edit}");
        }
    }
    go.send("join").unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while state(&g)["state"]["joined"] != json!(["Polle"]) { g.tick(&[Controls::default()]); std::thread::sleep(std::time::Duration::from_millis(2)); assert!(std::time::Instant::now() < deadline, "{}", state(&g)); }
    let s = state(&g);
    assert_eq!(s["state"]["runs"], json!(1), "a seat change never restarts the game");
    assert_eq!(s["players"].as_array().unwrap().iter().map(|p| (p["name"].as_str().unwrap().to_string(), p["view"].clone())).collect::<Vec<_>>(),
        vec![("Joep B".to_string(), json!(0)), ("Polle".to_string(), json!(1)), ("Player 2".to_string(), Value::Null)], "people first, each with a view");
    assert_eq!(g.local_players(), 2);
    // A host pause (Back, Alt+Tab) hands the screen to the lobby.
    for (step, screen) in [("pause", app::Screen::Hidden), ("resume", app::Screen::Fullscreen)] {
        go.send(step).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while g.screen() != screen { g.tick(&[Controls::default()]); std::thread::sleep(std::time::Duration::from_millis(2)); assert!(std::time::Instant::now() < deadline, "{step}: {:?}", g.screen()); }
    }
    go.send("stop").unwrap();
    host.join().unwrap();
}

/// Neon Trails, ported from the LÖVE party pack: four riders (one person,
/// three bots) on one shared view play rounds, and the same seed replays.
#[test]
fn neon_trails_plays_rounds_with_bots() {
    let run = || {
        let mut g = LuaGame::load(&repo().join("games/neon-trails"), &Overrides { bots: Some(3), ..Default::default() }, None).unwrap();
        g.echo = false;
        for _ in 0..3000 { g.tick(&[Controls::default()]); }
        state(&g)
    };
    let s = run();
    assert_eq!(s["errors"], json!([]), "{s}");
    assert_eq!(s["cameras"].as_array().unwrap().len(), 1, "one shared view");
    assert!(s["state"]["round"].as_u64().unwrap() >= 2, "rounds end and start again: {}", s["state"]);
    let points: u64 = s["state"]["scores"].as_object().unwrap().values().map(|v| v.as_u64().unwrap()).sum();
    assert!(points > 0 && points <= s["state"]["round"].as_u64().unwrap(), "at most one point per round: {}", s["state"]["scores"]);
    assert_eq!(run()["state"], s["state"]);
}

/// The two LÖVE ports play on their own with four bots: no errors, the match
/// moves, and the same seed replays.
#[test]
fn ported_party_games_play_with_bots_and_replay() {
    for (game, progress) in [("volley-trouble", "/state/g/round"), ("bubble-buddies", "/state/g/popped")] {
        let run = || {
            let mut g = LuaGame::load(&repo().join("games").join(game), &Overrides { bots: Some(3), ..Default::default() }, None).unwrap();
            g.echo = false;
            for _ in 0..1800 { g.tick(&[Controls::default()]); }
            state(&g)
        };
        let s = run();
        assert_eq!(s["errors"], json!([]), "{game}: {s}");
        assert!(s.pointer(progress).and_then(Value::as_u64).unwrap() > 1, "{game}: nothing happened: {s}");
        assert_eq!(s["state"], run()["state"], "{game}: the same seed must replay");
    }
}

/// Stack Together, ported from the LÖVE party pack: a person and a bot share
/// one well (six columns each), the bot builds its own half, Y passes a
/// piece through the shared slot, and the same seed replays.
#[test]
fn stack_together_shares_a_well_with_a_bot() {
    let run = || {
        let mut g = LuaGame::load(&repo().join("games/stack-together"), &Overrides::default(), None).unwrap();
        g.echo = false;
        g.tick(&[Controls::default()]);
        let hold = Controls { held: Buttons(Buttons::NORTH), pressed: Buttons(Buttons::NORTH), ..Default::default() };
        g.tick(&[hold]);
        let s = state(&g);
        assert_eq!(s["state"]["hold_by"], s["state"]["players"][0]["id"], "Y puts the person's piece in the shared slot: {}", s["state"]);
        assert_eq!(s["state"]["players"][0]["held"], json!(true));
        for _ in 0..1500 { g.tick(&[Controls::default()]); }
        state(&g)
    };
    let s = run();
    assert_eq!(s["errors"], json!([]), "{s}");
    assert_eq!(s["cameras"].as_array().unwrap().len(), 1, "one shared view");
    let lanes: Vec<u64> = s["state"]["players"].as_array().unwrap().iter().map(|p| p["lane"].as_u64().unwrap()).collect();
    assert_eq!(lanes, vec![1, 7], "two halves of six columns");
    let board = s["state"]["board"].as_array().unwrap();
    assert_eq!(board.len(), 12 * 18);
    let right = board.iter().enumerate().filter(|(i, k)| i % 12 >= 6 && k.as_u64().unwrap() != 0).count();
    assert!(right >= 8, "the bot stacks pieces in its own half: {right} cells");
    assert_eq!(run()["state"], s["state"]);
}

/// A fake party host that seats Joep (couch 0) and Polle (couch 1) on
/// pads a and b, starts, and on "swap" moves them on the couch (the lobby's
/// `players_updated`).
fn couch_host(listener: std::net::TcpListener, step: std::sync::mpsc::Receiver<&'static str>, couches: [i64; 2]) {
    use tungstenite::Message;
    let (stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(std::time::Duration::from_millis(20))).unwrap();
    let mut ws = tungstenite::accept(stream).unwrap();
    let send = |ws: &mut tungstenite::WebSocket<std::net::TcpStream>, v: Value| ws.send(Message::Text(v.to_string().into())).unwrap();
    let seats = json!([{"index":0,"controller":"pad-a","occupant":{"kind":"local","player_id":"p1"}},{"index":1,"controller":"pad-b","occupant":{"kind":"local","player_id":"p2"}}]);
    let players = |a: i64, b: i64| json!([{"id":"p1","name":"Joep","color":"#ff0000","couch":a},{"id":"p2","name":"Polle","color":"#0000ff","couch":b}]);
    loop {
        match ws.read() {
            Ok(Message::Text(t)) => {
                let v: Value = serde_json::from_str(t.as_str()).unwrap();
                if v["type"] == "hello" {
                    send(&mut ws, json!({"type":"welcome","protocol_version":1,"godot_sdk":6,"party":{}}));
                    send(&mut ws, json!({"type":"prepare","game":v["game"],"session":"s1","seats":seats,"players":players(couches[0], couches[1])}));
                }
                if v["type"] == "ready" { send(&mut ws, json!({"type":"start","session":"s1"})); }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => return,
        }
        match step.try_recv() {
            Ok("swap") => send(&mut ws, json!({"type":"players_updated","session":"s1","players":players(couches[1], couches[0])})),
            Ok(_) => return,
            Err(_) => {}
        }
    }
}

/// Run `dir` under [`couch_host`] until `until(state)` holds.
fn tick_until(g: &mut LuaGame, what: &str, until: impl Fn(&Value) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !until(&state(g)) {
        g.tick(&[Controls::default(), Controls::default()]);
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(std::time::Instant::now() < deadline, "{what}: {}\n{:?}", state(g), g.logs());
    }
}

/// Moving on the couch in the lobby mid-game reaches every Luau game: the
/// split-screen views follow the couch by themselves, `players.by_couch()`
/// is left to right, and `couch_changed(order)` runs once per move with
/// the new order. The game never restarts.
#[test]
fn a_move_on_the_couch_reaches_the_game() {
    let dir = folder("couch");
    std::fs::write(dir.join("game.toml"), "title = \"Couch\"\nsplit = true\nplayers = 2\n").unwrap();
    std::fs::write(dir.join("main.luau"), r#"
local function names(list) local out = {} for _, p in list do table.insert(out, p.name) end return out end
local function init()
    state.runs = (state.runs or 0) + 1
    state.start = names(players.by_couch())
    state.moves = {}
end
local function couch_changed(order) table.insert(state.moves, names(order)) end
return { init = init, couch_changed = couch_changed }
"#).unwrap();
    // Polle sits left, Joep right, although Joep has seat 0.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (go, step) = std::sync::mpsc::channel::<&'static str>();
    let host = std::thread::spawn(move || couch_host(listener, step, [1, 0]));
    let mut g = game(&dir);
    let client = splitscreen_club::Client::connect(splitscreen_club::Config { url: format!("ws://{address}"), game_id: "couch-test".into(), token: String::new(), launched_by_daemon: true }).unwrap();
    g.party = Some(warp::party::Party::new(client));
    tick_until(&mut g, "seated", |s| s["phase"] == "running");
    let views = |s: &Value| s["players"].as_array().unwrap().iter().map(|p| (p["name"].as_str().unwrap().to_string(), p["view"].as_u64().unwrap())).collect::<Vec<_>>();
    let s = state(&g);
    assert_eq!(s["state"]["start"], json!(["Polle", "Joep"]), "by_couch is left to right from the start");
    let mut v = views(&s);
    v.sort();
    assert_eq!(v, vec![("Joep".into(), 1), ("Polle".into(), 0)], "who sits left looks through the left view");
    go.send("swap").unwrap();
    tick_until(&mut g, "moved", |s| s["state"]["moves"].as_array().is_some_and(|m| !m.is_empty()));
    for _ in 0..20 { g.tick(&[Controls::default(), Controls::default()]); }
    let s = state(&g);
    assert_eq!(s["state"]["moves"], json!([["Joep", "Polle"]]), "couch_changed once, with the new order");
    let mut v = views(&s);
    v.sort();
    assert_eq!(v, vec![("Joep".into(), 0), ("Polle".into(), 1)], "the views swap with the couch");
    assert_eq!(s["state"]["runs"], json!(1), "a move never restarts the game");
    go.send("stop").unwrap();
    host.join().unwrap();
}

/// Stack Together under a party: who sits left plays the left half of the
/// well, and after a move on the couch the two swap halves mid-round while
/// the stacks stay.
#[test]
fn stack_together_follows_the_couch() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (go, step) = std::sync::mpsc::channel::<&'static str>();
    let host = std::thread::spawn(move || couch_host(listener, step, [0, 1]));
    let mut g = LuaGame::load(&repo().join("games/stack-together"), &Overrides::default(), None).unwrap();
    g.echo = false;
    let client = splitscreen_club::Client::connect(splitscreen_club::Config { url: format!("ws://{address}"), game_id: "stack-together".into(), token: String::new(), launched_by_daemon: true }).unwrap();
    g.party = Some(warp::party::Party::new(client));
    tick_until(&mut g, "seated", |s| s["phase"] == "running");
    let lane_of = |s: &Value, name: &str| {
        let id = s["players"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap()["id"].clone();
        s["state"]["players"].as_array().unwrap().iter().find(|p| p["id"] == id).map(|p| p["lane"].as_u64().unwrap())
    };
    let s = state(&g);
    assert_eq!((lane_of(&s, "Joep"), lane_of(&s, "Polle")), (Some(1), Some(7)), "Joep sits left: {}", s["state"]["players"]);
    for _ in 0..120 { g.tick(&[Controls::default(), Controls::default()]); }
    let s = state(&g);
    let (time, kinds) = (s["state"]["time"].as_f64().unwrap(), s["state"]["players"].as_array().unwrap().iter().map(|p| p["kind"].clone()).collect::<Vec<_>>());
    go.send("swap").unwrap();
    tick_until(&mut g, "swapped", |s| lane_of(s, "Joep") == Some(7));
    let s = state(&g);
    assert_eq!(lane_of(&s, "Polle"), Some(1), "Polle now plays the left half");
    assert_eq!(s["errors"], json!([]), "{s}");
    assert!(s["state"]["time"].as_f64().unwrap() > time, "the round goes on");
    assert_eq!(s["state"]["players"].as_array().unwrap().iter().map(|p| p["kind"].clone()).collect::<Vec<_>>(), kinds, "each half keeps its falling piece");
    go.send("stop").unwrap();
    host.join().unwrap();
}

#[test]
fn dead_miles_bot_searches_and_fights() {
    let run = || {
        let mut g = LuaGame::load(&repo().join("games/dead-miles"), &Overrides { bots: Some(3), ..Default::default() }, None).unwrap();
        g.echo = false;
        // The person walks east for twenty seconds, then waits for the bots.
        for t in 0..3600 {
            let c = Controls { mv: if t < 1200 { [0.6, 0.0] } else { [0.0, 0.0] }, ..Default::default() };
            g.tick(&[c]);
        }
        state(&g)
    };
    let s = run();
    assert_eq!(s["errors"], json!([]), "{s}");
    assert_eq!(s["cameras"].as_array().unwrap().len(), 1, "one shared view");
    let counts = &s["state"]["s"]["counts"];
    assert!(counts["searches"].as_u64().unwrap_or(0) >= 1, "the bots search buildings: {counts}");
    assert!(counts["swings"].as_u64().unwrap_or(0) >= 1, "someone swings a weapon: {counts}");
    assert_eq!(run()["state"], s["state"], "the same seed plays out the same way");
}

const FX_GAME: &str = r##"
local function init()
    world.warm("cube", { color = "#ff00ff", emissive = 0.06 })
    state.box = world.spawn("cube", { solid = false })
    fx.burst(vector.create(0, 1, 0), { color = "#ff00ff", count = 20, speed = 5, life = 0.5, stretch = 0.02, flat = true })
    fx.ring(vector.create(0, 0.1, 0), { color = "#ff00ff", radius = 3, segments = 12 })
    local parts, rings = fx.count()
    state.parts, state.rings, state.fx = parts, rings, #world.find("fx")
    state.typo = tostring(select(2, pcall(fx.burst, vector.create(0, 0, 0), { colour = "red" })))
    post.set({ bloom = 0.5, bloom_radius = 3, bloom_wide = false, vignette = 0.5, grain = 0.2, aberration = 1 })
    state.ring = world.get(world.spawn("outline6:0.05", { solid = false })).shape
    state.bad_ring = tostring(select(2, pcall(world.spawn, "outline2")))
    local many = {}
    for i = 1, 33 do many[i] = { pos = vector.create(i, 1, 0), color = "#ff8000", intensity = 100 } end
    state.too_many = tostring(select(2, pcall(lights.set, many)))
    table.remove(many)
    lights.set(many)
    local spots = {}
    for i = 1, 9 do spots[i] = { pos = vector.create(i, 3, 0), dir = vector.create(0, -1, 0), angle = 40 } end
    state.too_many_spots = tostring(select(2, pcall(lights.spots, spots)))
    state.zero_dir = tostring(select(2, pcall(lights.spots, { { pos = vector.create(0, 1, 0), dir = vector.create(0, 0, 0) } })))
    table.remove(spots)
    lights.spots(spots)
end
local function tick(dt, input)
    world.place(state.box, vector.create(2, 0, 3), 1.5)
    state.aim = input[1].aim_x
    local parts, rings = fx.count()
    state.left = parts + rings
end
return { init = init, tick = tick }
"##;

#[test]
fn mounted_spots_follow_rendered_parents_and_release_removed_owners() {
    use glam::{Quat, Vec3};

    let dir = folder("mounted-spots");
    write(&dir.join("main.luau"), r#"
        local v = vector.create
        local function init()
            assert(lights.supports_parent)
            state.root = world.spawn("cube", {visible=false})
            state.body = world.spawn("cube", {pos=v(0,0,-.5), size=v(3,2,4)}, state.root)
            local spots = {
                {parent=state.body, pos=v(0,.3,-2), dir=v(0,0,-1)},
                {parent=state.root, pos=v(0,.3,-2), dir=v(0,0,-1)},
                {pos=v(3,2,1), dir=v(0,-1,0)},
            }
            lights.spots(spots)
            assert(not pcall(lights.spots, {{parent=99999}}))
            state.x = 2
        end
        local function tick()
            world.place(state.root, v(state.x,0,0), math.pi/2)
        end
        return {init=init, tick=tick}
    "#);
    let mut g = game(&dir);
    g.tick(&[Controls::default()]);
    assert!(g.errors().is_empty(), "{:?}", g.errors());
    for alpha in [0., 0.25, 0.5, 0.75, 1.] {
        let spots: Vec<_> = g.core().render_spots(alpha).collect();
        assert_eq!(spots.len(), 3);
        let turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 * alpha);
        let offset = turn * Vec3::new(0., 0.3, -2.);
        // The visible child mesh and the invisible pivot have different translation paths.
        let child = Vec3::new(0., 0., -0.5).lerp(Vec3::new(1.5, 0., 0.), alpha);
        let root = Vec3::X * (2. * alpha);
        assert!(spots[0].pos.abs_diff_eq(child + offset, 1e-5));
        assert!(spots[1].pos.abs_diff_eq(root + offset, 1e-5));
        assert!(spots[0].dir.abs_diff_eq(turn * Vec3::NEG_Z, 1e-5));
        assert!(spots[1].dir.abs_diff_eq(spots[0].dir, 1e-5));
        assert_eq!(spots[2].pos, Vec3::new(3., 2., 1.));
    }
    for size in ["0,2,4", "1e-35,3,1", "2,-1,4", "-1,-2,3", "3,2,4"] {
        g.luau(&format!("world.set(state.body, {{size=vector.create({size})}})")).unwrap();
        g.tick(&[Controls::default()]);
        for alpha in [0., 0.5, 1.] {
            let spots: Vec<_> = g.core().render_spots(alpha).collect();
            assert!(spots[0].pos.abs_diff_eq(Vec3::new(-0.5, 0.3, 0.), 1e-5), "{size} {alpha}");
            assert!(spots[0].dir.abs_diff_eq(Vec3::NEG_X, 1e-5), "{size} {alpha}");
        }
    }
    g.luau("state.x = 20").unwrap();
    g.tick(&[Controls::default()]);
    {
        let core = g.core();
        assert!(core.render_spots(0.).eq(core.render_spots(1.)));
    }
    g.luau("world.remove(state.root); world.spawn('cube')").unwrap();
    let remaining: Vec<_> = g.core().render_spots(0.5).collect();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].parent, None);
}

#[test]
fn effects_fly_out_and_are_gone_after_their_life() {
    let dir = folder("fx");
    std::fs::write(dir.join("main.luau"), FX_GAME).unwrap();
    let mut g = game(&dir);
    let s = state(&g);
    assert_eq!((s["state"]["parts"].clone(), s["state"]["rings"].clone(), s["state"]["fx"].clone()), (json!(20), json!(1), json!(32)), "{s}");
    assert!(s["state"]["typo"].as_str().unwrap().contains("unknown option \"colour\""), "{s}");
    assert!(s["state"]["too_many"].as_str().unwrap().contains("at most 32 lights"), "{s}");
    assert!(s["state"]["too_many_spots"].as_str().unwrap().contains("at most 8 spots"), "{s}");
    assert!(s["state"]["zero_dir"].as_str().unwrap().contains("dir must not be zero"), "{s}");
    assert_eq!(g.core().lamps.len(), 32);
    let post = g.core().post.clone();
    assert_eq!((post.bloom, post.vignette, post.bloom_wide), (Some(0.5), 0.5, false));
    assert_eq!(s["state"]["ring"], json!("outline6:0.05"));
    assert!(s["state"]["bad_ring"].as_str().unwrap().contains("3 to 64 sides"), "{s}");
    ticks(&mut g, 10, Controls { aim: [0.5, 0.0], ..Default::default() });
    assert_eq!(state(&g)["state"]["aim"], json!(0.5), "the right stick's position");
    ticks(&mut g, 50, Controls::default());
    let s = state(&g);
    assert_eq!(s["state"]["left"], json!(0), "spent after their life: {s}");
    assert_eq!(g.command_line("lua #world.find('fx')").unwrap(), "0");
    assert_eq!(g.command_line("lua world.get(state.box).pos.z").unwrap(), "3");
    assert_eq!(g.command_line("lua world.get(state.box).rot.y").unwrap(), "1.5");
}

#[test]
fn explosions_share_the_world_clock_and_leave_entity_slots_free() {
    let dir = folder("explosion");
    write(&dir.join("main.luau"), "return { init = function() fx.warm_explosions(); fx.warm_explosions() end }");
    let mut g = game(&dir);
    assert!(g.core().world.explosions.is_none());
    g.luau("fx.explosion(vector.create(3, 2, -5), 6)").unwrap();
    assert!(g.luau("fx.explosion(vector.create(0, 0, 0), -2)").is_err());
    for invalid in ["0", "-1", "0/0", "1/0", "501"] {
        assert!(g.luau(&format!("fx.explosion(vector.create(0, 0, 0), 5, {invalid})")).is_err());
    }
    assert!(g.luau("fx.explosion(vector.create(0/0, 1, 1), 6)").is_err());
    assert!(g.luau("fx.explosion(vector.create(1, 1, 1), 1/0)").is_err());
    ticks(&mut g, 1, Controls::default());
    {
        let c = g.core();
        let effects = c.world.explosions.as_ref().unwrap();
        assert_eq!(effects.explosion_stats().full, 1);
        assert!(effects.len() > 0 && effects.len() <= render::fx::ExplosionBudget::LOW.live_puffs);
        assert!(effects.lights(0.0).iter().any(|light| light.position == glam::Vec3::new(3., 2., -5.)));
        assert!(c.world.entities.is_empty());
    }
    ticks(&mut g, 600, Controls::default());
    assert!(g.core().world.explosions.as_ref().unwrap().is_empty());
    g.luau("fx.explosion(vector.create(3, 2, -5), 6, 12); fx.gib_mist(vector.create(3, 2, -5), 1)").unwrap();
    assert!(g.luau("fx.gib_mist(vector.create(0, 0, 0), 0/0)").is_err());
    ticks(&mut g, 1, Controls::default());
    {
        let c = g.core();
        let lights = c.world.explosions.as_ref().unwrap().lights(c.tick as f32 / c.tick_rate);
        assert!(lights.iter().any(|light| light.range_m == 12.0));
        assert!(c.world.entities.is_empty());
    }
    g.luau("fx.explosion(vector.create(3, 2, -5), 6); world.clear()").unwrap();
    assert!(g.core().world.explosions.as_ref().unwrap().is_empty());
}

#[test]
fn neon_siege_bots_clear_waves_and_replay_exactly() {
    let run = || {
        let mut g = LuaGame::load(&repo().join("games/neon-siege"), &Overrides { bots: Some(3), ..Default::default() }, None).unwrap();
        g.echo = false;
        for _ in 0..3000 { g.tick(&[Controls::default()]); }
        state(&g)
    };
    let s = run();
    assert_eq!(s["errors"], json!([]), "{s}");
    assert_eq!(s["cameras"].as_array().unwrap().len(), 1, "one shared view");
    let siege = &s["state"]["s"];
    assert!(siege["wave"].as_u64().unwrap() >= 3, "the bots clear waves: wave {}", siege["wave"]);
    assert!(siege["teamScore"].as_u64().unwrap() > 0 && siege["kills"].as_u64().unwrap() > 20, "{}", siege["kills"]);
    assert_eq!(siege["players"].as_array().unwrap().len(), 4);
    assert_eq!(run()["state"], s["state"], "the same seed plays the same siege");
}

const EXPOSURE_GAME: &str = r##"
local function init()
    light.set({ exposure = "auto", exposure_min = 4, exposure_max = 14, exposure_bias = 0.5, adapt_speed = 6 })
    state.bad = tostring(select(2, pcall(light.set, { exposure = "bright" })))
end
local function tick(dt, input)
    if game.tick() == 3 then light.set({ exposure = 11 }) end
end
return { init = init, tick = tick }
"##;

#[test]
fn exposure_can_be_automatic_and_tuned_or_fixed_again() {
    let dir = folder("exposure");
    std::fs::write(dir.join("main.luau"), EXPOSURE_GAME).unwrap();
    let mut g = game(&dir);
    let s = state(&g);
    assert!(s["state"]["bad"].as_str().unwrap().contains("\"auto\""), "{s}");
    let auto = g.core().light.auto.expect("exposure = \"auto\" turns it on");
    assert_eq!((auto.min_ev100, auto.max_ev100, auto.compensation, auto.speed_light, auto.speed_dark), (4.0, 14.0, 0.5, 6.0, 2.0));
    ticks(&mut g, 5, Controls::default());
    let light = g.core().light;
    assert_eq!((light.auto, light.ev100), (None, Some(11.0)), "a number fixes the exposure again");
}

#[test]
fn parented_entities_follow_rotate_collide_reparent_and_remove() {
    let dir = folder("parenting");
    std::fs::write(dir.join("main.luau"), r#"
local v = vector.create
local function near(a, b) assert(vector.magnitude(a - b) < 0.0001) end
local function init()
    local root = world.spawn("cube", {pos = v(9, 1, 5), size = 8, solid = false})
    local arm = world.spawn("cube", {pos = v(2, 0, 0), solid = false}, root)
    local tip = world.spawn("sphere", {pos = v(0, 0, 1), tag = "tip"}, arm)
    world.place(root, v(4, 2, 0), math.pi / 2)
    local at = v(5, 2, -2)
    near(world.get(tip).world_pos, at)
    assert(world.get(arm).parent == root)
    assert(world.overlap(at, 0.01, {tag = "tip"})[1] == tip)
    assert(world.raycast(at + v(0, 2, 0), v(0, -1, 0), 4).id == tip)
    assert(not pcall(world.set, root, {pos = v(999, 0, 0), shape = "missing.glb"}))
    near(world.get(root).pos, v(4, 2, 0))
    near(world.get(tip).world_pos, at)
    world.move(tip, v(1, 0, 0), 0.1)
    near(world.get(tip).world_pos, at + v(0.1, 0, 0))
    assert(not pcall(world.set_parent, root, tip))
    assert(not pcall(world.set_parent, tip, tip))
    assert(not pcall(world.set_parent, tip, 9999))
    assert(not pcall(world.spawn, "cube", {}, 9999))
    assert(world.get(tip).parent == arm and world.count() == 3)
    world.set_parent(arm, nil)
    near(world.get(arm).world_pos, v(2, 0, 0))
    world.remove(root)
    assert(world.exists(tip))
    world.remove(arm)
    assert(world.count() == 0)
    state.ok = true
end
return {init = init}
"#).unwrap();
    let g = game(&dir);
    assert_eq!(state(&g)["errors"], json!([]));
    assert_eq!(state(&g)["state"]["ok"], true);
}

#[test]
fn nested_local_libraries_reload_their_consumers_and_keep_the_last_good_version() {
    let dir = folder("local-libraries");
    std::fs::create_dir(dir.join("lib")).unwrap();
    let leaf = dir.join("lib/value.module.luau");
    write(&leaf, "return { n = 2 }");
    write(&dir.join("outer.module.luau"), r#"
        local value = require("lib/value")
        assert(value == require("lib/value"))
        return { read = function() return value.n end, tick = function() error("library ran as a hook") end }
    "#);
    write(&dir.join("main.luau"), r#"
        local outer = require("outer")
        return { tick = function() state.n = outer.read() end,
                 reload = function() state.reloads = (state.reloads or 0) + 1 end }
    "#);
    write(&dir.join("other.luau"), "return { reload = function() error('unrelated module reloaded') end }");
    let mut g = game(&dir);
    ticks(&mut g, 1, Controls::default());
    assert_eq!(state(&g)["state"]["n"], 2);
    write(&leaf, "return { n = 17 }");
    g.reload();
    ticks(&mut g, 1, Controls::default());
    assert_eq!(state(&g)["errors"], json!([]));
    assert_eq!(state(&g)["state"]["n"], 17);
    assert_eq!(state(&g)["state"]["reloads"], 1);
    write(&leaf, "return require('outer')");
    g.reload();
    assert!(state(&g)["errors"].to_string().contains("cyclic require"));
    std::fs::remove_file(&leaf).unwrap();
    g.reload();
    assert!(state(&g)["errors"].to_string().contains("unknown local library"));
    ticks(&mut g, 1, Controls::default());
    assert_eq!(state(&g)["state"]["n"], 17);
    write(&leaf, "return { n = 35 }");
    g.reload();
    ticks(&mut g, 1, Controls::default());
    assert_eq!(state(&g)["errors"], json!([]));
    assert_eq!(state(&g)["state"]["n"], 35);
    assert_eq!(state(&g)["state"]["reloads"], 2);
}

#[test]
fn libraries_lists_a_content_folder_in_order() {
    let dir = folder("content-libraries");
    std::fs::create_dir_all(dir.join("content/cards")).unwrap();
    write(&dir.join("content/cards/b.module.luau"), "return { name = 'bee' }");
    write(&dir.join("content/cards/a.module.luau"), "return { name = 'ant' }");
    write(&dir.join("content/other.module.luau"), "return { name = 'other' }");
    write(&dir.join("main.luau"), r#"
        local names = {}
        for _, lib in libraries("content/cards") do table.insert(names, require(lib).name) end
        return { init = function() state.names = names end }
    "#);
    let g = game(&dir);
    assert_eq!(state(&g)["errors"], json!([]));
    assert_eq!(state(&g)["state"]["names"], json!(["ant", "bee"]));
}

#[test]
fn a_game_grows_plants_by_name_and_reads_a_biomes_flora() {
    let dir = folder("grown-plants");
    write(&dir.join("main.luau"), "return {}");
    let mut g = game(&dir);
    g.luau(r##"
        assert(table.find(plants.kinds(), "palm"))
        assert(plants.defaults("palm").species.frond > 0 and plants.defaults().species.frond == 0)
        local jungle = plants.flora("jungle")
        for _, layer in {jungle.trees, jungle.shrubs} do
            local total = 0
            for _, p in layer do total += p.share; assert(table.find(plants.kinds(), p.kind)) end
            assert(math.abs(total - 1) < 1e-3)
        end
        assert(plants.flora("desert") == nil)
        assert(not pcall(plants.flora, "moon"))
        assert(not pcall(plants.grow, {kind = "plastic_palm", age = 3}))
        plants.grow {kind = "banana", age = 3}
        plants.grow {kind = "tree_fern", age = 5, pos = vector.create(4, 0, 0), look = {leaf = 0.4}}
    "##).unwrap();
    let started = std::time::Instant::now();
    loop {
        let mut core = g.core();
        core.plants.poll();
        assert!(core.plants.error().is_none(), "{:?}", core.plants.error());
        if core.plants.status() == (2, 2, 0, 0) { break; }
        assert!(started.elapsed().as_secs() < 60, "{:?}", core.plants.status());
        drop(core);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn save_slots_survive_restart_migration_conflicts_and_aborted_writes() {
    use warp::storage::Location;
    let dir = folder("storage-game");
    let user = folder("storage-user");
    let load = || LuaGame::load_with_storage(&dir, &Overrides::default(), None, Location::Directory(&user)).unwrap();
    write(&dir.join("main.luau"), "return {}");
    write(&dir.join("game.toml"), "storage=true\nid='storage-test'");
    let schema = dir.join("storage.json");
    write(&schema, r#"{"save":[{"type":"integer"}],"settings":[{"type":"object"}],"profile":[{"type":"object"}]}"#);
    let mut old = load();
    old.command_line("lua assert(storage.read('save','one') == nil); assert(storage.write('save','one',0,3) == 1)").unwrap();
    old.command_line("lua storage.write('settings','local',0,{xs=storage.array(),x=storage.null}); local d=storage.read('settings','local').data; assert(d.x==storage.null and #d.xs==0)").unwrap();
    old.command_line("lua assert(storage.write('profile','one',0,{name='Ana'})==1); assert(storage.read('profile','one').data.name=='Ana'); assert(storage.read('save','one').data==3)").unwrap();
    write(&schema, r#"{"save":[{"type":"integer"},{"type":"object","required":["points"],"properties":{"points":{"type":"integer","minimum":0}}}]}"#);
    let mut game = load();
    game.command_line("lua local d=storage.read('save','one'); assert(d.version==1 and d.data==3); assert(not pcall(storage.write,'save','one',d.revision,{points=-1})); assert(storage.write('save','one',d.revision,{points=d.data})==2)").unwrap();
    old.command_line("lua assert(not pcall(storage.write,'save','one',1,4)); assert(not pcall(storage.write,'save','one',2,4))").unwrap();
    let db = rusqlite::Connection::open(user.join("storage.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER fail_update AFTER UPDATE ON documents BEGIN SELECT RAISE(ABORT,'injected write failure'); END;").unwrap();
    game.command_line("lua assert(not pcall(storage.write,'save','one',2,{points=7}))").unwrap();
    drop(game);
    write(&dir.join("game.toml"), "storage=true\nid='other-game'");
    load().command_line("lua assert(storage.read('save','one')==nil)").unwrap();
    write(&dir.join("game.toml"), "storage=true\nid='storage-test'");
    load().command_line("lua local d=storage.read('save','one'); assert(d.version==2 and d.revision==2 and d.data.points==3)").unwrap();
    LuaGame::load(&dir, &Overrides::default(), None).unwrap()
        .command_line("lua assert(storage.read('save','one')==nil)").unwrap();
}

#[test]
fn splitscreen_club_schema_validates_the_local_save_and_preserves_old_versions() {
    use warp::storage::{Location, Storage};
    let dir = folder("splitscreen-club-schema");
    let user = folder("splitscreen-club-schema-user");
    let open = || Storage::open(&dir, "score", Location::Directory(&user)).unwrap();
    let current = dir.join("save-schema.json");
    let v1 = json!({"$schema":"https://json-schema.org/draft/2020-12/schema",
        "$defs":{"Progress":{"type":"object","properties":{"wins":{"type":"integer"}},"required":["wins"]}}});
    write(&current, &v1.to_string());
    let mut store = open();
    assert!(store.write("save","one",0,json!({"wins":"wrong type"})).is_err());
    assert_eq!(store.write("save","one",0,json!({"wins":2})).unwrap(),1);
    drop(store);
    let history = dir.join("schema-history/save");
    std::fs::create_dir_all(&history).unwrap();
    std::fs::rename(&current,history.join("1.json")).unwrap();
    let v2 = json!({"$defs":{"Progress":{"type":"object","properties":{"victories":{"type":"integer"}},"required":["victories"]}},
        "x-gamenight-lenses":[{"from":"wins","to":"victories","op":"rename"}]});
    write(&current,&v2.to_string());
    let mut store = open();
    let old = store.read("save","one").unwrap().unwrap();
    assert_eq!(old.version,1);
    assert!(store.write("save","one",old.revision,old.data.clone()).is_err());
    store.write("save","one",old.revision,json!({"victories":old.data["wins"]})).unwrap();
    assert_eq!(store.read("save","one").unwrap().unwrap().version,2);
}

#[test]
fn luau_game_registers_nested_editor_pages_and_reloads_its_action() {
    use render::debug_ui::DebugAction;
    let dir = folder("editor-pages");
    let path = dir.join("main.luau");
    let src = r#"return {
        editor_pages = {
            { id = 1000, label = "Character" },
            { id = 1001, parent = 1000, label = "Grip", buttons = {{ id = 1002, label = "Apply" }} }
        },
        editor_action = function(id) state.last = id end
    }"#;
    write(&path, src);
    let mut g = game(&dir);
    let (pages, buttons) = g.debug();
    assert_eq!(pages[1].parent, Some(1000));
    assert_eq!(buttons[0].menu, Some(1001));
    g.debug_action(DebugAction::Activate { id: 1002 });
    assert_eq!(state(&g)["state"]["last"], 1002);
    write(&path, &src.replace("1002", "1003"));
    g.reload();
    g.debug_action(DebugAction::Activate { id: 1002 });
    assert_eq!(state(&g)["state"]["last"], 1002);
    g.debug_action(DebugAction::Activate { id: 1003 });
    assert_eq!(state(&g)["state"]["last"], 1003);
}

#[test]
fn artist_files_validate_independently_at_game_load() {
    let dir = folder("artist-files");
    std::fs::write(dir.join("main.luau"), "return {}").unwrap();
    std::fs::write(dir.join("finish.wgsl"),
        "fn game_finish(p: vec2<i32>, s: FinishSample) -> vec3<f32> { return scene_sample(p).color; }").unwrap();
    assert!(LuaGame::load(&dir, &Overrides::default(), None).is_ok());
    std::fs::remove_file(dir.join("finish.wgsl")).unwrap();
    std::fs::write(dir.join("lighting.wgsl"),
        "fn game_lighting(s: LightingSample) -> StyledLight { return StyledLight(s.radiance, 1u); }").unwrap();
    assert!(LuaGame::load(&dir, &Overrides::default(), None).is_ok());
    std::fs::write(dir.join("lighting.wgsl"), "fn game_lighting() -> f32 { return 1.0; }").unwrap();
    let error = LuaGame::load(&dir, &Overrides::default(), None).err().expect("wrong hook signature");
    assert!(error.contains("lighting.wgsl"), "{error}");
}

/// The kit (engine/crates/warp/kit, engine/docs/kit.md): `require("kit/...")`
/// works in folder and one-file games, and a game's own copy wins.
#[test]
fn the_kit_loads_everywhere_and_a_local_copy_wins() {
    let dir = folder("kit");
    let one = dir.join("one.luau");
    std::fs::write(&one, r#"--! bots = 1
local names = {}
for _, n in libraries("kit") do table.insert(names, n) end
local round = require("kit/round")
local timer = require("kit/timer")
local function init()
    state.names = names
    state.round = round.new({ countdown = 0, win_score = 2 })
    state.t = timer.new()
    state.fired = 0
    state.t:every(0.5, function() state.fired += 1 end)
end
local function tick(dt)
    state.round:tick(dt)
    state.t:tick(dt)
    if game.tick() == 10 then state.round:add(2, 2) end
end
return { init = init, tick = tick }
"#).unwrap();
    let mut g = game(&one);
    ticks(&mut g, 60, Controls::default());
    let s = state(&g);
    assert_eq!(s["errors"], json!([]), "{s}");
    let names: Vec<&str> = warp::kit::FILES.iter().map(|(n, _)| *n).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(s["state"]["names"], json!(sorted), "libraries(\"kit\") lists the kit");
    assert_eq!(s["state"]["fired"], json!(2), "every 0.5 s over one second");
    assert_eq!((s["state"]["round"]["phase"].clone(), s["state"]["round"]["winners"].clone()), (json!("results"), json!([2])));

    let game_dir = dir.join("folder");
    std::fs::create_dir_all(game_dir.join("kit")).unwrap();
    std::fs::write(game_dir.join("kit/util.module.luau"), "return { mine = true }").unwrap();
    std::fs::write(game_dir.join("main.luau"), r#"local util = require("kit/util")
local ui = require("kit/ui")
local function init() state.mine = util.mine == true; state.ui = ui.scale ~= nil end
return { init = init }
"#).unwrap();
    let mut g = game(&game_dir);
    ticks(&mut g, 2, Controls::default());
    let s = state(&g);
    // kit/ui requires kit/util too, and gets the game's copy: ui still loads
    // because it only uses util at call time.
    assert_eq!((s["errors"].clone(), s["state"]["mine"].clone(), s["state"]["ui"].clone()), (json!([]), json!(true), json!(true)), "{s}");
}

/// The controllers move bodies the way their docs say.
#[test]
fn kit_controllers_run_jump_and_drive() {
    let dir = folder("kit-move");
    let file = dir.join("move.luau");
    std::fs::write(&file, r#"local controller = require("kit/controller")
local bot = require("kit/bot")
local v = vector.create
local function init()
    world.spawn("cube", { pos = v(0, -0.5, 0), size = v(400, 1, 400) })
    local a = world.spawn("capsule", { pos = v(0, 1, 0), size = v(0.6, 0.65, 0.6), solid = false })
    local b = world.spawn("capsule", { pos = v(10, 1, 0), size = v(0.8, 0.9, 0.8), solid = false })
    local c = world.spawn("cube", { pos = v(-10, 0.5, 0), size = v(1.2, 0.8, 2), solid = false })
    state.plat = controller.platformer(a)
    state.walk = controller.walker(b, { dash = 14 })
    state.kart = controller.kart(c)
    state.peak = 0
    state.ids = { a, b, c }
end
local function tick(dt)
    local t = game.tick()
    local i = bot.input()
    i.move_x = 1
    if t == 30 then bot.press(i, "jump") elseif t > 30 and t < 50 then i.held.jump = true end
    local ev = state.plat:update(i, dt)
    if ev.jumped then state.jumped = t end
    state.peak = math.max(state.peak, world.get(state.ids[1]).pos.y)
    local w = bot.walk_to(world.get(state.ids[2]).pos, v(10, 0, -50))
    if t == 40 then bot.press(w, "east") end
    local wev = state.walk:update(w, dt)
    if wev.dashed then state.dashed = t end
    local k = bot.input()
    k.move_y = 1
    state.kart:update(k, dt)
    state.plat_x = world.get(state.ids[1]).pos.x
    state.walk_z = world.get(state.ids[2]).pos.z
    state.kart_z = world.get(state.ids[3]).pos.z
end
return { init = init, tick = tick }
"#).unwrap();
    let mut g = game(&file);
    ticks(&mut g, 180, Controls::default());
    let s = state(&g)["state"].clone();
    let f = |k: &str| s[k].as_f64().unwrap_or_else(|| panic!("{k}: {s}"));
    assert_eq!(s["jumped"], json!(30), "{s}");
    // The platformer's default jump clears about 2.6 m (feet; 0.65 half height).
    assert!((2.3..3.0).contains(&(f("peak") - 0.65)), "peak {}", f("peak"));
    assert!(f("plat_x") > 15.0, "runs right at about 7 m/s: {}", f("plat_x"));
    assert_eq!(s["dashed"], json!(40));
    assert!(f("walk_z") < -15.0, "walks towards -Z: {}", f("walk_z"));
    assert!(f("kart_z") < -40.0, "drives forward (-Z at yaw 0): {}", f("kart_z"));
}

/// Every template loads, plays and its bots score; `warp new --template`
/// writes it with the kit guide.
#[test]
fn templates_play_with_bots() {
    for t in warp::starter::TEMPLATES {
        let dir = folder("template").join(t.name);
        let files = warp::starter::write_template(&dir, "Tried", t).unwrap();
        assert!(files.contains(&"KIT.md".to_string()) && files.contains(&"sounds/jump.luau".to_string()), "{files:?}");
        let mut g = LuaGame::load(&dir, &Overrides { players: Some(1), bots: Some(3), ..Default::default() }, None).unwrap();
        g.echo = false;
        assert_eq!(g.cfg.title, "Tried");
        ticks(&mut g, 60 * 60, Controls::default());
        let s = state(&g);
        assert_eq!(s["errors"], json!([]), "{}: {s}", t.name);
        let scores: f64 = s["state"]["round"]["scores"].as_object().unwrap().values().map(|v| v.as_f64().unwrap()).sum();
        assert!(scores >= 3.0, "{}: bots scored {scores} in a minute", t.name);
    }
}

#[test]
fn street_crowd_updates_two_couches_without_restarting_a_walk() {
    use std::sync::Arc;
    use warp::online::{apply, Baseline, CrowdUpdate, Frame};

    fn send(frame: &Frame, follower: &LuaGame) {
        let bytes = postcard::to_allocvec(frame).unwrap();
        let received = postcard::from_bytes(&bytes).unwrap();
        assert!(apply(&mut follower.core(), &received).is_empty());
    }
    fn x(game: &LuaGame, resident: usize) -> Option<f32> {
        game.core().humans.distant_pose("street", resident, 1.0).map(|(pos, _)| pos.x)
    }
    fn paths(frame: &Frame) -> &Arc<[warp::online::WResident]> {
        let CrowdUpdate::Paths { residents, .. } = &frame.crowds[0].1 else { panic!("expected paths") };
        residents
    }

    let dir = folder("online-street");
    write(&dir.join("game.toml"), "[humans.street]\ndistant = 2");
    write(&dir.join("main.luau"), "return {}");
    let (mut host, first, late) = (game(&dir), game(&dir), game(&dir));
    let (mut first_seen, mut late_seen) = (Baseline::default(), Baseline::default());
    host.luau(r#"
        humans.distant("street", {
            {pos=vector.create(0,0,0), nextPos=vector.create(8,0,0)},
            {pos=vector.create(2,0,0)}
        }, {}, 1)
    "#).unwrap();
    let initial = first_seen.diff(&host.core(), 0);
    send(&initial, &first);
    for game in [&host, &first] {
        for _ in 0..3 { game.core().humans.tick(0.25); }
    }
    let joined = late_seen.diff(&host.core(), 1);
    assert!(Arc::ptr_eq(paths(&initial), paths(&joined)));
    send(&joined, &late);
    assert_eq!((x(&host, 1), x(&first, 1), x(&late, 1)), (Some(4.), Some(4.), Some(4.)));
    assert!(first_seen.diff(&host.core(), 1).crowds.is_empty());

    host.luau("assert(humans.hide_distant('street', 2))").unwrap();
    let first_update = first_seen.diff(&host.core(), 2);
    let late_update = late_seen.diff(&host.core(), 2);
    let (CrowdUpdate::Visibility(a), CrowdUpdate::Visibility(b)) =
        (&first_update.crowds[0].1, &late_update.crowds[0].1) else { panic!("expected visibility") };
    assert!(Arc::ptr_eq(a, b));
    send(&first_update, &first);
    send(&late_update, &late);
    for game in [&first, &late] {
        assert_eq!(x(game, 1), Some(4.));
        assert_eq!(x(game, 2), None);
    }
    let rejoined = Baseline::default().diff(&host.core(), 2);
    send(&rejoined, &late);
    assert_eq!(x(&late, 2), None, "fresh snapshot includes the visibility change");
    host.luau("assert(humans.hide_distant('street', 2))").unwrap();
    assert!(first_seen.diff(&host.core(), 3).crowds.is_empty());
    let fitted = host.core().humans.spawn_with_look("street", glam::Vec3::ZERO, 0., None, Some(1))
        .unwrap().unwrap();
    for (seen, client) in [(&mut first_seen, &first), (&mut late_seen, &late)] {
        send(&seen.diff(&host.core(), 4), client);
        assert_eq!(x(client, 1), None);
    }
    assert!(host.core().humans.remove(fitted));
    for (seen, client) in [(&mut first_seen, &first), (&mut late_seen, &late)] {
        send(&seen.diff(&host.core(), 5), client);
        assert_eq!(x(client, 1), Some(4.));
    }
    host.core().humans.clear();
    for (seen, client) in [(&mut first_seen, &first), (&mut late_seen, &late)] {
        let cleared = seen.diff(&host.core(), 6);
        assert!(matches!(cleared.crowds[0].1, CrowdUpdate::Clear));
        send(&cleared, client);
        assert_eq!(x(client, 1), None);
        assert!(seen.diff(&host.core(), 7).crowds.is_empty());
    }
}

#[test]
fn pocket_aces_uses_the_lobby_profile_on_first_deal_and_phone_sync() {
    let art = json!({"v":1,"w":1,"h":1,"px":["#119922"]}).to_string();
    let color = [0.2, 0.6, 0.8];
    let seat = warp::party::SeatInfo {
        seat: 3, name: "Zoë".into(), color: Some(color), bot: false, couch: Some(0),
        skin: "#906341".into(), avatar: art.clone(), profile: "test-profile".into(),
    };
    let opts = Overrides { seats: Some(vec![seat]), seed: Some(5), ..Default::default() };
    let mut g = LuaGame::load(&repo().join("games/pocket-aces"), &opts, None).unwrap();
    g.tick(&[Controls::default()]);
    g.command_line("phone 1 on").unwrap();
    let s = state(&g);
    let phone = &s["phones"]["last"][0]["data"];
    assert_eq!(phone["you"]["name"], "Zoë");
    assert_eq!(phone["you"]["color"], "#3399cc");
    let id = s["state"]["actors"][0].as_u64().unwrap() as u32;
    assert_eq!(g.core().humans.people[&id].dye[0], Some(color));
    let expected = warp::face::compose(&art, "#906341", color);
    assert_eq!(g.core().roster[0].face.as_deref(), Some(&expected));
    let png = splitscreen_club::artwork::data_url(phone["faces"]["1"].as_str().unwrap()).unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    assert!(img.pixels().any(|p| p.0 == [17, 153, 34, 255]));
    assert!(phone["faces"]["2"].is_null(), "no human portrait for a bot");
    assert!(!phone.to_string().contains("test-profile"));
    g.command_line(r#"phone 1 {"action":"ready","ready":true}"#).unwrap();
    g.tick(&[Controls::default()]);
    assert!(state(&g)["phones"]["last"][0]["data"]["faces"].is_null());
    g.command_line(r#"phone 1 {"action":"sync"}"#).unwrap();
    let snapshot = state(&g);
    let sync = &snapshot["phones"]["last"][0]["data"];
    assert_eq!(sync["faces"], phone["faces"]);
    assert_eq!(sync["you"]["cards"].as_array().unwrap().len(), 2);
    assert!(sync["players"][1]["cards"].is_null());
    assert_eq!(snapshot["errors"], json!([]));
}

fn pocket_aces_heads_up() -> LuaGame {
    let dir = repo().join("games/pocket-aces");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(2), ..Default::default() }, None).unwrap();
    g.echo = false;
    let idle = [Controls::default(), Controls::default()];
    g.tick(&idle);
    for player in state(&g)["players"].as_array().unwrap() {
        let id = player["id"].as_u64().unwrap();
        g.command_line(&format!("phone {id} on")).unwrap();
        g.command_line(&format!(r#"phone {id} {{"action":"ready","ready":true}}"#)).unwrap();
    }
    for _ in 0..180 { g.tick(&idle); }
    g
}

#[test]
fn pocket_aces_reactions_are_public_and_yield_to_the_phone() {
    let mut game = pocket_aces_heads_up();
    let mut swapped = pocket_aces_heads_up();
    let idle = [Controls::default(), Controls::default()];
    swapped.command_line("lua local p=state.g.players p[1].cards,p[2].cards=p[2].cards,p[1].cards").unwrap();
    for _ in 0..180 {
        game.tick(&idle);
        swapped.tick(&idle);
    }
    let s = &state(&game)["state"];
    let other = &state(&swapped)["state"];
    assert_ne!(s["g"]["players"][0]["cards"], other["g"]["players"][0]["cards"]);
    assert_eq!(s["stage"], other["stage"]);
    assert_eq!(s["dir"]["kind"], "close");
    assert_eq!(s["dir"]["subject"], 1);
    assert!(s["stage"]["lookAt"].is_null());
    assert_eq!(s["stage"]["people"][0]["chin"], 0);
    // Bring a chin rub forward to exercise the interrupt independently of the clock.
    for g in [&mut game, &mut swapped] {
        g.command_line("lua state.stage.nextLook=0 state.stage.nextVariant=1").unwrap();
        for _ in 0..77 { g.tick(&idle); }
    }
    let s = &state(&game)["state"];
    assert_eq!(s["stage"], state(&swapped)["state"]["stage"]);
    assert_eq!(s["dir"]["kind"], "study");
    let wait = s["stage"]["nextLook"].as_f64().unwrap() - s["stage"]["lookAt"].as_f64().unwrap();
    assert!((26.0..=46.0).contains(&wait));
    assert_ne!(s["stage"]["nextVariant"], 1);
    let actor = &s["stage"]["people"][0];
    assert_eq!(actor["chin"], 1);
    assert!(actor["eye"].as_f64().unwrap() < actor["yaw"].as_f64().unwrap() - 0.1);
    game.command_line(r#"phone 1 {"action":"peek","hand":1,"open":true}"#).unwrap();
    for _ in 0..25 { game.tick(&idle); }
    let actor = &state(&game)["state"]["stage"]["people"][0];
    assert_eq!(actor["chin"], 0);
    assert_eq!(actor["lift"], 1);
    game.command_line(r#"phone 1 {"action":"peek","hand":1,"open":false}"#).unwrap();
    for _ in 0..22 { game.tick(&idle); }
    assert_eq!(state(&game)["state"]["stage"]["people"][0]["chin"], 0);
    game.command_line(r#"phone 1 {"action":"raise","amount":120,"revision":1}"#).unwrap();
    for _ in 0..52 { game.tick(&idle); }
    let s = &state(&game)["state"];
    assert_eq!(s["dir"]["subject"], 2);
    assert_eq!(s["dir"]["kind"], "close");
    assert!(s["stage"]["people"][1]["brow"].as_f64().unwrap().abs() < 0.2);
    for _ in 0..70 { game.tick(&idle); }
    assert!(state(&game)["state"]["stage"]["lookAt"].is_null());
    assert_eq!(state(&game)["state"]["stage"]["people"][1]["smirk"], 0);
    assert_eq!(state(&game)["errors"], json!([]));
}

#[test]
fn pocket_aces_spaces_reactions_across_turns_and_hands() {
    let mut game = pocket_aces_heads_up();
    let idle = [Controls::default(), Controls::default()];
    let initial = &state(&game)["state"]["stage"];
    let due = initial["nextLook"].as_f64().unwrap();
    assert!((14.0..=24.0).contains(&(due - initial["deal"].as_f64().unwrap())));
    for _ in 0..(24 * 60) { game.tick(&idle); }
    let first = &state(&game)["state"]["stage"];
    assert!((first["lookAt"].as_f64().unwrap() - due).abs() < 0.02);
    game.command_line(r#"phone 1 {"action":"fold","revision":1}"#).unwrap();
    for _ in 0..(11 * 60) { game.tick(&idle); }
    let s = &state(&game)["state"];
    assert_eq!(s["g"]["hand"], 2);
    assert_eq!(s["stage"]["nextLook"], first["nextLook"]);
    assert!(s["stage"]["lookAt"].is_null());
    for _ in 0..(34 * 60) { game.tick(&idle); }
    let next = &state(&game)["state"]["stage"];
    assert!(next["lookAt"].as_f64().unwrap() >= first["nextLook"].as_f64().unwrap());
    assert_eq!(next["variant"], first["nextVariant"]);
    assert_eq!(state(&game)["errors"], json!([]));
}

#[test]
fn pocket_aces_phone_peek_only_lifts_that_seats_card_backs() {
    let mut g = pocket_aces_heads_up();
    let idle = [Controls::default(), Controls::default()];
    let open = r#"phone 2 {"action":"peek","hand":1,"open":true}"#;
    let close = r#"phone 2 {"action":"peek","hand":1,"open":false}"#;
    let raised = "lua local n=0 for _,a in state.card_anim do if a.mask and a.pitch>0.8 then n+=1 end end return n";
    assert_eq!(state(&g)["state"]["g"]["turn"], json!(1));
    assert_eq!(g.command_line(raised).unwrap().trim(), "0");
    g.command_line(open).unwrap();
    for _ in 0..25 { g.tick(&idle); }
    let s = &state(&g)["state"];
    assert_eq!(s["stage"]["people"][0]["lift"], json!(0));
    assert_eq!(s["stage"]["people"][1]["lift"], json!(1));
    assert_eq!(s["g"]["revision"], json!(1));
    assert_eq!(g.command_line(raised).unwrap().trim(), "2");
    assert_eq!(g.command_line("lua return next(state.peek)==nil").unwrap().trim(), "true");
    g.command_line(close).unwrap();
    g.tick(&idle);
    g.command_line(r#"phone 2 {"action":"peek","hand":0,"open":true}"#).unwrap();
    for _ in 0..25 { g.tick(&idle); }
    assert_eq!(g.command_line(raised).unwrap().trim(), "0");
    g.command_line(open).unwrap();
    for _ in 0..15 { g.tick(&idle); }
    g.command_line(close).unwrap();
    g.tick(&idle);
    g.command_line(open).unwrap();
    for _ in 0..12 { g.tick(&idle); }
    assert_eq!(g.command_line(raised).unwrap().trim(), "2");
    g.command_line("phone 2 off").unwrap();
    for _ in 0..25 { g.tick(&idle); }
    assert_eq!(g.command_line(raised).unwrap().trim(), "0");
    assert_eq!(state(&g)["errors"], json!([]));
}

#[test]
fn pocket_aces_rapid_bets_conserve_chips_in_flight() {
    let mut g = pocket_aces_heads_up();
    let idle = [Controls::default(), Controls::default()];
    // Let the entire betting round finish while the first push is still queued.
    for command in [
        r#"phone 1 {"action":"raise","amount":120,"revision":1}"#,
        r#"phone 2 {"action":"call","revision":2}"#,
        r#"phone 2 {"action":"raise","amount":180,"revision":3}"#,
        r#"phone 1 {"action":"fold","revision":4}"#,
    ] {
        g.command_line(command).unwrap();
        g.tick(&idle);
    }
    let total = "lua local f=state.felt local n=f.center assert(n>=0) \
        for _,s in f.seats do assert(s.stack>=0 and s.bet>=0) n+=s.stack+s.bet end \
        for _,m in f.moves do if m.started then n+=m.amount end end return n";
    assert_eq!(state(&g)["state"]["g"]["over"], json!(true));
    assert_ne!(g.command_line("lua return #state.felt.moves").unwrap().trim(), "0");
    for _ in 0..240 {
        g.tick(&idle);
        assert_eq!(g.command_line(total).unwrap().trim(), "2000");
    }
    let s = state(&g);
    let felt = &s["state"]["felt"];
    assert_eq!(s["sounds"]["played"], json!(0));
    assert_eq!(felt["center"], json!(0));
    assert_eq!(g.command_line("lua return #state.felt.moves").unwrap().trim(), "0");
    for i in 0..2 {
        assert_eq!(felt["seats"][i]["bet"], json!(0));
        assert_eq!(felt["seats"][i]["stack"], s["state"]["g"]["players"][i]["chips"]);
    }
    assert_eq!(s["errors"], json!([]));
}

#[test]
fn pocket_aces_keeps_both_faces_private_on_a_fold() {
    let mut g = pocket_aces_heads_up();
    let idle = [Controls::default(), Controls::default()];
    let snapshot = state(&g);
    let hand = &snapshot["state"]["g"];
    assert_eq!(hand["players"].as_array().unwrap().len(), 2);
    let turn = hand["turn"].as_u64().unwrap() as usize;
    let id = hand["players"][turn - 1]["id"].as_u64().unwrap();
    let rev = &hand["revision"];
    // Both pockets must use the double-backed props through the muck
    // animation, including the winner of an uncontested pot.
    let masks = "lua local n=0 for _,a in state.card_anim do if a.mask then n+=1 end end return n";
    assert_eq!(g.command_line(masks).unwrap().trim(), "4");
    g.command_line(&format!(r#"phone {id} {{"action":"fold","revision":{rev}}}"#)).unwrap();
    for _ in 0..12 { g.tick(&idle); }
    assert_eq!(state(&g)["state"]["g"]["over"], json!(true));
    assert_eq!(g.command_line(masks).unwrap().trim(), "4");
    assert_eq!(state(&g)["errors"], json!([]));
}

/// Run the ported rules checks and play from two phones. A disconnected
/// phone gets 20 seconds before an automatic check or fold.
#[test]
fn pocket_aces_rules_and_phones() {
    let dir = repo().join("games/pocket-aces");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(2), ..Default::default() }, None).unwrap();
    g.echo = false;
    let out = g.command_line("lua return debug.selftest()").unwrap();
    let checks: u64 = out.split('\t').next().unwrap().trim().parse().unwrap_or_else(|_| panic!("rules: {out}"));
    assert!(checks > 7000, "rules checks: {out}");
    let idle = [Controls::default(), Controls::default()];
    for _ in 0..10 { g.tick(&idle); }
    let ids: Vec<u64> = state(&g)["players"].as_array().unwrap().iter().filter(|p| p["bot"] == json!(false)).map(|p| p["id"].as_u64().unwrap()).collect();
    assert_eq!(ids.len(), 2);
    let last = |g: &LuaGame, id: u64| state(g)["phones"]["last"].as_array().unwrap().iter().rev().find(|m| m["to"] == json!(id)).map(|m| m["data"].clone()).unwrap_or(Value::Null);
    for id in &ids { g.command_line(&format!("phone {id} on")).unwrap(); }
    g.tick(&idle);
    let view = last(&g, ids[0]);
    assert_eq!(view["setup"]["waiting"], json!(true), "{view}");
    assert_eq!(view["you"]["id"], json!(ids[0]));
    assert!(view["players"].as_array().unwrap().iter().all(|p| p.get("cards").is_none()), "no one else's cards on a phone: {view}");
    for id in &ids { g.command_line(&format!("phone {id} {{\"action\":\"ready\",\"ready\":true}}")).unwrap(); }
    for _ in 0..240 { g.tick(&idle); }
    let s = state(&g);
    assert_eq!(s["state"]["phase"], json!("play"), "both phones ready deals: {}", s["state"]["phase"]);
    assert_eq!(s["errors"], json!([]), "{s}");
    // Whoever's turn it is plays from their phone.
    let turn_id = |g: &LuaGame| { let s = state(g); let gg = &s["state"]["g"]; let t = gg["turn"].as_u64().unwrap_or(0); if t == 0 { None } else { gg["players"][(t - 1) as usize]["id"].as_u64() } };
    let mut waited = 0;
    while turn_id(&g).is_none_or(|id| !ids.contains(&id)) && waited < 900 { g.tick(&idle); waited += 1; }
    let who = turn_id(&g).expect("a person's turn");
    let view = last(&g, who);
    assert!(view["actions"].as_object().is_some_and(|a| !a.is_empty()), "the phone lights up on its turn: {view}");
    let rev = view["revision"].clone();
    let kind = if view["actions"]["check"] == json!(true) { "check" } else { "call" };
    g.command_line(&format!("phone {who} {{\"action\":\"{kind}\",\"revision\":{rev}}}")).unwrap();
    g.tick(&idle);
    assert_ne!(state(&g)["state"]["g"]["revision"], rev, "the phone's {kind} moved the hand on");
    // The next person's phone goes away: the table keeps going.
    let mut waited = 0;
    while turn_id(&g).is_none_or(|id| !ids.contains(&id)) && waited < 900 { g.tick(&idle); waited += 1; }
    let away = turn_id(&g).expect("a person's turn");
    g.command_line(&format!("phone {away} off")).unwrap();
    let rev = state(&g)["state"]["g"]["revision"].clone();
    for _ in 0..(21 * 60) { g.tick(&idle); }
    let s = state(&g);
    assert_ne!(s["state"]["g"]["revision"], rev, "an away phone's turn passes after 20 s");
    assert_eq!(s["errors"], json!([]), "{s}");
}

#[test]
fn a_game_moves_to_the_music_and_plays_on_without() {
    let dir = folder("music");
    write(&dir.join("main.luau"), "return { tick = function() local b = music.beat() state.b = if b then { bpm = b.bpm, beats = b.beats, phase = b.phase, period = b.period } else 'none' end }");
    let mut g = game(&dir);
    g.beat_override = None;
    ticks(&mut g, 1, Controls::default());
    assert_eq!(state(&g)["state"]["b"], "none", "no host, no music");
    g.beat_override = Some(beat::Override::Metronome(120.0));
    ticks(&mut g, 45, Controls::default());
    // The 46th tick runs at 0.75 s of game time.
    assert_eq!(state(&g)["state"]["b"], json!({"bpm": 120, "beats": 1.5, "phase": 0.5, "period": 0.5}));
}

/// Hidden Armies: the rules checks, private phone views (no enemy ranks
/// before a battle), the setup handshake and a move from a phone.
#[test]
fn portraits_show_on_meshes_in_the_world() {
    let dir = std::env::temp_dir().join(format!("warp-faces-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("faces.luau");
    std::fs::write(&file, r##"local face = require("kit/face")
local function init()
    state.coin = world.mesh(face.medal(2, 0.4), {})
    state.flag = face.banner({ slot = 1, width = 1, height = 1.6, color = "#802020" })
    state.no_slot = world.mesh({ face.disc(17, 1) }, {}) == nil
end
local function tick()
    players.show_face(1, players.list()[1].id)
    players.show_face(2, "#2040ff")
    players.show_face(3, nil)
    state.flag.wave(game.time(), 1.5)
    state.refused = not pcall(players.show_face, 0, nil) and not pcall(players.show_face, 1, 999)
end
return { init = init, tick = tick }
"##).unwrap();
    let mut g = game(&file);
    ticks(&mut g, 5, Controls::default());
    let s = state(&g);
    assert_eq!(s["errors"], json!([]), "{s}");
    assert!(s["state"]["coin"].is_number());
    assert_eq!((&s["state"]["no_slot"], &s["state"]["refused"]), (&json!(true), &json!(true)));
}

#[test]
fn hidden_armies_rules_and_phones() {
    let dir = repo().join("games/hidden-armies");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(2), ..Default::default() }, None).unwrap();
    g.echo = false;
    let out = g.command_line("lua return debug.selftest()").unwrap();
    let checks: u64 = out.split('\t').next().unwrap().trim().parse().unwrap_or_else(|_| panic!("rules: {out}"));
    assert!(checks > 2000, "rules checks: {out}");
    let idle = [Controls::default(), Controls::default()];
    for _ in 0..10 { g.tick(&idle); }
    let last = |g: &LuaGame, id: u64| state(g)["phones"]["last"].as_array().unwrap().iter().rev()
        .find(|m| m["to"] == json!(id)).map(|m| m["data"].clone()).unwrap_or(Value::Null);
    let ids: Vec<u64> = state(&g)["players"].as_array().unwrap().iter().map(|p| p["id"].as_u64().unwrap()).collect();
    assert_eq!(ids.len(), 2);
    for id in &ids { g.command_line(&format!("phone {id} on")).unwrap(); }
    g.tick(&idle);
    for id in &ids {
        let view = last(&g, *id);
        assert_eq!(view["phase"], "setup");
        let team = view["you"]["team"].as_u64().unwrap();
        let board = view["board"].as_array().unwrap();
        assert_eq!(board.len(), 32);
        for p in board {
            let mine = p["team"].as_u64() == Some(team);
            assert_eq!(p["kind"].is_string(), mine, "only own ranks: {p}");
        }
        assert_eq!(view["layout"].as_array().unwrap().len(), 16);
    }
    // A swap in setup changes that phone's layout.
    let before = last(&g, ids[0])["layout"].clone();
    g.command_line(&format!(r#"phone {} {{"action":"swap","a":1,"b":16}}"#, ids[0])).unwrap();
    let after = last(&g, ids[0])["layout"].clone();
    assert_eq!(after[0], before[15]);
    assert_eq!(after[15], before[0]);
    for id in &ids { g.command_line(&format!(r#"phone {id} {{"action":"ready","ready":true}}"#)).unwrap(); }
    assert_eq!(state(&g)["state"]["g"]["phase"], "play");
    for _ in 0..280 { g.tick(&idle); }
    let view = last(&g, ids[0]);
    assert_eq!(view["yours"], json!(true), "Sun moves first: {}", view["mover"]);
    let other = last(&g, ids[1]);
    assert_eq!(other["yours"], json!(false));
    let moves = view["moves"].as_object().unwrap();
    let (piece, list) = moves.iter().next().unwrap();
    let m = &list[0];
    let rev = view["revision"].as_u64().unwrap();
    g.command_line(&format!(r#"phone {} {{"action":"move","piece":{piece},"x":{},"y":{},"revision":{rev}}}"#, ids[1], m[0], m[1])).unwrap();
    assert_eq!(last(&g, ids[1])["type"], "error", "not their turn");
    g.command_line(&format!(r#"phone {} {{"action":"move","piece":{piece},"x":{},"y":{},"revision":{rev}}}"#, ids[0], m[0], m[1])).unwrap();
    assert_eq!(state(&g)["state"]["g"]["turn"], 2);
    for _ in 0..120 { g.tick(&idle); }
    assert_eq!(last(&g, ids[1])["yours"], json!(true));
    // A staged battle plays its film and ends with both sides told.
    g.command_line(r#"lua state.g.turn = 1"#).unwrap();
    let r = g.command_line(r#"lua return debug.duel("dragon", "knight", 0)"#).unwrap();
    assert!(r.contains("ok"), "duel: {r}");
    for _ in 0..400 { g.tick(&idle); }
    let view = last(&g, ids[1]);
    assert_eq!(view["last"]["why"], "rank");
    assert_eq!(view["fallen"][1].as_array().unwrap().len(), 1);
    assert_eq!(state(&g)["errors"], json!([]));
}

/// Without a controller, someone whose phone is not there holds up nobody:
/// the house readies their army and moves for them, and stops once their
/// phone is back. Nothing starts by itself while no phone is there yet.
#[test]
fn hidden_armies_goes_on_without_an_absent_phone() {
    let dir = repo().join("games/hidden-armies");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(2), ..Default::default() }, None).unwrap();
    g.echo = false;
    let idle = [Controls::default(), Controls::default()];
    let phase = |g: &LuaGame| state(g)["state"]["g"]["phase"].as_str().unwrap().to_owned();
    for _ in 0..60 * 40 { g.tick(&idle); }
    assert_eq!(phase(&g), "setup", "both phones are still loading");
    let ids: Vec<u64> = state(&g)["players"].as_array().unwrap().iter().map(|p| p["id"].as_u64().unwrap()).collect();
    g.command_line(&format!("phone {} on", ids[0])).unwrap();
    g.command_line(&format!(r#"phone {} {{"action":"ready","ready":true}}"#, ids[0])).unwrap();
    for _ in 0..60 * 20 { g.tick(&idle); }
    assert_eq!(phase(&g), "setup", "the other phone has a while to open");
    for _ in 0..60 * 12 { g.tick(&idle); }
    assert_eq!(phase(&g), "play");
    // Moon's mover is absent: the house moves for them after the wait.
    g.command_line("lua state.g.turn = 2").unwrap();
    for _ in 0..60 * 20 { g.tick(&idle); }
    assert_eq!(state(&g)["state"]["g"]["turn"], 2);
    let mut moved = false;
    for _ in 0..60 * 12 { g.tick(&idle); moved |= state(&g)["state"]["g"]["turn"] == 1; }
    assert!(moved, "the house moved");
    // Their phone opens: it is their own move again, however long it takes.
    g.command_line(&format!("phone {} on", ids[1])).unwrap();
    g.command_line("lua state.g.turn = 2").unwrap();
    for _ in 0..60 * 60 { g.tick(&idle); }
    assert_eq!(state(&g)["state"]["g"]["turn"], 2);
    assert_eq!(state(&g)["errors"], json!([]));
}

/// A party host's `prepare` starts the match over in the same process, so
/// `init` runs a second time: no board game may remember the old world, and
/// each can be drawn before its first tick.
#[test]
fn board_games_start_a_second_match() {
    for (name, before_tick) in [("pocket-aces", "return type(state.peek)"), ("hexstead", "return type(state.g)"), ("goose-trail", "return type(state.g)"), ("hidden-armies", "return type(state.g)")] {
        let mut g = LuaGame::load(&repo().join("games").join(name), &Overrides { players: Some(2), ..Default::default() }, None).unwrap();
        g.echo = false;
        let idle = [Controls::default(), Controls::default()];
        for _ in 0..30 { g.tick(&idle); }
        for _ in 0..2 {
            g.command_line("restart").unwrap();
            assert_eq!(g.command_line(&format!("lua {before_tick}")).unwrap().trim(), "table", "{name}");
            for _ in 0..120 { g.tick(&idle); }
            assert_eq!(state(&g)["errors"], json!([]), "{name}");
        }
    }
}

/// Pocket Aces deals once everyone who is there is ready.
#[test]
fn pocket_aces_deals_without_an_absent_phone() {
    let dir = repo().join("games/pocket-aces");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(3), ..Default::default() }, None).unwrap();
    g.echo = false;
    let idle = [Controls::default(), Controls::default(), Controls::default()];
    let ready = |g: &LuaGame| state(g)["state"]["phase"] == "ready";
    let ids: Vec<u64> = state(&g)["players"].as_array().unwrap().iter().filter(|p| p["bot"] == json!(false)).map(|p| p["id"].as_u64().unwrap()).collect();
    for id in &ids[..2] { g.command_line(&format!("phone {id} on")).unwrap(); }
    g.command_line(&format!(r#"phone {} {{"action":"ready","ready":true}}"#, ids[0])).unwrap();
    for _ in 0..60 * 30 { g.tick(&idle); }
    assert!(ready(&g), "a phone that is there may take its time");
    g.command_line(&format!(r#"phone {} {{"action":"ready","ready":true}}"#, ids[1])).unwrap();
    for _ in 0..60 * 15 { g.tick(&idle); }
    assert!(ready(&g), "the third has a while to open the page");
    for _ in 0..60 * 8 { g.tick(&idle); }
    assert!(!ready(&g));
    assert_eq!(state(&g)["errors"], json!([]));
}

/// Goose Trail throws for someone who has no phone open and no controller.
#[test]
fn goose_trail_throws_for_an_absent_phone() {
    let dir = repo().join("games/goose-trail");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(2), ..Default::default() }, None).unwrap();
    g.echo = false;
    let idle = [Controls::default(), Controls::default()];
    let throws = |g: &LuaGame| state(g)["state"]["g"]["players"][0]["throws"].as_u64().unwrap();
    for _ in 0..60 * 15 { g.tick(&idle); }
    assert_eq!(throws(&g), 0, "the phone has a while to open");
    for _ in 0..60 * 8 { g.tick(&idle); }
    assert_eq!(throws(&g), 1);
    assert_eq!(state(&g)["errors"], json!([]));
}

/// Goose Trail: the rules checks, throwing from a phone on your own turn
/// only, and the turn passing once the goose has landed.
#[test]
fn goose_trail_rules_and_phones() {
    let dir = repo().join("games/goose-trail");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(2), ..Default::default() }, None).unwrap();
    g.echo = false;
    let out = g.command_line("lua return debug.selftest()").unwrap();
    let checks: u64 = out.split('\t').next().unwrap().trim().parse().unwrap_or_else(|_| panic!("rules: {out}"));
    assert!(checks > 1000, "rules checks: {out}");
    assert_eq!(g.command_line("lua return #debug.hidden()").unwrap().trim(), "0", "squares where a wall hides the goose from the camera");
    let shortest: f64 = g.command_line("lua return math.min(table.unpack(debug.rolls(1)))").unwrap().trim().parse().unwrap();
    assert!(shortest > 0.5, "a hard throw rolls further from every square: {shortest}");
    let idle = [Controls::default(), Controls::default()];
    for _ in 0..10 { g.tick(&idle); }
    let last = |g: &LuaGame, id: u64| state(g)["phones"]["last"].as_array().unwrap().iter().rev()
        .find(|m| m["to"] == json!(id)).map(|m| m["data"].clone()).unwrap_or(Value::Null);
    let ids: Vec<u64> = state(&g)["players"].as_array().unwrap().iter().filter(|p| p["bot"] == json!(false)).map(|p| p["id"].as_u64().unwrap()).collect();
    assert_eq!(ids.len(), 2);
    for id in &ids { g.command_line(&format!("phone {id} on")).unwrap(); }
    g.tick(&idle);
    assert_eq!(last(&g, ids[0])["yours"], json!(true));
    assert_eq!(last(&g, ids[1])["yours"], json!(false));
    g.command_line(&format!(r#"phone {} {{"action":"throw"}}"#, ids[1])).unwrap();
    assert_eq!(last(&g, ids[1])["type"], "error", "not their turn");
    g.command_line(&format!(r#"phone {} {{"action":"throw","power":7,"aim":"left"}}"#, ids[0])).unwrap();
    assert!(g.command_line("lua return state.show.dice_time").unwrap().starts_with("2.3"), "a phone's power is kept within 1");
    let view = last(&g, ids[0]);
    assert_eq!(view["busy"], json!(true));
    let dice = view["last"]["dice"].as_array().unwrap();
    assert_eq!(dice.len(), 2);
    for _ in 0..(60 * 30) { g.tick(&idle); }
    let view = last(&g, ids[1]);
    assert_eq!(view["busy"], json!(false));
    assert!(view["players"][0]["pos"].as_u64().unwrap() > 0);
    assert_eq!(state(&g)["errors"], json!([]));
}

#[test]
fn a_groove_eases_in_with_the_music_and_is_zero_without() {
    let dir = folder("groove");
    write(&dir.join("main.luau"), "return { tick = function() state.g = music.groove() end }");
    let mut g = game(&dir);
    g.beat_override = None;
    ticks(&mut g, 5, Controls::default());
    assert_eq!(state(&g)["state"]["g"]["amount"], json!(0));
    g.beat_override = Some(beat::Override::Metronome(120.0));
    ticks(&mut g, 1, Controls::default());
    let first = state(&g)["state"]["g"]["amount"].as_f64().unwrap();
    ticks(&mut g, 180, Controls::default());
    let on = state(&g)["state"]["g"]["amount"].as_f64().unwrap();
    assert!(first > 0.0 && first < 0.1 && on > 0.99, "{first} {on}");
    g.beat_override = Some(beat::Override::Off);
    ticks(&mut g, 200, Controls::default());
    assert_eq!(state(&g)["state"]["g"]["amount"], json!(0));
}

/// Hexstead: the ported rules checks, a phone player's setup move, offers
/// between players, and a won game that raises a new island.
#[test]
fn hexstead_rules_phones_and_next_island() {
    let dir = repo().join("games/hexstead");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(2), ..Default::default() }, None).unwrap();
    g.echo = false;
    let out = g.command_line("lua return debug.selftest()").unwrap();
    let checks: u64 = out.split('\t').next().unwrap().trim().parse().unwrap_or_else(|_| panic!("rules: {out}"));
    assert!(checks > 100_000, "rules checks: {out}");
    let idle = [Controls::default(), Controls::default()];
    g.tick(&idle);
    g.core().world.rebuild = false; // as the first frame leaves it
    let s = state(&g);
    let seats = s["state"]["g"]["players"].as_array().unwrap().clone();
    assert_eq!(seats.len(), 3, "a bot fills the table up to three");
    let first = seats[0]["id"].as_u64().unwrap();
    g.command_line(&format!("phone {first} on")).unwrap();
    g.tick(&idle);
    let last = |g: &LuaGame, id: u64| state(g)["phones"]["last"].as_array().unwrap().iter().rev().find(|m| m["to"] == json!(id)).map(|m| m["data"].clone()).unwrap_or(Value::Null);
    let view = last(&g, first);
    assert_eq!(view["t"], json!("view"), "{view}");
    assert_eq!(view["phase"], json!("setup_hamlet"));
    assert!(view["players"].as_array().unwrap().iter().all(|p| p.get("hand").is_none()), "nobody else's cards on a phone");
    // Point at a corner, then found a hamlet there.
    let spot = view["legal"]["hamlet"][0].as_u64().unwrap();
    g.command_line(&format!(r#"phone {first} {{"a":"aim","kind":"hamlet","id":{spot}}}"#)).unwrap();
    g.tick(&idle);
    assert!(state(&g)["tags"]["hint"].as_u64().unwrap_or(0) > 0, "the TV shows where the phone may build");
    g.command_line(&format!(r#"phone {first} {{"a":"hamlet","id":{spot}}}"#)).unwrap();
    g.tick(&idle);
    let s = state(&g);
    assert_eq!(s["state"]["g"]["phase"], json!("setup_road"));
    assert_eq!(s["state"]["g"]["verts"][(spot - 1) as usize]["owner"], json!(1));
    // A move out of order is refused.
    g.command_line(&format!(r#"phone {first} {{"a":"roll"}}"#)).unwrap();
    assert_eq!(state(&g)["state"]["g"]["phase"], json!("setup_road"), "out of turn order: refused");
    // Bots play on; a won game celebrates, then a new island rises.
    g.command_line("lua debug.fast(600)").unwrap();
    g.command_line("lua state.phase = 'over'; state.over = 0").unwrap();
    for _ in 0..(16 * 60) { g.tick(&idle); }
    let s = state(&g);
    assert_eq!(s["state"]["n"], json!(1), "a new island: {}", s["state"]["phase"]);
    assert_eq!(s["state"]["phase"], json!("play"));
    assert_eq!(s["state"]["g"]["phase"], json!("setup_hamlet"));
    assert_eq!(s["errors"], json!([]), "{}", s["errors"]);
    assert!(s["tags"]["piece"].is_null() || s["tags"]["piece"] == json!(0), "the old island's pieces are gone");
    assert!(s["tags"]["card"].is_null() || s["tags"]["card"] == json!(0), "no card is left in the air");
    assert_eq!(s["tags"]["die"], json!(2), "the same two dice serve every island");
    assert_eq!(s["tags"]["standard"], json!(1), "one standard, for whoever is on turn");
    assert_eq!(s["tags"]["face"], json!(1 + 3), "a picture on the standard and on each of the three ships");
    // A mesh or look made mid-game rebuilds the renderer and stops the
    // picture: a whole game and the next island must do without.
    assert_eq!(g.command_line("lua return debug.census().late").unwrap().trim(), "0", "meshes made after init");
    assert!(!g.core().world.rebuild, "the renderer is rebuilt during play");
}
