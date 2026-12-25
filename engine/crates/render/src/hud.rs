//! Native-resolution HUD geometry and cached text, shared by every split view.
//! Coordinates and clips are physical pixels; all rectangles are x/y/width/height.
use crate::Gpu;
#[path="hud_cached_labels.rs"] mod cached_labels;
#[path="hud_turned_text.rs"] mod turned_text;
use bytemuck::{Pod, Zeroable};
use glyphon::{Attrs, Buffer, Cache, Color, ColorMode, ContentType, CustomGlyph, CustomGlyphId, RasterizedCustomGlyph, Family, FontSystem, Metrics, Resolution, Shaping, Style, SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport, Weight, Wrap};
use glyphon::cosmic_text::Align;
use std::{collections::{HashMap, HashSet}, ops::Range};
use web_time::Instant;
use wgpu::util::DeviceExt;

pub use crate::hud_optics::Optics;

const BODY_FONT: &[u8] = include_bytes!("../../../assets/fonts/BarlowCondensed-SemiBold.ttf");
const TITLE_FONT: &[u8] = include_bytes!("../../../assets/fonts/BarlowCondensed-ExtraBoldItalic.ttf");
/// Barlow is packaged under SIL OFL 1.1; keep this notice with distributions.
pub const FONT_LICENSE: &str = include_str!("../../../assets/fonts/OFL-BarlowCondensed.txt");
const WARM_TEXT: &str = "0123456789:-+. /()<> ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz";
const MAX_RUNS: usize = 2048;
const MAX_VERTICES: usize = 131_072;
const MAX_LAYERS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontFace {
    Body,
    Title,
    /// A face a game registered with [`register_font`].
    Custom(u16),
}

/// Fonts games add next to the two bundled faces, in registration order.
static REGISTERED: std::sync::Mutex<Vec<&'static [u8]>> = std::sync::Mutex::new(Vec::new());

/// Make a font file (TTF/OTF bytes) available to every HUD renderer and to
/// [`measure`]. Registering the same bytes again returns the same face.
pub fn register_font(data: &'static [u8]) -> FontFace {
    let mut fonts = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
    let k = fonts.iter().position(|f| std::ptr::eq(f.as_ptr(), data.as_ptr()) && f.len() == data.len()).unwrap_or_else(|| { fonts.push(data); fonts.len() - 1 });
    FontFace::Custom(k as u16)
}

fn registered() -> Vec<&'static [u8]> { REGISTERED.lock().unwrap_or_else(|e| e.into_inner()).clone() }

/// Width and height in pixels of `text` laid out on one line (height is
/// lines times the 1.2 line height every run uses), for fitting and
/// centring text before drawing it.
pub fn measure(text: &str, face: FontFace, size: f32) -> [f32; 2] {
    static CACHE: std::sync::Mutex<Option<FontCache>> = std::sync::Mutex::new(None);
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() { *guard = FontCache::new().ok(); }
    let Some(cache) = guard.as_mut() else { return [0.0; 2] };
    cache.sync_registered();
    if !size.is_finite() || size <= 0.0 { return [0.0; 2]; }
    let buffer = cache.buffer(text, face, size, 1.0e6, TextAlign::Left, Wrap::None);
    let (mut w, mut lines) = (0.0f32, 0usize);
    for run in buffer.layout_runs() { w = w.max(run.line_w); lines += 1; }
    [w, lines.max(1) as f32 * size * 1.2]
}
/// Whether `face` has every letter of `text` itself. Text it lacks draws
/// boxes until the installed fonts are loaded, so a game checks its own.
pub fn covers(text: &str, face: FontFace) -> bool {
    let Ok(mut cache) = FontCache::new() else { return false };
    let buffer = cache.buffer(text, face, 32.0, 1.0e6, TextAlign::Left, Wrap::None);
    let covered = buffer.layout_runs().all(|run| run.glyphs.iter().all(|g| g.glyph_id != 0));
    covered
}

