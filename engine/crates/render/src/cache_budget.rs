//! Native disk caches are shared by all games. Reclaim space off the render
//! and texture worker threads, including on the first fully warm launch.
use std::{
    fs,
    io::{self, Read},
    path::Path,
    sync::{OnceLock, mpsc},
    time::Duration,
};

const MIB: u64 = 1024 * 1024;
// Shared by every game. Warp Theft Auto alone keeps about 1 GB of BC7
// blocks; at 1.5 GB (and mips beside the blocks) its starts evicted each
// other and rebuilt every layer (20 December 2026).
pub(crate) static TEXTURES: Budget = Budget::new("mips", 6 * 1024 * MIB);
// One blob per program (pipeline_cache.rs), each at most 128 MB.
pub(crate) static PIPELINES: Budget = Budget::new("wgpu-cache", 1536 * MIB);

pub(crate) struct Budget {
    extension: &'static str,
    limit: u64,
    worker: OnceLock<Option<mpsc::Sender<u64>>>,
}

impl Budget {
    const fn new(extension: &'static str, limit: u64) -> Self {
        Self {
            extension,
            limit,
            worker: OnceLock::new(),
        }
    }

    // Called only for Warp's own default directories. Explicit developer
    // overrides may contain fixtures or unrelated files and stay unmanaged.
    pub fn start(&'static self, directory: &Path) {
        self.worker.get_or_init(|| {
            let dir = directory.to_owned();
            let (send, receive) = mpsc::channel();
            std::thread::Builder::new()
                .name(format!("warp-{}", self.extension))
                .spawn(move || self.maintain(&dir, receive))
                .ok()?;
            Some(send)
        });
    }

    pub fn published(&self, bytes: u64) {
        if let Some(Some(worker)) = self.worker.get() {
            let _ = worker.send(bytes);
        }
    }

    fn maintain(&self, directory: &Path, updates: mpsc::Receiver<u64>) {
        let sweep = || self.trim(directory).unwrap_or(self.limit / 8);
        let mut free = sweep();
        while let Ok(mut written) = updates.recv() {
            loop {
                // A burst of parallel writes needs one listing, not one per mip.
                for bytes in updates.try_iter() {
                    written = written.saturating_add(bytes);
                }
                if written >= free {
                    free = sweep();
                } else {
                    free -= written;
                }
                match updates.recv_timeout(Duration::from_secs(1)) {
                    Ok(bytes) => written = bytes,
                    Err(_) => {
                        // Account for replacements and other game processes.
                        free = sweep();
                        break;
                    }
                }
            }
        }
    }

    fn trim(&self, directory: &Path) -> io::Result<u64> {
        let meta = fs::symlink_metadata(directory)?;
        if !meta.is_dir() || linked(&meta) {
            return Ok(self.limit);
        }
        let mut entries = Vec::new();
        let mut total = 0u64;
        for item in fs::read_dir(directory)?.flatten() {
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) != Some(self.extension) {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.len() != 64 || !name.bytes().all(|c| c.is_ascii_hexdigit()) {
                continue;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            if !meta.is_file() || linked(&meta) {
                continue;
            }
            let Ok(time) = meta.modified() else {
                continue;
            };
            total = total.saturating_add(meta.len());
            entries.push((time, path, meta.len()));
        }
        if total > self.limit {
            // Leave room for a batch of new textures before the next trim.
            entries.sort_unstable();
            for (time, path, size) in entries {
                if total <= self.limit - self.limit / 8 {
                    break;
                }
                // A concurrent writer may already have replaced this blob.
                match fs::symlink_metadata(&path) {
                    Ok(m)
                        if m.is_file()
                            && !linked(&m)
                            && m.len() == size
                            && m.modified().ok() == Some(time)
                            && self.owned(&path) =>
                    {
                        if fs::remove_file(path).is_err() {
                            continue;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    _ => continue,
                }
                total = total.saturating_sub(size);
            }
        }
        Ok(self.limit.saturating_sub(total))
    }

    fn owned(&self, path: &Path) -> bool {
        let mut prefix = [0; 40];
        if fs::File::open(path)
            .and_then(|mut file| file.read_exact(&mut prefix))
            .is_err()
        {
            return false;
        }
        let magic = &prefix[..8];
        let expected = match self.extension {
            "mips" => magic == b"WRPMIP01" || magic == b"WRPBLK01",
            "wgpu-cache" => magic == b"WRPPIP01",
            _ => false,
        };
        let key: String = prefix[8..].iter().map(|b| format!("{b:02x}")).collect();
        expected && path.file_stem().is_some_and(|s| s == key.as_str())
    }
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "warp-budget-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn write(&self, id: u8, magic: &[u8; 8], extension: &str) -> PathBuf {
            let path = self
                .0
                .join(format!("{}.{extension}", format!("{id:02x}").repeat(32)));
            fs::write(&path, [magic.as_slice(), &[id; 32], &[0; 60]].concat()).unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000 + id as u64))
                .unwrap();
            path
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    #[test]
    fn trims_oldest_mips_and_blocks_without_touching_other_data() {
        let dir = Dir::new();
        let budget = Budget::new("mips", 350);
        let old = dir.write(1, b"WRPMIP01", "mips");
        let block = dir.write(2, b"WRPBLK01", "mips");
        let fresh = dir.write(3, b"WRPMIP01", "mips");
        let other = dir.write(4, b"WRPPIP01", "wgpu-cache");
        let temp = dir.write(5, b"WRPMIP01", "tmp");
        let extra = dir.0.join("personal.mips");
        fs::write(&extra, [1; 1000]).unwrap();
        assert_eq!(budget.trim(&dir.0).unwrap(), 50);
        let unrelated = dir.write(0, b"notwarp!", "mips");
        budget.trim(&dir.0).unwrap();
        assert!(!old.exists());
        assert!(
            [block, fresh, other, temp, extra, unrelated]
                .iter()
                .all(|p| p.exists())
        );
    }
    #[test]
    fn worker_handles_existing_excess_and_new_publications() {
        let dir = Dir::new();
        let budget = Budget::new("wgpu-cache", 240);
        let first = dir.write(1, b"WRPPIP01", "wgpu-cache");
        let next = dir.write(2, b"WRPPIP01", "wgpu-cache");
        let newest = dir.write(3, b"WRPPIP01", "wgpu-cache");
        let (tx, rx) = mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| budget.maintain(&dir.0, rx));
            for _ in 0..200 {
                if !first.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!first.exists() && next.exists());
            dir.write(4, b"WRPPIP01", "wgpu-cache");
            tx.send(100).unwrap();
            drop(tx);
        });
        assert!(!next.exists() && newest.exists());
    }
}
