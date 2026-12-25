//! Luau scripting for Warp games.
//!
//! A [`Host`] loads every `*.luau` file (not `*.d.luau`) under a folder as a module, each in
//! its own sandboxed environment, and reloads a file when it changes while the
//! game runs. A module returns a table of exports (hooks and data) that the
//! game reads; the game decides which hooks exist and what they get.
//!
//! Rules that keep scripts safe to run inside a deterministic simulation:
//! - no clock, no files, no `os`, no `math.random`: the game hands out time
//!   and random numbers itself;
//! - every call runs under a step budget counted in VM interrupts (function
//!   calls and loop back-edges), so a runaway loop stops at the same point on
//!   every machine instead of freezing the game;
//! - a memory cap for the whole VM;
//! - a load error keeps the previous version running; a runtime error turns
//!   that module's hooks off until the file changes again.
//!
//! Each module has a `state` table that survives reloads, so a running match
//! keeps what its scripts remembered while their code is replaced.
use mlua::{Function, Lua, LuaOptions, StdLib, Table, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// What Luau needs in a browser (wasm32): call [`web::init`] first.
#[cfg(target_arch = "wasm32")]
pub mod web;
mod imports;
pub mod knobs;
pub mod profile;
pub mod data;
use std::collections::BTreeSet;
pub use mlua;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Bytes for the whole VM.
    pub memory: usize,
    /// VM interrupts (calls and loop iterations) per hook call or load.
    pub steps: u32,
}

impl Default for Limits {
    fn default() -> Self { Limits { memory: 64 << 20, steps: 200_000 } }
}

thread_local! {
    /// The running slice of [`Host::run_slowly`]: when it is over, and the
    /// interrupts since the clock was read.
    static SLICE: std::cell::Cell<Option<(web_time::Instant, u32)>> = const { std::cell::Cell::new(None) };
}

fn slice_due() -> bool {
    let Some((end, n)) = SLICE.get() else { return false };
    // The clock costs more than a step.
    if n < 64 { SLICE.set(Some((end, n + 1))); return false; }
    SLICE.set(Some((end, 0)));
    web_time::Instant::now() >= end
}

/// A native function a script called took long: look at the clock at the
/// script's next step ([`Host::run_slowly`]).
pub fn breathe() { if let Some((end, _)) = SLICE.get() { SLICE.set(Some((end, 64))); } }

pub struct Module {
    /// Path under the root with `/` separators, e.g. `base/cards.luau`.
    pub name: String,
    dependencies: BTreeSet<String>,
    path: Option<PathBuf>,
    stamp: Option<(SystemTime, u64)>,
    /// What the module returned; `None` until it first loads.
    pub exports: Option<Table>,
    /// The module's own globals from its last good load.
    env: Option<Table>,
    state: Table,
    /// The last load error, while the previous version (if any) still runs.
    pub error: Option<String>,
    /// A hook failed at runtime: this module's hooks stay off until it reloads.
    pub broken: bool,
    /// The last version that ran for a while (exports, globals), to fall
    /// back to when a fresh edit fails at runtime.
    proven: Option<(Table, Table)>,
    /// Calls the current version has completed, up to PROVEN_AFTER.
    calls: u32,
}

/// Successful calls after which a version counts as working.
const PROVEN_AFTER: u32 = 30;

/// Set by the Splitscreen Club host: the folder with the players' mods that
/// are switched on for this game, one subfolder per mod ([`Host::mods`]).
pub const MODS_ENV: &str = "WARP_MODS";
/// Names of modules from a player's mod start with this (`+<id>/x.luau`).
pub const MOD_PREFIX: &str = "+";

static MODS_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where [`Host::mods_from_env`] looks when `WARP_MODS` is not set: a
/// browser host keeps the mods that are on in the vfs ([`sync_mods`]).
pub fn set_mods_dir(dir: Option<PathBuf>) { *MODS_DIR.lock().unwrap() = dir; }

/// Make `root` (through the vfs: in a browser, the copy in memory) hold
/// exactly `mods`: id -> (path -> text). Unchanged files are left alone, so
/// their modules keep running; files and mods that are gone are removed.
/// Returns what changed.
pub fn sync_mods(root: &Path, mods: &std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>) -> Vec<String> {
    let ok_id = |id: &str| !id.is_empty() && id.len() <= 120 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let ok_path = |p: &str| !p.is_empty() && !p.starts_with('/') && !p.contains('\\') && p.split('/').all(|x| !x.is_empty() && x != "." && x != ".." && !x.starts_with('.'));
    let mut lines = Vec::new();
    let mut have = Vec::new();
    if vfs::is_dir(root) { all_files(root, root, &mut have); }
    for (rel, path) in &have {
        let mut parts = rel.splitn(2, '/');
        let (id, file) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        if !mods.get(id).is_some_and(|m| m.contains_key(file)) {
            let _ = vfs::remove(path);
            if !mods.contains_key(id) && !lines.iter().any(|l: &String| l == &format!("mod {id} off")) { lines.push(format!("mod {id} off")); }
        }
    }
    for (id, files) in mods.iter().filter(|(id, _)| ok_id(id)) {
        let fresh = !have.iter().any(|(rel, _)| rel.starts_with(&format!("{id}/")));
        let mut changed = 0;
        for (path, text) in files.iter().filter(|(p, _)| ok_path(p)) {
            let target = root.join(id).join(path);
            if vfs::read_to_string(&target).ok().as_deref() == Some(text.as_str()) { continue; }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(dir) = target.parent() { let _ = std::fs::create_dir_all(dir); }
            if vfs::write(&target, text.as_bytes()).is_ok() { changed += 1; }
        }
        if fresh { lines.push(format!("mod {id} on")); } else if changed > 0 { lines.push(format!("mod {id}: {changed} files changed")); }
    }
    lines
}