/// Distance from a run's `position` (layout top) down to the first line's
/// baseline, for callers that place text by its baseline (as Godot does).
pub fn baseline(face: FontFace, size: f32) -> f32 {
    static CACHE: std::sync::Mutex<Option<FontCache>> = std::sync::Mutex::new(None);
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() { *guard = FontCache::new().ok(); }
    let Some(cache) = guard.as_mut() else { return size };
    cache.sync_registered();
    if !size.is_finite() || size <= 0.0 { return 0.0; }
    let buffer = cache.buffer("Hg", face, size, 1.0e6, TextAlign::Left, Wrap::None);
    buffer.layout_runs().next().map_or(size, |run| run.line_y)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextAlign { Left, Center, Right }

#[derive(Clone, Debug)]
pub struct TextRun {
    pub id: u64,
    pub text: String,
    /// Top-left of the text layout, not the baseline.
    pub position: [f32; 2],
    pub bounds: [f32; 4],
    pub font_size: f32,
    /// Straight-alpha sRGB bytes.
    pub color: [u8; 4],
    pub font: FontFace,
    pub align: TextAlign,
    pub width: f32,
}

/// A stroke around a text run ([`HudDrawList::outline`]): `width` pixels
/// outside the letters, in straight-alpha sRGB `color`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline { pub width: f32, pub color: [u8; 4] }

/// A text run turned `angle` radians (clockwise on screen) and scaled by
/// `scale` around `pivot` ([`HudDrawList::turn`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn { pub pivot: [f32; 2], pub angle: f32, pub scale: f32 }

impl Turn {
    /// Where the point `p` lands.
    pub fn apply(&self, p: [f32; 2]) -> [f32; 2] {
        let (s, c) = self.angle.sin_cos();
        let (x, y) = ((p[0] - self.pivot[0]) * self.scale, (p[1] - self.pivot[1]) * self.scale);
        [self.pivot[0] + x * c - y * s, self.pivot[1] + x * s + y * c]
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct HudVertex {
    pub position: [f32; 2],
    pub color: [f32; 4],
    pub clip: [f32; 4],
    // 0: plain triangle; 1: circle (center x/y, radius); 2: line (distance, half-width);
    // 3: picture (uv in x/y, the image bound by its run in `HudDrawList`).
    pub shape: [f32; 4],
}

/// A picture uploaded with `HudRenderer::set_image`, named by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HudImage(pub u64);

/// Pixel art wants `Nearest`; photos and covers `Linear` (mipmapped).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFilter { Linear, Nearest }

#[derive(Clone, Debug)]
pub struct HudDrawList {
    /// Optional glass projection, independently bounded to each viewport (max four).
    /// Use `provide_image` for pictures. Content outside these rectangles is hidden;
    /// leave empty for flat menus/overlays. Other games are unchanged by default.
    pub optics: Vec<Optics>,
    /// Full-field display tints, in painter order (straight-alpha sRGB).
    /// XR submits these over the complete eye projection, outside the HUD panel.
    pub vision_tints: Vec<[f32;4]>,
    /// Full-field tints behind the HUD, so card choices remain readable.
    pub vision_background_tints: Vec<[f32;4]>,
    /// Cache fixed-resolution label pictures and scale their quads. Bounded; opt-in for low graphics.
    pub cached_text: bool,
    pub size: [u32; 2],
    pub vertices: Vec<HudVertex>,
    pub text: Vec<TextRun>,
    screen_space: Option<(usize,usize)>,
    foreground: Option<(usize,usize)>,
    overlay_boundaries: Vec<(usize, usize)>,
    // Layer origin, stable window ID, normalized rectangle in its drawing viewport.
    pub(crate) editor_windows: Vec<((usize,usize), u64, [f32;4])>,
    pub(crate) window_order: Vec<u64>,
    /// (first vertex, picture) where the bound picture changes; plain shapes use None.
    image_runs: Vec<(u32, Option<HudImage>)>,
    /// Pictures this list brings along ([`HudDrawList::provide_image`]):
    /// whoever prepares it uploads the ones it does not hold yet.
    pub pictures: Vec<(HudImage, std::sync::Arc<crate::picture::Picture>, ImageFilter)>,
    /// Text runs drawn with a stroke, by run id.
    pub outlines: HashMap<u64, Outline>,
    /// Text runs drawn turned or scaled, by run id, and how many vertices
    /// the list held when each was asked for (its place in the painting order).
    pub turns: HashMap<u64, (Turn, usize)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct HudLayer { vertices: Range<u32>, text: Range<usize> }

impl HudDrawList {
    pub fn new(size: [u32; 2]) -> Self { Self { cached_text:false,size, optics: Vec::new(), vision_tints: Vec::new(), vision_background_tints:Vec::new(), vertices: Vec::new(), text: Vec::new(), screen_space:None, foreground: None, overlay_boundaries: Vec::new(), editor_windows: Vec::new(), window_order: Vec::new(), image_runs: Vec::new(), pictures: Vec::new(), outlines: HashMap::new(), turns: HashMap::new() } }

    /// Equal for two lists that draw the same picture: whether a screen in
    /// the world (`screen::Screen`) needs drawing again. Shapes, text and
    /// pictures count; strokes, turns, tints and optics do not.
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.size.hash(&mut h);
        h.write(bytemuck::cast_slice(&self.vertices));
        self.image_runs.hash(&mut h);
        for (id, picture, _) in &self.pictures { (id, std::sync::Arc::as_ptr(picture) as usize).hash(&mut h); }
        for t in &self.text {
            (t.id, &t.text, t.color, t.align as u8, t.font_size.to_bits(), t.width.to_bits()).hash(&mut h);
            for v in t.position.iter().chain(&t.bounds) { v.to_bits().hash(&mut h); }
        }
        h.finish()
    }

    /// Draw text run `id` with a real stroke of `width` pixels around its
    /// letters (under the fill), for text over busy scenes.
    pub fn outline(&mut self, id: u64, width: f32, color: [u8; 4]) {
        if width > 0.0 && width.is_finite() { self.outlines.insert(id, Outline { width: width.min(64.0), color }); }
    }

    /// Draw text run `id` turned `angle` radians (clockwise on screen) and
    /// scaled by `scale` around `pivot`, stroke included: a tilted sticker,
    /// a label that pops. The run is laid out as usual and then turned.
    /// Unlike upright text (which lies over all shapes of its layer), a
    /// turned run is painted in order: over the shapes drawn before this
    /// call and under the ones drawn after it, so overlapping stickers
    /// cover each other's words.
    pub fn turn(&mut self, id: u64, pivot: [f32; 2], angle: f32, scale: f32) {
        if angle != 0.0 || scale != 1.0 { self.turns.insert(id, (Turn { pivot, angle, scale }, self.vertices.len())); } else { self.turns.remove(&id); }
    }

    fn bind(&mut self, image: Option<HudImage>) {
        let current = self.image_runs.last().and_then(|r| r.1);
        if self.image_runs.is_empty() && image.is_none() { return; }
        if current != image || self.image_runs.is_empty() { self.image_runs.push((self.vertices.len() as u32, image)); }
    }

    /// Vertex ranges of `range` with their pictures, in draw order.
    fn image_spans(&self, range: Range<u32>) -> Vec<(Range<u32>, Option<HudImage>)> {
        let mut spans = vec![];
        let mut start = range.start;
        let mut image = self.image_runs.iter().take_while(|r| r.0 <= start).last().and_then(|r| r.1);
        for &(at, next) in self.image_runs.iter().filter(|r| r.0 > range.start && r.0 < range.end) {
            if at > start { spans.push((start..at, image)); }
            start = at;
            image = next;
        }
        if range.end > start { spans.push((start..range.end, image)); }
        spans
    }

    /// Bring a picture along for [`HudDrawList::image`]: the renderer that
    /// prepares this list uploads it once (again only when a different
    /// `Arc` arrives under the same id). Lets a game whose shell owns the
    /// HUD renderer use pictures without reaching it.
    pub fn provide_image(&mut self, id: HudImage, picture: &std::sync::Arc<crate::picture::Picture>, filter: ImageFilter) {
        if !self.pictures.iter().any(|p| p.0 == id) { self.pictures.push((id, picture.clone(), filter)); }
    }

    /// Draw `image` into `rect`, sampling `uv` (x/y/width/height in 0..1; a
    /// negative width or height mirrors), times `tint` (straight-alpha sRGB).
    pub fn image(&mut self, rect: [f32; 4], image: HudImage, uv: [f32; 4], tint: [f32; 4], clip: [f32; 4]) {
        let [x, y, w, h] = rect;
        if w <= 0.0 || h <= 0.0 { return; }
        self.image_quad([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], image, uv, tint, clip);
    }

    /// Any four corners (clockwise from the top-left of the picture), e.g. rotated.
    pub fn image_quad(&mut self, points: [[f32; 2]; 4], image: HudImage, uv: [f32; 4], tint: [f32; 4], clip: [f32; 4]) {
        let [u, v, uw, vh] = uv;
        let uvs = [[u, v], [u + uw, v], [u + uw, v + vh], [u, v + vh]];
        self.bind(Some(image));
        for i in [0, 1, 2, 0, 2, 3] { self.vertices.push(HudVertex { position: points[i], color: tint, clip, shape: [uvs[i][0], uvs[i][1], 0.0, 3.0] }); }
    }

    /// Start a layer above ALL geometry and text already in the list. Within
    /// each layer, geometry is drawn before text, as in the original HUD API.
    /// Repeated calls without intervening content do not create empty layers.
    /// Keep appending to the public vectors; truncating prior layers is invalid.
    pub fn begin_overlay(&mut self) {
        let end = (self.vertices.len(), self.text.len());
        if end != self.overlay_boundaries.last().copied().unwrap_or((0, 0)) {
            self.overlay_boundaries.push(end);
        }
    }

    /// The game HUD can use lens effects; developer controls use display coordinates.
    pub fn begin_screen_space(&mut self) {
        self.begin_overlay();
        self.screen_space.get_or_insert((self.vertices.len(),self.text.len()));
    }

    pub(crate) fn take_screen_space(&mut self)->Option<Self> {
        let cut=self.screen_space.take()?;
        if cut==(self.vertices.len(),self.text.len()) {return None;}
        let mut flat=Self::new(self.size);
        flat.vertices=self.vertices.split_off(cut.0);
        flat.text=self.text.split_off(cut.1);
        let rebase=|(v,t):(usize,usize)|(v-cut.0,t-cut.1);
        let start=self.overlay_boundaries.partition_point(|p|*p<=cut);
        flat.overlay_boundaries.extend(self.overlay_boundaries.drain(start..).map(rebase));
        flat.editor_windows.extend(self.editor_windows.drain(..).map(|(p,id,r)|(rebase(p),id,r)));
        flat.foreground=self.foreground.take().map(rebase);
        flat.window_order=std::mem::take(&mut self.window_order);
        flat.pictures.clone_from(&self.pictures);
        flat.outlines.clone_from(&self.outlines);
        flat.turns = self.turns.iter().map(|(id, (t, at))| (*id, (*t, at.saturating_sub(cut.0)))).collect();
        let v=cut.0 as u32;
        let start=self.image_runs.partition_point(|(i,_)|*i<v);
        let previous=start.checked_sub(1).and_then(|i|self.image_runs[i].1);
        flat.bind(previous);
        flat.image_runs.extend(self.image_runs.drain(start..).map(|(i,image)|(i-v,image)));
        Some(flat)
    }

    /// Pin subsequent overlays above floating windows.
    pub fn begin_foreground(&mut self) {
        self.begin_screen_space();
        self.foreground.get_or_insert((self.vertices.len(),self.text.len()));
    }
    fn layer_ranges(&self) -> Result<Vec<HudLayer>, String> {
        if self.overlay_boundaries.len() > MAX_LAYERS {
            return Err("HUD draw list exceeds layer capacity".into());
        }
        let mut result = Vec::new();
        let mut start = (0, 0);
        for end in self.overlay_boundaries.iter().copied()
            .chain(std::iter::once((self.vertices.len(), self.text.len())))
        {
            if end.0 < start.0 || end.1 < start.1
                || end.0 > self.vertices.len() || end.1 > self.text.len()
                || end.0 % 3 != 0 || end.0 > MAX_VERTICES
            {
                return Err("HUD overlay boundary no longer matches complete geometry/text".into());
            }
            if end != start {
                result.push(HudLayer { vertices: start.0 as u32..end.0 as u32, text: start.1..end.1 });
            }
            start = end;
        }
        if result.len() > MAX_LAYERS { return Err("HUD draw list exceeds layer capacity".into()); }
        if !self.window_order.is_empty() {
            result.sort_by_key(|layer| {
                let origin=(layer.vertices.start as usize,layer.text.start);
                if self.foreground.is_some_and(|start|origin>=start) {return usize::MAX;}
                self.editor_windows.iter().rev().find(|(start,_,_)| *start <= origin)
                    .and_then(|(_,id,_)| self.window_order.iter().position(|known| known==id))
                    .map_or(0,|index|index+1)
            });
        }
        Ok(result)
    }

    fn quad(&mut self, points: [[f32; 2]; 4], shapes: [[f32; 4]; 4], color: [f32; 4], clip: [f32; 4]) {
        self.bind(None);
        for i in [0, 1, 2, 0, 2, 3] { self.vertices.push(HudVertex { position: points[i], color, clip, shape: shapes[i] }); }
    }

    pub fn rect(&mut self, rect: [f32; 4], color: [f32; 4], clip: [f32; 4]) {
        let [x,y,w,h]=rect;
        if w<=0.0 || h<=0.0 {return;}
        self.quad([[x,y],[x+w,y],[x+w,y+h],[x,y+h]], [[0.0;4];4], color, clip);
    }

    pub fn triangle(&mut self, points: [[f32; 2]; 3], color: [f32; 4], clip: [f32; 4]) {
        self.bind(None);
        for position in points {self.vertices.push(HudVertex{position,color,clip,shape:[0.0;4]});}
    }

    pub fn line(&mut self, from: [f32; 2], to: [f32; 2], width: f32, color: [f32; 4], clip: [f32; 4]) {
        let dx=to[0]-from[0];let dy=to[1]-from[1];let length=dx.hypot(dy);
        if length<=0.0001 || width<=0.0 {return;}
        let half=width*0.5;let extent=half+1.0;
        let nx=-dy/length*extent;let ny=dx/length*extent;
        self.quad([[from[0]-nx,from[1]-ny],[to[0]-nx,to[1]-ny],[to[0]+nx,to[1]+ny],[from[0]+nx,from[1]+ny]],
            [[-extent,half,0.0,2.0],[-extent,half,0.0,2.0],[extent,half,0.0,2.0],[extent,half,0.0,2.0]],color,clip);
    }

    /// A filled polygon, fanned from its centroid: right for convex and
    /// star-shaped outlines (plates, hearts, stars). No edge antialiasing.
    pub fn polygon(&mut self, points: &[[f32; 2]], color: [f32; 4], clip: [f32; 4]) {
        if points.len() < 3 { return; }
        let n = points.len() as f32;
        let c = points.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n]);
        for k in 0..points.len() { self.triangle([c, points[k], points[(k + 1) % points.len()]], color, clip); }
    }

    /// A filled convex polygon with antialiased edges (a one pixel feather
    /// around the outline): turned boxes, rounded plates.
    pub fn smooth_polygon(&mut self, points: &[[f32; 2]], color: [f32; 4], clip: [f32; 4]) {
        let n = points.len();
        if n < 3 { return; }
        let c = points.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] / n as f32, a[1] + p[1] / n as f32]);
        // Each corner's way out: between the normals of its two edges,
        // long enough to move both edges half a pixel.
        let normal = |a: [f32; 2], b: [f32; 2]| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy).max(1.0e-6);
            let m = [(a[0] + b[0]) * 0.5 - c[0], (a[1] + b[1]) * 0.5 - c[1]];
            if dy / l * m[0] - dx / l * m[1] >= 0.0 { [dy / l, -dx / l] } else { [-dy / l, dx / l] }
        };
        let mut rim = Vec::with_capacity(n);
        for k in 0..n {
            let (p, a, b) = (points[k], normal(points[(k + n - 1) % n], points[k]), normal(points[k], points[(k + 1) % n]));
            let (mx, my) = (a[0] + b[0], a[1] + b[1]);
            let l = mx.hypot(my);
            let out = if l < 1.0e-4 { a } else { [mx / l, my / l] };
            let d = 0.5 / (out[0] * a[0] + out[1] * a[1]).max(0.35);
            rim.push(([p[0] - out[0] * d, p[1] - out[1] * d], [p[0] + out[0] * d, p[1] + out[1] * d]));
        }
        self.bind(None);
        let clear = [color[0], color[1], color[2], 0.0];
        let mut put = |position: [f32; 2], color: [f32; 4]| self.vertices.push(HudVertex { position, color, clip, shape: [0.0; 4] });
        for k in 0..n {
            let ((i0, o0), (i1, o1)) = (rim[k], rim[(k + 1) % n]);
            put(c, color); put(i0, color); put(i1, color);
            put(i0, color); put(o0, clear); put(o1, clear);
            put(i0, color); put(o1, clear); put(i1, color);
        }
    }

    /// A ring segment from angle `from` to `to` (radians, 0 = +x, clockwise
    /// on screen), `width` thick, centred on `radius`.
    pub fn arc(&mut self, center: [f32; 2], radius: f32, from: f32, to: f32, width: f32, color: [f32; 4], clip: [f32; 4]) {
        let steps = (((to - from).abs() * radius.max(1.0) / 6.0).ceil() as usize).clamp(2, 96);
        let (r0, r1) = ((radius - width * 0.5).max(0.0), radius + width * 0.5);
        let at = |a: f32, r: f32| [center[0] + a.cos() * r, center[1] + a.sin() * r];
        for k in 0..steps {
            let (a, b) = (from + (to - from) * k as f32 / steps as f32, from + (to - from) * (k + 1) as f32 / steps as f32);
            let q = [at(a, r0), at(a, r1), at(b, r1), at(b, r0)];
            self.triangle([q[0], q[1], q[2]], color, clip);
            self.triangle([q[0], q[2], q[3]], color, clip);
        }
    }

    /// An anti-aliased circle outline of `width` pixels: smooth at any size,
    /// unlike a tessellated `arc`, for button rims and markers.
    pub fn ring(&mut self, center: [f32; 2], radius: f32, width: f32, color: [f32; 4], clip: [f32; 4]) {
        if radius<=0.0 || width<=0.0 {return;}
        let [x,y]=center;let r=radius+width*0.5+1.0;
        self.quad([[x-r,y-r],[x+r,y-r],[x+r,y+r],[x-r,y+r]],[[x,y,radius,4.0+width*0.5];4],color,clip);
    }

    pub fn circle(&mut self, center: [f32; 2], radius: f32, color: [f32; 4], clip: [f32; 4]) {
        if radius<=0.0 {return;}
        let [x,y]=center;let r=radius+1.0;
        self.quad([[x-r,y-r],[x+r,y-r],[x+r,y+r],[x-r,y+r]],[[x,y,radius,1.0];4],color,clip);
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HudStats {
    pub text_runs: usize,
    /// Number of shaped glyphs in the visible draw list, before pixel clipping.
    pub glyphs: usize,
    pub vertices: usize,
    /// Text buffers rebuilt this frame; changing only position/color does not reshape.
    pub reshaped: usize,
    pub prepare_ms: f64,
    /// CPU wall milliseconds: image/geometry upload, shaping, glyph warmup, outlines, atlas preparation.
    pub phase_ms: [f64;5],
}

struct CachedText { text: String, font: FontFace, align: TextAlign, size: u32, width: u32, buffer: Buffer, /// The update that last drew it.
    drawn: u64 }
impl CachedText {
    fn matches(&self, run: &TextRun) -> bool {
        self.text==run.text && self.font==run.font && self.align==run.align && self.size==run.font_size.to_bits() && self.width==run.width.to_bits()
    }
}

struct FontCache {
    fonts: FontSystem,
    body_family: String,
    title_family: String,
    /// Registered faces loaded so far: family, weight, style.
    custom: Vec<(String, Weight, Style)>,
    buffers: HashMap<u64,CachedText>,
    /// Updates so far, and how many of them a shaped run outlives its last use.
    updates: u64,
    keep: u64,
    fallback: SystemFallback,
}

/// The installed fonts, for glyphs the bundled and registered ones lack.
/// Scanning them takes up to half a second, so a thread does it: until it
/// is done such a glyph draws as the font's empty box and no frame waits.
enum SystemFallback { Unused, Loading(std::sync::Mutex<std::sync::mpsc::Receiver<FontCache>>), Loaded }

impl FontCache {
    fn new() -> Result<Self,String> {
        let mut db=glyphon::fontdb::Database::new();
        db.load_font_data(BODY_FONT.to_vec());
        let body_family=db.faces().next().and_then(|f|f.families.first()).map(|f|f.0.clone()).ok_or("bundled HUD body font failed to load")?;
        let body_ids:HashSet<_>=db.faces().map(|f|f.id).collect();
        db.load_font_data(TITLE_FONT.to_vec());
        let title_family=db.faces().find(|f|!body_ids.contains(&f.id)).and_then(|f|f.families.first()).map(|f|f.0.clone()).ok_or("bundled HUD title font failed to load")?;
        let mut cache=Self{fonts:FontSystem::new_with_locale_and_db("en-US".into(),db),body_family,title_family,custom:Vec::new(),buffers:HashMap::new(),updates:0,keep:0,fallback:SystemFallback::Unused};
        cache.sync_registered();
        Ok(cache)
    }

    /// Load fonts registered since the last call.
    fn sync_registered(&mut self) {
        let all=registered();
        for data in &all[self.custom.len().min(all.len())..] {
            let db=self.fonts.db_mut();
            let before:HashSet<_>=db.faces().map(|f|f.id).collect();
            db.load_font_data(data.to_vec());
            let face=db.faces().find(|f|!before.contains(&f.id)).map(|f|(f.families.first().map(|n|n.0.clone()).unwrap_or_default(),f.weight,f.style));
            self.custom.push(face.unwrap_or_else(||(self.body_family.clone(),Weight::SEMIBOLD,Style::Normal)));
        }
    }

    fn buffer(&mut self, text:&str, face:FontFace, size:f32, width:f32, align:TextAlign, wrap:Wrap)->Buffer {
        let mut buffer=Buffer::new(&mut self.fonts,Metrics::new(size,size*1.2));
        buffer.set_size(Some(width.max(1.0)),None);
        buffer.set_wrap(wrap);
        let (family,weight,style)=match face {
            FontFace::Body=>(&self.body_family,Weight::SEMIBOLD,Style::Normal),
            FontFace::Title=>(&self.title_family,Weight::EXTRA_BOLD,Style::Italic),
            FontFace::Custom(k)=>self.custom.get(k as usize).map_or((&self.body_family,Weight::SEMIBOLD,Style::Normal),|c|(&c.0,c.1,c.2)),
        };
        let attrs=Attrs::new().family(Family::Name(family)).weight(weight).style(style);
        let alignment=match align {TextAlign::Left=>Align::Left,TextAlign::Center=>Align::Center,TextAlign::Right=>Align::Right};
        buffer.set_text(text,&attrs,Shaping::Advanced,Some(alignment));
        buffer.shape_until_scroll(&mut self.fonts,false);
        buffer
    }

    fn update(&mut self,runs:&[TextRun])->usize {
        if runs.iter().any(|r|matches!(r.font,FontFace::Custom(k) if k as usize>=self.custom.len())) {self.sync_registered();}
        let mut changed=0;
        self.updates+=1;
        let now=self.updates;
        for run in runs {
            if let Some(cached)=self.buffers.get_mut(&run.id).filter(|cached|cached.matches(run)) {cached.drawn=now;continue;}
            let buffer=self.buffer(&run.text,run.font,run.font_size,run.width,run.align,Wrap::None);
            self.buffers.insert(run.id,CachedText{text:run.text.clone(),font:run.font,align:run.align,size:run.font_size.to_bits(),width:run.width.to_bits(),buffer,drawn:now});
            changed+=1;
        }
        let keep=self.keep;
        self.buffers.retain(|_,b|now-b.drawn<=keep);
        changed
    }

    #[cfg(test)]
    fn missing_glyphs(&self)->bool {!self.missing_text().is_empty()}

    /// The text among the shaped runs that needs a glyph no loaded font has.
    fn missing_text(&self)->Vec<(String,FontFace)> {
        self.buffers.values().filter(|b|b.buffer.layout_runs().any(|line|line.glyphs.iter().any(|g|g.glyph_id==0))).map(|b|(b.text.clone(),b.font)).collect()
    }

    /// Packaged Latin is deterministic. Only consult installed fonts when an
    /// actual requested Unicode glyph cannot be shaped by the loaded fonts.
    /// `texts` are shaped on the thread too, so the faces they need are open.
    fn load_fallback(&mut self,texts:Vec<(String,FontFace)>) {
        if !matches!(self.fallback,SystemFallback::Unused) {return;}
        let db=self.fonts.db().clone();
        let (body_family,title_family,custom)=(self.body_family.clone(),self.title_family.clone(),self.custom.clone());
        let load=move || {
            let mut db=db;db.load_system_fonts();
            let mut cache=FontCache{fonts:FontSystem::new_with_locale_and_db("en-US".into(),db),body_family,title_family,custom,buffers:HashMap::new(),updates:0,keep:0,fallback:SystemFallback::Loaded};
            for (text,face) in texts {cache.buffer(&text,face,32.0,1.0e6,TextAlign::Left,Wrap::None);}
            cache
        };
        let (send,receive)=std::sync::mpsc::channel();
        // A browser has no installed fonts to scan, and no threads here.
        #[cfg(target_arch="wasm32")]
        let _=send.send(load());
        #[cfg(not(target_arch="wasm32"))]
        if let Err(e)=std::thread::Builder::new().name("system fonts".into()).spawn(move||{let _=send.send(load());}) {
            eprintln!("HUD: no system font fallback: {e}");
        }
        self.fallback=SystemFallback::Loading(std::sync::Mutex::new(receive));
    }

    /// Take the installed fonts once their thread has them. True when they
    /// came in: everything shaped and rasterized before is stale.
    fn take_fallback(&mut self)->bool {
        let SystemFallback::Loading(receive)=&self.fallback else {return false};
        let got=receive.lock().unwrap_or_else(|e|e.into_inner()).try_recv();
        let Ok(cache)=got else {return false};
        let keep=self.keep;
        *self=cache;
        self.keep=keep;
        // Faces a game registered meanwhile.
        self.sync_registered();
        eprintln!("HUD: enabling system font fallback for requested non-bundled glyphs");
        true
    }
}

struct GpuImage { bind: wgpu::BindGroup, size: [u32; 2] }

pub struct HudRenderer {
    optics: Option<Box<crate::hud_optics::Pass>>,
    optics_active: bool,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    image_layout: wgpu::BindGroupLayout,
    linear: wgpu::Sampler,
    nearest: wgpu::Sampler,
    /// Bound for plain shapes and for pictures that are not (or no longer) uploaded.
    blank: wgpu::BindGroup,
    images: HashMap<HudImage, GpuImage>,
    /// Which provided picture each id holds (by `Arc` address).
    provided: HashMap<HudImage, usize>,
    spans: Vec<Vec<(Range<u32>, Option<HudImage>)>>,
    uniform: wgpu::Buffer,
    vertices: wgpu::Buffer,
    vertex_capacity: u64,
    layers: Vec<HudLayer>,
    srgb: bool,
    text: FontCache,
    swash: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    renderers: Vec<TextRenderer>,
    warmed: HashSet<(FontFace,u32)>,
    /// Fonts and sizes of the last list (or lists, with [`Self::keep_text`])
    /// and the update that last drew them: a size is warmed once it stays.
    last_sizes: HashMap<(FontFace,u32),u64>,
    size: [u32;2],
    /// To start a fresh glyph atlas when the old one is full.
    cache: Cache,
    format: wgpu::TextureFormat,
    full_said: bool,
    /// Stroked glyphs, by glyph and stroke width: their custom-glyph id
    /// and placement. The id indexes `stroke_images`.
    strokes: HashMap<(glyphon::CacheKey,u32),Option<(CustomGlyphId,swash::zeno::Placement)>>,
    stroke_images: Vec<Vec<u8>>,
    stroke_context: swash::scale::ScaleContext,
    text_phase_ms:[f64;3],
    cached_labels:cached_labels::Labels, cached_label_ids:HashSet<HudImage>,
    turned_text:turned_text::Turned, turned_ids:HashSet<HudImage>,
}

/// Custom glyph ids are 16 bit; past this the stroke cache (and the atlas
/// that holds them) starts over.
const MAX_STROKES: usize = 60_000;

/// Larger text (titles) is not warmed with the whole alphabet: at 4K that
/// alone can fill the glyph atlas.
const WARM_MAX_PX: f32 = 96.0;

/// A glyph's outline stroked `width` pixels each side of its edge (the
/// fill covers the inner half), as an alpha mask and its placement.
fn stroke_image(fonts:&mut FontSystem,context:&mut swash::scale::ScaleContext,key:glyphon::CacheKey,width:f32)->Option<(swash::zeno::Placement,Vec<u8>)> {
    use swash::scale::{Render,Source};
    use swash::zeno::{Cap,Format,Join,Stroke,Vector};
    let font=fonts.get_font(key.font_id,key.font_weight)?;
    let mut scaler=context.builder(font.as_swash()).size(f32::from_bits(key.font_size_bits)).hint(false).build();
    let mut stroke=Stroke::new(width*2.0);
    stroke.join(Join::Round).cap(Cap::Round);
    let image=Render::new(&[Source::Outline]).format(Format::Alpha).style(stroke)
        .offset(Vector::new(key.x_bin.as_float(),key.y_bin.as_float())).render(&mut scaler,key.glyph_id)?;
    (image.placement.width>0 && image.placement.height>0).then_some((image.placement,image.data))
}

/// The side a glyph atlas starts with, a power of two.
const ATLAS_SIDE:u32=1024;

/// An empty glyph atlas of `ATLAS_SIDE`. glyphon starts at 256 and doubles
/// when full, rasterizing every letter it holds again without its cache: a
/// frame of 250 ms once thousands of them came by. Growing an empty one is
/// free, and only a letter that doesn't fit makes it grow.
fn new_atlas(gpu:&Gpu,cache:&Cache,format:wgpu::TextureFormat)->TextAtlas {
    let mut atlas=TextAtlas::with_color_mode(&gpu.device,&gpu.queue,cache,format,if format.is_srgb(){ColorMode::Accurate}else{ColorMode::Web});
    let mut db=glyphon::fontdb::Database::new();
    // Even an empty text asks for a font.
    db.load_font_data(BODY_FONT.to_vec());
    let mut fonts=FontSystem::new_with_locale_and_db("en-US".into(),db);
    let buffer=Buffer::new(&mut fonts,Metrics::new(16.,16.));
    let mut viewport=Viewport::new(&gpu.device,cache);
    viewport.update(&gpu.queue,Resolution{width:ATLAS_SIDE,height:ATLAS_SIDE});
    let side=(ATLAS_SIDE/2+1) as f32;
    let block=[CustomGlyph{id:0,left:0.,top:0.,width:side,height:side,color:None,snap_to_physical_pixel:true,metadata:0}];
    let area=TextArea{buffer:&buffer,left:0.,top:0.,scale:1.,bounds:TextBounds::default(),default_color:Color::rgba(0,0,0,0),custom_glyphs:&block};
    let mut renderer=TextRenderer::new(&mut atlas,&gpu.device,wgpu::MultisampleState::default(),None);
    // Should it fail, the atlas is a small one that grows in play.
    let _=renderer.prepare_with_custom(&gpu.device,&gpu.queue,&mut fonts,&mut atlas,&viewport,[area],&mut SwashCache::new(),
        |r|Some(RasterizedCustomGlyph{data:vec![0;r.width as usize*r.height as usize],content_type:ContentType::Mask}));
    atlas.trim();
    atlas
}

impl HudRenderer {
    pub fn new(gpu:&Gpu,format:wgpu::TextureFormat)->Result<Self,String> {
        let layout=gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("HUD geometry"),entries:&[
            wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},
        ]});
        let uniform=gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("HUD display"),contents:bytemuck::cast_slice(&[1f32,1.0,0.0,0.0]),usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST});
        let bind=gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("HUD geometry"),layout:&layout,entries:&[wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()}]});
        let image_layout=gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("HUD picture"),entries:&[
            wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),count:None},
        ]});
        let sampler=|filter:wgpu::FilterMode,mip:wgpu::MipmapFilterMode|gpu.device.create_sampler(&wgpu::SamplerDescriptor{label:Some("HUD picture"),
            address_mode_u:wgpu::AddressMode::ClampToEdge,address_mode_v:wgpu::AddressMode::ClampToEdge,mag_filter:filter,min_filter:wgpu::FilterMode::Linear,mipmap_filter:mip,..Default::default()});
        let linear=sampler(wgpu::FilterMode::Linear,wgpu::MipmapFilterMode::Linear);
        let nearest=sampler(wgpu::FilterMode::Nearest,wgpu::MipmapFilterMode::Nearest);
        let blank=image_bind(gpu,&image_layout,&linear,&crate::picture::Picture::solid(1,1,[0,0,0,0]),"HUD blank picture");
        let shader=crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor{label:Some("HUD geometry"),source:wgpu::ShaderSource::Wgsl(include_str!("shaders/hud.wgsl").into())});
        let pipeline_layout=gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some("HUD geometry"),bind_group_layouts:&[Some(&layout),Some(&image_layout)],immediate_size:0});
        let pipeline=gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{
            label:Some("HUD geometry"),layout:Some(&pipeline_layout),
            vertex:wgpu::VertexState{module:&shader,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[Some(wgpu::VertexBufferLayout{array_stride:std::mem::size_of::<HudVertex>() as u64,step_mode:wgpu::VertexStepMode::Vertex,attributes:&wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x4,2=>Float32x4,3=>Float32x4]})]},
            primitive:wgpu::PrimitiveState::default(),depth_stencil:None,multisample:Default::default(),
            fragment:Some(wgpu::FragmentState{module:&shader,entry_point:Some("fs"),compilation_options:Default::default(),targets:&[Some(wgpu::ColorTargetState{format,blend:Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),write_mask:wgpu::ColorWrites::ALL})]}),
            multiview_mask:None,cache: gpu.pipeline_cache(),
        });
        let vertex_capacity=4096;
        let vertices=gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("HUD vertices"),size:vertex_capacity,usage:wgpu::BufferUsages::VERTEX|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let cache=Cache::new(&gpu.device);
        let viewport=Viewport::new(&gpu.device,&cache);
        let mut atlas=new_atlas(gpu,&cache,format);
        let renderer=TextRenderer::new(&mut atlas,&gpu.device,wgpu::MultisampleState::default(),None);
        Ok(Self{optics:None,optics_active:false,pipeline,bind,image_layout,linear,nearest,blank,images:HashMap::new(),provided:HashMap::new(),spans:Vec::new(),uniform,vertices,vertex_capacity,layers:Vec::new(),srgb:format.is_srgb(),text:FontCache::new()?,swash:SwashCache::new(),viewport,atlas,renderers:vec![renderer],last_sizes:HashMap::new(),warmed:HashSet::new(),size:[0;2],cache,format,full_said:false,strokes:HashMap::new(),stroke_images:Vec::new(),cached_labels:Default::default(),cached_label_ids:HashSet::new(),turned_text:Default::default(),turned_ids:HashSet::new(),text_phase_ms:[0.;3],stroke_context:swash::scale::ScaleContext::new()})
    }

    /// Upload (or replace) the picture drawn by `HudDrawList::image` with `id`.
    /// Linear pictures get a mip chain, so covers stay smooth when drawn small.
    pub fn set_image(&mut self,gpu:&Gpu,id:HudImage,picture:&crate::picture::Picture,filter:ImageFilter) {
        let sampler=match filter {ImageFilter::Linear=>&self.linear,ImageFilter::Nearest=>&self.nearest};
        let bind=image_bind(gpu,&self.image_layout,sampler,picture,"HUD picture");
        self.images.insert(id,GpuImage{bind,size:[picture.width,picture.height]});
    }
    pub fn remove_image(&mut self,id:HudImage) {self.images.remove(&id);self.provided.remove(&id);}
    /// Uploaded size, if any.
    pub fn image_size(&self,id:HudImage)->Option<[u32;2]> {self.images.get(&id).map(|i|i.size)}

    /// Keep the shaped text of a list for this many draws of other lists, for
    /// a renderer that takes turns between several (`screen::Screen`). Their
    /// runs need ids that differ from list to list.
    pub fn keep_text(&mut self,draws:u64) {self.text.keep=draws;}

    pub fn prepare(&mut self,gpu:&Gpu,list:&HudDrawList)->Result<HudStats,String> {
        // Turned text becomes pictures first, so every path below draws it.
        if self.text.take_fallback() {self.swash=SwashCache::new();self.warmed.clear();self.cached_labels.clear();self.turned_text.clear();}
        let turned=self.turned_text.convert(list,&mut self.text,&mut self.swash,&mut self.stroke_context);
        let alive=self.turned_text.ids();
        for id in self.turned_ids.difference(&alive) {self.images.remove(id);self.provided.remove(id);}
        self.turned_ids=alive;
        let list=turned.as_ref().unwrap_or(list);
        self.optics_active=false;
        if !list.optics.is_empty() {
            if list.optics.len()>4 || list.size.contains(&0) || list.size.iter().any(|v|*v>16384) || list.optics.iter().any(|v|v.rect.iter().any(|x|!x.is_finite()) || v.rect[0]<0. || v.rect[1]<0. || v.rect[2]<=0. || v.rect[3]<=0. || v.rect[0]+v.rect[2]>list.size[0] as f32+0.01 || v.rect[1]+v.rect[3]>list.size[1] as f32+0.01 || !v.curvature.is_finite() || v.curvature.abs()>0.1 || !v.glow.is_finite() || !(0.0..=2.0).contains(&v.glow)) {return Err("invalid HUD optics viewport".into());}
            if self.optics.as_ref().is_none_or(|p|p.size()!=list.size) {self.optics=Some(Box::new(crate::hud_optics::Pass::new(gpu,list.size,self.format)?));}
            let (mut stats,flat)=self.optics.as_mut().unwrap().prepare(gpu,list,self.srgb)?;
            self.layers.clear();
            self.spans.clear();
            if let Some(flat)=flat {
                let ui=self.prepare_flat(gpu,&flat)?;
                stats.vertices+=ui.vertices;
                stats.text_runs+=ui.text_runs;
                stats.glyphs+=ui.glyphs;
                stats.reshaped+=ui.reshaped;
                stats.prepare_ms+=ui.prepare_ms;
                for (total,extra) in stats.phase_ms.iter_mut().zip(ui.phase_ms){*total+=extra;}
            }
            self.optics_active=true;
            return Ok(stats);
        }
        self.prepare_flat(gpu,list)
    }

    fn prepare_flat(&mut self,gpu:&Gpu,list:&HudDrawList)->Result<HudStats,String>{
        let begin=Instant::now();
        self.layers.clear(); self.spans.clear();
        if list.text.len()>MAX_RUNS {return Err("HUD draw list exceeds bounded capacity".into());}
        let mut ids=HashSet::new();
        for run in &list.text {
            if !ids.insert(run.id){return Err(format!("duplicate HUD text id {}",run.id));}
            if !run.font_size.is_finite() || !(1.0..=512.0).contains(&run.font_size) || !run.width.is_finite() || run.width<0.0 || run.text.len()>16_384 || !run.position.iter().chain(run.bounds.iter()).all(|v|v.is_finite()) || run.bounds[2]<0.0 || run.bounds[3]<0.0 {
                return Err(format!("invalid HUD text layout {}",run.id));
            }
        }
        let converted=if list.cached_text {self.cached_labels.convert(list,&mut self.text,&mut self.swash)?}else{None};
        let alive=self.cached_labels.ids();
        for id in self.cached_label_ids.difference(&alive) {self.images.remove(id);self.provided.remove(id);}
        self.cached_label_ids=alive;
        let list=converted.as_ref().unwrap_or(list);
        for (id,picture,filter) in &list.pictures {
            let at=std::sync::Arc::as_ptr(picture) as usize;
            if self.provided.get(id)!=Some(&at) {self.set_image(gpu,*id,picture,*filter);self.provided.insert(*id,at);}
        }
        // A failed prepare must not advertise stale overlay draw buffers.
        self.layers.clear();
        self.spans.clear();
        if list.size.contains(&0){return Err("HUD output dimensions must be positive".into());}
        if list.text.len()>MAX_RUNS || list.vertices.len()>MAX_VERTICES{return Err("HUD draw list exceeds bounded capacity".into());}
        let layers = list.layer_ranges()?;
        if list.vertices.iter().any(|v|!v.position.iter().chain(v.color.iter()).chain(v.clip.iter()).chain(v.shape.iter()).all(|f|f.is_finite())){return Err("non-finite HUD geometry".into());}
        if self.size!=list.size {self.size=list.size;self.warmed.clear();}
        self.viewport.update(&gpu.queue,Resolution{width:list.size[0],height:list.size[1]});
        gpu.queue.write_buffer(&self.uniform,0,bytemuck::cast_slice(&[list.size[0] as f32,list.size[1] as f32,if self.srgb{1.0}else{0.0},0.0]));
        let bytes=bytemuck::cast_slice(&list.vertices);
        if bytes.len() as u64>self.vertex_capacity {
            self.vertex_capacity=(bytes.len() as u64).next_power_of_two();
            self.vertices=gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("HUD vertices"),size:self.vertex_capacity,usage:wgpu::BufferUsages::VERTEX|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        }
        if !bytes.is_empty(){gpu.queue.write_buffer(&self.vertices,0,bytes);}
        let uploaded=Instant::now();
        let reshaped=self.text.update(&list.text);
        if reshaped>0 && matches!(self.text.fallback,SystemFallback::Unused) {
            let missing=self.text.missing_text();
            if !missing.is_empty() {self.text.load_fallback(missing);}
        }
        let shaped=Instant::now();self.text_phase_ms.fill(0.);
        // A full glyph atlas (huge titles at 4K) starts a fresh one once; if
        // the text still does not fit, this frame draws without it rather
        // than failing the game.
        match self.prepare_text(gpu,list,&layers) {
            Err(glyphon::PrepareError::AtlasFull) => {
                self.atlas=new_atlas(gpu,&self.cache,self.format);
                self.renderers.clear();
                self.warmed.clear();
                self.strokes.clear();self.stroke_images.clear();
                if let Err(e)=self.prepare_text(gpu,list,&layers) {
                    if !std::mem::replace(&mut self.full_said,true) { eprintln!("HUD text left out: {e}"); }
                    self.atlas=new_atlas(gpu,&self.cache,self.format);
                    self.renderers.clear();
                    self.warmed.clear();
                    self.strokes.clear();self.stroke_images.clear();
                    let none=HudDrawList::new(list.size);
                    self.prepare_text(gpu,&none,&none.layer_ranges()?).map_err(|e|format!("HUD text preparation: {e}"))?;
                    self.renderers.resize_with(layers.len().max(1),||TextRenderer::new(&mut self.atlas,&gpu.device,wgpu::MultisampleState::default(),None));
                }
            }
            r => r.map_err(|e|format!("HUD text preparation: {e}"))?,
        }
        let (now,keep)=(self.text.updates,self.text.keep);
        self.last_sizes.extend(list.text.iter().map(|r|((r.font,r.font_size.to_bits()),now)));
        self.last_sizes.retain(|_,drawn|now-*drawn<=keep);
        self.spans = layers.iter().map(|layer| list.image_spans(layer.vertices.clone())).collect();
        self.layers = layers;
        let glyphs=self.text.buffers.values().map(|b|b.buffer.layout_runs().map(|line|line.glyphs.len()).sum::<usize>()).sum();
        // Atlas remains GPU-resident. Bound the auxiliary CPU raster cache if
        // repeated window sizes or many changing Unicode names expand it.
        if self.swash.image_cache.len()>16_384 {self.swash.image_cache.clear();self.swash.outline_command_cache.clear();}
        Ok(HudStats{text_runs:list.text.len(),glyphs,vertices:list.vertices.len(),reshaped,prepare_ms:begin.elapsed().as_secs_f64()*1000.0,phase_ms:[(uploaded-begin).as_secs_f64()*1000.,(shaped-uploaded).as_secs_f64()*1000.,self.text_phase_ms[0],self.text_phase_ms[1],self.text_phase_ms[2]]})
    }

    /// Glyphs for every text layer into the shared atlas.
    fn prepare_text(&mut self,gpu:&Gpu,list:&HudDrawList,layers:&[HudLayer])->Result<(),glyphon::PrepareError> {
        let start=Instant::now();
        // Release last frame's pin set, preserving the atlas's resident glyphs.
        self.atlas.trim();
        // Prepare invisible warm text first: uploads the complete instrument
        // alphabet before changing digits can introduce a rasterization hitch.
        let mut warm=Vec::new();
        // Only a size that was there last frame too: text scaled by distance
        // has a new size every frame and would rasterize an alphabet for each
        // (25 ms a frame for Hexstead's 19 numbers). One size per frame, so a
        // menu that opens with ten sizes does not hold one frame up.
        for run in &list.text {
            let size=(run.font,run.font_size.to_bits());
            if run.font_size<=WARM_MAX_PX && self.last_sizes.contains_key(&size) && self.warmed.insert(size) {
                warm.push(self.text.buffer(WARM_TEXT,run.font,run.font_size,list.size[0] as f32,TextAlign::Left,Wrap::Glyph));
                break;
            }
        }
        if !warm.is_empty() {
            let areas=warm.iter().map(|buffer|TextArea{buffer,left:0.0,top:0.0,scale:1.0,bounds:TextBounds::default(),default_color:Color::rgba(255,255,255,0),custom_glyphs:&[]});
            if self.renderers.is_empty() { self.renderers.push(TextRenderer::new(&mut self.atlas,&gpu.device,wgpu::MultisampleState::default(),None)); }
            self.renderers[0].prepare(&gpu.device,&gpu.queue,&mut self.text.fonts,&mut self.atlas,&self.viewport,areas,&mut self.swash)?;
        }
        while self.renderers.len() < layers.len() {
            self.renderers.push(TextRenderer::new(&mut self.atlas,&gpu.device,wgpu::MultisampleState::default(),None));
        }
        // One retained glyph buffer per layer, one shared atlas/font cache.
        // Do not trim between layers: earlier glyphs stay pinned while later
        // overlays are prepared. Atlas growth preserves glyph coordinates.
        if self.stroke_images.len()>MAX_STROKES { return Err(glyphon::PrepareError::AtlasFull); }
        let warmed=Instant::now();self.text_phase_ms[0]+=(warmed-start).as_secs_f64()*1000.;
        let strokes:Vec<Vec<CustomGlyph>>=list.text.iter().map(|run| list.outlines.get(&run.id).map_or_else(Vec::new,|o|self.stroke_glyphs(run.id,o))).collect();
        let outlined=Instant::now();self.text_phase_ms[1]+=(outlined-warmed).as_secs_f64()*1000.;
        let images=&self.stroke_images;
        for (renderer, layer) in self.renderers.iter_mut().zip(layers) {
            let areas=list.text[layer.text.clone()].iter().zip(&strokes[layer.text.clone()]).map(|(run,stroke)| {
                let [x,y,w,h]=run.bounds;
                TextArea{buffer:&self.text.buffers[&run.id].buffer,left:run.position[0],top:run.position[1],scale:1.0,
                    bounds:TextBounds{left:x.ceil() as i32,top:y.ceil() as i32,right:(x+w).floor() as i32,bottom:(y+h).floor() as i32},
                    default_color:Color::rgba(run.color[0],run.color[1],run.color[2],run.color[3]),custom_glyphs:stroke}
            });
            // Custom glyphs (the strokes) go down before the area's letters.
            renderer.prepare_with_custom(&gpu.device,&gpu.queue,&mut self.text.fonts,&mut self.atlas,&self.viewport,areas,&mut self.swash,
                |req| images.get(req.id as usize).map(|data| RasterizedCustomGlyph{data:data.clone(),content_type:ContentType::Mask}))?;
        }
        self.text_phase_ms[2]+=outlined.elapsed().as_secs_f64()*1000.;
        Ok(())
    }

    /// The stroke under every letter of run `id`, as custom glyphs placed
    /// like glyphon places the letters themselves.
    fn stroke_glyphs(&mut self,id:u64,outline:&Outline)->Vec<CustomGlyph> {
        let Some(text)=self.text.buffers.get(&id) else { return Vec::new() };
        let c=outline.color;
        let color=Some(Color::rgba(c[0],c[1],c[2],c[3]));
        let mut out=Vec::new();
        for run in text.buffer.layout_runs() {
            for glyph in run.glyphs.iter() {
                let physical=glyph.physical((0.0,0.0),1.0);
                let key=(physical.cache_key,outline.width.to_bits());
                let entry=match self.strokes.get(&key) {
                    Some(e)=>*e,
                    None=>{
                        let e=stroke_image(&mut self.text.fonts,&mut self.stroke_context,physical.cache_key,outline.width).map(|(placement,data)| {
                            self.stroke_images.push(data);
                            ((self.stroke_images.len()-1) as CustomGlyphId,placement)
                        });
                        self.strokes.insert(key,e);
                        e
                    }
                };
                let Some((gid,p))=entry else { continue };
                out.push(CustomGlyph{id:gid,left:(physical.x+p.left) as f32,top:(run.line_y.round() as i32+physical.y-p.top) as f32,
                    width:p.width as f32,height:p.height as f32,color,snap_to_physical_pixel:true,metadata:0});
            }
        }
        out
    }

    pub fn render(&self,pass:&mut wgpu::RenderPass<'_>)->Result<(),String> {
        if self.optics_active {self.optics.as_ref().unwrap().render(pass);}
        for ((layer, renderer), spans) in self.layers.iter().zip(&self.renderers).zip(&self.spans) {
            if !layer.vertices.is_empty() {
                // Glyph rendering changes pipeline/bindings/vertex buffer.
                // Rebind all geometry state at each subsequent overlay.
                pass.set_pipeline(&self.pipeline);pass.set_bind_group(0,&self.bind,&[]);
                pass.set_vertex_buffer(0,self.vertices.slice(..));
                for (range,image) in spans {
                    let bind=image.and_then(|id|self.images.get(&id)).map_or(&self.blank,|i|&i.bind);
                    pass.set_bind_group(1,bind,&[]);pass.draw(range.clone(),0..1);
                }
            }
            renderer.render(&self.atlas,&self.viewport,pass).map_err(|e|format!("HUD rendering: {e}"))?;
        }
        Ok(())
    }
}

