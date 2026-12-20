//! A game's own surface shader: `surface.wgsl` in the game folder replaces
//! the renderer's game_surface.wgsl (see render::set_game_surface), and
//! entities pick one of its kinds with `surface = N`. An edited file
//! recompiles on the next frame; one that does not compile keeps the last
//! good version and reports the compiler's message.
//!
//! Mid-game (natively) the edit compiles on a thread while the game keeps
//! drawing with the last good version ([`GameSurface::begin`]), and goes in
//! once it is done ([`GameSurface::finish`]): a cold compile of a game's
//! surface took 13 s, a frozen match, on the Mancave (20 December 2026).
//! The first renderer still compiles it in its frame, behind the host's
//! loading bar.
use std::path::PathBuf;
use std::time::SystemTime;

/// The engine's copy: keeps the material as it is.
pub const BUILT_IN: &str = include_str!("../../render/src/shaders/game_surface.wgsl");
pub const FILE: &str = "surface.wgsl";

pub struct GameSurface {
    path: PathBuf,
    stamp: Option<SystemTime>,
    /// The source the renderer runs now.
    good: String,
    /// An edit waiting for the next frame.
    pending: Option<String>,
    /// An edit compiling on a thread, and that thread.
    compiling: Option<(String, render::ShaderReload)>,
    pub error: Option<String>,
}

/// What [`GameSurface::begin`] did.
pub enum Begun {
    /// No edit waits.
    Nothing,
    /// The edit compiles on a thread (or failed before it could): a log line.
    Started(String),
    /// Nothing for a thread to do (no shade pipelines to make, a browser):
    /// [`GameSurface::apply`] it in the frame, as before.
    InFrame,
}

impl GameSurface {
    pub fn new(dir: &std::path::Path) -> Self {
        let mut s = GameSurface { path: dir.join(FILE), stamp: None, good: BUILT_IN.to_owned(), pending: None, compiling: None, error: None };
        s.scan();
        s
    }

    /// Notice an edited (or new, or removed) surface.wgsl.
    pub fn scan(&mut self) -> Option<String> {
        let stamp = vfs::stamp(&self.path).map(|s| s.0);
        if stamp == self.stamp { return None; }
        self.stamp = stamp;
        let text = match stamp { Some(_) => vfs::read_to_string(&self.path).ok()?, None => BUILT_IN.to_owned() };
        if text == self.good && self.error.is_none() { return None; }
        self.pending = Some(text);
        Some(format!("{FILE}: compiles on the next frame"))
    }

    /// Before the renderer is (re)built: the source it should compile.
    /// With a pending edit, try that one; `built` reports whether it compiled.
    pub fn pending(&self) -> bool { self.pending.is_some() }

    /// Build or reload with the pending source; on a compiler error put the
    /// last good one back and run `retry` with it. Returns a log line.
    pub fn apply(&mut self, mut build: impl FnMut() -> Result<(), String>) -> Option<String> {
        let new = self.pending.take()?;
        render::set_game_surface(&new);
        match build() {
            Ok(()) => { self.good = new; self.error = None; Some(format!("{FILE}: compiled")) }
            Err(e) => {
                render::set_game_surface(&self.good);
                let line = format!("{FILE}: {e}");
                self.error = Some(line.clone());
                if let Err(e) = build() { return Some(format!("{line}; the last good version failed too: {e}")); }
                Some(format!("{line} (the last good version keeps running)"))
            }
        }
    }

