//! The PC host: the same OpenXR session as the Quest's, on whatever runtime
//! the PC has (Virtual Desktop, Quest Link, SteamVR, WMR). The game draws
//! with the full renderer into its own texture; both eyes are copied into
//! the runtime's images ([`Present::Copy`]).
use crate::{Game, session::{self, Present}};
use openxr as xr;
use std::sync::{Arc, atomic::AtomicBool};

struct Stderr;
impl log::Log for Stderr {
    fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Info }
    fn log(&self, r: &log::Record) { if self.enabled(r.metadata()) { eprintln!("[xr] {}", r.args()); } }
    fn flush(&self) {}
}
static LOGGER: Stderr = Stderr;

/// Run `game` in the PC's OpenXR runtime until the headset session ends.
/// The OpenXR loader (`openxr_loader.dll` on Windows, `libopenxr_loader.so`
/// on Linux) is looked for beside the executable, then by the system's
/// library search; `WARP_OPENXR_LOADER` names another file.
pub fn run_desktop(game: impl Game, scale: f32) -> Result<(), String> {
    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Info));
    let entry = unsafe {
        let named = std::env::var_os("WARP_OPENXR_LOADER").map(std::path::PathBuf::from);
        let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(if cfg!(windows) { "openxr_loader.dll" } else { "libopenxr_loader.so" })));
        match named.or(beside.filter(|p| p.exists())) {
            Some(path) => xr::Entry::load_from(&path, &()),
            None => xr::Entry::load(&()),
        }
    }.map_err(|e| format!("OpenXR loader not found ({e}): put openxr_loader.dll beside the executable or set WARP_OPENXR_LOADER"))?;
    session::run(entry, &(), game, Arc::new(AtomicBool::new(false)), Present::Copy { scale }).map_err(|e| format!("{e:#}"))
}
