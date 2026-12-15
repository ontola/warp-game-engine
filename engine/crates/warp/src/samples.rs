//! Recorded sounds a game names in `samples.lock` (TOML, text only, so it
//! lives in git and in Atomic): each `[file.ID]` says where the recording
//! comes from (a dataset row or a URL) and its sha256; each `[[sample]]`
//! cuts a sound out of a file (`from`, `to`, `db`, `loop`). Remote originals are kept outside git: `warp run` (and `warp samples DIR`) fetches
//! missing ones into a cache and checks the hash. Browser shelf games fetch
//! direct HTTPS clips in the background. An offline package can carry
//! them in its `samples/` folder (`warp samples DIR --bundle`). A small pre-edited
//! recording can instead declare its game-relative `path` for offline and web playback.
//!
//! A sample named like a synth patch (`groan`, or variants `groan.1`,
//! `groan.2` ...) replaces that patch once its file is there, so a game
//! sounds the same everywhere, only better once the recordings arrived.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const LOCK: &str = "samples.lock";

#[derive(Deserialize, Default, Debug)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    #[serde(default)]
    pub source: BTreeMap<String, Source>,
    #[serde(default)]
    pub file: BTreeMap<String, File>,
    #[serde(default)]
    pub sample: Vec<Sample>,
}

/// A dataset served by the Hugging Face datasets server: `rows` is its rows
/// endpoint (dataset, config and split in the query); a row's `column` holds
/// the audio, `id_field` the original's id (checked against the file's `id`).
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub rows: String,
    #[serde(default = "audio_column")]
    pub column: String,
    #[serde(default)]
    pub id_field: Option<String>,
    /// The dataset revision the hashes were taken from (informational: the
    /// hash is what decides).
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub about: Option<String>,
}

fn audio_column() -> String { "audio".into() }

#[derive(Clone, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct File {
    /// A cooked recording distributed inside the game, relative to its root.
    #[serde(default)]
    pub path: Option<PathBuf>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub row: Option<u64>,
    #[serde(default)]
    pub id: Option<u64>,
    /// A direct download instead of a dataset row.
    #[serde(default)]
    pub url: Option<String>,
    pub sha256: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    pub license: String,
    /// Where a person finds the original.
    #[serde(default)]
    pub link: Option<String>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub name: String,
    pub file: String,
    #[serde(default)]
    pub from: f32,
    #[serde(default)]
    pub to: Option<f32>,
    /// Gain in dB (to bring recordings to one loudness).
    #[serde(default)]
    pub db: f32,
    /// Plays until stopped; the end crossfades into the start.
    #[serde(default, rename = "loop")]
    pub looping: bool,
}

pub fn read(game: &Path) -> Result<Option<Lock>, String> {
    let path = game.join(LOCK);
    let Ok(text) = vfs::read_to_string(&path) else { return Ok(None) };
    let lock: Lock = toml::from_str(&text).map_err(|e| format!("{LOCK}: {e}"))?;
    for s in &lock.sample {
        if !lock.file.contains_key(&s.file) { return Err(format!("{LOCK}: sample {:?} names file {:?}, which is not listed", s.name, s.file)); }
    }
    for (id, f) in &lock.file {
        if let Some(path) = &f.path {
            if path.as_os_str().is_empty() || path.components().any(|p| !matches!(p, std::path::Component::Normal(_))) {
                return Err(format!("{LOCK}: file {id:?}: path must stay inside the game folder"));
            }
        }
        if f.path.is_none() && f.url.is_none() && f.source.as_ref().is_none_or(|s| !lock.source.contains_key(s)) { return Err(format!("{LOCK}: file {id:?} needs a game-relative `path`, a `url`, or a listed `source`")); }
        if f.path.is_none() && f.url.is_none() && f.row.is_none() { return Err(format!("{LOCK}: file {id:?} needs the dataset `row`")); }
        if f.sha256.len() != 64 || !f.sha256.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(format!("{LOCK}: file {id:?}: sha256 is 64 hex digits")); }
    }
    Ok(Some(lock))
}

/// The user's sample cache (WARP_SAMPLES_CACHE overrides it).
pub fn cache_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("WARP_SAMPLES_CACHE") { return Some(PathBuf::from(d)); }
    directories::ProjectDirs::from("io", "Ontola", "Warp").map(|p| p.cache_dir().join("samples"))
}