fn all_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = vfs::list(dir) else { return };
    for p in rd {
        if vfs::is_dir(&p) { all_files(root, &p, out); continue; }
        let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
        out.push((rel, p));
    }
}

impl Module {
    /// The module's `state` table, which survives reloads.
    pub fn state(&self) -> &Table { &self.state }

    /// The module comes from a player's mod ([`Host::mods`]).
    pub fn is_mod(&self) -> bool { self.name.starts_with(MOD_PREFIX) }

    /// The id of the player's mod it comes from.
    pub fn mod_id(&self) -> Option<&str> { self.name.strip_prefix(MOD_PREFIX)?.split('/').next() }
}

pub struct Host {
    lua: Lua,
    root: Option<PathBuf>,
    /// Players' mods switched on: one folder per mod (see [`Host::mods`]).
    mods: Option<PathBuf>,
    /// Read-only names every module sees: safe libraries plus the game's API.
    base: Table,
    console: Table,
    modules: Vec<Module>,
    steps: Arc<AtomicU32>,
    limits: Limits,
    log: Arc<Mutex<Vec<String>>>,
    /// Bumped on every successful load or removal.
    generation: u64,
    hooks: Vec<String>,
    /// Top-level folders under the root that hold no modules.
    ignored: Vec<String>,
    /// Load only this module of the root (a one-file game).
    only: Option<String>,
    libraries: Option<imports::Libraries>,
    profile: Option<profile::Profile>,
}

const BASE: &[&str] = &[
    "assert", "error", "ipairs", "next", "pairs", "pcall", "xpcall", "select", "tonumber", "tostring", "type", "typeof",
    "unpack", "rawequal", "rawget", "rawset", "rawlen", "setmetatable", "getmetatable",
    "string", "table", "utf8", "bit32", "buffer", "vector",
];

impl Host {
    /// A VM with the safe libraries; `api` adds the game's names (functions,
    /// constants, tables) before everything is frozen.
    pub fn new(limits: Limits, api: impl FnOnce(&Lua, &Table) -> mlua::Result<()>) -> Result<Self, String> {
        let libs = StdLib::MATH | StdLib::STRING | StdLib::TABLE | StdLib::UTF8 | StdLib::BIT | StdLib::BUFFER | StdLib::VECTOR;
        let lua = Lua::new_with(libs, LuaOptions::default()).map_err(err)?;
        lua.set_memory_limit(limits.memory).map_err(err)?;
        let steps = Arc::new(AtomicU32::new(limits.steps));
        lua.set_step_budget(steps.clone(), "step budget used up (a loop that never ends?)");
        let log = Arc::new(Mutex::new(Vec::new()));
        let base = (|| -> mlua::Result<Table> {
            let g = lua.globals();
            let base = lua.create_table()?;
            for &name in BASE {
                let v: Value = g.raw_get(name)?;
                if let Value::Table(t) = &v { t.set_readonly(true); }
                base.raw_set(name, v)?;
            }
            // math without its own random generator (not seeded by the game).
            let math = lua.create_table()?;
            g.raw_get::<Table>("math")?.for_each(|k: String, v: Value| if k == "random" || k == "randomseed" { Ok(()) } else { math.raw_set(k, v) })?;
            math.set_readonly(true);
            base.raw_set("math", math)?;
            let sink = log.clone();
            base.raw_set("print", lua.create_function(move |_, args: mlua::Variadic<Value>| {
                let line: Vec<String> = args.iter().map(|v| v.to_string().unwrap_or_else(|_| v.type_name().into())).collect();
                sink.lock().unwrap().push(line.join("\t"));
                Ok(())
            })?)?;
            api(&lua, &base)?;
            base.set_readonly(true);
            Ok(base)
        })().map_err(err)?;
        let console = env(&lua, &base, &lua.create_table().map_err(err)?).map_err(err)?;
        Ok(Host { lua, root: None, mods: None, base, console, modules: Vec::new(), steps, limits, log, generation: 0, hooks: Vec::new(), ignored: Vec::new(), only: None, libraries: None, profile: None })
    }

    /// Load every `*.luau` under `root` and watch it from now on ([`Host::poll`]).
    pub fn watch(&mut self, root: impl Into<PathBuf>) -> Vec<String> {
        self.root = Some(root.into());
        self.poll()
    }

