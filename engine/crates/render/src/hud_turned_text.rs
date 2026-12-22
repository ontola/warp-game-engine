//! Text runs turned or scaled around a point ([`HudDrawList::turn`]). The
//! glyph renderer only draws upright text, so such a run is rasterised once
//! (letters over their stroke) into a picture and drawn as a turned quad.
//! Turning and scaling move the quad; only new words, sizes or colours
//! rasterise again. Bounded: old pictures leave when the cache is full.
use super::*;
use std::sync::Arc;

const LIMIT: usize = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 384;

#[derive(Clone, Hash, PartialEq, Eq)]
// `width` only places centred and right-aligned text: 0 for left-aligned,
// so a label that slides keeps its picture.
struct Key { text: String, font: FontFace, align: TextAlign, size: u32, width: u32, outline: u32, fill: [u8; 3], ink: [u8; 4] }
struct Entry { id: HudImage, picture: Arc<crate::picture::Picture>, origin: [f32; 2], used: u64 }

#[derive(Default)]
pub(super) struct Turned { entries: HashMap<Key, Entry>, clock: u64, next: u64, bytes: usize }

struct Mask { x: i32, y: i32, w: u32, h: u32, data: Vec<u8> }

impl Turned {
    /// Forget every picture: the fonts changed.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }

    /// `list` with every turned run replaced by a picture quad in the same
    /// layer, at its place among that layer's shapes. None: nothing is turned.
    pub fn convert(&mut self, list: &HudDrawList, fonts: &mut FontCache, swash: &mut SwashCache, context: &mut swash::scale::ScaleContext) -> Option<HudDrawList> {
        if list.turns.is_empty() || !list.text.iter().any(|r| list.turns.contains_key(&r.id)) { return None; }
        self.clock += 1;
        fonts.sync_registered();
        let mut out = list.clone();
        out.vertices.clear();
        out.text.clear();
        out.image_runs.clear();
        out.overlay_boundaries.clear();
        out.turns.clear();
        // Layer by layer, so each picture stays in the layer of its run.
        let ends: Vec<(usize, usize)> = list.overlay_boundaries.iter().copied().chain(std::iter::once((list.vertices.len(), list.text.len()))).collect();
        let mut moved: Vec<((usize, usize), (usize, usize))> = vec![((0, 0), (0, 0))];
        let mut start = (0usize, 0usize);
        for (k, end) in ends.iter().copied().enumerate() {
            if end.0 < start.0 || end.1 < start.1 || end.0 > list.vertices.len() || end.1 > list.text.len() { return None; }
            // The layer's turned runs by their place among its shapes (whole
            // triangles, inside the layer).
            let mut turned: Vec<(usize, &TextRun, &Turn)> = list.text[start.1..end.1].iter()
                .filter_map(|run| list.turns.get(&run.id).map(|(t, at)| ((*at).clamp(start.0, end.0) / 3 * 3, run, t))).collect();
            turned.sort_by_key(|t| t.0);
            let mut copied = start.0;
            let mut failed = HashSet::new();
            let shapes = |out: &mut HudDrawList, to: usize, copied: &mut usize| {
                if to <= *copied { return; }
                for (range, image) in list.image_spans(*copied as u32..to as u32) {
                    out.bind(image);
                    out.vertices.extend_from_slice(&list.vertices[range.start as usize..range.end as usize]);
                }
                *copied = to;
            };
            for (at, run, turn) in turned {
                shapes(&mut out, at.max(start.0), &mut copied);
                if !self.draw(&mut out, run, turn, list.outlines.get(&run.id), fonts, swash, context) { failed.insert(run.id); }
            }
            shapes(&mut out, end.0, &mut copied);
            // Upright runs, and turned ones that could not be drawn, stay text.
            for run in &list.text[start.1..end.1] {
                if !list.turns.contains_key(&run.id) || failed.contains(&run.id) { out.text.push(run.clone()); }
            }
            let new = (out.vertices.len(), out.text.len());
            moved.push((end, new));
            if k + 1 < ends.len() { out.overlay_boundaries.push(new); }
            start = end;
        }
        let at = |p: (usize, usize)| moved.iter().find(|m| m.0 == p).map(|m| m.1);
        if let Some(p) = out.screen_space { out.screen_space = Some(at(p)?); }
        if let Some(p) = out.foreground { out.foreground = Some(at(p)?); }
        for w in &mut out.editor_windows { w.0 = at(w.0)?; }
        Some(out)
    }

    pub fn ids(&self) -> HashSet<HudImage> { self.entries.values().map(|v| v.id).collect() }

