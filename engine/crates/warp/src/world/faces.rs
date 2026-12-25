//! Player portraits in the world: sixteen picture slots in one albedo layer.
//! A part of `world.mesh` with `face = slot` shows the slot with its own uv
//! (0..1 over the picture), so it bends with cloth, takes light and has mips.
//! `players.show_face(slot, id)` says whose portrait a slot holds; a change
//! (another player, new profile art) only uploads the layer again, it never
//! rebuilds the renderer. A slot without a player draws nothing.
use super::Look;
use crate::face::Face;
use render::cluster::Vertex;
use render::scene::{Material, Scene, ALPHA_TEST, TWO_SIDED};
use std::sync::Arc;

pub const SLOTS: usize = 16;
const GRID: u32 = 4;
/// Pixels of a cell, and the empty border that keeps neighbours apart in
/// the smaller mips.
const CELL: u32 = 256;
const BORDER: u32 = 16;

#[derive(Clone, Default)]
pub(crate) enum Slot {
    #[default]
    Empty,
    Player(u32),
    /// Nobody's seat (the house): a bot's head in this colour.
    House(Arc<Face>, [f32; 3]),
}

#[derive(Default)]
pub(crate) struct Faces {
    pub layer: Option<i32>,
    /// What each slot shows.
    pub slots: [Slot; SLOTS],
    /// What the GPU has, or is getting.
    shown: [Option<Arc<Face>>; SLOTS],
    baking: Option<std::sync::mpsc::Receiver<render::BakedPicture>>,
}

/// A vertex as the scene keeps it: uv over the slot's cell of the layer.
pub(super) fn vertex(slot: Option<u8>, mut v: Vertex) -> Vertex {
    if let Some(slot) = slot {
        let cell = [u32::from(slot) % GRID, u32::from(slot) / GRID];
        for k in 0..2 {
            v.uv[k] = ((cell[k] * CELL + BORDER) as f32 + v.uv[k].clamp(0.0, 1.0) * (CELL - 2 * BORDER) as f32) / (GRID * CELL) as f32;
        }
    }
    v
}

impl Faces {
    /// Calls may repeat every tick: an unchanged house keeps its picture.
    pub fn show_house(&mut self, slot: usize, color: [f32; 3]) {
        if !matches!(&self.slots[slot], Slot::House(_, c) if *c == color) {
            self.slots[slot] = Slot::House(Arc::new(crate::face::bot(color)), color);
        }
    }

    pub(super) fn material(&mut self, scene: &mut Scene, look: &Look) -> Material {
        let layer = *self.layer.get_or_insert_with(|| scene.add_picture_texture("player faces"));
        Material { layer, flags: ALPHA_TEST | TWO_SIDED, scale: 1.0, ..super::material(&Look { surface: None, emissive: 0.0, ..*look }) }
    }

    /// Bring the layer up to date with `want` (the portrait of each slot's
    /// player). `fresh`: the renderer is new and its layer is empty; that
    /// bake happens here, others on a thread so that no frame waits.
    pub fn flush(&mut self, gpu: &render::Gpu, r: &render::Renderer, want: [Option<Arc<Face>>; SLOTS], fresh: bool) -> Result<(), String> {
        let Some(layer) = self.layer else { return Ok(()) };
        if let Some(done) = &self.baking {
            match done.try_recv() {
                Ok(picture) => {
                    self.baking = None;
                    if !r.upload_picture(gpu, layer, &picture)? { self.shown = Default::default(); }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.baking = None,
                Err(std::sync::mpsc::TryRecvError::Empty) if !fresh => return Ok(()),
                Err(_) => self.baking = None,
            }
        }
        if fresh { self.shown = Default::default(); }
        let same = |a: &Option<Arc<Face>>, b: &Option<Arc<Face>>| match (a, b) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (None, None) => true, _ => false };
        if want.iter().zip(&self.shown).all(|(a, b)| same(a, b)) { return Ok(()); }
        self.shown = want;
        let (faces, bake) = (self.shown.clone(), r.picture_bake());
        if fresh || cfg!(target_arch = "wasm32") {
            r.upload_picture(gpu, layer, &bake.bake(&atlas(&faces)))?;
        } else {
            let (send, done) = std::sync::mpsc::channel();
            std::thread::spawn(move || { let _ = send.send(bake.bake(&atlas(&faces))); });
            self.baking = Some(done);
        }
        Ok(())
    }
}

fn atlas(faces: &[Option<Arc<Face>>; SLOTS]) -> image::RgbaImage {
    let mut out = image::RgbaImage::new(GRID * CELL, GRID * CELL);
    let inner = CELL - 2 * BORDER;
    for (i, face) in faces.iter().enumerate() {
        let Some(face) = face else { continue };
        let [left, top, side, _] = face.bounds();
        let at = [i as u32 % GRID * CELL + BORDER, i as u32 / GRID * CELL + BORDER];
        for y in 0..inner {
            for x in 0..inner {
                let (u, v) = (left + x * side / inner, top + y * side / inner);
                if u < face.side && v < face.side { out.put_pixel(at[0] + x, at[1] + y, image::Rgba(face.px[(v * face.side + u) as usize])); }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{geometry::MeshPart, Spawn, World};

    #[test]
    fn a_slot_keeps_to_its_own_cell_and_a_face_fills_it() {
        let face = Arc::new(crate::face::compose("", "#aabbcc", [1.0, 0.0, 0.0]));
        let mut faces: [Option<Arc<Face>>; SLOTS] = Default::default();
        faces[5] = Some(face);
        let a = atlas(&faces);
        let at = |u: f32, v: f32| {
            let p = vertex(Some(5), Vertex { pos: [0.0; 3], normal: [0.0, 1.0, 0.0], uv: [u, v] }).uv;
            a.get_pixel(((p[0] * 1024.0) as u32).min(1023), ((p[1] * 1024.0) as u32).min(1023)).0
        };
        assert_eq!(at(0.5, 0.25), [170, 187, 204, 255], "the forehead is skin");
        assert_eq!(at(0.5, 0.01), [255, 0, 0, 255], "rimmed in the player's colour");
        assert_eq!(at(0.0, 0.0)[3], 0, "round, so the corners are empty");
        let drawn = |x0: u32, y0: u32| (0..CELL).any(|y| (0..CELL).any(|x| a.get_pixel(x0 + x, y0 + y)[3] > 0));
        assert!(drawn(CELL, CELL) && !drawn(0, CELL) && !drawn(2 * CELL, CELL));
    }

    #[test]
    fn face_parts_share_one_layer_that_survives_a_fresh_scene() {
        let mut w = World::new(std::path::Path::new("."), 16);
        let part = |slot| MeshPart {
            vertices: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]].map(|uv: [f32; 2]| Vertex { pos: [uv[0], uv[1], 0.0], normal: [0.0, 0.0, 1.0], uv }).to_vec(),
            indices: vec![0, 1, 2], look: Look { face: Some(slot), ..Default::default() },
        };
        w.add_geometry_with(vec![part(0), part(6)], Spawn::default(), Some(4.0)).unwrap();
        w.faces.slots[6] = Slot::Player(3);
        w.fresh_scene().unwrap();
        let layer = w.faces.layer.unwrap();
        assert_eq!(w.scene.picture_layers, [layer as u32]);
        assert_eq!(w.scene.materials.iter().filter(|m| m.layer == layer && m.flags & ALPHA_TEST != 0).count(), 2);
        assert!(matches!(w.faces.slots[6], Slot::Player(3)));
    }
}