    /// Also load the players' mods under `dir`, switched on while the game
    /// runs: each subfolder is one mod (`dir/<id>/*.luau`), its modules are
    /// named `+<id>/<path>` and run after the game's own (so a mod's data
    /// overrides the base, and its hooks run last). A mod folder that
    /// appears loads on the next [`Host::poll`]; one that goes away is
    /// switched off: its modules' `unload()` runs, then they drop. The
    /// Splitscreen Club host fills `dir` (docs/mods.md).
    /// The folders [`Host::poll`] reads: the game's root and the mods folder.
    pub fn watched_dirs(&self) -> Vec<PathBuf> { self.root.iter().chain(&self.mods).cloned().collect() }

    pub fn mods(&mut self, dir: impl Into<PathBuf>) -> Vec<String> {
        self.mods = Some(dir.into());
        self.poll()
    }

    /// [`Host::mods`] from `WARP_MODS`, when the host set it, else from
    /// [`set_mods_dir`] (a browser page, which has no environment). Returns
    /// whether there was one.
    pub fn mods_from_env(&mut self) -> bool {
        let dir = std::env::var_os(MODS_ENV).filter(|d| !d.is_empty()).map(PathBuf::from)
            .or_else(|| MODS_DIR.lock().unwrap().clone());
        match dir {
            Some(d) => { self.mods(d); true }
            None => false,
        }
    }

    /// The players' mods folder, if any.
    pub fn mods_dir(&self) -> Option<&Path> { self.mods.as_deref() }

    /// Enable local *.module.luau libraries for a folder game before watching it.
    pub fn enable_libraries(&mut self) { self.libraries.get_or_insert_with(Default::default); }

    /// Add a library compiled into the engine, `require`-able by `name` from
    /// every module (also in a one-file game). A game's own
    /// `name.module.luau` wins over it. Enables libraries.
    pub fn builtin_library(&mut self, name: &str, source: &'static str) {
        self.libraries.get_or_insert_with(Default::default).builtin(name, source);
    }

    /// Skip these top-level folders of the root when scanning for modules
    /// (a game folder whose `sounds/` hold synth patches, not modules).
    pub fn ignore(&mut self, folders: &[&str]) { self.ignored = folders.iter().map(|f| f.to_string()).collect(); }

    /// Load and watch only the root's module `name` (a path relative to the
    /// root, such as `game.luau`): a one-file game in a folder of other things.
    pub fn only(&mut self, name: &str) { self.only = Some(name.to_string()); }

    /// A module from a string that never reloads (built-in content, tests).
    pub fn add_source(&mut self, name: &str, source: &str) -> Result<(), String> {
        let state = self.lua.create_table().map_err(err)?;
        self.modules.push(Module { dependencies: BTreeSet::new(), name: name.into(), path: None, stamp: None, exports: None, env: None, state, error: None, broken: false, proven: None, calls: 0 });
        let i = self.modules.len() - 1;
        self.load(i, source);
        self.modules[i].error.clone().map_or(Ok(()), Err)
    }

    /// Load a watched module from `source` instead of its file (a trial
    /// edit). The file is not touched; editing it on disk loads it again.
    /// Returns the load error, if any (the previous version keeps running).
    pub fn load_text(&mut self, name: &str, source: &str) -> Result<(), String> {
        let i = self.modules.iter().position(|m| m.name == name).ok_or_else(|| format!("no module {name}"))?;
        self.load(i, source);
        self.modules[i].error.clone().map_or(Ok(()), Err)
    }

    /// Reload what changed under the root: new and edited files load (in
    /// path order), deleted ones drop. Returns the names that changed.
    /// Load `name` again on the next poll even if its time and size match
    /// (an edit that keeps the length within the file system's clock tick).
    pub fn forget(&mut self, name: &str) {
        if let Some(libs) = &mut self.libraries { libs.forget(name); }
        if let Some(m) = self.modules.iter_mut().find(|m| m.name == name) { m.stamp = None; }
    }