    /// Mid-game: start compiling the pending edit on a thread. `start` runs
    /// with the edit installed (render::Renderer::begin_shader_reload reads
    /// the sources then); the last good version is put back right after,
    /// so a renderer rebuilt meanwhile keeps it.
    pub fn begin(&mut self, start: impl FnOnce() -> Result<Option<render::ShaderReload>, String>) -> Begun {
        if self.compiling.is_some() { return Begun::Nothing; }
        let Some(new) = self.pending.take() else { return Begun::Nothing };
        render::set_game_surface(&new);
        let started = start();
        render::set_game_surface(&self.good);
        match started {
            Ok(Some(job)) => {
                self.compiling = Some((new, job));
                Begun::Started(format!("{FILE}: compiling in the background; the last good version keeps running until then"))
            }
            Ok(None) => { self.pending = Some(new); Begun::InFrame }
            Err(e) => {
                let line = format!("{FILE}: {e} (the last good version keeps running)");
                self.error = Some(line.clone());
                Begun::Started(line)
            }
        }
    }

    /// The edit [`Self::begin`] started has compiled (or failed to).
    pub fn ready(&self) -> bool { self.compiling.as_ref().is_some_and(|(_, job)| job.is_ready()) }

    /// Commit the compiled edit with `finish`
    /// (render::Renderer::finish_shader_reload). Returns a log line.
    pub fn finish(&mut self, finish: impl FnOnce(render::ShaderReload) -> Result<bool, String>) -> Option<String> {
        let (new, job) = self.compiling.take()?;
        match finish(job) {
            Ok(_) => {
                render::set_game_surface(&new);
                self.good = new;
                self.error = None;
                Some(format!("{FILE}: compiled"))
            }
            Err(e) => {
                let line = format!("{FILE}: {e} (the last good version keeps running)");
                self.error = Some(line.clone());
                Some(line)
            }
        }
    }

    /// The renderer is about to be rebuilt while an edit waits or compiles:
    /// build it with the last good version, and compile the edit for the
    /// new renderer afterwards (a compile for the old one cannot go in).
    pub fn defer(&mut self) {
        if let Some((new, _)) = self.compiling.take() { self.pending.get_or_insert(new); }
        render::set_game_surface(&self.good);
    }

    /// An edit waits or compiles.
    pub fn busy(&self) -> bool { self.pending.is_some() || self.compiling.is_some() }

    /// Set the current source before the first renderer.
    pub fn install(&self) { render::set_game_surface(self.pending.as_deref().unwrap_or(&self.good)); }
}

pub fn load_style(dir: &std::path::Path) -> Result<render::scene::GameStyle, String> {
    let read = |name| {
        let path = dir.join(name);
        match vfs::read_to_string(&path) {
            Ok(source) => Ok(Some(source)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    };
    let style = render::scene::GameStyle { lighting: read("lighting.wgsl")?, finish: read("finish.wgsl")? };
    style.validate()?;
    Ok(style)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edited() -> (std::path::PathBuf, GameSurface) {
        let dir = std::env::temp_dir().join(format!("game-surface-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = GameSurface::new(&dir);
        assert!(!s.busy());
        std::fs::write(dir.join(FILE), format!("{BUILT_IN}\n// edited\n")).unwrap();
        assert!(s.scan().is_some());
        assert!(s.pending() && s.busy());
        (dir, s)
    }

    #[test]
    fn nothing_for_a_thread_compiles_in_the_frame() {
        let (dir, mut s) = edited();
        assert!(matches!(s.begin(|| Ok(None)), Begun::InFrame));
        // Still waiting, for apply in the frame.
        assert!(s.pending() && !s.ready());
        assert_eq!(s.apply(|| Ok(())).as_deref(), Some("surface.wgsl: compiled"));
        assert!(!s.busy() && s.error.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_start_keeps_the_last_good_version() {
        let (dir, mut s) = edited();
        let Begun::Started(line) = s.begin(|| Err("no".into())) else { panic!("a failure is reported") };
        assert!(line.contains("last good version keeps running"), "{line}");
        assert!(!s.busy() && s.error.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_rebuild_keeps_the_edit_waiting() {
        let (dir, mut s) = edited();
        s.defer();
        assert!(s.pending(), "the edit compiles for the new renderer");
        let _ = std::fs::remove_dir_all(dir);
    }
}
