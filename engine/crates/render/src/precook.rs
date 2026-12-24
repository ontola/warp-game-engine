//! Heavy, pure steps of a build computed ahead, somewhere else.
//!
//! A game's build (its people, their meshes) is one long synchronous call.
//! In a browser that holds the page still. Instead, run parts of the same
//! code in background workers with [`record`]: every [`step`] inside a
//! [`scope`] leaves its result behind as bytes. [`keep`] those bytes where
//! the real build runs; the steps then take the stored result instead of
//! computing it. A build nothing was kept for computes as always, so only
//! the time differs, never the outcome.
//!
//! A scope's key must name everything its steps depend on (seed, slot,
//! colours, quality). Steps are taken in order; a step's name should carry
//! the sizes of its input, so a build that turns out to differ computes
//! from there instead of taking another mesh.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};

type Steps = VecDeque<(String, Vec<u8>)>;

/// Kept scopes, for a build on any thread. Taken by the first scope that
/// asks: a match is built once.
static KEPT: LazyLock<Mutex<HashMap<String, Steps>>> = LazyLock::new(Default::default);

enum Mode { Record(Steps), Play(Steps) }

thread_local! {
    static RECORDING: RefCell<Option<Vec<(String, Steps)>>> = const { RefCell::new(None) };
    static SCOPE: RefCell<Option<Mode>> = const { RefCell::new(None) };
}

/// Run `f`; the answer holds the steps of every [`scope`] it entered.
pub fn record(f: impl FnOnce()) -> Vec<u8> {
    let before = RECORDING.with_borrow_mut(|r| r.replace(Vec::new()));
    f();
    let scopes = RECORDING.with_borrow_mut(|r| std::mem::replace(r, before)).unwrap_or_default();
    postcard::to_allocvec(&scopes.into_iter().map(|(key, steps)| (key, steps.into_iter().map(|(what, bytes)| (what, Bytes(bytes))).collect())).collect::<Vec<(String, Vec<(String, Bytes)>)>>()).expect("steps encode")
}

/// Keep what [`record`] gave for the next build here.
pub fn keep(recorded: &[u8]) -> Result<(), String> {
    let scopes: Vec<(String, Vec<(String, Bytes)>)> = postcard::from_bytes(recorded).map_err(|e| format!("precook: {e}"))?;
    KEPT.lock().unwrap().extend(scopes.into_iter().map(|(key, steps)| (key, steps.into_iter().map(|(what, b)| (what, b.0)).collect())));
    Ok(())
}

/// Forget what no scope took whose key starts with `prefix`.
pub fn forget(prefix: &str) { KEPT.lock().unwrap().retain(|key, _| !key.starts_with(prefix)); }

/// Whether something is kept whose key starts with `prefix`.
pub fn left(prefix: &str) -> bool { KEPT.lock().unwrap().keys().any(|key| key.starts_with(prefix)) }

/// `f`, with its [`step`]s recorded, or taken from what was kept for `key`.
pub fn scope<R>(key: &str, f: impl FnOnce() -> R) -> R {
    let mode = if RECORDING.with_borrow(|r| r.is_some()) { Some(Mode::Record(Default::default())) }
        else { KEPT.lock().unwrap().remove(key).map(Mode::Play) };
    let before = SCOPE.replace(mode);
    let result = f();
    if let Some(Mode::Record(steps)) = SCOPE.replace(before) {
        RECORDING.with_borrow_mut(|r| if let Some(r) = r { r.push((key.to_string(), steps)); });
    }
    result
}

/// One heavy pure computation. Outside a [`scope`] this is just `make()`.
pub fn step<T: Serialize + DeserializeOwned>(what: &str, make: impl FnOnce() -> T) -> T {
    enum Found { Nothing, Record, Bytes(Vec<u8>) }
    // Out of the cell first: `make` may have steps of its own.
    let found = SCOPE.with_borrow_mut(|scope| match scope {
        None => Found::Nothing,
        Some(Mode::Record(_)) => Found::Record,
        Some(Mode::Play(steps)) => match steps.pop_front() {
            Some((name, bytes)) if name == what => Found::Bytes(bytes),
            // Not the build that was recorded: compute from here on.
            _ => { *scope = None; Found::Nothing }
        },
    });
    match found {
        Found::Nothing => make(),
        Found::Record => {
            let outer = SCOPE.take();
            let value = make();
            SCOPE.set(outer);
            let bytes = postcard::to_allocvec(&value).expect("a step encodes");
            SCOPE.with_borrow_mut(|scope| if let Some(Mode::Record(steps)) = scope { steps.push_back((what.to_string(), bytes)); });
            value
        }
        Found::Bytes(bytes) => postcard::from_bytes(&bytes).unwrap_or_else(|_| { SCOPE.set(None); make() }),
    }
}

/// Bytes serde moves in one piece.
pub struct Bytes(pub Vec<u8>);

impl Serialize for Bytes {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.serialize_bytes(&self.0) }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Bytes;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("bytes") }
            fn visit_bytes<E>(self, b: &[u8]) -> Result<Bytes, E> { Ok(Bytes(b.to_vec())) }
        }
        d.deserialize_bytes(V)
    }
}

/// [`step`] for plain data (vertices, strand points), moved as raw bytes.
pub fn step_pod<T: bytemuck::Pod>(what: &str, make: impl FnOnce() -> Vec<T>) -> Vec<T> {
    let mut made = None;
    let bytes = step(what, || { let v = made.insert(make()); Bytes(if recording() { bytemuck::cast_slice(v).to_vec() } else { Vec::new() }) });
    made.unwrap_or_else(|| bytemuck::pod_collect_to_vec(&bytes.0))
}