    pub fn poll(&mut self) -> Vec<String> {
        if self.root.is_none() && self.mods.is_none() { return Vec::new(); }
        let mut found = Vec::new();
        if let Some(root) = &self.root { scan(root, root, &mut found); }
        found.retain(|(name, _)| !self.ignored.iter().any(|f| name.strip_prefix(f.as_str()).is_some_and(|r| r.starts_with('/'))));
        if let Some(only) = &self.only { found.retain(|(name, _)| name == only); }
        found.sort();
        let edited = match (&mut self.libraries, &self.root) { (Some(libs), Some(root)) => libs.refresh(root, &mut found), _ => Default::default() };
        if let Some(dir) = &self.mods {
            let mut mods = Vec::new();
            scan(dir, dir, &mut mods);
            // Only files inside a mod's folder; `+` keeps them apart from the game's names.
            mods.retain(|(name, _)| name.contains('/'));
            mods.sort();
            found.extend(mods.into_iter().map(|(name, path)| (format!("{MOD_PREFIX}{name}"), path)));
        }
        let mut changed = Vec::new();
        let before = self.modules.len();
        let gone: Vec<usize> = (0..self.modules.len()).filter(|&i| self.modules[i].path.is_some() && !found.iter().any(|(n, _)| *n == self.modules[i].name)).collect();
        for i in gone {
            let unload = self.modules[i].exports.as_ref().and_then(|x| x.raw_get::<Option<Function>>("unload").ok().flatten());
            if let Some(f) = unload { self.run(i, "unload", |_| f.call::<()>(())); }
            let name = self.modules[i].name.clone();
            self.say(format!("removed {name}"));
            changed.push(name);
        }
        self.modules.retain(|m| m.path.is_none() || found.iter().any(|(n, _)| *n == m.name));
        if self.modules.len() != before { self.generation += 1; self.rehook(); }
        for (name, path) in found {
            let stamp = vfs::stamp(&path);
            let i = match self.modules.iter().position(|m| m.name == name) {
                Some(i) if self.modules[i].stamp == stamp && self.modules[i].dependencies.is_disjoint(&edited) => continue,
                Some(i) => i,
                None => {
                    let Ok(state) = self.lua.create_table() else { continue };
                    self.modules.push(Module { dependencies: BTreeSet::new(), name: name.clone(), path: Some(path.clone()), stamp: None, exports: None, env: None, state, error: None, broken: false, proven: None, calls: 0 });
                    self.modules.len() - 1
                }
            };
            self.modules[i].stamp = stamp;
            match vfs::read_to_string(&path) {
                Ok(src) => self.load(i, &src),
                Err(e) => self.modules[i].error = Some(format!("{name}: {e}")),
            }
            changed.push(name);
        }
        // Keep path order (the order hooks run in) after additions: built-in
        // sources, the game's files, then the players' mods.
        self.modules.sort_by(|a, b| (a.path.is_some(), a.is_mod(), &a.name).cmp(&(b.path.is_some(), b.is_mod(), &b.name)));
        changed
    }

    fn load(&mut self, i: usize, source: &str) {
        let m = &self.modules[i];
        let name = m.name.clone();
        let mut dependencies = BTreeSet::new();
        let result = env(&self.lua, &self.base, &m.state).and_then(|e| {
            self.fresh_budget();
            let value = match &self.libraries {
                Some(libs) => libs.eval(&self.lua, &self.base, &e, &name, source, &mut dependencies),
                None => self.lua.load(source).set_name(format!("@{name}")).set_environment(e.clone()).eval::<Value>(),
            };
            value.map(|v| (v, e))
        });
        let m = &mut self.modules[i];
        match result {
            Ok((Value::Table(t), e)) => { m.exports = Some(t); m.env = Some(e); m.error = None; m.broken = false; m.calls = 0; }
            Ok((Value::Nil, e)) => { m.exports = self.lua.create_table().ok(); m.env = Some(e); m.error = None; m.broken = false; m.calls = 0; }
            Ok((v, _)) => m.error = Some(format!("{name}: must return a table of exports, not a {}", v.type_name())),
            Err(e) => m.error = Some(short(&e)),
        }
        if m.error.is_none() { m.dependencies = dependencies; } else { m.dependencies.extend(dependencies); }
        match &m.error {
            None => { self.generation += 1; self.say(format!("loaded {name}")); }
            Some(e) => { let keep = if m.exports.is_some() { " (keeping the previous version)" } else { "" }; let e = format!("{e}{keep}"); self.say(e); }
        }
        self.rehook();
    }

    fn rehook(&mut self) {
        self.hooks = self.modules.iter().filter_map(|m| m.exports.as_ref()).flat_map(|t| t.pairs::<String, Value>().filter_map(|kv| kv.ok()).filter(|(_, v)| v.is_function()).map(|(k, _)| k).collect::<Vec<_>>()).collect();
        self.hooks.sort();
        self.hooks.dedup();
    }

    /// Changes on every successful load, reload or removal: the game
    /// re-reads exported data (cards, tuning) when this moves.
    pub fn generation(&self) -> u64 { self.generation }

    pub fn modules(&self) -> &[Module] { &self.modules }

    pub fn lua(&self) -> &Lua { &self.lua }

    /// Measure from now on where script time goes, per function and line.
    /// For tools: the step budget is off from here on.
    pub fn profile(&mut self) -> profile::Profile {
        let p = profile::Profile::default();
        p.attach(&self.lua);
        self.profile = Some(p.clone());
        p
    }

    /// A script call begins.
    fn fresh_budget(&self) {
        self.steps.store(self.limits.steps, Ordering::Relaxed);
        if let Some(p) = &self.profile { p.enter(); }
    }

    /// Any loaded module exports a function under this name.
    pub fn has(&self, hook: &str) -> bool { self.hooks.binary_search_by(|h| h.as_str().cmp(hook)).is_ok() }