/// Where a file is: the game's own `samples/` folder, else the cache.
pub fn find(game: &Path, sha: &str) -> Option<PathBuf> {
    let own = game.join("samples").join(sha);
    if vfs::is_file(&own) { return Some(own); }
    cache_dir().map(|d| d.join(sha)).filter(|p| p.is_file())
}

impl File {
    pub fn find(&self, game: &Path) -> Option<PathBuf> {
        self.path.as_ref().map(|p| game.join(p)).filter(|p| vfs::is_file(p))
            .or_else(|| find(game, &self.sha256))
    }

    pub fn read_clip(&self, path: &Path) -> Result<audio::sfx::Clip, String> {
        audio::sfx::decode_any(&self.read_verified(path)?)
    }

    fn read_verified(&self, path: &Path) -> Result<Vec<u8>, String> {
        let bytes = vfs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.verify(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(bytes)
    }

    fn verify(&self, bytes: &[u8]) -> Result<(), String> {
        let actual = sha256(bytes);
        if actual.eq_ignore_ascii_case(&self.sha256) { return Ok(()); }
        Err(format!("recording differs from the SHA-256 in samples.lock: expected {}, got {actual}", self.sha256))
    }
}

fn sha256(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Download with the system's curl (on Windows 10+, macOS and Linux; it
/// follows the system's proxy and certificates), a few tries.
fn get(url: &str) -> Result<Vec<u8>, String> {
    let mut last = String::new();
    for k in 0..5u64 {
        // A rate limit (429) needs a real pause; other errors a short one.
        if k > 0 { std::thread::sleep(std::time::Duration::from_secs(if last.contains("429") { 15 * k } else { 2 * k })); }
        match std::process::Command::new("curl").args(["-sSfL", "--max-time", "180", url]).output() {
            Ok(o) if o.status.success() => return Ok(o.stdout),
            Ok(o) => last = String::from_utf8_lossy(&o.stderr).trim().to_string(),
            Err(e) => return Err(format!("curl: {e} (warp fetches samples with curl)")),
        }
    }
    Err(last)
}

fn fetch_one(lock: &Lock, f: &File) -> Result<Vec<u8>, String> {
    if let Some(url) = &f.url { return get(url); }
    let src = f.source.as_ref().and_then(|key| lock.source.get(key))
        .ok_or_else(|| format!("packaged recording {:?} is missing", f.path))?;
    let row = f.row.unwrap_or_default();
    let url = format!("{}{}offset={row}&length=1", src.rows, if src.rows.contains('?') { "&" } else { "?" });
    let json: serde_json::Value = serde_json::from_slice(&get(&url)?).map_err(|e| format!("{url}: {e}"))?;
    let r = &json["rows"][0]["row"];
    if let (Some(field), Some(id)) = (&src.id_field, f.id) {
        if r[field.as_str()].as_u64() != Some(id) { return Err(format!("row {row} is no longer {field} {id} (the dataset changed)")); }
    }
    let a = &r[src.column.as_str()];
    let audio = a[0]["src"].as_str().or_else(|| a["src"].as_str()).ok_or_else(|| format!("row {row} has no {} file", src.column))?;
    get(audio)
}

/// Verify every listed recording. Fetch missing remote files into the cache
/// or the game's `samples/` for a bundle. A local `path` already ships as is.
pub fn fetch(game: &Path, into: Option<&Path>, say: &mut dyn FnMut(String)) -> Result<usize, String> {
    fetch_with_cache(game, into, cache_dir().as_deref(), say)
}

fn fetch_with_cache(game: &Path, into: Option<&Path>, cache: Option<&Path>, say: &mut dyn FnMut(String)) -> Result<usize, String> {
    let Some(lock) = read(game)? else { return Ok(0) };
    let samples = game.join("samples");
    let mut errors = Vec::new();
    let mut got = 0;
    for (id, f) in &lock.file {
        // Older packages can contain both the named file and a hash copy.
        // Check the bytes we ship, even when the user's cache is warm.
        let bundled = into.unwrap_or(&samples).join(&f.sha256);
        let mut packaged = false;
        for path in f.path.iter().map(|p| game.join(p)).chain([bundled]) {
            if vfs::is_file(&path) {
                if let Err(e) = f.read_verified(&path) { errors.push(format!("{id}: {e}")); }
                packaged = true;
            }
        }
        if packaged { continue; }
        if let Some(path) = &f.path && f.url.is_none() && f.source.is_none() {
            errors.push(format!("{id}: required recording {} is missing; stage it in the game folder", path.display()));
            continue;
        }
        let cached = cache.map(|d| d.join(&f.sha256)).filter(|p| p.is_file());
        let bytes = match &cached {
            Some(path) => f.read_verified(path),
            None => fetch_one(&lock, f).and_then(|b| f.verify(&b).map(|_| b)),
        };
        match bytes {
            Ok(_) if cached.is_some() && into.is_none() => continue,
            Ok(b) => {
                let dir = into.or(cache).ok_or("no cache directory")?;
                let target = dir.join(&f.sha256);
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                let tmp = dir.join(format!("{}.part", f.sha256));
                std::fs::write(&tmp, &b).and_then(|_| std::fs::rename(&tmp, &target)).map_err(|e| format!("{}: {e}", target.display()))?;
                if let Some(path) = cached {
                    say(format!("samples: copied {id} from {}", path.display()));
                } else {
                    say(format!("samples: fetched {id} ({} kB, {})", b.len() / 1024, f.license));
                }
                got += 1;
            }
            Err(e) => errors.push(format!("{id}: {e}")),
        }
    }
    if errors.is_empty() { Ok(got) } else { Err(format!("samples: {} not fetched: {}", errors.len(), errors.join("; "))) }
}

/// Fetch in the background (a played game: the sounds swap in once here).
pub fn fetch_later(game: &Path) {
    let game = game.to_path_buf();
    let Ok(Some(lock)) = read(&game) else { return };
    if lock.file.values().all(|f| f.find(&game).is_some()) { return; }
    let work = move || {
        if let Err(e) = fetch(&game, None, &mut |l| eprintln!("{l}")) { eprintln!("{e} (the synth versions play instead)"); }
    };
    // The browser uses fetch_hosted instead of curl and a filesystem cache.
    #[cfg(target_arch = "wasm32")]
    drop(work);
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(work);
}

// Only fetch recordings a game uses. A single clip can supply several
// variants or cuts. Local files and offline bundles take precedence.
#[cfg(any(test, target_arch = "wasm32", target_os = "android"))]
fn hosted<'a>(game: &Path, lock: &'a Lock) -> Vec<(&'a str, &'a File, &'a str)> {
    let mut seen = std::collections::BTreeSet::new();
    lock.sample.iter().filter_map(|s| {
        let f = lock.file.get(&s.file)?;
        let url = f.url.as_deref()?;
        if !url.starts_with("https://") || f.find(game).is_some() || !seen.insert(&f.sha256) { return None; }
        Some((s.file.as_str(), f, url))
    }).collect()
}

/// A slow or offline host must never delay entry into the game. The sound
/// bank notices new files on its regular poll, just like native downloads.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(super) fn fetch_hosted(game: &Path) {
    let Ok(Some(lock)) = read(game) else { return };
    let game = game.to_owned();
    app::web::spawn(async move {
        for (id, file, url) in hosted(&game, &lock) {
            match app::web::fetch(url).await {
                Ok(bytes) => match file.verify(&bytes) {
                    Ok(()) => vfs::insert(game.join("samples").join(&file.sha256), bytes),
                    Err(e) => app::web::log(&format!("samples: {id}: {e}")),
                },
                Err(_) => app::web::log(&format!("samples: {id} unavailable, keeping fallback")),
            }
        }
    });
}

