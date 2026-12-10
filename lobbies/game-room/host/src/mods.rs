//! Players' mods switched on at this table (engine/docs/mods.md), in the
//! browser and Android hosts. The cloud's poll reply says which are on
//! (`mods`: a revision and, per mod, its game and a files link); this host
//! fetches them and keeps them in the vfs under `warp-mods/<game>/<id>/`.
//! A game started here reads its folder ([`script::set_mods_dir`], set in
//! builtin.rs and worker_game.rs before it loads); a game in a worker gets
//! the same files sent over (worker-host.js `gameMods`).
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// game -> mod id -> (path -> text).
type Mods = BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>;

thread_local! {
    /// The revision this host has; None: not fetched yet, or a fetch failed.
    static REV: Cell<Option<u64>> = const { Cell::new(None) };
    static FETCHING: Cell<bool> = const { Cell::new(false) };
    /// Games whose folder holds mods here, to empty once none are on.
    static GAMES: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// The folder game `game` reads its mods from.
pub(crate) fn dir(game: &str) -> PathBuf { PathBuf::from("warp-mods").join(game) }

/// Point the script host at `game`'s mods before it loads.
pub(crate) fn before_load(game: &str) { script::set_mods_dir(Some(dir(game))); }

/// From each cloud poll reply: fetch the mods again when their revision moved.
pub(crate) fn from_poll(origin: &str, reply: &Value) {
    let rev = reply["mods"]["rev"].as_u64().unwrap_or(0);
    if REV.get() == Some(rev) || FETCHING.get() { return; }
    FETCHING.set(true);
    let list = reply["mods"]["on"].as_array().cloned().unwrap_or_default();
    let origin = origin.to_string();
    app::web::spawn(async move {
        let mut mods = Mods::new();
        let mut ok = true;
        for m in &list {
            let (Some(game), Some(id), Some(url)) = (m["game"].as_str(), m["id"].as_str(), m["url"].as_str()) else { continue };
            if !url.starts_with("/v1/game-files/") { continue; }
            let files = app::web::fetch(&format!("{origin}{url}")).await.ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .and_then(|v| serde_json::from_value::<BTreeMap<String, String>>(v["files"].clone()).ok());
            match files {
                Some(files) => { mods.entry(game.to_string()).or_default().insert(id.to_string(), files); }
                None => ok = false,
            }
        }
        FETCHING.set(false);
        // A mod that did not come keeps the whole set as it was: try again.
        if !ok { return; }
        REV.set(Some(rev));
        let json = serde_json::to_string(&mods).unwrap_or_default();
        apply(&json);
        #[cfg(target_arch = "wasm32")]
        super::worker_game::send_mods(&json);
    });
}

/// Make this wasm instance's vfs hold exactly these mods (JSON [`Mods`]).
pub(crate) fn apply(json: &str) {
    let Ok(mods) = serde_json::from_str::<Mods>(json) else { return };
    let before = GAMES.with(|g| std::mem::replace(&mut *g.borrow_mut(), mods.keys().cloned().collect()));
    let none = BTreeMap::new();
    for game in before.iter().chain(mods.keys()).collect::<BTreeSet<_>>() {
        for line in script::sync_mods(&dir(game), mods.get(game).unwrap_or(&none)) {
            app::web::log(&format!("{game}: {line}"));
        }
    }
}