/// [`step`] for pictures of one size each.
pub fn step_images<const N: usize>(what: &str, make: impl FnOnce() -> [image::RgbaImage; N]) -> [image::RgbaImage; N] {
    let mut made = None;
    let parts: Vec<(u32, u32, Bytes)> = step(what, || made.insert(make()).iter().map(|i| (i.width(), i.height(), Bytes(if recording() { i.as_raw().clone() } else { Vec::new() }))).collect());
    made.unwrap_or_else(|| {
        let mut parts = parts.into_iter();
        std::array::from_fn(|_| parts.next().and_then(|(w, h, b)| image::RgbaImage::from_raw(w, h, b.0)).expect("a recorded picture"))
    })
}

/// [`step`] for one picture that may not decode.
pub fn step_picture(what: &str, make: impl FnOnce() -> Result<image::RgbaImage, String>) -> Result<image::RgbaImage, String> {
    let mut made = None;
    let kept: Result<(u32, u32, Bytes), String> = step(what, || match make() {
        Ok(i) => { let i = made.insert(i); Ok((i.width(), i.height(), Bytes(if recording() { i.as_raw().clone() } else { Vec::new() }))) }
        Err(e) => Err(e),
    });
    let (w, h, bytes) = kept?;
    match made {
        Some(i) => Ok(i),
        None => image::RgbaImage::from_raw(w, h, bytes.0).ok_or_else(|| "a recorded picture has another size".into()),
    }
}

/// [`step`] for pictures that may be missing or not decode.
pub fn step_pictures(what: &str, make: impl FnOnce() -> Result<Vec<Option<image::RgbaImage>>, String>) -> Result<Vec<Option<image::RgbaImage>>, String> {
    let mut made = None;
    let kept: Result<Vec<Option<(u32, u32, Bytes)>>, String> = step(what, || {
        let pictures = made.insert(make()?);
        Ok(pictures.iter().map(|i| i.as_ref().map(|i| (i.width(), i.height(), Bytes(if recording() { i.as_raw().clone() } else { Vec::new() })))).collect())
    });
    let kept = kept?;
    if let Some(made) = made { return Ok(made); }
    kept.into_iter().map(|p| p.map(|(w, h, b)| image::RgbaImage::from_raw(w, h, b.0).ok_or_else(|| "a recorded picture has another size".to_string())).transpose()).collect()
}

/// Whether [`record`] is running on this thread.
pub fn recording() -> bool { RECORDING.with_borrow(|r| r.is_some()) }

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn build(made: &Cell<u32>, key: &str) -> (Vec<u32>, Vec<[f32; 2]>, String) {
        let make = |v: u32| { made.set(made.get() + 1); v };
        scope(key, || (step("numbers", || vec![make(3), 4]), step_pod("points", || vec![[make(1) as f32, f32::INFINITY]]), step("name", || format!("n{}", make(7)))))
    }

    #[test]
    fn a_kept_build_computes_nothing_and_is_the_same() {
        let made = Cell::new(0);
        let plain = build(&made, "t1/a");
        assert_eq!(made.replace(0), 3);
        let bytes = record(|| { build(&made, "t1/a"); });
        assert_eq!(made.replace(0), 3);
        keep(&bytes).unwrap();
        assert_eq!(build(&made, "t1/a"), plain);
        assert_eq!(made.get(), 0);
        // Once: the next build computes, as does another key.
        assert_eq!(build(&made, "t1/a"), plain);
        assert_eq!(made.replace(0), 3);
        keep(&bytes).unwrap();
        assert_eq!(build(&made, "t1/b"), plain);
        assert_eq!(made.get(), 3);
        forget("t1/");
    }

    #[test]
    fn a_build_that_differs_computes_from_there() {
        let bytes = record(|| { scope("t2/a", || (step("one", || 1), step("two", || 2))); });
        keep(&bytes).unwrap();
        let got = scope("t2/a", || (step("one", || 10), step("other", || 20), step("two", || 30)));
        assert_eq!(got, (1, 20, 30));
    }

    #[test]
    fn a_mesh_takes_the_materials_of_the_build_that_uses_it() {
        let sphere = crate::primitives::sphere(3, 10, 16);
        let cap = crate::primitives::cube(5);
        let build = |a, b| crate::cluster::ClusterMesh::build(&[
            crate::cluster::Part { vertices: &sphere.vertices, indices: &sphere.indices, material: a },
            crate::cluster::Part { vertices: &cap.vertices, indices: &cap.indices, material: b }]);
        let plain = build(41, 40);
        keep(&record(|| { scope("t3", || build(0, 0)); })).unwrap();
        let kept = scope("t3", || build(41, 40));
        assert_eq!(postcard::to_allocvec(&kept).unwrap(), postcard::to_allocvec(&plain).unwrap());
        // Another mesh in the same place is made, not taken.
        keep(&record(|| { scope("t4", || build(0, 0)); })).unwrap();
        let one = |material| crate::cluster::ClusterMesh::build(&[crate::cluster::Part { vertices: &cap.vertices, indices: &cap.indices, material }]);
        assert_eq!(postcard::to_allocvec(&scope("t4", || one(7))).unwrap(), postcard::to_allocvec(&one(7)).unwrap());
    }
}