/// A CREDITS text for the files (CC0 needs none, but it is kind and lets a
/// person find the originals).
pub fn credits(lock: &Lock) -> String {
    let mut out = String::from("Recorded sounds\n\n");
    for (id, f) in &lock.file {
        out.push_str(&format!("- {}{} ({}){}\n", f.title.as_deref().unwrap_or(id), f.author.as_ref().map(|a| format!(" by {a}")).unwrap_or_default(), f.license, f.link.as_ref().map(|l| format!(", {l}")).unwrap_or_default()));
    }
    out
}

/// Cut, level and fade one sample out of a decoded file.
pub fn cut(all: &[f32], s: &Sample) -> Vec<f32> {
    let sr = audio::SAMPLE_RATE;
    let a = ((s.from.max(0.0) * sr) as usize).min(all.len());
    let b = s.to.map_or(all.len(), |t| ((t * sr) as usize).clamp(a, all.len()));
    let gain = 10f32.powf(s.db / 20.0);
    let mut x: Vec<f32> = all[a..b].iter().map(|v| v * gain).collect();
    let n = x.len();
    if s.looping {
        // Fold the last half second into the start: the loop has no seam.
        let f = ((0.5 * sr) as usize).min(n / 3);
        if f > 0 {
            let tail: Vec<f32> = x[n - f..].to_vec();
            x.truncate(n - f);
            for (k, t) in tail.iter().enumerate() {
                let w = k as f32 / f as f32;
                x[k] = x[k] * (w * std::f32::consts::FRAC_PI_2).sin() + t * (w * std::f32::consts::FRAC_PI_2).cos();
            }
        }
    } else {
        let f = ((0.004 * sr) as usize).min(n / 2);
        for k in 0..f {
            let w = k as f32 / f as f32;
            x[k] *= w;
            x[n - 1 - k] *= w;
        }
    }
    x
}

