//! The pipeline log: one JSON line for every shader module and pipeline a
//! device makes (`KERN_PIPELINE_LOG=<path>` appends them to that file; a
//! browser has no environment and calls [`collect`], then [`take`]). It
//! answers which pipelines two games share: equal (module text, entry point,
//! override constants) is what a browser's shader caches and Warp's own memo
//! (vendor/wgpu webgpu.rs) can reuse. `engine/tools/shader-share-report.py`
//! reads it.
//!
//! It hooks `wgpu::Device` itself ([`wgpu::set_create_hook`]), so every call
//! site in every crate is covered. Without the switch no hook is installed and
//! a create call costs one atomic load more.
//!
//! Lines (all hashes are FNV-1a 64 in hex, stable across runs and machines):
//! - `{"kind":"module","label","module","bytes","ms"}`: `module` hashes the WGSL text.
//! - `{"kind":"compute","label","module","module_label","entry","constants","constants_hash","ms"}`
//! - `{"kind":"render", ... same, plus "fragment_module","fragment_entry","fragment_constants"}`
//! - `{"kind":"mark","name"}` from [`mark`].
//!
//! Natively each distinct module's WGSL is also written once to
//! `<path>.modules/HASH.wgsl`, to diff two games' modules.
//!
//! `constants` is the override constants sorted by name (`A=1,B=0`); a name
//! given twice keeps its last value, as wgpu does. `ms` is the CPU time of the
//! create call on the calling thread: on Vulkan that is the driver's compile,
//! in a browser only the call (the GPU process compiles later), and on
//! lavapipe a software compile, not a GPU's.

use std::{collections::HashMap, fmt::Write as _, io::Write as _, sync::{Mutex, atomic::{AtomicBool, Ordering}}};
use web_time::Instant;

struct Hook;
static INSTALLED: AtomicBool = AtomicBool::new(false);
static MEMORY: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<Option<State>> = Mutex::new(None);

struct Module { hash: u64, label: String }
struct State {
    start: Instant,
    seq: u64,
    modules: HashMap<wgpu::ShaderModule, Module>,
    lines: Vec<String>,
    file: Option<std::fs::File>,
    /// `<log>.modules/`: each distinct module's WGSL once, as `HASH.wgsl`.
    texts: Option<std::path::PathBuf>,
}

/// Install the hook if `KERN_PIPELINE_LOG` names a file (or [`collect`] is
/// on). Called before each device is made; cheap after the first time.
pub(crate) fn install_from_env() {
    if INSTALLED.load(Ordering::Relaxed) { return; }
    let Some(path) = crate::switches::PIPELINE_LOG.get().filter(|p| !p.is_empty()) else { return; };
    match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => {
            install(Some(file));
            let texts = std::path::PathBuf::from(format!("{path}.modules"));
            if std::fs::create_dir_all(&texts).is_ok() {
                if let Some(s) = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { s.texts = Some(texts); }
            }
        }
        Err(error) => eprintln!("pipeline log: cannot open {path}: {error}"),
    }
}

/// Keep the lines in memory for [`take`] (a browser: no files, no
/// environment). Off again stops recording; the hook stays installed.
pub fn collect(on: bool) {
    MEMORY.store(on, Ordering::Relaxed);
    if on { install(None); }
}

/// The lines recorded in memory since the last call, one JSON object each.
pub fn take() -> Vec<String> {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(|s| std::mem::take(&mut s.lines)).unwrap_or_default()
}

/// A `{"kind":"mark"}` line, to tell apart what came before and after (the
/// room, then a game, in one browser session).
pub fn mark(name: &str) {
    record(|line| { write!(line, "\"kind\":\"mark\",\"name\":{}", json(name)).unwrap(); });
}

fn install(file: Option<std::fs::File>) {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    match state.as_mut() {
        Some(s) => { if s.file.is_none() { s.file = file; } }
        None => *state = Some(State { start: Instant::now(), seq: 0, modules: HashMap::new(), lines: Vec::new(), file, texts: None }),
    }
    if !INSTALLED.swap(true, Ordering::Relaxed) { wgpu::set_create_hook(&Hook); }
}

fn record(body: impl FnOnce(&mut String)) {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(state) = guard.as_mut() else { return };
    let memory = MEMORY.load(Ordering::Relaxed);
    if state.file.is_none() && !memory { return; }
    state.seq += 1;
    let mut line = format!("{{\"seq\":{},\"t_ms\":{:.3},", state.seq, state.start.elapsed().as_secs_f64() * 1000.0);
    body(&mut line);
    line.push('}');
    if let Some(file) = state.file.as_mut() { let _ = writeln!(file, "{line}"); }
    if memory { state.lines.push(line); }
}