    /// The modules (in path order) that export `hook` and still run.
    pub fn each(&self, hook: &str) -> Vec<(usize, Function)> {
        if !self.has(hook) { return Vec::new(); }
        self.modules.iter().enumerate()
            .filter(|(_, m)| !m.broken)
            .filter_map(|(i, m)| m.exports.as_ref()?.raw_get::<Option<Function>>(hook).ok().flatten().map(|f| (i, f)))
            .collect()
    }

    /// Run one call on behalf of `module` with a fresh step budget. A
    /// failure is logged. A fresh edit that fails falls back to the version
    /// that ran before it (the error stays shown until the next good load);
    /// otherwise the module's hooks are off until it reloads.
    pub fn run<R>(&mut self, module: usize, what: &str, f: impl FnOnce(&Lua) -> mlua::Result<R>) -> Option<R> {
        self.fresh_budget();
        let result = f(&self.lua);
        self.settle(module, what, result)
    }

    /// [`Host::run`] of `f()` in slices: `pause` is awaited in between,
    /// wherever the script can let go, and says how long the next slice may
    /// take. One step budget covers the whole call. Nothing else may run in
    /// this host meanwhile.
    pub async fn run_slowly(&mut self, module: usize, what: &str, f: &Function, mut slice: std::time::Duration, mut pause: impl AsyncFnMut() -> std::time::Duration) -> Option<()> {
        self.fresh_budget();
        let thread = match self.lua.create_thread(f.clone()) {
            Ok(t) => t,
            Err(e) => return self.settle(module, what, Err(e)),
        };
        loop {
            SLICE.set(Some((web_time::Instant::now() + slice, 0)));
            self.lua.set_slice_due(Some(slice_due));
            let result = thread.resume::<mlua::MultiValue>(());
            self.lua.set_slice_due(None);
            SLICE.set(None);
            match result {
                Ok(_) if thread.status() == mlua::thread::ThreadStatus::Resumable => slice = pause().await,
                other => return self.settle(module, what, other.map(|_| ())),
            }
        }
    }

    /// Count a hook's call, or log its failure (see [`Host::run`]).
    fn settle<R>(&mut self, module: usize, what: &str, result: mlua::Result<R>) -> Option<R> {
        match result {
            Ok(r) => {
                let m = &mut self.modules[module];
                if m.calls < PROVEN_AFTER {
                    m.calls += 1;
                    if m.calls == PROVEN_AFTER && let (Some(x), Some(e)) = (&m.exports, &m.env) { m.proven = Some((x.clone(), e.clone())); }
                }
                Some(r)
            }
            Err(e) => {
                let m = &mut self.modules[module];
                let fresh = m.calls < PROVEN_AFTER;
                let line = match m.proven.clone().filter(|(x, _)| fresh && m.exports.as_ref() != Some(x)) {
                    Some((x, env)) => {
                        m.exports = Some(x);
                        m.env = Some(env);
                        m.calls = PROVEN_AFTER;
                        let line = format!("{} ({what}): {} (back to the version that ran before this edit)", m.name, short(&e));
                        m.error = Some(line.clone());
                        self.rehook();
                        line
                    }
                    None => {
                        m.broken = true;
                        format!("{} ({what}): {} (its hooks are off until the file changes)", m.name, short(&e))
                    }
                };
                self.say(line);
                None
            }
        }
    }

    /// Run Rust code that builds or reads Luau values (hook arguments, a
    /// returned table) with the memory cap lifted; see [`unguarded`].
    pub fn unguarded<R>(&self, f: impl FnOnce(&Lua) -> R) -> R { unguarded(&self.lua, self.limits.memory, f) }

    /// A trusted data-validation hook may reject an editor submission. Start
    /// it with a fresh budget without disabling the game's simulation hooks.
    pub fn with_call_budget<R>(&self, f: impl FnOnce(&Lua) -> mlua::Result<R>) -> Result<R, String> {
        self.fresh_budget();
        f(&self.lua).map_err(|e| short(&e))
    }

    /// The limits this host was made with.
    pub fn limits(&self) -> Limits { self.limits }

    /// Steps left in the current call's budget.
    pub fn steps_left(&self) -> u32 { self.steps.load(Ordering::Relaxed) }

    /// A function for a console line: an expression (`1 + 2`) or statements,
    /// in an environment that persists between lines. The game binds its
    /// live objects into [`Host::console`] around the call.
    pub fn console_line(&mut self, line: &str) -> Result<Function, String> {
        self.fresh_budget();
        let load = |src: &str| self.lua.load(src).set_name("=console").set_environment(self.console.clone()).into_function();
        load(&format!("return {line}")).or_else(|_| load(line)).map_err(|e| short(&e))
    }

    pub fn console(&self) -> &Table { &self.console }