/// The patch that plays a cut sample: `rate` (1 = as recorded) and `gain`
/// (linear, for beds whose level the game moves).
pub fn patch(name: &str, samples: Arc<[f32]>, looping: bool) -> audio::synth::Patch {
    use audio::synth::{In, Node, Patch, Unit};
    Patch {
        name: name.to_string(),
        nodes: vec![
            Node { unit: Unit::Clip { name: name.to_string(), samples, looping }, inputs: vec![In::P("rate".into())] },
            Node { unit: Unit::Mul, inputs: vec![In::N(0), In::P("gain".into())] },
        ],
        out: 1,
        params: vec![("rate".into(), 1.0), ("gain".into(), 1.0)],
        looping,
        ..Default::default()
    }
}

/// The group a variant belongs to: `groan.2` is one of `groan`.
pub fn group(name: &str) -> &str {
    match name.rsplit_once('.') { Some((g, n)) if !g.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() => g, _ => name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_group_and_loops_have_no_seam() {
        assert_eq!(group("groan.12"), "groan");
        assert_eq!(group("groan"), "groan");
        assert_eq!(group("v1.x"), "v1.x");
        let sr = audio::SAMPLE_RATE as usize;
        let all: Vec<f32> = (0..sr * 3).map(|i| (i as f32 * 0.01).sin()).collect();
        let s = Sample { name: "bed".into(), file: "f".into(), from: 0.5, to: Some(2.5), db: -6.0, looping: true };
        let x = cut(&all, &s);
        assert_eq!(x.len(), sr * 2 - sr / 2);
        let one = Sample { looping: false, ..s };
        let y = cut(&all, &one);
        assert_eq!(y[0], 0.0);
        assert!((y[sr] - all[sr + sr / 2] * 0.501).abs() < 0.01);
    }

    #[test]
    fn required_recordings_ship_once_and_cannot_come_from_the_user_cache() {
        let root = std::env::temp_dir().join(format!("warp-required-audio-{}", std::process::id()));
        let game = root.join("game");
        let cache = root.join("cache");
        let bundle = game.join("samples");
        let clip = game.join("line.ogg");
        let bytes = b"staged recording";
        let hash = sha256(bytes);
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join(&hash), bytes).unwrap();
        std::fs::write(game.join(LOCK), format!(r#"
            [file.line]
            path = "line.ogg"
            sha256 = "{hash}"
            license = "MIT"
        "#)).unwrap();
        let fetch = |into| fetch_with_cache(&game, into, Some(&cache), &mut |_| {});
        for into in [None, Some(bundle.as_path())] {
            assert!(fetch(into).unwrap_err().contains("required recording line.ogg is missing"));
        }
        std::fs::write(&clip, b"wrong").unwrap();
        assert!(fetch(Some(&bundle)).unwrap_err().contains("SHA-256"));
        std::fs::write(&clip, bytes).unwrap();
        assert_eq!(fetch(Some(&bundle)).unwrap(), 0);
        assert!(!bundle.exists());
        // A previous bundle can have a hash copy alongside or instead of the path.
        std::fs::create_dir(&bundle).unwrap();
        std::fs::write(bundle.join(&hash), bytes).unwrap();
        assert_eq!(fetch(Some(&bundle)).unwrap(), 0);
        std::fs::remove_file(clip).unwrap();
        assert_eq!(fetch(Some(&bundle)).unwrap(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn cached_and_bundled_recordings_are_checked_before_reuse() {
        let root = std::env::temp_dir().join(format!("warp-cached-audio-{}", std::process::id()));
        let game = root.join("game");
        let cache = root.join("cache");
        let bundle = game.join("samples");
        let bytes = b"cached recording";
        let hash = sha256(bytes);
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(game.join(LOCK), format!(r#"
            [file.line]
            url = "https://example.org/{hash}.ogg"
            sha256 = "{hash}"
            license = "MIT"
        "#)).unwrap();
        let fetch = |into| fetch_with_cache(&game, into, Some(&cache), &mut |_| {});
        std::fs::write(cache.join(&hash), b"wrong").unwrap();
        for into in [None, Some(bundle.as_path())] {
            assert!(fetch(into).unwrap_err().contains("SHA-256"));
        }
        assert!(!bundle.exists());
        std::fs::write(cache.join(&hash), bytes).unwrap();
        assert_eq!(fetch(None).unwrap(), 0);
        assert_eq!(fetch(Some(&bundle)).unwrap(), 1);
        assert_eq!(std::fs::read(bundle.join(&hash)).unwrap(), bytes);
        std::fs::write(bundle.join(&hash), b"wrong").unwrap();
        assert!(fetch(Some(&bundle)).unwrap_err().contains("SHA-256"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn hosted_clips_are_verified_and_become_playable_after_init() {
        let dir = std::env::temp_dir().join(format!("warp-hosted-audio-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("samples")).unwrap();
        let wav = dir.join("line.wav");
        audio::analysis::write_wav(&wav, 32000, 1, &[0.2; 3200]).unwrap();
        let bytes = std::fs::read(&wav).unwrap();
        let hash = sha256(&bytes);
        std::fs::write(dir.join(LOCK), format!(r#"
            [file.line]
            url = "https://example.org/{hash}.wav"
            sha256 = "{hash}"
            license = "MIT"
            [file.unused]
            url = "https://example.org/unreferenced"
            sha256 = "{unused}"
            license = "MIT"
            [[sample]]
            name = "first"
            file = "line"
            [[sample]]
            name = "second"
            file = "line"
            to = 0.05
        "#, unused = "a".repeat(64))).unwrap();
        let mut lock = read(&dir).unwrap().unwrap();
        lock.file.get_mut("line").unwrap().path = Some("line.wav".into());
        assert!(hosted(&dir, &lock).is_empty());
        lock.file.get_mut("line").unwrap().path = None;
        let pending = hosted(&dir, &lock);
        assert_eq!(pending.len(), 1);
        let (id, file, url) = pending[0];
        assert_eq!(id, "line");
        assert_eq!(url, format!("https://example.org/{hash}.wav"));
        let mut bank = crate::sounds::Bank::new(None).with_samples(&dir);
        bank.scan();
        assert!(!bank.is_sampled("first"));
        assert!(file.verify(b"not the line").is_err());
        file.verify(&bytes).unwrap();
        std::fs::write(dir.join("samples").join(hash), bytes).unwrap();
        assert!(hosted(&dir, &lock).is_empty());
        bank.scan();
        assert!(bank.is_sampled("first") && bank.is_sampled("second"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lock_files_must_be_listed() {
        let dir = std::env::temp_dir().join(format!("warp-samples-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(LOCK), "[[sample]]\nname = \"a\"\nfile = \"missing\"\n").unwrap();
        assert!(read(&dir).unwrap_err().contains("not listed"));
        std::fs::write(dir.join(LOCK), "[file.f]\nurl = \"https://example.org/a.flac\"\nsha256 = \"00\"\nlicense = \"CC0-1.0\"\n").unwrap();
        assert!(read(&dir).unwrap_err().contains("64 hex"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