/// FNV-1a 64: stable across runs, platforms and Rust versions.
pub(crate) fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// Constants sorted by name, last value of a repeated name winning.
pub(crate) fn constants_text(constants: &[(&str, f64)]) -> String {
    let mut map = std::collections::BTreeMap::new();
    for (name, value) in constants { map.insert(*name, *value); }
    map.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(",")
}

fn json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => { write!(out, "\\u{:04x}", c as u32).unwrap(); }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn module_fields(line: &mut String, prefix: &str, module: &wgpu::ShaderModule, entry: Option<&str>, constants: &[(&str, f64)]) {
    let (hash, label) = module_info(module);
    let constants = constants_text(constants);
    write!(line, ",\"{prefix}module\":\"{hash}\",\"{prefix}module_label\":{},\"{prefix}entry\":{},\"{prefix}constants\":{},\"{prefix}constants_hash\":\"{:016x}\"",
        json(&label), json(entry.unwrap_or("")), json(&constants), fnv(constants.as_bytes())).unwrap();
}

/// The hash and label [`Hook::shader_module`] noted for `module`.
fn module_info(module: &wgpu::ShaderModule) -> (String, String) {
    let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    match guard.as_ref().and_then(|s| s.modules.get(module)) {
        Some(m) => (format!("{:016x}", m.hash), m.label.clone()),
        None => ("unknown".into(), String::new()),
    }
}

fn enabled() -> bool {
    MEMORY.load(Ordering::Relaxed) || STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.file.is_some())
}

impl wgpu::CreateHook for Hook {
    fn now_ms(&self) -> f64 { thread_local! { static START: Instant = Instant::now(); } START.with(|s| s.elapsed().as_secs_f64() * 1000.0) }

    fn shader_module(&self, desc: &wgpu::ShaderModuleDescriptor<'_>, module: &wgpu::ShaderModule, ms: f64) {
        if !enabled() { return; }
        let (hash, bytes) = match &desc.source {
            wgpu::ShaderSource::Wgsl(text) => (fnv(text.as_bytes()), text.len()),
            _ => (0, 0),
        };
        let label = desc.label.unwrap_or("").to_owned();
        if let Some(state) = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            state.modules.insert(module.clone(), Module { hash, label: label.clone() });
            if let (Some(dir), wgpu::ShaderSource::Wgsl(text)) = (&state.texts, &desc.source) {
                let file = dir.join(format!("{hash:016x}.wgsl"));
                if !file.exists() { let _ = std::fs::write(file, text.as_bytes()); }
            }
        }
        record(|line| { write!(line, "\"kind\":\"module\",\"label\":{},\"module\":\"{hash:016x}\",\"bytes\":{bytes},\"ms\":{ms:.3}", json(&label)).unwrap(); });
    }

    fn compute_pipeline(&self, desc: &wgpu::ComputePipelineDescriptor<'_>, ms: f64) {
        if !enabled() { return; }
        let mut fields = String::new();
        module_fields(&mut fields, "", desc.module, desc.entry_point, desc.compilation_options.constants);
        record(|line| { write!(line, "\"kind\":\"compute\",\"label\":{}{fields},\"ms\":{ms:.3}", json(desc.label.unwrap_or(""))).unwrap(); });
    }

    fn render_pipeline(&self, desc: &wgpu::RenderPipelineDescriptor<'_>, ms: f64) {
        if !enabled() { return; }
        let mut fields = String::new();
        module_fields(&mut fields, "", desc.vertex.module, desc.vertex.entry_point, desc.vertex.compilation_options.constants);
        if let Some(f) = &desc.fragment {
            module_fields(&mut fields, "fragment_", f.module, f.entry_point, f.compilation_options.constants);
        }
        record(|line| { write!(line, "\"kind\":\"render\",\"label\":{}{fields},\"ms\":{ms:.3}", json(desc.label.unwrap_or(""))).unwrap(); });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_constants_are_stable() {
        // FNV-1a 64 test vectors: the report compares hashes across runs.
        assert_eq!(fnv(b""), 0xcbf29ce484222325);
        assert_eq!(fnv(b"a"), 0xaf63dc4c8601ec8c);
        assert_eq!(constants_text(&[("B", 1.0), ("A", 0.5), ("B", 2.0)]), "A=0.5,B=2");
        assert_eq!(json("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
    }
}