/// Texture with a CPU box-filtered mip chain (premultiplied, so transparent
/// edges do not darken; the shader divides alpha back out).
fn image_bind(gpu:&Gpu,layout:&wgpu::BindGroupLayout,sampler:&wgpu::Sampler,picture:&crate::picture::Picture,label:&str)->wgpu::BindGroup {
    let mut level:Vec<u8>=picture.rgba.chunks_exact(4).flat_map(|p|{let a=p[3] as u32;[(p[0] as u32*a/255) as u8,(p[1] as u32*a/255) as u8,(p[2] as u32*a/255) as u8,p[3]]}).collect();
    let (mut w,mut h)=(picture.width,picture.height);
    let mips=w.max(h).ilog2()+1;
    let texture=gpu.device.create_texture(&wgpu::TextureDescriptor{label:Some(label),size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},
        mip_level_count:mips,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,
        usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
    for mip in 0..mips {
        gpu.queue.write_texture(wgpu::TexelCopyTextureInfo{texture:&texture,mip_level:mip,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},&level,
            wgpu::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(4*w),rows_per_image:Some(h)},wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1});
        if mip+1==mips {break;}
        let (nw,nh)=((w/2).max(1),(h/2).max(1));
        let mut next=vec![0u8;(nw*nh*4) as usize];
        for y in 0..nh { for x in 0..nw { for c in 0..4 {
            let mut sum=0u32;
            for (dx,dy) in [(0,0),(1,0),(0,1),(1,1)] {let sx=(x*2+dx).min(w-1);let sy=(y*2+dy).min(h-1);sum+=level[((sy*w+sx)*4+c) as usize] as u32;}
            next[((y*nw+x)*4+c) as usize]=((sum+2)/4) as u8;
        }}}
        level=next;w=nw;h=nh;
    }
    let view=texture.create_view(&Default::default());
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some(label),layout,entries:&[
        wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&view)},
        wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(sampler)}]})
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_fingerprint_changes_with_what_is_drawn() {
        let list = |text: &str, x: f32| {
            let mut l = HudDrawList::new([64, 64]);
            l.rect([x, 0.0, 4.0, 4.0], [1.0; 4], [0.0, 0.0, 64.0, 64.0]);
            l.text.push(TextRun { id: 1, text: text.into(), position: [0.0; 2], bounds: [0.0, 0.0, 64.0, 64.0], font_size: 12.0, color: [255; 4], font: FontFace::Body, align: TextAlign::Left, width: 60.0 });
            l.fingerprint()
        };
        assert_eq!(list("A", 1.0), list("A", 1.0));
        assert_ne!(list("A", 1.0), list("B", 1.0));
        assert_ne!(list("A", 1.0), list("A", 2.0));
    }

    /// A renderer that takes turns between lists keeps the text of each.
    #[test]
    fn text_kept_between_turns_is_not_shaped_again() {
        let run = |id: u64, text: &str| TextRun { id, text: text.into(), position: [0.0; 2], bounds: [0.0, 0.0, 64.0, 64.0], font_size: 12.0, color: [255; 4], font: FontFace::Body, align: TextAlign::Left, width: 60.0 };
        let mut fonts = FontCache::new().unwrap();
        assert_eq!([fonts.update(&[run(1, "A")]), fonts.update(&[run(2, "B")]), fonts.update(&[run(1, "A")])], [1, 1, 1]);
        fonts.keep = 2;
        assert_eq!([fonts.update(&[run(2, "B")]), fonts.update(&[run(1, "A")]), fonts.update(&[run(2, "C")])], [1, 0, 1]);
        for _ in 0..3 { fonts.update(&[]); }
        assert!(fonts.buffers.is_empty());
    }

    use super::*;
    #[test]
    fn pictures_split_draws_by_image_and_plain_shapes_keep_the_blank_binding() {
        let mut list=HudDrawList::new([100,100]);let clip=[0.0,0.0,100.0,100.0];
        list.rect([0.0,0.0,10.0,10.0],[1.0;4],clip);
        list.image([0.0,0.0,10.0,10.0],HudImage(7),[0.0,0.0,1.0,1.0],[1.0;4],clip);
        list.image([10.0,0.0,10.0,10.0],HudImage(7),[1.0,0.0,-1.0,1.0],[1.0;4],clip);
        list.circle([5.0,5.0],3.0,[1.0;4],clip);
        assert_eq!(list.image_spans(0..24),vec![(0..6,None),(6..18,Some(HudImage(7))),(18..24,None)]);
        assert_eq!(list.image_spans(12..24),vec![(12..18,Some(HudImage(7))),(18..24,None)]);
        assert_eq!(list.vertices[12].shape,[1.0,0.0,0.0,3.0],"mirrored uv");
        let mut plain=HudDrawList::new([10,10]);plain.rect([0.0,0.0,1.0,1.0],[1.0;4],clip);
        assert_eq!(plain.image_spans(0..6),vec![(0..6,None)]);
    }
    #[test]
    fn gpu_glass_projection_stays_in_its_view_and_flat_menus_restore() {
        let gpu=Gpu::new().unwrap();let format=wgpu::TextureFormat::Rgba8Unorm;
        let presenter=crate::present::Presenter::new(&gpu,format);
        let mut hud=HudRenderer::new(&gpu,format).unwrap();
        let background=gpu.device.create_texture_with_data(&gpu.queue,&wgpu::TextureDescriptor{label:None,size:wgpu::Extent3d{width:128,height:64,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format,usage:wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]},Default::default(),&[10u8,10,10,255].repeat(128*64));
        let mut list=HudDrawList::new([128,64]);
        let left=[0.,0.,64.,64.];list.rect([26.,26.,12.,12.],[1.,0.,0.,1.],left);
        list.optics.push(Optics{rect:left,curvature:0.035,glow:1.,quiet:false});
        hud.prepare(&gpu,&list).unwrap();
        let out=presenter.capture_rgba(&gpu,&background,format,Some(&hud)).unwrap();
        assert!(out[(32*128+32)*4]>150,"sharp red core survives projection");
        assert_eq!(&out[(32*128+70)*4..(32*128+70)*4+3],&[10,10,10],"no glow or smoked film in the other view");
        list.begin_screen_space();
        let clip=[0.,0.,128.,64.];
        list.rect([6.,5.,100.,4.],[0.,1.,0.,1.],clip);
        hud.prepare(&gpu,&list).unwrap();
        let with_bar=presenter.capture_rgba(&gpu,&background,format,Some(&hud)).unwrap();
        list.optics.clear();hud.prepare(&gpu,&list).unwrap();
        let flat=presenter.capture_rgba(&gpu,&background,format,Some(&hud)).unwrap();
        for y in 5..9 {
            let row=(128*y+6)*4..(128*y+106)*4;
            assert_eq!(&with_bar[row.clone()],&flat[row],"flat toolbar crosses the optics boundary at its original pixels");
        }
        assert_eq!(&flat[(32*128+32)*4..(32*128+32)*4+3],&[255,0,0],"menu exits optics path");
        list.optics.push(Optics{rect:[0.,0.,129.,64.],curvature:0.,glow:1.,quiet:false});
        assert!(hud.prepare(&gpu,&list).is_err());
    }
    #[test]
    fn gpu_pictures_draw_mirrored_tinted_and_missing_ones_stay_invisible() {
        let gpu=Gpu::new().unwrap();let format=wgpu::TextureFormat::Rgba8Unorm;
        let presenter=crate::present::Presenter::new(&gpu,format);
        let mut hud=HudRenderer::new(&gpu,format).unwrap();
        // Left half red, right half half-transparent blue.
        let rgba:Vec<u8>=(0..4*4).flat_map(|i|if i%4<2{[255,0,0,255]}else{[0,0,255,128]}).collect();
        hud.set_image(&gpu,HudImage(1),&crate::picture::Picture::new(4,4,rgba).unwrap(),ImageFilter::Nearest);
        let background=gpu.device.create_texture_with_data(&gpu.queue,&wgpu::TextureDescriptor{label:None,size:wgpu::Extent3d{width:64,height:32,depth_or_array_layers:1},
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,usage:wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]},
            Default::default(),&[255u8,255,255,255].repeat(64*32));
        let mut list=HudDrawList::new([64,32]);let clip=[0.0,0.0,64.0,32.0];
        list.image([0.0,0.0,16.0,16.0],HudImage(1),[0.0,0.0,1.0,1.0],[1.0;4],clip);
        list.image([16.0,0.0,16.0,16.0],HudImage(1),[1.0,0.0,-1.0,1.0],[1.0;4],clip);
        list.image([32.0,0.0,16.0,16.0],HudImage(1),[0.0,0.0,1.0,1.0],[0.0,1.0,0.0,1.0],clip);
        list.image([48.0,0.0,16.0,16.0],HudImage(99),[0.0,0.0,1.0,1.0],[1.0;4],clip);
        list.rect([0.0,16.0,64.0,16.0],[0.0,0.0,0.0,1.0],clip);
        hud.prepare(&gpu,&list).unwrap();
        let out=presenter.capture_rgba(&gpu,&background,format,Some(&hud)).unwrap();
        let px=|x:usize,y:usize|{let i=(y*64+x)*4;[out[i],out[i+1],out[i+2]]};
        assert_eq!(px(2,8),[255,0,0],"left half red");
        let blend=px(13,8);assert!(blend[2]==255 && (120..=136).contains(&blend[0]),"half blue over white: {blend:?}");
        assert_eq!(px(17,8),blend,"mirrored: blue on the left");assert_eq!(px(30,8),[255,0,0]);
        assert_eq!(px(34,8),[0,0,0],"green tint times red");
        assert_eq!(px(56,8),[255,255,255],"missing picture draws nothing");
        assert_eq!(px(8,24),[0,0,0],"plain shapes still draw");
    }
    #[test]
    fn gpu_rings_and_discs_are_smooth_round_shapes() {
        let gpu=Gpu::new().unwrap();let format=wgpu::TextureFormat::Rgba8Unorm;
        let presenter=crate::present::Presenter::new(&gpu,format);
        let mut hud=HudRenderer::new(&gpu,format).unwrap();
        let background=gpu.device.create_texture_with_data(&gpu.queue,&wgpu::TextureDescriptor{label:None,size:wgpu::Extent3d{width:64,height:32,depth_or_array_layers:1},
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,usage:wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]},
            Default::default(),&[0u8,0,0,255].repeat(64*32));
        let mut list=HudDrawList::new([64,32]);let clip=[0.0,0.0,64.0,32.0];
        list.ring([16.0,16.0],10.0,2.0,[1.0;4],clip);
        list.circle([48.0,16.0],10.0,[1.0;4],clip);
        hud.prepare(&gpu,&list).unwrap();
        let out=presenter.capture_rgba(&gpu,&background,format,Some(&hud)).unwrap();
        let px=|x:usize,y:usize|out[(y*64+x)*4];
        assert!(px(26,16)>240,"on the ring");assert_eq!(px(16,16),0,"hollow centre");assert_eq!(px(16,30),0,"outside");
        assert!(px(48,16)>240,"disc");assert_eq!(px(48,30),0,"outside the disc");
        let edge=px(16+(11.0f32*0.7071) as usize,16+(11.0f32*0.7071) as usize);assert!(edge>0,"diagonal rim is drawn");
    }
    #[test]
    fn outlined_text_gets_a_real_stroke() {
        let gpu=Gpu::new().unwrap();let format=wgpu::TextureFormat::Rgba8Unorm;
        let presenter=crate::present::Presenter::new(&gpu,format);
        let mut hud=HudRenderer::new(&gpu,format).unwrap();
        let (w,h)=(240usize,80usize);
        let background=gpu.device.create_texture_with_data(&gpu.queue,&wgpu::TextureDescriptor{label:None,size:wgpu::Extent3d{width:w as u32,height:h as u32,depth_or_array_layers:1},
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,usage:wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]},
            Default::default(),&[128u8,128,128,255].repeat(w*h));
        let shot=|hud:&mut HudRenderer,outline:bool| {
            let mut list=HudDrawList::new([w as u32,h as u32]);
            list.text.push(TextRun{id:7,text:"Wave 3".into(),position:[12.0,10.0],bounds:[0.0,0.0,w as f32,h as f32],font_size:48.0,color:[255;4],font:FontFace::Body,align:TextAlign::Left,width:w as f32});
            if outline { list.outline(7,4.0,[0,0,0,255]); }
            hud.prepare(&gpu,&list).unwrap();
            presenter.capture_rgba(&gpu,&background,format,Some(hud)).unwrap()
        };
        let count=|px:&[u8],f:&dyn Fn(&[u8])->bool| px.chunks(4).filter(|p|f(p)).count();
        let plain=shot(&mut hud,false);
        let stroked=shot(&mut hud,true);
        if let Ok(dir)=std::env::var("HUD_OUTLINE_PNG") { crate::write_png(std::path::Path::new(&dir),w as u32,h as u32,&stroked).unwrap(); }
        let dark=|p:&[u8]|p[0]<40&&p[1]<40&&p[2]<40;
        let white=|p:&[u8]|p[0]>230;
        assert_eq!(count(&plain,&dark),0,"no stroke without an outline");
        assert!(count(&stroked,&dark)>300,"a dark stroke around the letters: {}",count(&stroked,&dark));
        assert!(count(&stroked,&white)*10>count(&plain,&white)*7,"the white fill stays on top");
    }

    #[test]
    fn only_a_font_size_that_stays_gets_its_alphabet() {
        let gpu=Gpu::new().unwrap();
        let mut hud=HudRenderer::new(&gpu,wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
        let mut list=HudDrawList::new([320,180]);
        for id in 0..3 {let mut r=run();r.id=id;list.text.push(r);}
        for frame in 0..20 {
            for (i,r) in list.text.iter_mut().enumerate() {r.font_size=20.0+i as f32+frame as f32*0.01;}
            hud.prepare(&gpu,&list).unwrap();
        }
        assert!(hud.warmed.is_empty(),"a size that changes every frame is never warmed");
        for warm in 1..=3 {hud.prepare(&gpu,&list).unwrap();assert_eq!(hud.warmed.len(),warm);}
    }

    #[test]
    fn lists_that_take_turns_get_their_alphabets_too() {
        let gpu=Gpu::new().unwrap();
        for (keep,warmed) in [(0,0),(2,2)] {
            let mut hud=HudRenderer::new(&gpu,wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
            hud.keep_text(keep);
            for turn in 0..8u64 {
                let mut list=HudDrawList::new([320,180]);
                list.text.push(TextRun{id:turn%2,font_size:20.0+(turn%2) as f32,..run()});
                hud.prepare(&gpu,&list).unwrap();
            }
            assert_eq!(hud.warmed.len(),warmed,"lists kept: {keep}");
        }
    }

    #[test]
    fn a_full_glyph_atlas_never_fails_the_frame() {
        // A small device: one huge title fills its largest glyph atlas.
        crate::gpu::TEST_MAX_TEXTURE.with(|c| c.set(Some(1024)));
        let gpu=Gpu::new().unwrap();
        crate::gpu::TEST_MAX_TEXTURE.with(|c| c.set(None));
        let mut hud=HudRenderer::new(&gpu,wgpu::TextureFormat::Rgba8Unorm).unwrap();
        let mut list=HudDrawList::new([3840,2160]);
        list.text.push(TextRun{id:1,text:"ABCDEFGHIJKLMNOPQRSTUVWXYZ".into(),position:[0.0;2],bounds:[0.0,0.0,3840.0,2160.0],font_size:400.0,color:[255;4],font:FontFace::Body,align:TextAlign::Left,width:3840.0});
        hud.prepare(&gpu,&list).expect("a full atlas leaves text out, never errors");
        list.text[0].text="Level 2".into();
        list.text[0].font_size=120.0;
        hud.prepare(&gpu,&list).expect("and the next frame draws again");
    }

    fn run()->TextRun {TextRun{id:1,text:"Zoë Ångström 120 km/h".into(),position:[0.0;2],bounds:[0.0,0.0,600.0,100.0],font_size:32.0,color:[255;4],font:FontFace::Body,align:TextAlign::Left,width:600.0}}
    #[test]
    fn registered_fonts_shape_and_measure() {
        static FACE: &[u8] = include_bytes!("../../../assets/fonts/Barlow-SemiBold.ttf");
        let face = register_font(FACE);
        assert_eq!(register_font(FACE), face, "registering twice gives the same face");
        let mut cache = FontCache::new().unwrap();
        let mut text = run(); text.font = face;
        assert_eq!(cache.update(&[text]), 1);
        assert!(!cache.missing_glyphs());
        let [w, h] = measure("ABC", face, 20.0);
        let [w2, _] = measure("ABCABC", face, 20.0);
        assert!(w > 10.0 && (w2 - 2.0 * w).abs() < 2.0 && (h - 24.0).abs() < 0.01, "{w} {w2} {h}");
    }
    #[test]
    fn polygons_and_arcs_make_whole_triangles() {
        let mut list = HudDrawList::new([100, 100]);
        list.polygon(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], [1.0; 4], [0.0, 0.0, 100.0, 100.0]);
        assert_eq!(list.vertices.len(), 12);
        list.arc([50.0, 50.0], 20.0, 0.0, 1.0, 4.0, [1.0; 4], [0.0, 0.0, 100.0, 100.0]);
        assert_eq!(list.vertices.len() % 3, 0);
        assert!(list.layer_ranges().is_ok());
    }
    #[test]
    fn bundled_fonts_shape_latin_without_system_dependencies() {
        let mut cache=FontCache::new().unwrap();let mut text=run();
        for font in [FontFace::Body,FontFace::Title] {text.font=font;assert_eq!(cache.update(&[text.clone()]),1);assert!(!cache.missing_glyphs());}
        assert!(matches!(cache.fallback,SystemFallback::Unused));assert!(FONT_LICENSE.contains("SIL OPEN FONT LICENSE"));
    }
    /// A glyph no bundled font has never holds up the frame that asks for it.
    #[test]
    fn installed_fonts_load_off_the_frame_thread() {
        let mut cache=FontCache::new().unwrap();let mut text=run();text.text="\u{271d} \u{4e2d}".into();
        cache.update(&[text.clone()]);
        let missing=cache.missing_text();assert_eq!(missing.len(),1);
        cache.load_fallback(missing);
        assert!(matches!(cache.fallback,SystemFallback::Loading(_)));
        // Text goes on meanwhile, and a game may register a face.
        let face=register_font(include_bytes!("../../../assets/fonts/Barlow-SemiBold.ttf"));
        let begin=Instant::now();
        while !cache.take_fallback() {
            assert!(begin.elapsed().as_secs()<60,"the installed fonts never came");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(matches!(cache.fallback,SystemFallback::Loaded)&&cache.buffers.is_empty());
        let FontFace::Custom(k)=face else {panic!()};assert!((k as usize)<cache.custom.len());
        assert_eq!(cache.update(&[text]),1);
    }
    #[test]
    fn text_cache_ignores_position_color_and_clip_but_tracks_layout_changes() {
        let mut cache=FontCache::new().unwrap();let mut text=run();
        assert_eq!(cache.update(&[text.clone()]),1);text.position=[400.0,200.0];text.color=[255,0,0,128];text.bounds[0]=300.0;
        assert_eq!(cache.update(&[text.clone()]),0);text.text.push('!');assert_eq!(cache.update(&[text.clone()]),1);
        text.width=450.0;assert_eq!(cache.update(&[text.clone()]),1);text.font_size=48.0;assert_eq!(cache.update(&[text.clone()]),1);
        text.align=TextAlign::Right;assert_eq!(cache.update(&[text]),1);cache.update(&[]);assert!(cache.buffers.is_empty());
    }
    #[test]
    fn geometry_preserves_each_players_clip_and_has_finite_degenerate_handling() {
        let mut list=HudDrawList::new([3840,2160]);let clip=[1924.0,1084.0,1916.0,1076.0];
        list.rect([1940.0,1100.0,100.0,40.0],[1.0;4],clip);list.circle([2000.0,1200.0],20.0,[1.0;4],clip);
        list.line([2000.0,1300.0],[2040.0,1300.0],3.0,[1.0;4],clip);
        list.line([0.0;2],[0.0;2],3.0,[1.0;4],clip);assert_eq!(list.vertices.len(),18);
        assert!(list.vertices.iter().all(|v|v.clip==clip && v.position.iter().all(|x|x.is_finite())));
    }

    #[test]
    fn overlay_geometry_follows_base_text_and_nested_overlay_is_last() {
        let mut list=HudDrawList::new([800,600]);
        let clip=[0.0,0.0,800.0,600.0];
        // All three rectangles and text layouts overlap deliberately. Merely
        // appending vertices/text to their old global batches cannot pass.
        for layer in 0..3 {
            if layer>0 {list.begin_overlay();}
            list.rect([0.0,0.0,600.0,100.0],[layer as f32/2.0,0.0,0.0,1.0],clip);
            let mut text=run();text.id=layer+1;list.text.push(text);
        }
        let layers=list.layer_ranges().unwrap();
        assert_eq!(layers,vec![
            HudLayer{vertices:0..6,text:0..1},
            HudLayer{vertices:6..12,text:1..2},
            HudLayer{vertices:12..18,text:2..3},
        ]);
        let mut order=Vec::new();
        for layer in &layers {
            if !layer.vertices.is_empty() {order.push(("geometry",layer.vertices.start as u64));}
            for text in &list.text[layer.text.clone()] {order.push(("text",text.id));}
        }
        assert_eq!(order,vec![("geometry",0),("text",1),("geometry",6),("text",2),("geometry",12),("text",3)]);
    }

    #[test]
    fn clicking_exposed_window_changes_painter_and_hit_order_together() {
        use crate::editor_window::{WindowFrame, WindowStack};
        let size=[600,400];
        let mut stack=WindowStack::default();
        let draw=|stack:&mut WindowStack| {
            let mut hud=HudDrawList::new(size);
            for (id,x) in [(21,20.),(42,160.)] {
                WindowFrame{rect:[x,20.,230.,180.],scale:1.}.draw(&mut hud,id,2,"Test");
            }
            stack.sync(&mut hud);
            let layers=hud.layer_ranges().unwrap();
            layers.iter().map(|layer|hud.text[layer.text.start].id).collect::<Vec<_>>()
        };
        assert_eq!(draw(&mut stack),[21,42]);
        let overlap=Some([190.,40.]);
        assert_eq!(stack.hit(overlap,size),Some(42));
        stack.raise(stack.hit(Some([90.,40.]),size).unwrap());
        assert_eq!(draw(&mut stack),[42,21]);
        assert_eq!(stack.hit(overlap,size),Some(21));
    }

    #[test]
    fn overlay_boundaries_preserve_normal_hud_and_cached_text() {
        let mut list=HudDrawList::new([800,600]);
        list.text.push(run());
        assert_eq!(list.layer_ranges().unwrap(),vec![HudLayer{vertices:0..0,text:0..1}]);
        let mut cache=FontCache::new().unwrap();
        assert_eq!(cache.update(&list.text),1);
        list.begin_overlay();list.begin_overlay();
        list.rect([0.0,0.0,600.0,100.0],[0.0,0.0,0.0,1.0],[0.0,0.0,800.0,600.0]);
        assert_eq!(list.layer_ranges().unwrap(),vec![
            HudLayer{vertices:0..0,text:0..1},HudLayer{vertices:0..6,text:1..1}]);
        assert_eq!(cache.update(&list.text),0,"layer boundaries must not reshape existing text");
        assert_eq!(cache.buffers.len(),1);
        let mut empty=HudDrawList::new([800,600]);empty.begin_overlay();empty.begin_overlay();
        assert!(empty.layer_ranges().unwrap().is_empty());
    }

    #[test]
    fn overlay_boundaries_reject_truncation_and_excess_layers() {
        let mut list=HudDrawList::new([800,600]);list.text.push(run());list.begin_overlay();
        list.text.clear();
        assert!(list.layer_ranges().is_err());
        let mut list=HudDrawList::new([800,600]);
        for i in 0..=MAX_LAYERS {
            list.begin_overlay();let mut text=run();text.id=i as u64;list.text.push(text);
        }
        assert!(list.layer_ranges().is_err());
    }
}