    /// Let console lines see a module: its globals, then its exports (so
    /// `spawn("chaser", 100, 100)` or a function the module returns works),
    /// then the base library. Console assignments stay in the console.
    pub fn console_in(&self, module: Option<usize>) -> mlua::Result<()> {
        let m = module.and_then(|i| self.modules.get(i));
        let (env, exports) = (m.and_then(|m| m.env.clone()), m.and_then(|m| m.exports.clone()));
        let base = self.base.clone();
        let index = self.lua.create_function(move |_, (_, k): (Value, Value)| {
            for t in [&env, &exports].into_iter().flatten() {
                let v: Value = t.raw_get(k.clone())?;
                if !v.is_nil() { return Ok(v); }
            }
            base.raw_get::<Value>(k)
        })?;
        let meta = self.lua.create_table()?;
        meta.raw_set("__index", index)?;
        meta.raw_set("__metatable", false)?;
        self.console.set_metatable(Some(meta))?;
        Ok(())
    }

    /// Lines from `print` and from loads and failures, oldest first.
    pub fn drain_log(&mut self) -> Vec<String> { std::mem::take(&mut *self.log.lock().unwrap()) }

    fn say(&self, line: String) { self.log.lock().unwrap().push(line); }
}

/// A fresh module environment: its own globals, `state` kept across
/// reloads, everything else read from the frozen base.
fn env(lua: &Lua, base: &Table, state: &Table) -> mlua::Result<Table> {
    let e = lua.create_table()?;
    e.raw_set("state", state.clone())?;
    let meta = lua.create_table()?;
    meta.raw_set("__index", base.clone())?;
    meta.raw_set("__metatable", false)?;
    e.set_metatable(Some(meta))?;
    Ok(e)
}

fn scan(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = vfs::list(dir) else { return };
    for p in rd {
        if vfs::is_dir(&p) { scan(root, &p, out); continue; }
        // `*.d.luau` are type definitions, not modules.
        if p.extension().is_some_and(|e| e == "luau") && !p.to_string_lossy().ends_with(".d.luau") {
            let name = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            out.push((name, p));
        }
    }
}

fn err(e: mlua::Error) -> String { short(&e) }

/// Run Rust code that builds or reads Luau values with the memory cap
/// lifted, then put `cap` back. While a cap is set, mlua guards every
/// allocating call against an out-of-memory error, which makes building a
/// table from Rust about four times slower (engine/docs/luau-or-rust.md).
/// The cap still holds for scripts as long as `f` runs no Luau: convert
/// values here, call hooks outside.
pub fn unguarded<R>(lua: &Lua, cap: usize, f: impl FnOnce(&Lua) -> R) -> R {
    struct Restore<'a>(&'a Lua, usize);
    impl Drop for Restore<'_> { fn drop(&mut self) { let _ = self.0.set_memory_limit(self.1); } }
    let _ = lua.set_memory_limit(0);
    let _restore = Restore(lua, cap);
    f(lua)
}

