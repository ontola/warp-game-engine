//! The Quest app: unpack what the game reads, then play until the session ends.
use std::path::PathBuf;

#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_tag("WarpXR").with_max_level(log::LevelFilter::Info));
    stderr_to_log();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<(), String> {
        let root = install_assets(&app)?;
        warp_xr::run(app, move || {
            let mut game = crate::new_game(&root, None, false, true)?;
            game.open_sound();
            Ok(crate::game::xr::VrGame::new(game))
        }).map_err(|e| format!("{e:#}"))
    }));
    match result { Ok(Ok(())) => {}, Ok(Err(e)) => log::error!("Warp XR stopped: {e}"), Err(_) => log::error!("Warp XR panicked; inspect logcat") }
}

/// The game and the renderer say how they fare on stderr, which Android
/// throws away: one thread reads it and logs every line.
fn stderr_to_log() {
    use std::io::BufRead;
    use std::os::fd::{AsRawFd, FromRawFd};
    let mut ends = [0i32; 2];
    unsafe extern "C" { fn pipe(ends: *mut i32) -> i32; fn dup2(from: i32, to: i32) -> i32; }
    // Both ends live as long as the process.
    if unsafe { pipe(ends.as_mut_ptr()) } != 0 { return; }
    unsafe { dup2(ends[1], std::io::stderr().as_raw_fd()); }
    let read = unsafe { std::fs::File::from_raw_fd(ends[0]) };
    std::thread::spawn(move || for line in std::io::BufReader::new(read).lines().map_while(Result::ok) { log::info!("{line}"); });
}

fn install_assets(app: &android_activity::AndroidApp) -> Result<PathBuf, String> {
    use std::io::Read;
    let root = app.internal_data_path().ok_or("Android internal data path missing")?.join("rotorwash");
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let mut asset = app.asset_manager().open(c"rotorwash.zip").ok_or("APK missing Chopper Duo's assets")?;
    let mut bytes = Vec::new();
    asset.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    zip.extract(&root).map_err(|e| e.to_string())?;
    // Before any other thread starts: where the menu's settings and the
    // compiled pipelines are kept.
    unsafe {
        std::env::set_var("KERN_PIPELINE_CACHE_DIR", root.join("pipeline-cache"));
        std::env::set_var("HOME", &root);
    }
    std::env::set_current_dir(&root).map_err(|e| e.to_string())?;
    Ok(root)
}
