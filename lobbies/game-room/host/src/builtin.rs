//! Rust games built into the page's engine (not Luau scripts): each is a
//! crate with a `web::load` that fetches its assets and makes the game.
//! Add a game here with one arm, a wasm32 dev-dependency in
//! lobbies/game-room/Cargo.toml and an entry in build-web.py `RUST_GAMES`
//! (its assets and shelf entry).

use app::{Config, Game};

pub(crate) type Loaded = Result<(Config, Box<dyn Game>), String>;

/// Whether `folder` is one of these (not a Luau game), built into this
/// host. Sideways is the page's only (a wasm32 dependency).
#[allow(dead_code)]
pub(crate) fn is_builtin(folder: &str) -> bool {
    matches!(folder, "spellstorm" | "spaceracer" | "growing-guns")
        || (cfg!(target_arch = "wasm32") && folder == "sideways")
}

/// Every Rust game some host builds in; each host has only some of them.
const RUST_GAMES: [&str; 4] = ["spellstorm", "spaceracer", "sideways", "growing-guns"];

/// Whether this host can start the library entry `game` at all: a Rust
/// game it doesn't build in, or a web export (`web_entry`) outside a
/// browser, can't. Those stay off the shelf and the queue, instead of
/// being picked and silently skipped (Joep, 10 December 2026: Growing
/// Guns on the Android tablet).
pub(crate) fn runs_here(game: &serde_json::Value) -> bool {
    let folder = game["folder"].as_str().unwrap_or_default();
    if game["web_entry"].is_string() && !cfg!(target_arch = "wasm32") { return false; }
    !RUST_GAMES.contains(&folder) || is_builtin(folder)
}

/// Whether built-in game `folder`, drawn once into a stand-in renderer to
/// compile its pipelines, takes the real renderer after Game::gpu_reset:
/// the page then keeps that game instead of loading it a second time.
pub(crate) fn keeps_stand_in_game(folder: &str) -> bool {
    matches!(folder, "spaceracer" | "growing-guns" | "spellstorm")
}

/// Load built-in game `folder` for `players`, or None: not one of these
/// (a Luau game). The render hooks (game surface, glow, mask) are global;
/// a game that sets them does so while it loads, the others get them
/// cleared.
pub(crate) async fn load(folder: &str, players: usize) -> Option<Loaded> {
    load_seeded(folder, players, new_seed()).await
}

/// A seed for [`load_seeded`].
pub(crate) fn new_seed() -> u64 { getrandom::u64().unwrap_or(0x5eed) % 1_000_000_000 }

/// [`load`] with world seed `seed`: a copy made with the same one builds
/// the same scene and asks for the same pipelines (worker_game.rs).
pub(crate) async fn load_seeded(folder: &str, players: usize, seed: u64) -> Option<Loaded> {
    // A game that sets no hooks (Growing Guns) must not inherit the last
    // game's surface: one that reads shade-only names (sky_radiance) turns
    // the low tier off.
    render::clear_game_hooks();
    // Players' mods switched on at this table (mods.rs).
    super::mods::before_load(folder);
    match folder {
        "spellstorm" => Some(spellstorm_app::web::load(players, seed).await),
        "spaceracer" => Some(spaceracer_app::web::load(players, seed).await),
        // Only in the page (a wasm32 dependency); not in the Android host.
        #[cfg(target_arch = "wasm32")]
        "sideways" => Some(sideways_web::load(players, seed).await),
        "growing-guns" => Some(growing_guns_app::web::load(players, seed).await),
        _ => None,
    }
}

/// The page's background worker (job-worker.js, app::web_jobs): a built-in
/// game's job by name, such as Growing Guns' lighting bakes.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn worker_job(name: &str, input: &[u8]) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    // Some jobs read data through Luau (script::data).
    script::web::init();
    let out = if name.starts_with("growing-guns/") { growing_guns_app::web::job(name, input) }
        else if name == "warp/ahead" { warp::ahead::worker(input) }
        else if name == "sideways/ahead" { sideways_web::ahead::worker(input) }
        else if name == "spellstorm/clip" { spellstorm_app::web::decode_clip(input) }
        else { Err(format!("unknown job {name}")) };
    out.map_err(|e| wasm_bindgen::JsValue::from_str(&e))
}