/// The message without the Rust-side wrapping and the stack traceback.
pub fn short(e: &mlua::Error) -> String {
    let mut e = e;
    loop {
        match e {
            mlua::Error::CallbackError { cause, .. } => e = cause,
            mlua::Error::WithContext { cause, .. } => e = cause,
            _ => break,
        }
    }
    let s = e.to_string();
    let s = s.split("\nstack traceback").next().unwrap_or(&s);
    s.trim_start_matches("runtime error: ").trim_start_matches("syntax error: ").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> Host {
        Host::new(Limits { memory: 8 << 20, steps: 10_000 }, |lua, api| api.raw_set("twice", lua.create_function(|_, x: f64| Ok(x * 2.0))?)).unwrap()
    }

    #[test]
    fn modules_get_the_api_and_return_exports() {
        let mut h = host();
        h.add_source("a.luau", "return { f = function(x) return twice(x) + 1 end }").unwrap();
        assert!(h.has("f") && !h.has("g"));
        let (m, f) = h.each("f").pop().unwrap();
        assert_eq!(h.run(m, "f", |_| f.call::<f64>(20.0)), Some(41.0));
    }

    #[test]
    fn sandbox_hides_clock_files_and_random() {
        let mut h = host();
        h.add_source("a.luau", "return { os = os, io = io, rnd = math.random, getfenv = getfenv, load = loadstring, req = require, floor = math.floor }").unwrap();
        let e = h.modules()[0].exports.clone().unwrap();
        for k in ["os", "io", "rnd", "getfenv", "load", "req"] { assert!(e.raw_get::<Value>(k).unwrap().is_nil(), "{k} visible"); }
        assert!(e.raw_get::<Value>("floor").unwrap().is_function());
        // The shared base and libraries are frozen.
        assert!(h.add_source("b.luau", "math.floor = nil").is_err());
        assert!(h.add_source("c.luau", "getmetatable(_G).__index.twice = nil").is_err());
    }

    #[test]
    fn a_slow_run_pauses_and_gives_the_same() {
        fn now<F: Future>(f: F) -> F::Output {
            let mut f = std::pin::pin!(f);
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            loop { if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) { return v; } }
        }
        let mut h = host();
        h.add_source("slow.luau", "local M = {n = 0}\nfunction M.init() for i = 1, 2000 do M.n += twice(i) end end\nfunction M.bad() for i = 1, 1000 do twice(i) end error('no') end\nfunction M.forever() while true do twice(1) end end\nreturn M").unwrap();
        let i = 0;
        let get = |h: &Host, name: &str| h.modules()[i].exports.as_ref().unwrap().raw_get::<Function>(name).unwrap();
        let mut pauses = 0;
        let init = get(&h, "init");
        assert!(now(h.run_slowly(i, "init", &init, std::time::Duration::ZERO, async || { pauses += 1; std::time::Duration::ZERO })).is_some());
        assert!(pauses > 10, "{pauses}");
        assert_eq!(h.modules()[i].exports.as_ref().unwrap().raw_get::<f64>("n").unwrap(), 2000. * 2001.);
        // The budget covers all slices together, and an error is one.
        let forever = get(&h, "forever");
        assert!(now(h.run_slowly(i, "forever", &forever, std::time::Duration::ZERO, async || std::time::Duration::ZERO)).is_none());
        let bad = get(&h, "bad");
        assert!(now(h.run_slowly(i, "bad", &bad, std::time::Duration::ZERO, async || std::time::Duration::ZERO)).is_none());
        // Afterwards a plain run is whole again.
        assert!(h.run(i, "init", |_| init.call::<()>(())).is_some());
    }

    #[test]
    fn runaway_loops_stop_at_the_budget() {
        let mut h = host();
        h.add_source("a.luau", "return { spin = function() while true do pcall(function() while true do end end) end end, ok = function() return 1 end }").unwrap();
        let (m, f) = h.each("spin").pop().unwrap();
        assert_eq!(h.run(m, "spin", |_| f.call::<()>(())), None);
        assert!(h.modules()[0].broken);
        assert!(h.drain_log().iter().any(|l| l.contains("step budget")));
        assert!(h.each("ok").is_empty(), "a broken module's hooks are off");
    }

    #[test]
    fn hot_reload_keeps_state_and_survives_bad_edits() {
        let dir = std::env::temp_dir().join(format!("warp-script-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let file = dir.join("sub/m.luau");
        std::fs::write(&file, "state.n = (state.n or 0) + 1\nreturn { n = function() return state.n end, v = function() return 1 end }").unwrap();
        let mut h = host();
        assert_eq!(h.watch(&dir), vec!["sub/m.luau".to_string()]);
        let call = |h: &mut Host, k: &str| { let (m, f) = h.each(k).pop().unwrap(); h.run(m, k, |_| f.call::<f64>(())).unwrap() };
        assert_eq!(call(&mut h, "v"), 1.0);
        // Edit: new code, state carried over (n counts loads).
        std::fs::write(&file, "state.n = (state.n or 0) + 1\nreturn { n = function() return state.n end, v = function() return 2 end }   ").unwrap();
        assert_eq!(h.poll(), vec!["sub/m.luau".to_string()]);
        assert_eq!((call(&mut h, "v"), call(&mut h, "n")), (2.0, 2.0));
        // A syntax error keeps version 2 running and reports the line.
        std::fs::write(&file, "return {\n v = function() return 3 end,\n oops oops }").unwrap();
        h.poll();
        assert_eq!(call(&mut h, "v"), 2.0);
        let e = h.modules()[0].error.clone().unwrap();
        assert!(e.contains("sub/m.luau:3"), "{e}");
        assert!(h.poll().is_empty(), "unchanged files do not reload");
        assert_eq!(h.modules()[0].state().get::<f64>("n").unwrap(), 2.0);
        // Ignored folders hold no modules.
        std::fs::create_dir_all(dir.join("sounds")).unwrap();
        std::fs::write(dir.join("sounds/beep.luau"), "return 1").unwrap();
        h.ignore(&["sounds"]);
        assert!(h.poll().is_empty(), "sounds/ is ignored");
        std::fs::remove_file(&file).unwrap();
        h.poll();
        assert!(h.modules().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn players_mods_switch_on_and_off_while_running_and_come_after_the_game() {
        let base = std::env::temp_dir().join(format!("warp-script-mods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (game, mods) = (base.join("game"), base.join("on"));
        std::fs::create_dir_all(game.join("base")).unwrap();
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(game.join("base/rules.luau"), "return { speed = 1 }").unwrap();
        let mut h = host();
        h.watch(&game);
        h.mods(&mods);
        let speed = |h: &Host| h.modules().iter().filter_map(|m| m.exports.as_ref()?.raw_get::<Option<f64>>("speed").ok().flatten()).last();
        assert_eq!(speed(&h), Some(1.0));
        // Switch a mod on: its folder appears; it loads after the game, even
        // with a name that sorts before `base`.
        std::fs::create_dir_all(mods.join("aaa-fast")).unwrap();
        std::fs::write(mods.join("aaa-fast/fast.luau"), "state.on = true\nreturn { speed = 2, unload = function() print(\"bye\") end }").unwrap();
        std::fs::write(mods.join("stray.luau"), "return { speed = 9 }").unwrap();
        let g = h.generation();
        assert_eq!(h.poll(), vec!["+aaa-fast/fast.luau".to_string()], "files outside a mod folder are not modules");
        assert!(h.generation() > g);
        assert_eq!(h.modules().last().unwrap().mod_id(), Some("aaa-fast"));
        assert_eq!(speed(&h), Some(2.0));
        assert!(h.has("unload"));
        // Switch it off: unload runs, the module drops, the base answers again.
        std::fs::remove_dir_all(mods.join("aaa-fast")).unwrap();
        assert_eq!(h.poll(), vec!["+aaa-fast/fast.luau".to_string()]);
        assert_eq!(speed(&h), Some(1.0));
        assert!(!h.has("unload"));
        assert!(h.drain_log().iter().any(|l| l == "bye"), "unload ran");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sync_mods_writes_changes_only_and_removes_what_went_off() {
        let root = std::env::temp_dir().join(format!("warp-script-sync-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mods = |list: &[(&str, &[(&str, &str)])]| list.iter().map(|(id, files)| (id.to_string(), files.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect())).collect::<std::collections::BTreeMap<_, _>>();
        let mut h = host();
        set_mods_dir(Some(root.clone()));
        assert!(h.mods_from_env() || std::env::var_os(MODS_ENV).is_some());
        set_mods_dir(None);
        assert_eq!(sync_mods(&root, &mods(&[("fast", &[("a.luau", "return { speed = 2 }")])])), vec!["mod fast on"]);
        h.poll();
        assert_eq!(h.modules().last().map(|m| m.name.as_str()), Some("+fast/a.luau"));
        assert!(sync_mods(&root, &mods(&[("fast", &[("a.luau", "return { speed = 2 }")])])).is_empty());
        assert!(h.poll().is_empty(), "nothing rewritten, nothing reloads");
        assert_eq!(sync_mods(&root, &mods(&[("fast", &[("a.luau", "return { speed = 3 }"), ("../x.luau", "return {}")])])), vec!["mod fast: 1 files changed"]);
        assert_eq!(sync_mods(&root, &mods(&[])), vec!["mod fast off"]);
        h.poll();
        assert!(h.modules().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_fresh_edit_that_fails_falls_back_to_the_version_before() {
        let dir = std::env::temp_dir().join(format!("warp-script-back-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("m.luau");
        std::fs::write(&file, "return { v = function() return 1 end }").unwrap();
        let mut h = host();
        h.watch(&dir);
        let call = |h: &mut Host| { let (m, f) = h.each("v").pop()?; h.run(m, "v", |_| f.call::<f64>(())) };
        for _ in 0..PROVEN_AFTER { assert_eq!(call(&mut h), Some(1.0)); }
        std::fs::write(&file, "return { v = function() return nil + 1 end }   ").unwrap();
        h.poll();
        assert_eq!(call(&mut h), None, "the edit fails");
        assert!(!h.modules()[0].broken);
        assert!(h.modules()[0].error.as_deref().unwrap().contains("back to the version"));
        assert_eq!(call(&mut h), Some(1.0), "the version before runs again");
        std::fs::write(&file, "return { v = function() return 3 end }").unwrap();
        h.poll();
        assert_eq!(call(&mut h), Some(3.0));
        assert!(h.modules()[0].error.is_none(), "a good load clears the message");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_console_sees_a_modules_globals_and_exports() {
        let mut h = host();
        h.add_source("a.luau", "function spawn(n) return n + 1 end local function hidden() end return { peek = function() return 7 end }").unwrap();
        assert!(h.console_line("spawn").unwrap().call::<Value>(()).unwrap().is_nil());
        h.console_in(Some(0)).unwrap();
        assert_eq!(h.console_line("spawn(41)").unwrap().call::<f64>(()).unwrap(), 42.0);
        assert_eq!(h.console_line("peek()").unwrap().call::<f64>(()).unwrap(), 7.0);
        assert_eq!(h.console_line("twice(2)").unwrap().call::<f64>(()).unwrap(), 4.0);
        assert!(h.console_line("hidden").unwrap().call::<Value>(()).unwrap().is_nil());
    }

    #[test]
    fn console_lines_are_expressions_or_statements() {
        let mut h = host();
        let f = h.console_line("x = 20").unwrap();
        f.call::<()>(()).unwrap();
        let f = h.console_line("twice(x) + 2").unwrap();
        assert_eq!(f.call::<f64>(()).unwrap(), 42.0);
        assert!(h.console_line("1 +").is_err());
    }

    #[test]
    fn memory_cap_holds() {
        let mut h = host();
        let r = h.add_source("a.luau", "local s = string.rep('x', 1e8) return {}");
        assert!(r.is_err());
    }

    #[test]
    fn unguarded_puts_the_cap_back() {
        let mut h = host();
        let t = h.unguarded(|lua| lua.create_table_from((1..=100).map(|i| (i, i)))).unwrap();
        assert_eq!(t.raw_len(), 100);
        // The cap is back for scripts after the conversion.
        assert!(h.add_source("b.luau", "local s = string.rep('x', 1e8) return {}").is_err());
    }
}
