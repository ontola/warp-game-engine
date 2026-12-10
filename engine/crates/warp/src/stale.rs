//! Is this `warp` older than the engine it was built from?
//!
//! A checkout's Luau games follow its engine: a script that calls an API added
//! after the runtime was built fails with a bare "attempt to call a nil value".
//! When `warp` runs from `<repo>/target/<profile>/` and an engine source in
//! `<repo>/engine` is newer than the executable, the runtime is stale, and the
//! error list says so, so the fix (rebuild warp) is on screen next to the
//! script error instead of hours of guessing (Mancave, 2026-12-04).

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod native {
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;
    use std::time::SystemTime;

    static NOTE: OnceLock<Option<String>> = OnceLock::new();

    /// Start looking in the background; `note` answers once it is done.
    pub fn check_later() {
        if NOTE.get().is_some() { return; }
        let _ = std::thread::Builder::new().name("warp-stale".into()).spawn(|| {
            let note = std::env::current_exe().ok().and_then(|exe| stale(&exe));
            if let Some(n) = &note { eprintln!("warp: {n}"); }
            let _ = NOTE.set(note);
        });
    }

    pub fn note() -> Option<String> { NOTE.get().cloned().flatten() }

    /// The note for `exe`, if it sits in a checkout whose engine changed
    /// after it was built.
    pub fn stale(exe: &Path) -> Option<String> {
        let built = std::fs::metadata(exe).and_then(|m| m.modified()).ok()?;
        let repo = exe.ancestors().find(|a| a.file_name().is_some_and(|n| n == "target"))?.parent()?;
        let engine = repo.join("engine");
        if !engine.is_dir() { return None; }
        let (newest, at) = newest_source(&engine)?;
        if at <= built { return None; }
        let mins = at.duration_since(built).map(|d| d.as_secs() / 60).unwrap_or(0);
        let rel = newest.strip_prefix(repo).unwrap_or(&newest).display().to_string().replace('\\', "/");
        Some(format!(
            "this warp is older than the engine in {} ({rel} changed {mins} min after the build): Luau games there may call APIs it lacks. Rebuild: cargo build --release -p warp",
            repo.display()
        ))
    }

    fn newest_source(dir: &Path) -> Option<(PathBuf, SystemTime)> {
        let mut best: Option<(PathBuf, SystemTime)> = None;
        let mut todo = vec![dir.to_path_buf()];
        while let Some(d) = todo.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else { continue };
            for e in entries.flatten() {
                let p = e.path();
                let Ok(kind) = e.file_type() else { continue };
                if kind.is_dir() {
                    let name = e.file_name();
                    if name != "target" && !name.to_string_lossy().starts_with('.') { todo.push(p); }
                } else if p.extension().is_some_and(|x| x == "rs") || p.file_name().is_some_and(|n| n == "Cargo.toml") {
                    let Ok(at) = e.metadata().and_then(|m| m.modified()) else { continue };
                    if best.as_ref().is_none_or(|(_, b)| at > *b) { best = Some((p, at)); }
                }
            }
        }
        best
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub use native::{check_later, note, stale};

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub fn check_later() {}
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub fn note() -> Option<String> { None }

#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
mod tests {
    use std::time::{Duration, SystemTime};

    fn touch(p: &std::path::Path, at: SystemTime) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "").unwrap();
        std::fs::File::options().write(true).open(p).unwrap().set_modified(at).unwrap();
    }

    #[test]
    fn a_runtime_older_than_its_engine_says_so() {
        let root = std::env::temp_dir().join(format!("warp-stale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let now = SystemTime::now();
        let exe = root.join("target/release/warp.exe");
        touch(&exe, now - Duration::from_secs(3600));
        touch(&root.join("engine/crates/warp/src/api.rs"), now - Duration::from_secs(7200));
        assert_eq!(super::stale(&exe), None);
        touch(&root.join("engine/crates/warp/src/api.rs"), now);
        let note = super::stale(&exe).expect("stale");
        assert!(note.contains("engine/crates/warp/src/api.rs") && note.contains("60 min"), "{note}");
        // Not in a checkout: nothing to say.
        let lone = root.join("bin/warp.exe");
        touch(&lone, now - Duration::from_secs(3600));
        assert_eq!(super::stale(&lone), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
