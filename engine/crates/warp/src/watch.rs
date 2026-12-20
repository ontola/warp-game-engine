//! Notices edits to a game's files off the tick. Checking every script,
//! sound patch and folder for a change means one file-system call per
//! entry: well under a millisecond on Linux, but tens of milliseconds on a
//! Windows machine with a virus scanner, a hitch every quarter second if
//! the tick did it. A thread walks the folders instead and the tick only
//! reloads ([`crate::LuaGame::reload`]) once something changed.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// How often the thread looks: about as often as the tick used to.
const EVERY: Duration = Duration::from_millis(250);

pub(crate) struct Watch {
    changed: Arc<AtomicBool>,
    dirs: Arc<Mutex<Vec<PathBuf>>>,
    /// No thread could start: every check looks at the files itself.
    always: bool,
}

impl Watch {
    /// Start watching `dirs`, recursively. The thread ends with the watch.
    /// The first [`Watch::take`] says changed, so the files are read once
    /// where the thread has not looked yet.
    pub(crate) fn new(dirs: Vec<PathBuf>) -> Self {
        let changed = Arc::new(AtomicBool::new(true));
        let dirs = Arc::new(Mutex::new(dirs));
        let (flag, list) = (Arc::downgrade(&changed), Arc::downgrade(&dirs));
        let spawned = std::thread::Builder::new().name("warp file watch".into()).spawn(move || {
            let mut last = None;
            loop {
                let Some(list) = list.upgrade() else { return };
                let dirs = list.lock().unwrap().clone();
                drop(list);
                let now = fingerprint(&dirs);
                let Some(flag) = flag.upgrade() else { return };
                if last.is_some_and(|l| l != now) { flag.store(true, Ordering::Release); }
                drop(flag);
                last = Some(now);
                std::thread::sleep(EVERY);
            }
        });
        Watch { changed, dirs, always: spawned.is_err() }
    }

    /// Watch these folders from now on (a mods folder switched on later).
    pub(crate) fn set_dirs(&self, dirs: Vec<PathBuf>) {
        let mut d = self.dirs.lock().unwrap();
        if *d != dirs {
            *d = dirs;
            self.changed.store(true, Ordering::Release);
        }
    }

    /// Whether anything changed since the last call.
    pub(crate) fn take(&self) -> bool { self.changed.swap(false, Ordering::AcqRel) || self.always }
}

/// One number for every entry under `dirs`: its path, kind, size and
/// modification time. Any edit, new file or removal changes it.
fn fingerprint(dirs: &[PathBuf]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |bytes: &[u8]| for &b in bytes { h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3); };
    for dir in dirs { walk(dir, &mut mix); }
    h
}

fn walk(dir: &Path, mix: &mut impl FnMut(&[u8])) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let Ok(meta) = e.metadata() else { continue };
        mix(e.file_name().as_encoded_bytes());
        if meta.is_dir() {
            mix(b"/");
            walk(&e.path(), mix);
            mix(b"..");
            continue;
        }
        mix(&meta.len().to_le_bytes());
        let t = meta.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).unwrap_or_default();
        mix(&t.as_nanos().to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_an_edit_and_a_new_file() {
        let dir = std::env::temp_dir().join(format!("warp-watch-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.luau"), "return 1").unwrap();
        let before = fingerprint(std::slice::from_ref(&dir));
        assert_eq!(before, fingerprint(std::slice::from_ref(&dir)));
        std::fs::write(dir.join("a.luau"), "return 22").unwrap();
        let edited = fingerprint(std::slice::from_ref(&dir));
        assert_ne!(before, edited);
        std::fs::write(dir.join("sub/b.luau"), "").unwrap();
        assert_ne!(edited, fingerprint(std::slice::from_ref(&dir)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