    fn draw(&mut self, out: &mut HudDrawList, run: &TextRun, turn: &Turn, outline: Option<&Outline>, fonts: &mut FontCache, swash: &mut SwashCache, context: &mut swash::scale::ScaleContext) -> bool {
        if !run.font_size.is_finite() || !(1.0..=512.0).contains(&run.font_size) || !run.width.is_finite() || run.width < 0.0 || run.text.len() > 16_384 { return false; }
        if ![turn.pivot[0], turn.pivot[1], turn.angle, turn.scale].iter().all(|v| v.is_finite()) { return false; }
        if run.color[3] == 0 || turn.scale <= 0.0 { return true; }
        // The picture holds the colours; the run's alpha fades the quad, so
        // a fading label keeps its picture.
        let alpha = run.color[3] as f32 / 255.0;
        let (width, ink) = match outline {
            Some(o) if o.width > 0.0 && o.color[3] > 0 => (o.width, [o.color[0], o.color[1], o.color[2], (((o.color[3] as f32 / run.color[3] as f32).min(1.0) * 16.0).round() * 255.0 / 16.0) as u8]),
            _ => (0.0, [0; 4]),
        };
        let key = Key { text: run.text.clone(), font: run.font, align: run.align, size: run.font_size.to_bits(), width: if run.align == TextAlign::Left { 0 } else { run.width.to_bits() }, outline: width.to_bits(), fill: [run.color[0], run.color[1], run.color[2]], ink };
        if !self.entries.contains_key(&key) {
            let Some((picture, origin)) = raster(fonts, swash, context, run, width, key.fill, ink) else { return false };
            while self.bytes + picture.rgba.len() > LIMIT || self.entries.len() >= MAX_ENTRIES {
                // Never a picture this frame already draws.
                let old = self.entries.iter().filter(|(_, v)| v.used != self.clock).min_by_key(|(_, v)| v.used).map(|(k, _)| k.clone());
                let Some(old) = old else { return false };
                self.bytes -= self.entries.remove(&old).unwrap().picture.rgba.len();
            }
            self.next += 1;
            self.bytes += picture.rgba.len();
            self.entries.insert(key.clone(), Entry { id: HudImage(0xfca1_0000_0000_0000 + self.next), picture: Arc::new(picture), origin, used: self.clock });
        }
        let entry = self.entries.get_mut(&key).unwrap();
        entry.used = self.clock;
        let (x, y) = (run.position[0] + entry.origin[0], run.position[1] + entry.origin[1]);
        let (w, h) = (entry.picture.width as f32, entry.picture.height as f32);
        out.provide_image(entry.id, &entry.picture, ImageFilter::Linear);
        out.image_quad([[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(|p| turn.apply(p)), entry.id, [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, alpha], run.bounds);
        true
    }
}

/// The run's letters in `fill` over a stroke of `outline` pixels in `ink`,
/// and where the picture's corner lies from the run's position.
fn raster(fonts: &mut FontCache, swash: &mut SwashCache, context: &mut swash::scale::ScaleContext, run: &TextRun, outline: f32, fill: [u8; 3], ink: [u8; 4]) -> Option<(crate::picture::Picture, [f32; 2])> {
    let buffer = fonts.buffer(&run.text, run.font, run.font_size, run.width, run.align, Wrap::None);
    // Drawn as it is until the installed fonts are in (then `clear`).
    if buffer.layout_runs().any(|r| r.glyphs.iter().any(|g| g.glyph_id == 0)) {
        fonts.load_fallback(vec![(run.text.clone(), run.font)]);
    }
    let (mut fills, mut strokes) = (Vec::new(), Vec::new());
    for line in buffer.layout_runs() {
        for glyph in line.glyphs.iter() {
            let p = glyph.physical((0.0, 0.0), 1.0);
            let top = line.line_y.round() as i32 + p.y;
            if outline > 0.0 {
                if let Some((place, data)) = stroke_image(&mut fonts.fonts, context, p.cache_key, outline) {
                    strokes.push(Mask { x: p.x + place.left, y: top - place.top, w: place.width, h: place.height, data });
                }
            }
            let Some(image) = swash.get_image(&mut fonts.fonts, p.cache_key).as_ref() else { continue };
            if image.content != glyphon::cosmic_text::SwashContent::Mask { return None; }
            fills.push(Mask { x: p.x + image.placement.left, y: top - image.placement.top, w: image.placement.width, h: image.placement.height, data: image.data.clone() });
        }
    }
    let all = || fills.iter().chain(strokes.iter()).filter(|m| m.w > 0 && m.h > 0);
    let minx = all().map(|m| m.x).min()? - 1;
    let miny = all().map(|m| m.y).min()? - 1;
    let maxx = all().map(|m| m.x + m.w as i32).max()? + 1;
    let maxy = all().map(|m| m.y + m.h as i32).max()? + 1;
    let (w, h) = ((maxx - minx) as u32, (maxy - miny) as u32);
    if w > 4096 || h > 2048 || w as usize * h as usize * 4 > LIMIT { return None; }
    let union = |masks: &[Mask]| {
        let mut cover = vec![0u8; (w * h) as usize];
        for m in masks {
            if m.data.len() < (m.w * m.h) as usize { continue; }
            for iy in 0..m.h { for ix in 0..m.w {
                let a = m.data[(iy * m.w + ix) as usize] as u32;
                let at = (((m.y - miny) as u32 + iy) * w + (m.x - minx) as u32 + ix) as usize;
                let old = cover[at] as u32;
                cover[at] = (a + old * (255 - a) / 255) as u8;
            }}
        }
        cover
    };
    let (letters, stroke) = (union(&fills), union(&strokes));
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for (k, px) in rgba.chunks_exact_mut(4).enumerate() {
        let fa = letters[k] as u32;
        let ia = stroke[k] as u32 * ink[3] as u32 / 255;
        let under = ia * (255 - fa) / 255;
        let a = fa + under;
        if a == 0 { continue; }
        for c in 0..3 { px[c] = ((fill[c] as u32 * fa + ink[c] as u32 * under) / a) as u8; }
        px[3] = a as u8;
    }
    Some((crate::picture::Picture { width: w, height: h, rgba }, [minx as f32, miny as f32]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: u64, text: &str) -> TextRun {
        TextRun { id, text: text.into(), position: [40.0, 30.0], bounds: [0.0, 0.0, 320.0, 180.0], font_size: 32.0, color: [255, 220, 40, 255], font: FontFace::Body, align: TextAlign::Left, width: 200.0 }
    }

    #[test]
    fn a_turned_run_becomes_a_picture_in_its_own_layer() {
        let (mut cache, mut fonts, mut swash, mut context) = (Turned::default(), FontCache::new().unwrap(), SwashCache::new(), swash::scale::ScaleContext::new());
        let mut list = HudDrawList::new([320, 180]);
        list.rect([0.0, 0.0, 20.0, 20.0], [1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 320.0, 180.0]);
        list.text.push(run(1, "LAP 2"));
        list.text.push(run(2, "straight"));
        list.outline(1, 3.0, [10, 10, 30, 255]);
        list.turn(1, [60.0, 40.0], 0.2, 1.0);
        list.rect([0.0, 0.0, 20.0, 20.0], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 320.0, 180.0]);
        list.begin_overlay();
        list.rect([0.0, 0.0, 20.0, 20.0], [0.0, 1.0, 0.0, 1.0], [0.0, 0.0, 320.0, 180.0]);
        assert!(cache.convert(&HudDrawList::new([320, 180]), &mut fonts, &mut swash, &mut context).is_none());
        let out = cache.convert(&list, &mut fonts, &mut swash, &mut context).unwrap();
        // The straight run stays text; the turned one is six vertices
        // between the boxes drawn before and after it, in the first layer.
        assert_eq!(out.text.len(), 1);
        assert_eq!(out.text[0].id, 2);
        assert_eq!(out.vertices.len(), 24);
        let layers = out.layer_ranges().unwrap();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].vertices, 0..18);
        assert_eq!(layers[1].vertices, 18..24);
        assert_eq!(out.image_spans(0..24), vec![(0..6, None), (6..12, Some(out.pictures[0].0)), (12..24, None)]);
        assert_eq!(out.vertices[12].color, [0.0, 0.0, 1.0, 1.0]);
        // The picture holds the letters' colour and the stroke's.
        let p = &out.pictures[0].1;
        let has = |c: [u8; 3]| p.rgba.chunks_exact(4).any(|q| q[3] == 255 && q[..3] == c);
        assert!(has([255, 220, 40]) && has([10, 10, 30]));
        // Turning, moving and fading reuse the picture.
        for k in 0..50 {
            list.turns.get_mut(&1).unwrap().0 = Turn { pivot: [60.0, 40.0], angle: 0.2 + k as f32 * 0.01, scale: 1.0 + k as f32 * 0.01 };
            list.text[0].position[0] += 0.3;
            list.text[0].color[3] = 255 - k as u8;
            let _ = list.outlines.insert(1, Outline { width: 3.0, color: [10, 10, 30, 255 - k as u8] });
            let next = cache.convert(&list, &mut fonts, &mut swash, &mut context).unwrap();
            assert_eq!(next.pictures[0].0, out.pictures[0].0);
        }
        assert_eq!(cache.entries.len(), 1);
    }

    #[test]
    fn the_cache_stays_bounded() {
        let (mut cache, mut fonts, mut swash, mut context) = (Turned::default(), FontCache::new().unwrap(), SwashCache::new(), swash::scale::ScaleContext::new());
        for i in 0..(MAX_ENTRIES + 60) {
            let mut list = HudDrawList::new([320, 180]);
            list.text.push(run(1, &format!("Score {i}")));
            list.turn(1, [0.0, 0.0], 0.1, 1.0);
            assert!(cache.convert(&list, &mut fonts, &mut swash, &mut context).unwrap().text.is_empty());
        }
        assert!(cache.entries.len() <= MAX_ENTRIES && cache.bytes <= LIMIT);
    }
}
