//! A person's hair, grown from their seed out of their own scalp: where the
//! hairline runs, how long the hair is, where it parts, how it is combed and
//! how it falls. No groom mesh: a strand starts on the head's skin, leaves
//! it at an angle, bends under its weight and rests on the skull. The
//! renderer draws the strands as they are (render::humans::PlayerStrands).
use super::warp_skin::{hash, hash3, noise, smooth, unit, FACE, METRES};
use glam::Vec3;
use render::humans::BodyVertex;

/// Points along one strand, root to tip (the strand renderer's nine
/// segments).
pub(super) const POINTS: usize = 10;
/// Strands on a full head of hair (the strand renderer's budget per head).
const STRANDS: usize = 16_384;

/// The height of the hairline at a point of the head, metres above the
/// eyes: across the forehead, down at the temples to a sideburn before the
/// ear, close over the ear, and down behind it to the nape.
fn hairline(p: Vec3, recede: f32) -> f32 {
    // A hairline that recedes goes back furthest above the temples.
    let corners = smooth(0.015, 0.040, p.x.abs()) * smooth(0.075, 0.050, p.x.abs());
    let front = 0.062 + recede * (0.6 + 0.9 * corners) - 0.034 * smooth(0.030, 0.072, p.x.abs());
    // Curve up to the rim of the ear (about 80 mm behind the eyes).
    // Both slopes meet at a single tip so the sideburn narrows as it falls.
    let side = 0.002;
    let nape = -0.072;
    let line = front + (side - front) * smooth(-0.020, -0.050, p.z);
    let sideburn = 0.017 * smooth(-0.032, -0.051, p.z) * smooth(-0.073, -0.051, p.z);
    line - sideburn + (nape - side) * smooth(-0.084, -0.122, p.z)
}

/// Metres over the skin from the hairline to `p`, negative on bare skin.
/// The line runs level over the forehead and nearly upright at the temples:
/// the height over it alone would make a wall of the hair there.
fn behind(p: Vec3, recede: f32) -> f32 {
    let over = |p: Vec3| p.y - hairline(p, recede);
    let step = 0.002;
    let slope = |d: Vec3| (over(p + d * step) - over(p - d * step)) / (2. * step);
    // No hairline is drawn with a ruler.
    let ragged = 0.0042 * noise(p, 0.007, 0x71) + 0.0038 * noise(p, 0.020, 0x72);
    over(p) / (1. + slope(Vec3::X).powi(2) + slope(Vec3::Z).powi(2)).sqrt() + ragged
}

/// How thickly hair grows at a point of the head, 0 to 1: `p` in metres
/// from the point between the eyes (x to the person's left, y up, z out of
/// the face). It thickens over the first centimetre and a half.
pub(super) fn scalp(p: Vec3, recede: f32) -> f32 {
    // The hair comes right up to the ear; the ear itself, which stands off
    // the side of the head there, grows none.
    let ear = smooth(0.0785, 0.0825, p.x.abs()) * smooth(0.016, 0.010, p.y) * smooth(-0.050, -0.056, p.z) * smooth(-0.122, -0.114, p.z);
    smooth(-0.003, 0.015, behind(p, recede)) * (1. - ear)
}

/// What the seed decides about a head of hair: a cut as a hairdresser
/// makes it. Short cuts are tapered (short at the ears and the nape,
/// growing to the length on top); long cuts are cut to a hem, the height
/// at which all the hair ends.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cut {
    pub seed: u32,
    /// Undo the fitted mesh's compensation for body breadth on the head.
    pub head_scale: f32,
    /// Metres on top of the head.
    pub top: f32,
    /// Metres at the hairline over the ears and at the nape; `band` is how
    /// far up from that hairline to the crown the hair is as long as on
    /// top (1 at the crown), and `fade` how late it grows on the way up
    /// (1 evenly, more for a fade).
    pub taper: f32,
    pub band: f32,
    pub fade: f32,
    /// Height in metres from the eyes below which hair is cut off.
    pub hem: f32,
    /// Where the hair parts across the head, metres from the middle; hair
    /// lies away from it on both sides.
    pub part: f32,
    /// How far the front is swept back (1) or worn forward (-1).
    pub sweep: f32,
    /// Whether the front hair comes down over the forehead while the rest
    /// follows the parting (1), or not (0).
    pub bangs: f32,
    /// Height above the eyes at which hair over the face is cut, metres.
    pub fringe: f32,
    /// How steeply hair leaves the scalp, 0 flat to 1 upright.
    pub lift: f32,
    /// How far locks lie out of the comb's line, 0 combed to 1 tousled.
    pub mess: f32,
    /// Waves: sideways swing in metres, and waves per metre of hair.
    pub wave: f32,
    pub pitch: f32,
    /// Tightly coiled hair (1) or not (0): it stands off the head in
    /// small spirals and does not hang.
    pub coil: f32,
    /// Matted into locs: every lock is one cord with its own hang.
    pub locs: bool,
    /// Metres the hairline has gone back at the forehead, and how bare the
    /// crown is (0 full to 1 bald).
    pub recede: f32,
    pub thin: f32,
    /// The share of hairs that are grey.
    pub grey: f32,
    /// The share of a young head's hairs that are left.
    pub full: f32,
}

/// Strand haircuts for a fitted face, chosen explicitly or by its seed.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    Buzz,
    Crop,
    SidePart,
    SweptBack,
    Fringe,
    Afro,
    Curtains,
    Bob,
    Shoulder,
    Long,
    /// Loose, layered waves.
    Waves,
    /// Cords of matted hair, shoulder length or shorter.
    Locs,
}

/// No hem: the hair ends where its length does.
const UNCUT: f32 = -10.;

impl Cut {
    /// `skin`: how light the person's skin is, 0 to 1. `years`: their age.
    pub fn new(seed: u32, skin: f32, years: f32) -> Self {
        let roll = |k: u32| unit(hash(seed ^ k.wrapping_mul(0x9e37_79b9)));
        // Most people with dark skin have tightly coiled hair.
        let coily = roll(20) < 0.92 * smooth(0.42, 0.26, skin);
        // With the years the hairline goes back in some and the crown
        // thins in fewer; almost everyone greys.
        let older = smooth(28., 70., years);
        let recede = if roll(21) < 0.6 { 0.05 * older * (0.4 + 0.6 * roll(22)) } else { 0.012 * older };
        let thin = if roll(23) < 0.5 { smooth(40., 75., years) * (0.4 + 0.6 * roll(24)) } else { 0.25 * smooth(55., 85., years) };
        // And everyone's hair gets sparser.
        let full = 1. - smooth(45., 85., years) * (0.25 + 0.35 * roll(29));
        let grey = (smooth(35., 80., years).powf(1.5) * (0.3 + 1.2 * roll(25))).min(1.);
        let r = roll(1);
        let pick = |odds: &[(Style, f32)]| {
            let mut left = r * odds.iter().map(|o| o.1).sum::<f32>();
            for &(style, share) in odds {
                if left < share {
                    return style;
                }
                left -= share;
            }
            odds[0].0
        };
        let mut style = if coily {
            pick(&[(Style::Buzz, 0.28), (Style::Crop, 0.40), (Style::Afro, 0.32)])
        } else {
            // Short cuts by far the most; long hair is rare.
            pick(&[
                (Style::Buzz, 0.08),
                (Style::Crop, 0.27),
                (Style::SidePart, 0.22),
                (Style::SweptBack, 0.15),
                (Style::Fringe, 0.12),
                (Style::Curtains, 0.05),
                (Style::Bob, 0.05),
                (Style::Shoulder, 0.04),
                (Style::Long, 0.02),
            ])
        };
        // Thin hair is mostly worn short, and the young cuts are for the
        // young.
        if (recede > 0.02 || thin > 0.4) && roll(26) < 0.5 {
            style = Style::Buzz;
        } else if years > 50. && !coily && matches!(style, Style::Crop | Style::Fringe) && roll(27) < 0.6 {
            style = if roll(28) < 0.6 { Style::SidePart } else { Style::SweptBack };
        }
        let cut = Self { recede, thin, grey, full, ..Self::styled(seed, style) };
        if coily { cut.coiled(style) } else { cut }
    }

    /// The same cut of tightly coiled hair.
    fn coiled(self, style: Style) -> Self {
        // Coiled hair is not combed flat or aside: it stands, and a short
        // cut of it is shorter than the same cut of straight hair.
        let top = if style == Style::Crop { 0.55 * self.top } else { self.top };
        Self { coil: 1., top, taper: self.taper.min(top), lift: 0.9, sweep: 0., part: 0., bangs: 0., wave: 0., ..self }
    }

    /// Change the cut, keeping this person's age-dependent hairline,
    /// thinning, density and greying at the temples.
    pub fn restyled(self, style: Style) -> Self {
        let cut = Self {
            coil: f32::from(style == Style::Afro),
            recede: self.recede, thin: self.thin, full: self.full, grey: self.grey,
            ..Self::styled(self.seed, style)
        };
        // Cut short, hair keeps its own coils; combed or grown long it was
        // straightened.
        if self.coil > 0.5 && matches!(style, Style::Buzz | Style::Crop) { cut.coiled(style) } else { cut }
    }

    /// What a game asks for in place of the seed's own.
    pub fn asked(self, look: &super::Look) -> Self {
        let mut cut = self;
        if let Some(curl) = look.curl {
            if curl >= 0.7 {
                if cut.coil < 0.5 && !cut.locs {
                    // Worn longer than a crop, coils make an afro.
                    cut = cut.coiled(Style::Afro);
                }
            } else {
                if cut.coil > 0.5 {
                    cut = Self { coil: 0., lift: 0.35, mess: 0.5, sweep: 0.2, ..cut };
                }
                cut.wave = 0.020 * curl;
                cut.pitch = 25. + 60. * curl;
            }
        }
        if let Some(length) = look.hair_length {
            let times = 8f32.powf(length - 0.5);
            cut.top *= times;
            cut.taper *= times;
            if cut.hem > UNCUT {
                cut.hem -= 0.16 * (length - 0.5);
            }
        }
        Self {
            grey: look.grey.unwrap_or(cut.grey),
            recede: look.hairline.map_or(cut.recede, |r| 0.055 * r),
            thin: look.thinning.unwrap_or(cut.thin),
            ..cut
        }
    }

    pub fn styled(seed: u32, style: Style) -> Self {
        let roll = |k: u32| unit(hash(seed ^ k.wrapping_mul(0x9e37_79b9)));
        let side = if roll(7) < 0.5 { -1. } else { 1. };
        let wavy = roll(6).powi(2);
        let short = Self {
            seed,
            head_scale: 1.,
            top: 0.05,
            taper: 0.005 + 0.009 * roll(3),
            band: 0.75 + 0.25 * roll(12),
            fade: 1.3 + 1.7 * roll(13),
            hem: UNCUT,
            part: 0.,
            sweep: 0.,
            bangs: 0.,
            fringe: 0.022 + 0.022 * roll(11),
            lift: 0.2,
            mess: 0.2,
            wave: 0.006 * wavy,
            pitch: 12. + 25. * roll(10),
            coil: 0.,
            locs: false,
            recede: 0.,
            thin: 0.,
            grey: 0.,
            full: 1.,
        };
        // Cut to a hem: no taper, and long enough to reach it from the top.
        // The front is drawn back a little, so it falls beside the face and
        // not before it.
        let long = Self { top: 0.6, taper: 0.6, sweep: 0.35 + 0.25 * roll(8), wave: 0.014 * wavy, lift: 0.08 + 0.10 * roll(9), mess: 0.15, ..short };
        let parted = if roll(4) < 0.45 { 0. } else { (0.028 + 0.015 * roll(5)) * side };
        match style {
            Style::Buzz => Self { top: 0.004 + 0.007 * roll(2), taper: 0.002 + 0.002 * roll(3), lift: 0.8, mess: 0.3, wave: 0., ..short },
            // Short and tousled, pushed up or forward.
            Style::Crop => Self {
                top: 0.028 + 0.027 * roll(2),
                part: 0.02 * side * roll(5),
                sweep: if roll(8) < 0.5 { -0.5 - 0.3 * roll(14) } else { 0.2 + 0.5 * roll(14) },
                lift: 0.40 + 0.30 * roll(9),
                mess: 0.6 + 0.4 * roll(15),
                ..short
            },
            Style::SidePart => Self {
                top: 0.05 + 0.035 * roll(2),
                part: (0.030 + 0.014 * roll(5)) * side,
                sweep: 0.25 + 0.35 * roll(8),
                lift: 0.14 + 0.16 * roll(9),
                ..short
            },
            Style::SweptBack => Self {
                top: 0.06 + 0.035 * roll(2),
                part: if roll(4) < 0.5 { 0. } else { 0.035 * side },
                sweep: 0.8 + 0.2 * roll(8),
                lift: 0.25 + 0.25 * roll(9),
                mess: 0.3,
                ..short
            },
            // Worn forward from the crown and cut across the forehead.
            Style::Fringe => Self {
                top: 0.05 + 0.03 * roll(2),
                part: 0.02 * side * roll(5),
                sweep: -1.,
                lift: 0.10 + 0.12 * roll(9),
                mess: 0.35 + 0.3 * roll(15),
                ..short
            },
            // Grown out evenly all round, a little shorter low down.
            Style::Afro => {
                let top = 0.03 + 0.05 * roll(2).powi(2);
                Self { top, taper: 0.6 * top, band: 0.5, fade: 1., lift: 0.9, mess: 1., wave: 0., ..short }
            }
            // Parted in the middle and cut round at the ears.
            // Cut in layers: at one length, so it ends higher the nearer the
            // parting it grows, and short round the ears.
            Style::Curtains => Self { top: 0.135 + 0.035 * roll(2), taper: 0.06, hem: -0.035 - 0.035 * roll(2), part: 0.012 * side * roll(5), ..long },
            Style::Bob => Self { hem: -0.075 - 0.03 * roll(2), part: parted, bangs: f32::from(roll(16) < 0.25), fringe: 0.010 + 0.012 * roll(11), ..long },
            Style::Shoulder => Self { hem: -0.17 - 0.06 * roll(2), part: parted, bangs: f32::from(roll(16) < 0.25), fringe: 0.010 + 0.012 * roll(11), ..long },
            Style::Long => Self { hem: -0.26 - 0.04 * roll(2), part: parted, bangs: f32::from(roll(16) < 0.2), fringe: 0.010 + 0.012 * roll(11), ..long },
            Style::Waves => Self {
                part: 0.018 * side, hem: -0.29 - 0.045 * roll(2), lift: 0.22,
                wave: 0.014, pitch: 32., ..long
            },
            Style::Locs => Self {
                hem: -0.08 - 0.13 * roll(2), part: 0.012 * side * roll(5), locs: true,
                lift: 0.30, mess: 0.8, wave: 0.004, pitch: 60., ..long
            },
        }
    }

    /// How wide a strand is drawn, in widths of a strand of straight hair:
    /// coiled hair stands apart, so the same strands have more room to fill
    /// and each stands for more hairs.
    pub fn width(&self) -> f32 {
        if self.locs { 1.6 } else { 1. + 0.8 * self.coil }
    }

    /// Keep the baked scalp and the strands registered to the same ear
    /// landmarks, even on a narrow or broad body.
    fn scalp_point(&self, p: Vec3) -> Vec3 {
        Vec3::new(p.x * self.head_scale, p.y, p.z * self.head_scale)
    }

    /// How thickly this person's hair grows at `p`, 0 to 1.
    pub fn grows(&self, p: Vec3) -> f32 {
        let p = self.scalp_point(p);
        let crown = Vec3::new(0., 0.118, -0.125);
        scalp(p, self.recede) * (1. - self.thin * smooth(0.085, 0.025, p.distance(crown)))
    }

    /// How far `p` lies under this person's hair, 0 at the hairline (where
    /// the skin is in plain view and light) to 1 a few centimetres in.
    pub fn under(&self, p: Vec3) -> f32 {
        self.inside(p, 0.009, 0.030)
    }

    /// The same between `from` and `to` metres behind the hairline.
    pub fn inside(&self, p: Vec3, from: f32, to: f32) -> f32 {
        smooth(from, to, behind(self.scalp_point(p), self.recede)) * self.grows(p) * self.full
    }

    /// How closely the hair is clipped at `p`, as beside the ears of a short
    /// cut: 0 where it is long enough to lie over its neighbours, to 1.
    /// Clipped hairs cover no skin but their own spot, so it takes more of
    /// them, and finer ones, and the skin between shows their stubs.
    pub fn clipped(&self, p: Vec3) -> f32 {
        if self.coil > 0.5 || self.locs || self.hem > UNCUT {
            return 0.;
        }
        smooth(0.034, 0.012, self.length(p, 0.130)) * smooth(-0.020, -0.055, self.scalp_point(p).z)
    }

    /// The length in metres to which hair is cut where it grows at, or lies
    /// over, `p`.
    fn length(&self, p: Vec3, crown: f32) -> f32 {
        let p = self.scalp_point(p);
        // The front hairline is not tapered: hair there is as on top.
        let tapered = smooth(-0.015, -0.050, p.z);
        let line = hairline(p, 0.);
        let up = ((p.y - line) / (crown - line).max(0.01) / self.band).clamp(0., 1.).powf(self.fade);
        // Under the hairline nothing is left long: the neck and the ears
        // are cut clean.
        let grown = (self.taper + (self.top - self.taper) * up) * smooth(-0.012, 0., p.y - line);
        if self.taper >= self.top { self.top } else { self.top + (grown - self.top) * tapered }
    }
}

/// Directions round the head's middle in which its skin is measured.
const AROUND: usize = 64;
const UPWARD: usize = 32;

/// The head as the hair rests on it, in metres from the eye midpoint: an
/// ellipsoid through the skin above the ears for the way hair is combed,
/// and how far the skin itself (ears included) reaches from the middle in
/// every direction, for what hair may not pass.
struct Skull {
    centre: Vec3,
    radii: Vec3,
    reach: Vec<f32>,
    /// The same before the ears and the nape are smoothed over: where the
    /// head itself is, for what stands in the light.
    solid: Vec<f32>,
    /// The height of the neck, the shoulders and what is worn over them,
    /// seen from above; empty without a body.
    shoulders: Vec<f32>,
}

impl Skull {
    /// `triangles`: the head's skin, three corners each.
    fn of(triangles: &[[Vec3; 3]]) -> Self {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for &p in triangles.iter().flatten().filter(|p| p.y > 0.03) {
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        // The crown is the top of the ellipsoid; its middle sits at brow
        // height, where the head is widest.
        let centre = Vec3::new(0., 0.02, (lo.z + hi.z) * 0.5);
        let radii = Vec3::new(hi.x.max(-lo.x), hi.y - centre.y, (hi.z - lo.z) * 0.5);
        let mut reach = vec![0f32; AROUND * UPWARD];
        for t in triangles {
            // Points every few millimetres over the triangle.
            let n = (((t[1] - t[0]).length().max((t[2] - t[0]).length()) / 0.003).ceil() as usize).clamp(1, 12);
            for a in 0..=n {
                for b in 0..=n - a {
                    let (u, v) = (a as f32 / n as f32, b as f32 / n as f32);
                    let d = t[0] * (1. - u - v) + t[1] * u + t[2] * v - centre;
                    let (x, y) = Self::cell(d);
                    let at = &mut reach[x as usize % AROUND + (y as usize).min(UPWARD - 1) * AROUND];
                    *at = at.max(d.length());
                }
            }
        }
        // Where there is no skin (the open neck), the ellipsoid stands in.
        for y in 0..UPWARD {
            for x in 0..AROUND {
                if reach[x + y * AROUND] == 0. {
                    let lon = (x as f32 + 0.5) / AROUND as f32 * std::f32::consts::TAU - std::f32::consts::PI;
                    let lat = (y as f32 + 0.5) / UPWARD as f32 * std::f32::consts::PI - std::f32::consts::FRAC_PI_2;
                    let d = Vec3::new(lon.sin() * lat.cos(), lat.sin(), lon.cos() * lat.cos());
                    reach[x + y * AROUND] = 1. / (d / radii).length();
                }
            }
        }
        let solid = reach.clone();
        // Hair lies over an ear as over a soft rise, not into its folds:
        // every direction takes the furthest skin near it, smoothed.
        for _ in 0..2 {
            let near = |reach: &[f32], x: usize, y: usize, fold: fn(f32, f32) -> f32, start: f32| {
                let mut out = start;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let yy = (y as i32 + dy).clamp(0, UPWARD as i32 - 1) as usize;
                        let xx = (x as i32 + dx).rem_euclid(AROUND as i32) as usize;
                        out = fold(out, reach[xx + yy * AROUND]);
                    }
                }
                out
            };
            let furthest: Vec<f32> = (0..AROUND * UPWARD).map(|i| near(&reach, i % AROUND, i / AROUND, f32::max, 0.)).collect();
            reach = (0..AROUND * UPWARD).map(|i| near(&furthest, i % AROUND, i / AROUND, |a, b| a + b, 0.) / 9.).collect();
        }
        Self { centre, radii, reach, solid, shoulders: Vec::new() }
    }

    /// Cells of the shoulders' map across x and z, and metres a cell.
    const LAP: [usize; 2] = [120, 100];
    const LAP_CELL: f32 = 0.004;

    /// Where in the shoulders' map a point lies.
    fn lap(&self, p: Vec3) -> (f32, f32) {
        (
            p.x / Self::LAP_CELL + 0.5 * Self::LAP[0] as f32,
            (p.z - self.centre.z) / Self::LAP_CELL + 0.5 * Self::LAP[1] as f32,
        )
    }

    /// Let hair rest on a body under the head: its triangles, in metres.
    fn over(mut self, body: impl Iterator<Item = [Vec3; 3]>) -> Self {
        self.shoulders = vec![f32::MIN; Self::LAP[0] * Self::LAP[1]];
        for t in body.filter(|t| t.iter().all(|p| p.y < -0.06 && p.y > -0.5)) {
            let at = t.map(|p| self.lap(p));
            let area = (at[1].0 - at[0].0) * (at[2].1 - at[0].1) - (at[2].0 - at[0].0) * (at[1].1 - at[0].1);
            if area.abs() < 1e-6 {
                continue;
            }
            let span = |v: [f32; 3], n: usize| {
                let (lo, hi) = (v[0].min(v[1]).min(v[2]).floor().max(0.), v[0].max(v[1]).max(v[2]).ceil().min(n as f32 - 1.));
                lo as usize..=hi.max(0.) as usize
            };
            for j in span(at.map(|a| a.1), Self::LAP[1]) {
                for i in span(at.map(|a| a.0), Self::LAP[0]) {
                    let (x, z) = (i as f32 + 0.5, j as f32 + 0.5);
                    let u = ((x - at[0].0) * (at[2].1 - at[0].1) - (at[2].0 - at[0].0) * (z - at[0].1)) / area;
                    let v = ((at[1].0 - at[0].0) * (z - at[0].1) - (x - at[0].0) * (at[1].1 - at[0].1)) / area;
                    // A little over the edges, so that no cell between two
                    // triangles is missed.
                    if u < -0.05 || v < -0.05 || u + v > 1.05 {
                        continue;
                    }
                    let y = t[0].y + (t[1].y - t[0].y) * u + (t[2].y - t[0].y) * v;
                    let cell = &mut self.shoulders[i + j * Self::LAP[0]];
                    *cell = cell.max(y);
                }
            }
        }
        self
    }

    /// The height of the shoulders under `p`, if there are any.
    fn shoulder(&self, p: Vec3) -> f32 {
        let (x, z) = self.lap(p);
        if self.shoulders.is_empty() || x < 0. || z < 0. || x as usize >= Self::LAP[0] || z as usize >= Self::LAP[1] {
            return f32::MIN;
        }
        self.shoulders[x as usize + z as usize * Self::LAP[0]]
    }

    /// Where direction `d` falls in the map, in cells.
    fn cell(d: Vec3) -> (f32, f32) {
        let lon = d.x.atan2(d.z);
        let lat = (d.y / d.length().max(1e-9)).clamp(-1., 1.).asin();
        (
            (lon + std::f32::consts::PI) / std::f32::consts::TAU * AROUND as f32,
            (lat + std::f32::consts::FRAC_PI_2) / std::f32::consts::PI * UPWARD as f32,
        )
    }

    /// How far the skin reaches from the middle in direction `d`.
    fn skin(&self, d: Vec3) -> f32 {
        Self::read(&self.reach, d)
    }

    fn read(reach: &[f32], d: Vec3) -> f32 {
        let (x, y) = Self::cell(d);
        let (x, y) = (x - 0.5, (y - 0.5).clamp(0., UPWARD as f32 - 1.));
        let (x0, y0) = (x.floor(), y.floor());
        let at = |i: f32, j: f32| {
            reach[(i.rem_euclid(AROUND as f32)) as usize % AROUND + (j as usize).min(UPWARD - 1) * AROUND]
        };
        let (fx, fy) = (x - x0, y - y0);
        (at(x0, y0) * (1. - fx) + at(x0 + 1., y0) * fx) * (1. - fy) + (at(x0, y0 + 1.) * (1. - fx) + at(x0 + 1., y0 + 1.) * fx) * fy
    }

    /// Keep `p` at least `clear` metres outside the skin.
    fn rest(&self, p: Vec3, clear: f32) -> Vec3 {
        let d = p - self.centre;
        let r = d.length();
        if r < 1e-5 {
            return p;
        }
        let skin = self.skin(d);
        if r >= skin + clear { p } else { self.centre + d / r * (skin + clear) }
    }

    /// Metres between `p` and the skin under it.
    fn above(&self, p: Vec3) -> f32 {
        let d = p - self.centre;
        d.length() - self.skin(d)
    }

    fn outward(&self, p: Vec3) -> Vec3 {
        ((p - self.centre) / (self.radii * self.radii)).normalize_or(Vec3::Y)
    }
}

/// Hair lying over shorter hair is cut to blend with it: no longer past a
/// point than this many times the length of the hair that grows there.
const BLEND: f32 = 1.1;

/// Which loc the hair at `root` is matted into, and the middle of its patch.
fn loc_at(root: Vec3, seed: u32) -> (u32, Vec3) {
    let astray = Vec3::new(noise(root, 0.02, seed ^ 0xa1), noise(root, 0.02, seed ^ 0xa2), noise(root, 0.02, seed ^ 0xa3));
    let cell = (root / LOC + astray * 0.6).floor();
    let key = hash3([cell.x as i32, cell.y as i32, cell.z as i32], seed ^ 0x10c5);
    // One middle for the whole patch: its hairs follow one line.
    let off = Vec3::new(unit(hash(key ^ 11)), unit(hash(key ^ 12)), unit(hash(key ^ 13))) - 0.5;
    (key, (cell + 0.5 + off * 0.4) * LOC)
}

/// A strand of a loc: the hairs of one patch of scalp follow one centreline,
/// wound round it. With it where in the cord every point lies: from its
/// middle, in cord radii.
fn grow_loc(root: Vec3, cut: Cut, skull: &Skull, id: u32) -> ([Vec3; POINTS], [Vec3; POINTS]) {
    let (key, middle) = loc_at(root, cut.seed);
    let of = |k: u32| unit(hash(key ^ k));
    let way = (middle - skull.centre).normalize_or(Vec3::Y);
    let middle = skull.centre + way * skull.skin(way);
    // Patches cut by the hairline belong to no lock.
    if scalp(cut.scalp_point(middle), cut.recede) < 0.4 {
        return ([root; POINTS], [Vec3::ZERO; POINTS]);
    }
    let line = grow(middle, skull.outward(middle), Cut { locs: false, ..cut }, skull, key);
    let roll = |k: u32| unit(hash(id.wrapping_mul(0x85eb_ca6b) ^ k));
    let thick = 0.0036 + 0.0014 * of(1);
    let (angle, depth) = (std::f32::consts::TAU * roll(1), 0.55 + 0.45 * roll(2).sqrt());
    let mut side = Vec3::X;
    let mut along = 0.;
    let mut within = [Vec3::ZERO; POINTS];
    let points = std::array::from_fn(|k| {
        let dir = (line[(k + 1).min(POINTS - 1)] - line[k.saturating_sub(1)]).normalize_or(Vec3::NEG_Y);
        side = (side - dir * side.dot(dir)).normalize_or(dir.any_orthonormal_vector());
        if k > 0 {
            along += line[k].distance(line[k - 1]);
        }
        // Matted unevenly, wound slowly, and blunt at the end.
        let lump = 1. + 0.22 * noise(line[k], 0.012, key);
        let end = if k == POINTS - 1 { 0.6 } else { 1. };
        let turn = angle + along * 35. * if key & 1 == 0 { 1. } else { -1. };
        within[k] = (side * turn.cos() + dir.cross(side) * turn.sin()) * depth;
        let cord = line[k] + within[k] * (thick * lump * end);
        // The hairs of the patch come together over the first centimetre.
        root.lerp(cord, smooth(0., 0.012, along))
    });
    (points, within)
}

/// One strand from a root: POINTS positions in metres from the eye midpoint.
fn grow(root: Vec3, normal: Vec3, cut: Cut, skull: &Skull, id: u32) -> [Vec3; POINTS] {
    if cut.locs {
        return grow_loc(root, cut, skull, id).0;
    }
    let roll = |k: u32| unit(hash(id.wrapping_mul(0x85eb_ca6b) ^ k));
    // Hair lies as its lock does: neighbours share length and bend.
    let lock = |k: u32| 0.5 + 0.5 * noise(root, 0.012, cut.seed ^ k);
    // Coiled hair grows in small tufts: the hairs of a tuft gather a few
    // millimetres out and wind together as one coil. It stands straight
    // off the round of the head, whatever the skin does under it.
    // The tufts are not in rows: where one ends and the next begins wanders.
    let astray = Vec3::new(noise(root, 0.011, cut.seed ^ 0xa1), noise(root, 0.011, cut.seed ^ 0xa2), noise(root, 0.011, cut.seed ^ 0xa3));
    let cell = (root / TUFT + astray * 1.5).floor();
    let tuft = hash3([cell.x as i32, cell.y as i32, cell.z as i32], cut.seed ^ 0xc1);
    let of_tuft = |k: u32| unit(hash(tuft ^ k));
    // Low on the head it stands out more than down, and each tuft a little
    // its own way: grown out it is a ball, not a curtain.
    let normal = {
        let round = skull.outward(root) + Vec3::Y * 0.8 * smooth(0.05, -0.06, root.y);
        let astray = (Vec3::new(of_tuft(21), of_tuft(22), of_tuft(23)) - 0.5) * 0.3;
        normal.lerp((round + astray).normalize_or(normal), 0.9 * cut.coil).normalize_or(normal)
    };
    let gather = {
        let centre = (cell - astray * 1.5 + Vec3::splat(0.5) + (Vec3::new(of_tuft(1), of_tuft(2), of_tuft(3)) - 0.5) * 0.4) * TUFT;
        let to = centre - root;
        (to - normal * to.dot(normal)) * 0.45 * cut.coil
    };
    // Straight hair hangs in locks: its hairs draw together towards their
    // ends, some locks more than others.
    let (pinch, off_lock, of_lock) = {
        let cell = (root / LOCK + astray * 1.2).floor();
        let key = hash3([cell.x as i32, cell.y as i32, cell.z as i32], cut.seed ^ 0xd7);
        let to = (cell + Vec3::splat(0.5) - astray * 1.2) * LOCK - root;
        let to = to - normal * to.dot(normal);
        (to * (0.25 + 0.6 * unit(key)) * (1. - cut.coil), (to.length() / (0.6 * LOCK)).min(1.), unit(hash(key ^ 0x3b)))
    };
    // And every hair strays a little from its lock, one in twenty a lot.
    let astray_by = (if roll(31) < 0.05 { 0.16 } else { 0.03 }) * (0.4 + 0.6 * roll(32)) * (1. - cut.coil);
    let astray_to = Vec3::new(roll(33) - 0.5, roll(34) - 0.5, roll(35) - 0.5).normalize_or(Vec3::X);
    let uneven = (0.78 + 0.2 * lock(11) + 0.12 * roll(1) - 0.25 * roll(37).powi(2)) * (1. - cut.coil) + (0.92 + 0.10 * of_tuft(7)) * cut.coil;
    let length = cut.length(root, skull.centre.y + skull.radii.y) * uneven;
    // The first hairs behind the hairline are short and fine, more of them
    // the closer to it.
    let edge = behind(cut.scalp_point(root), cut.recede);
    let length = if cut.coil > 0.5 {
        length * (0.5 + 0.5 * smooth(0., 0.012, edge))
    } else if roll(38) > smooth(-0.002, 0.018, edge) {
        length.min(0.004 + 0.014 * roll(39))
    } else {
        length
    };
    let top = smooth(0.05, 0.85, normal.y);
    // The comb: away from the parting on top, back or forward at the front,
    // down everywhere else.
    // Next to the parting hair runs back along it before it turns aside,
    // so the parting is a line and not a bare strip.
    let away = smooth(-0.006, 0.006, root.x - cut.part) * 2. - 1.;
    let fore = smooth(-0.07, -0.01, root.z);
    let back = cut.sweep.max(0.);
    let mut comb = Vec3::new(away * (0.35 + 0.65 * (1. - fore * back)), -0.15, -back * fore - 0.25 * (1. - fore));
    // Hair worn forward grows out of a whorl at the back of the crown:
    // away from it on every side, and round it close by, so that the hair
    // next to the whorl lies over it.
    let forward = (-cut.sweep / 0.6).clamp(0., 1.);
    if forward > 0. {
        // Each lock takes the whorl a little elsewhere, so the locks cross
        // over its middle and none of it is bare.
        let whorl = Vec3::new(cut.part * 0.6 + 0.024 * (lock(23) - 0.5), 0., skull.centre.z - 0.55 * skull.radii.z + 0.024 * (lock(29) - 0.5));
        let from = Vec3::new(root.x - whorl.x, 0., root.z - whorl.z);
        let far = from.length();
        let outward = from / far.max(1e-4);
        let round = Vec3::new(-outward.z, 0., outward.x) * if cut.seed & 1 == 0 { 1. } else { -1. };
        let turn = 0.9 * smooth(0.05, 0.0, far) + 0.15;
        // At the front it comes down over the forehead as a fringe.
        comb = comb.lerp((outward * (1. - turn) + round * turn).normalize_or(Vec3::Z) + Vec3::new(0., -0.15 - 1.2 * fore, 0.), forward);
    }
    // Bangs: the hair above the forehead comes forward and down, whatever
    // the rest does.
    // Lock by lock, so that where bangs end the two lie through each other
    // and no parting opens between them.
    let front = smooth(-0.065, -0.030, root.z) * smooth(0.078, 0.045, root.x.abs());
    let bangs = cut.bangs * smooth(lock(43) - 0.15, lock(43) + 0.15, front * 1.3);
    comb = comb.lerp(Vec3::new(0.2 * away, -0.8, 1.), bangs);
    let flat = |v: Vec3, n: Vec3| (v - n * v.dot(n)).normalize_or(Vec3::NEG_Y);
    // Off the top hair lies down the head, except at a front that is
    // combed back: down from the hairline is over the face.
    let mut lie = flat(comb.lerp(Vec3::NEG_Y, (1. - top) * (1. - fore * back.min(1.)) * (1. - bangs)), normal);
    // Hair worn forward keeps its heading over the round of the forehead:
    // following the slope down it would part from the middle to both sides.
    let onward = forward.max(bangs) * smooth(-0.075, -0.040, root.z) * (1. - cut.coil);
    let aside = Vec3::Y.cross(comb).normalize_or(Vec3::X);
    lie = (lie - aside * lie.dot(aside) * onward).normalize_or(lie);
    // Tousled hair: every lock lies a little its own way.
    let stray = (lock(31) - 0.5) * 2.4 * cut.mess * (0.3 + 0.7 * top);
    lie = (lie * stray.cos() + normal.cross(lie) * stray.sin()).normalize_or(lie);
    // Hair stands up most on top; at the sides it lies down the head.
    // Coiled hair stands off the head all round.
    let lift = (cut.lift * ((0.7 + 0.6 * lock(13)) * (1. - cut.coil) + cut.coil) * (0.5 + 0.5 * top.max(cut.coil))).clamp(0.03, 0.9);
    // Beside the face it lies on the skin where it begins.
    let beside = smooth(-0.015, -0.040, root.z) * (1. - smooth(0.002, 0.030, edge));
    let lift = (lift * (1. - 0.75 * beside)).max(0.03);
    // Coiled hair is not combed any way at all.
    let lift = lift + (1. - lift) * cut.coil;
    let mut dir = (normal * lift + lie * (1. - lift)).normalize();
    let heading = dir.dot(aside);
    let across = dir.cross(normal).normalize_or(Vec3::X);
    let phase = std::f32::consts::TAU * lock(17);
    let swing = |s: f32| cut.wave * (cut.pitch * s + phase).sin() * (s / 0.04).clamp(0., 1.);
    // Where this strand is cut: the hem, a little ragged, and thinned so
    // the ends are not one edge. A lock ends in a point: its middle hangs
    // lowest, its outer hairs stop sooner, and no two locks are as long. A
    // bob is cut straighter. Hair that grows below the hem (the nape under a
    // bob) is kept short instead.
    let layered = if cut.hem < -0.07 && cut.hem > -0.11 { 0.55 } else { 1. };
    let broad = 0.5 + 0.5 * noise(root, 0.035, cut.seed ^ 0x6d);
    let ragged = 0.018 * (of_lock - 0.35) + 0.024 * (broad - 0.4) + 0.016 * off_lock * off_lock + (0.04 - 0.28 * cut.hem.clamp(-0.4, 0.)) * roll(7).powf(2.5);
    let hem = (cut.hem + layered * ragged).min(root.y - 0.015 - 0.01 * roll(9));
    let fringe = cut.fringe + 0.010 * (of_lock - 0.35) + 0.010 * (broad - 0.4) + 0.006 * off_lock * off_lock + 0.026 * roll(11).powf(2.5);
    let face = (-0.018 - 0.014 * roll(5), 0.058 + 0.008 * lock(41));
    // The strand is laid in steps much shorter than its segments.
    let pace = (length / 18.).clamp(0.0008, 0.005 - 0.004 * cut.coil);
    // A coil: the strand winds round its own line.
    // Grown long, the coils are larger and looser. The hairs of one tuft
    // wind at their own width and turn, so a short crop covers the scalp
    // instead of stacking on one coil.
    let loose = (length / 0.03).clamp(1., 1.6);
    let spiral = (
        (0.0020 + 0.0012 * of_tuft(4) + 0.00055 * (1.6 - loose)) * (0.8 + 0.35 * roll(13)) * loose,
        std::f32::consts::TAU / ((0.0065 + 0.004 * of_tuft(5)) * loose) * if tuft & 1 == 0 { 1. } else { -1. },
        std::f32::consts::TAU * of_tuft(6) + 2.8 * (roll(17) - 0.5),
    );
    // Every coiled hair also kinks its own way as it grows, so a mass of
    // it is hairs in all directions and not a brush of spokes.
    let kink = Vec3::new(roll(21) - 0.5, roll(22) - 0.5, roll(23) - 0.5).normalize_or(Vec3::X) * (cut.coil / (0.012 + 0.02 * roll(24)));
    let mut side = dir.any_orthonormal_vector();
    let wind = |along: f32, dir: Vec3, u: Vec3| {
        let v = dir.cross(u);
        let turn = spiral.1 * along + spiral.2;
        (u * turn.cos() + v * turn.sin()) * (spiral.0 * cut.coil * (along / 0.004).min(1.))
    };
    // Each hair at its own length, so where they end is no line.
    let blend = BLEND * (1. - 0.65 * roll(36) * (1. - cut.coil));
    let mut path = Vec::with_capacity(64);
    let mut laid = Vec::with_capacity(64);
    path.push(root);
    laid.push(0f32);
    let mut p = root;
    let mut along = 0.;
    let mut limit = length;
    while along < limit && path.len() < 400 {
        let step = pace.min(limit - along);
        // Weight bends a strand more the longer it reaches past its root;
        // stray hairs stand off a little.
        // Coils carry their own weight.
        let sag = ((along / 0.06).min(1.) * 0.55 + 0.05) * (1. - cut.coil);
        // On top of the head hair lies where the comb left it: its weight
        // presses it down but does not drag it downhill (that parts it in
        // a star round the highest point). Past a few centimetres it
        // settles onto the head; where the head falls away, it hangs.
        let out = skull.outward(p);
        let carried = smooth(0.05, 0.45, out.y);
        let settle = carried * smooth(0.02, 0.08, along) * (step / 0.012).min(1.) * (1. - cut.coil);
        // Long hair that has left the head there is pressed back onto it.
        let press = carried * sag * smooth(0.03, 0.10, along) * smooth(0.002, 0.012, skull.above(p)) * 0.5;
        dir = (dir - out * (dir.dot(out).max(0.) * settle + press * step / 0.012) + Vec3::NEG_Y * sag * (1. - carried) * step / 0.012 * 0.25).normalize();
        dir = (dir + flat(kink, dir) * kink.length() * step * smooth(0.004, 0.02, along)).normalize();
        // Towards its end long hair falls in to the neck.
        if cut.hem > UNCUT && cut.coil < 0.5 && p.y < 0. {
            let inward = Vec3::new(-out.x, 0., -out.z).normalize_or_zero();
            dir = (dir + inward * 0.10 * smooth(hem + 0.06, hem, p.y) * step / 0.005).normalize();
        }
        side = flat(side, dir);
        let next = p + dir * step + across * (swing(along + step) - swing(along));
        along += step;
        // Rest on the skull, lower layers under upper ones.
        let clear = 0.002 + 0.006 * roll(3) * (along / length.max(1e-4)).min(1.) + 0.004 * lift;
        // Hair leaves the scalp where it grows and rises over what stands
        // out next to it (an ear) on a slope, not at once.
        let rise = (root - skull.centre).length() + 0.003 + 0.7 * along;
        let risen = |q: Vec3, clear: f32| {
            let rested = skull.rest(q, clear);
            let (from, to) = ((q - skull.centre).length(), (rested - skull.centre).length());
            if to > rise.max(from) { skull.centre + (rested - skull.centre) * (rise.max(from) / to) } else { rested }
        };
        let mut rested = risen(next, clear);
        // Long hair comes to lie on the shoulders, and ends there; what
        // hangs before or behind them goes on down.
        let lap = skull.shoulder(rested) + 0.003 + 0.006 * roll(41);
        if rested.y < lap {
            if lap - rested.y > 0.015 || cut.coil > 0.5 {
                break;
            }
            rested.y = lap;
            dir = (flat(dir, Vec3::Y) + 0.15 * Vec3::Y).normalize();
            limit = limit.min(along + 0.004 + 0.02 * roll(42));
        }
        let (from, to) = ((next - skull.centre).length(), (rested - skull.centre).length());
        // Coiled hair does not lie along what it meets (an ear, the neck):
        // it ends there.
        if cut.coil > 0.5 && along > 0.006 && to > from + 0.003 {
            break;
        }
        if rested != next {
            // Slide along the head instead of into it.
            let out = skull.outward(rested);
            // Coiled hair stands off whatever is under it.
            dir = flat(dir, out).lerp(dir, 0.2 + 0.8 * cut.coil).normalize();
        }
        // (Its own share of the way aside, from the comb and the mess.)
        dir = (dir + aside * (heading - dir.dot(aside)) * onward * (step / 0.006).min(1.)).normalize();
        // Cut at the hem, and where it would come down over the face (a
        // fringe across the forehead; beside the face it hangs free).
        let over_face = rested.z > face.0 && rested.x.abs() < face.1;
        // Bangs are cut straight across, also where they reach past it.
        let floor = if over_face || bangs > 0.5 { fringe.max(hem) } else { hem };
        if rested.y < floor {
            if p.y > floor {
                path.push(p + (rested - p) * ((p.y - floor) / (p.y - rested.y)));
            }
            break;
        }
        p = rested;
        let drawn = pinch * smooth(0.1, 1., along / length.min(0.18)) + astray_to * astray_by * along.min(0.08) * smooth(0., 0.03, along);
        path.push(risen(p + gather * smooth(0., 0.006, along) + drawn + wind(along, dir, side), 0.001));
        laid.push(along);
        // Lying over shorter hair, it is cut to blend with it.
        limit = limit.min(along + blend * cut.length(p, skull.centre.y + skull.radii.y) * uneven);
    }
    // Ten points along what was laid, closer together where it bends
    // (over the head) than where it hangs straight: a radian of bend
    // counts as BEND metres of hair.
    const BEND: f32 = 0.06;
    // Ten points hold two or three turns of a coil and no more. Of coiled
    // hair longer than that each strand is drawn over one such stretch,
    // every strand at its own depth, more of them further out: together
    // they fill the mass with coils from the scalp to its surface.
    let shell = SHELL * loose;
    if cut.coil > 0.5 && along > shell {
        // At the edge of the hair nothing stands in front of the roots:
        // there every strand is drawn from the skin.
        let inside = smooth(0.002, 0.022, edge);
        let start = (along - shell) * roll(19).powf(0.85) * inside;
        let from = laid.iter().position(|&a| a >= start).unwrap_or(0);
        let to = laid.iter().position(|&a| a > start + shell).unwrap_or(path.len());
        path.truncate(to.max(from + 2).min(path.len()));
        path.drain(..from.min(path.len() - 2));
    }
    let mut measure = vec![0f32; path.len()];
    for k in 1..path.len() {
        let bend = if k >= 2 { (path[k] - path[k - 1]).angle_between(path[k - 1] - path[k - 2]) } else { 0. };
        measure[k] = measure[k - 1] + path[k].distance(path[k - 1]) + BEND * if bend.is_finite() { bend } else { 0. };
    }
    let whole = measure[path.len() - 1];
    let mut points = [path[0]; POINTS];
    let mut at = 1;
    for (k, point) in points.iter_mut().enumerate().skip(1) {
        if path.len() < 2 {
            break;
        }
        let want = whole * k as f32 / (POINTS - 1) as f32;
        while at < path.len() - 1 && measure[at] < want {
            at += 1;
        }
        let span = measure[at] - measure[at - 1];
        *point = path[at - 1].lerp(path[at], if span > 0. { ((want - measure[at - 1]) / span).clamp(0., 1.) } else { 1. });
    }
    points
}

/// A strand's shade carries how grey it is: 2 is added for every eighth
/// (player_strands.wgsl takes them apart again).
pub(super) const GREY: f32 = 2.;
pub(super) const GREYS: f32 = 8.;
/// Added to the shade of a strand on the face, until it is packed.
pub(super) const WHISKER: f32 = 32.;
/// The same for a hair of a brow and for a lash (warp_brow).
pub(super) const BROW: f32 = 64.;
pub(super) const LASH: f32 = 128.;

/// The greatest optical depth a point can carry (player_strands.wgsl
/// `grown_within`): so deep that a sun just past the edge of the head stays
/// dark behind it.
const DEEPEST: f32 = 64.;

/// Metres of scalp whose hair makes one loc.
const LOC: f32 = 0.015;

/// Metres of scalp whose hair hangs in one lock.
const LOCK: f32 = 0.010;

/// Metres across a tuft of coiled hair.
const TUFT: f32 = 0.007;
/// How much of a long coiled hair is drawn, in metres.
const SHELL: f32 = 0.02;

/// How much hair and head stand between every point of a groom and the
/// light, along the six axes of the head: the optical depth through the
/// drawn strands as a fog of the same density. What shades hair inside
/// itself, at any light and for the price of a lookup.
struct Shade {
    low: Vec3,
    size: [usize; 3],
    /// +x, -x, +y, -y, +z, -z.
    depth: [Vec<f32>; 6],
}

impl Shade {
    /// Metres across a cell.
    const CELL: f32 = 0.004;

    /// `points` in metres from the eyes, POINTS per strand; `width` how wide
    /// a strand is drawn, in metres; `skin` the head's triangles, or none
    /// for the hair alone.
    fn of(points: &[Vec3], skull: &Skull, skin: Option<&[[Vec3; 3]]>, width: f32) -> Self {
        let (mut lo, mut hi) = (skull.centre - skull.radii, skull.centre + skull.radii);
        for &p in points {
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        let low = lo - 2. * Self::CELL;
        let size = ((hi - low) / Self::CELL).ceil().to_array().map(|n| n as usize + 3);
        let [nx, ny, nz] = size;
        let at = |x: usize, y: usize, z: usize| x + nx * (y + ny * z);
        let mut fog = vec![0f32; nx * ny * nz];
        // Hairs in all directions show pi/4 of their width times length.
        let per_metre = width * std::f32::consts::FRAC_PI_4 / Self::CELL.powi(3);
        for strand in points.chunks_exact(POINTS) {
            for pair in strand.windows(2) {
                let length = pair[0].distance(pair[1]);
                let n = (length / (0.6 * Self::CELL)).ceil() as usize;
                for i in 0..n {
                    let q = (pair[0].lerp(pair[1], (i as f32 + 0.5) / n as f32) - low) / Self::CELL - 0.5;
                    let (c, f) = (q.floor(), q - q.floor());
                    for corner in 0..8 {
                        let on = [corner & 1, corner >> 1 & 1, corner >> 2];
                        let w = |k: usize| if on[k] == 1 { f[k] } else { 1. - f[k] };
                        fog[at(c.x as usize + on[0], c.y as usize + on[1], c.z as usize + on[2])] += w(0) * w(1) * w(2) * per_metre * length / n as f32;
                    }
                }
            }
        }
        // The head itself lets nothing through, its jaw and neck neither: a
        // beard is dark when the sun is behind the head. Seen from its middle
        // a jaw is all grazing, so the head is also cut to what the skin
        // reaches to the front and to both sides: a hollow under the lip or
        // in a cheek is open air, and the beard in it is lit.
        let mut front = vec![f32::MIN; nx * ny];
        let mut flanks = [vec![f32::MIN; ny * nz], vec![f32::MIN; ny * nz]];
        for t in skin.into_iter().flatten() {
            let n = (((t[1] - t[0]).length().max((t[2] - t[0]).length()) / 0.003).ceil() as usize).clamp(1, 12);
            for a in 0..=n {
                for b in 0..=n - a {
                    let (u, v) = (a as f32 / n as f32, b as f32 / n as f32);
                    let p = t[0] * (1. - u - v) + t[1] * u + t[2] * v;
                    let c = ((p - low) / Self::CELL).floor();
                    if c.min_element() < 0. || c.x as usize >= nx || c.y as usize >= ny || c.z as usize >= nz {
                        continue;
                    }
                    let (x, y, z) = (c.x as usize, c.y as usize, c.z as usize);
                    front[x + nx * y] = front[x + nx * y].max(p.z);
                    for (flank, out) in flanks.iter_mut().zip([p.x, -p.x]) {
                        flank[y + ny * z] = flank[y + ny * z].max(out);
                    }
                }
            }
        }
        // No skin there says nothing: the open neck.
        let within = |out: f32, skin: f32| skin == f32::MIN || out < skin - 0.006;
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let p = low + (Vec3::new(x as f32, y as f32, z as f32) + 0.5) * Self::CELL;
                    let d = p - skull.centre;
                    if skin.is_some() && p.y > -0.16 && d.length() < Skull::read(&skull.solid, d) - 0.006
                        && within(p.z, front[x + nx * y])
                        && within(p.x, flanks[0][y + ny * z])
                        && within(-p.x, flanks[1][y + ny * z])
                    {
                        fog[at(x, y, z)] += 400.;
                    }
                }
            }
        }
        let strides = [1, nx, nx * ny];
        let depth = std::array::from_fn(|side| {
            let (axis, up) = (side / 2, side % 2 == 0);
            let (step, n) = (strides[axis], size[axis]);
            let mut out = vec![0f32; fog.len()];
            for start in (0..fog.len()).filter(|i| i / step % n == 0) {
                let mut sum = 0.;
                for k in 0..n {
                    let i = start + step * if up { n - 1 - k } else { k };
                    let half = 0.5 * fog[i] * Self::CELL;
                    out[i] = sum + half;
                    sum += 2. * half;
                }
            }
            out
        });
        Self { low, size, depth }
    }

    fn at(&self, p: Vec3) -> [f32; 6] {
        let q = (p - self.low) / Self::CELL - 0.5;
        let (c, f) = (q.floor(), q - q.floor());
        let mut out = [0f32; 6];
        for corner in 0..8 {
            let on = [corner & 1, corner >> 1 & 1, corner >> 2];
            let i = c.x as usize + on[0] + self.size[0] * (c.y as usize + on[1] + self.size[1] * (c.z as usize + on[2]));
            let w: f32 = (0..3).map(|k| if on[k] == 1 { f[k] } else { 1. - f[k] }).product();
            for (o, depth) in out.iter_mut().zip(&self.depth) {
                *o += w * depth[i];
            }
        }
        out
    }
}

/// Strands as the renderer reads them (player_strands.wgsl `grown_point`):
/// position, colour, depth in the hair, its width and what it moves with, 16
/// bytes a point: the jaw (`jaw`, at a point of the body), or for brows and
/// lashes the brow and the lid (`rides`, of every point, as `warp_brow`).
pub(super) fn packed(points: &[[f32; 4]], cords: &[Vec3], rides: &[Vec3], jaw: impl Fn(Vec3) -> f32, eyes: Vec3, skull: f32, triangles: &[[Vec3; 3]], cut: &Cut) -> Vec<[u32; 4]> {
    if points.is_empty() {
        return Vec::new();
    }
    let metres: Vec<Vec3> = points.iter().map(|p| (Vec3::new(p[0] * skull, p[1], p[2] * skull) - eyes) * METRES).collect();
    let head = Skull::of(triangles);
    let width = 0.00037 * cut.width();
    let shade = Shade::of(&metres, &head, Some(triangles), width);
    // The grid is too coarse for a face: a nose is a cell or two across, and
    // a hollow cheek would be solid. What stands before the hairs of a beard
    // is looked up in the skin itself, from a little off it.
    let bearded = |i: usize| (WHISKER..BROW).contains(&points[i][3]);
    let outward = |m: Vec3| m + (m - head.centre).normalize_or_zero() * 0.005;
    let beard: Vec<usize> = (0..points.len()).filter(|&i| bearded(i)).collect();
    let mut before_beard = vec![None; points.len()];
    if !beard.is_empty() {
        let hair = Shade::of(&metres, &head, None, width);
        let at: Vec<Vec3> = beard.iter().map(|&i| outward(metres[i])).collect();
        for ((&i, &at), skin) in beard.iter().zip(&at).zip(super::warp_light::behind_skin(&at, triangles, DEEPEST)) {
            // Its hairs are thinner than those the grid counts.
            let hair = hair.at(at);
            before_beard[i] = Some(std::array::from_fn(|side| hair[side] * 0.62 + skin[side]));
        }
    }
    let snorm = |v: f32| ((v * 2.).clamp(-1., 1.) * 32767.).round() as i32 as u32 & 0xffff;
    // A loc is far denser than the grid can tell: across a cord light goes
    // through a solid cylinder, so each is lit round on its own.
    const CORD: f32 = 2.5;
    let through_cord = |o: Vec3, side: usize| {
        let ahead = o[side / 2] * if side % 2 == 0 { 1. } else { -1. };
        CORD * ((1. - o.length_squared() + ahead * ahead).max(0.).sqrt() - ahead)
    };
    points
        .iter()
        .zip(&metres)
        .enumerate()
        .map(|(i, (p, &m))| {
            let kind = p[3];
            let whisker = kind >= WHISKER;
            let p = [p[0], p[1], p[2], p[3] % WHISKER];
            let grey = (p[3] / GREY).floor();
            let tone = ((p[3] - GREY * grey) * 0.5 * 255.).round() as u32;
            let mut d = before_beard[i].unwrap_or_else(|| if whisker { shade.at(outward(m)).map(|d| d * 0.62) } else { shade.at(m) });
            if let Some(&cord) = cords.get(i).filter(|c| c.is_finite()) {
                for (side, d) in d.iter_mut().enumerate() {
                    *d += through_cord(cord, side);
                }
            }
            // A whole strand moves as its root does.
            let ride = rides.get(i).copied().unwrap_or_default();
            let (part, jaw) = if kind >= LASH {
                // The three directions a lid travels, one at each of the first points.
                let far = if i % POINTS < 3 { ride[i % POINTS] / METRES / super::warp_human::LID_RANGE } else { 0. };
                (2, (far.clamp(-1., 1.) * 127.).round() as i32 as u32 & 0xff)
            } else if kind >= BROW {
                (1, (ride.x.clamp(0., 1.) * 255.).round() as u32)
            } else {
                (0, (jaw(Vec3::from_slice(&points[i / POINTS * POINTS]) * Vec3::new(skull, 1., skull)) * 255.).round() as u32)
            };
            // Drawn as wide as the hair of the head, or as straight hair is.
            // A hair of a brow is half as thick as one of the head.
            let thin = if kind >= LASH { 0.55 } else if kind >= BROW { 0.28 } else { 0.62 };
            let fine = if whisker {
                thin / cut.width()
            } else {
                // The first hairs behind the hairline are down, not hair: the
                // line is where they thicken, not where they stop.
                let root = cut.scalp_point(metres[i / POINTS * POINTS]);
                (0.22 + 0.78 * smooth(-0.002, 0.022, behind(root, cut.recede)))
                    * (1. - 0.45 * cut.clipped(metres[i / POINTS * POINTS]))
            };
            let fine = (255. * fine).round() as u32;
            let d = d.map(|d| ((d / DEEPEST).min(1.).sqrt() * 255.).round() as u32);
            [
                snorm(p[0]) | snorm(p[1] - 0.85) << 16,
                snorm(p[2]) | tone << 16 | (grey as u32 | part << 6) << 24,
                d[0] | d[1] << 8 | d[2] << 16 | d[3] << 24,
                d[4] | d[5] << 8 | jaw << 16 | fine << 24,
            ]
        })
        .collect()
}

/// The head's skin in metres from the eye midpoint.
pub(super) fn head_triangles(body: &[BodyVertex], indices: &[u32], eyes: Vec3) -> Vec<[Vec3; 3]> {
    indices
        .chunks_exact(3)
        .map(|t| [0, 1, 2].map(|k| &body[t[k] as usize]))
        .filter(|t| t[0].material == FACE)
        .map(|t| t.map(|v| (v.position - eyes) * METRES))
        .collect()
}

/// The strands of one person: POINTS points each, as [x, y, z, shade] in
/// the fitted body's normalized units, for a groom whose fit scales x and z
/// by `skull`. `eyes` is the eye midpoint in the same units. Of locs also
/// where in its cord every point lies (`grow_loc`).
pub(super) fn strands(body: &[BodyVertex], indices: &[u32], eyes: Vec3, skull: f32, cut: Cut) -> (Vec<[f32; 4]>, Vec<Vec3>) {
    let metres = |p: Vec3| (p - eyes) * METRES;
    let triangles: Vec<[&BodyVertex; 3]> = indices
        .chunks_exact(3)
        .map(|t| [0, 1, 2].map(|k| &body[t[k] as usize]))
        .filter(|t| t[0].material == FACE)
        .collect();
    let below = indices
        .chunks_exact(3)
        .filter(|t| body[t[0] as usize].material != FACE)
        .map(|t| [0, 1, 2].map(|k| metres(body[t[k] as usize].position)));
    let skull_shape = Skull::of(&head_triangles(body, indices, eyes)).over(below);
    // Over the forehead the hairs are finer (`packed`), so more of them grow.
    let crowded = |p: Vec3, recede: f32| {
        let clipped = cut.clipped(p);
        let p = cut.scalp_point(p);
        1. + 1.5 * clipped + 1.8 * smooth(0.022, 0.006, behind(p, recede)) * smooth(-0.055, -0.020, p.z)
    };
    // Hair-bearing area, to share the strands out evenly.
    let cover = |t: &[&BodyVertex; 3]| {
        let p = t.map(|v| metres(v.position));
        0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length() * cut.grows((p[0] + p[1] + p[2]) / 3.) * crowded((p[0] + p[1] + p[2]) / 3., cut.recede)
    };
    // The budget is for a full head: where hair has gone, it is not made
    // up for elsewhere.
    let total: f32 = triangles
        .iter()
        .map(|t| {
            let p = t.map(|v| metres(v.position));
            0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length() * scalp(cut.scalp_point((p[0] + p[1] + p[2]) / 3.), 0.) * crowded((p[0] + p[1] + p[2]) / 3., 0.)
        })
        .sum();
    let mut cords = Vec::new();
    if total <= 0. {
        return (Vec::new(), cords);
    }
    let mut out = Vec::with_capacity(STRANDS * POINTS);
    let mut owed = 0.;
    let mut id = cut.seed;
    for t in &triangles {
        owed += cover(t) / total * STRANDS as f32 * cut.full;
        while owed >= 1. && out.len() < STRANDS * POINTS {
            owed -= 1.;
            id = hash(id.wrapping_add(0x9e37_79b9));
            let (mut u, mut v) = (unit(id), unit(hash(id ^ 0x51)));
            if u + v > 1. {
                (u, v) = (1. - u, 1. - v);
            }
            let w = 1. - u - v;
            let root = metres(t[0].position * w + t[1].position * u + t[2].position * v);
            // Thin out along the hairline rather than end at a triangle edge.
            if cut.grows(root) < unit(hash(id ^ 0x77)) {
                continue;
            }
            let normal = (t[0].normal * w + t[1].normal * u + t[2].normal * v).normalize_or(Vec3::Y);
            let mut shade = 0.62 + 0.55 * unit(hash(id ^ 0x99)) * (0.6 + 0.4 * noise(root, 0.01, cut.seed ^ 5).abs());
            // A loc is one colour through and through.
            let lock = if cut.locs { loc_at(root, cut.seed).0 } else { id };
            if cut.locs {
                shade = 0.62 + 0.45 * unit(hash(lock ^ 0x99)) + 0.14 * unit(hash(id ^ 0x99));
            }
            // A strand stands for many hairs, so greying mixes into its
            // colour: first at the temples, in streaks lock by lock, never
            // as single white strands among dark ones.
            let temples = smooth(0.03, 0.07, root.x.abs()) * smooth(-0.10, -0.03, root.z);
            let share = (cut.grey * (0.7 + 0.8 * temples)).min(1.);
            let streak = noise(root, 0.016, cut.seed ^ 0x6e) + 0.25 * (unit(hash(lock ^ 0x6e)) - 0.5);
            let grey = (share + 1.1 * share * (1. - share) * streak).clamp(0., 1.);
            shade += GREY * (grey * GREYS).round();
            let (grown, within) = if cut.locs {
                let (points, within) = grow_loc(root, cut, &skull_shape, id);
                (points, Some(within))
            } else {
                (grow(root, normal, cut, &skull_shape, id), None)
            };
            // A strand cut at its root is no hair.
            if grown[1] == grown[0] {
                continue;
            }
            cords.extend(within.into_iter().flatten());
            for p in grown {
                let q = p / METRES + eyes;
                out.push([q.x / skull, q.y, q.z / skull, shade]);
            }
        }
    }
    (out, cords)
}

/// The strands in an order in which every first so many lie all over the
/// head: what a far head draws, and what casts into a sun map
/// (player_strands.wgsl `choose`).
pub(super) fn scattered<T: Copy>(points: &[T]) -> Vec<T> {
    let n = points.len() / POINTS;
    // By the golden ratio's multiples, whose fractions below any bound are
    // spread evenly over the strands. (Striding through them by a whole number
    // near that ratio does so for most counts of strands, not for all.)
    let turn = |i: usize| (i as f64 * 0.618_033_988_749_895).fract();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| turn(a).total_cmp(&turn(b)));
    order.into_iter().flat_map(|i| &points[i * POINTS..][..POINTS]).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(seed: u64) -> (Vec<BodyVertex>, Vec<u32>, Vec3) {
        let person = render::humans::Instance::person(seed, Vec3::ZERO, 0., &Default::default());
        let (body, indices) = person.fitted_mesh(false);
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in body.iter().filter(|v| v.material == 6) {
            (lo, hi) = (lo.min(v.position), hi.max(v.position));
        }
        (body, indices, (lo + hi) * 0.5)
    }

    fn metres(strand: &[[f32; 4]], eyes: Vec3, k: usize) -> Vec3 {
        (Vec3::new(strand[k][0], strand[k][1], strand[k][2]) - eyes) * METRES
    }

    #[test]
    fn buzz_cut_fades_to_a_narrow_tip_in_front_of_the_ear() {
        for head_scale in [0.85, 1., 1.15] {
            let cut = Cut { head_scale, ..Cut::styled(7, Style::Buzz) };
            let density = |y, z| cut.grows(Vec3::new(0.072 / head_scale, y, z / head_scale));
            assert!(density(0.004, -0.051) > 0.7, "{}", density(0.004, -0.051));
            assert!(density(-0.013, -0.051) < density(-0.002, -0.051));
            assert_eq!(density(-0.024, -0.051), 0.);
            assert_eq!(density(-0.009, -0.064), 0.);
            // Close over the ear, whose rim ends at 0.010.
            assert!(density(-0.006, -0.080) < 0.2);
            assert!(density(0.027, -0.080) > 0.95);
        }
    }

    /// Hair thickens over about a centimetre and a half of skin wherever the line runs,
    /// also at the temples, where it stands nearly upright.
    #[test]
    fn the_hairline_is_as_soft_at_the_temples_as_over_the_forehead() {
        let width = |from: Vec3, to: Vec3| {
            let n = 400;
            let half = (0..n).filter(|&i| {
                let d = scalp(from.lerp(to, i as f32 / n as f32), 0.);
                d > 0.05 && d < 0.95
            }).count();
            half as f32 / n as f32 * from.distance(to)
        };
        for x in [0.0, 0.01, 0.02] {
            let forehead = width(Vec3::new(x, 0.03, 0.), Vec3::new(x, 0.11, 0.));
            assert!((0.004..0.025).contains(&forehead), "forehead {forehead}");
        }
        for y in [0.013, 0.02] {
            let temple = width(Vec3::new(0.072, y, 0.), Vec3::new(0.072, y, -0.08));
            assert!((0.004..0.036).contains(&temple), "temple {temple}");
        }
    }

    /// The hairs of a loc hang together in one cord to their ends.
    #[test]
    fn a_loc_is_one_cord() {
        let (body, indices, eyes) = person(7);
        let cut = Cut::styled(5, Style::Locs);
        let (hair, cords) = strands(&body, &indices, eyes, 1., cut);
        assert_eq!(hair.len(), cords.len());
        let mut tips: std::collections::HashMap<[i32; 3], Vec<Vec3>> = Default::default();
        for s in hair.chunks_exact(POINTS) {
            let long = metres(s, eyes, 0).distance(metres(s, eyes, POINTS - 1)) > 0.05;
            if long {
                let patch = (loc_at(metres(s, eyes, 0), cut.seed).1 * 1e5).as_ivec3().to_array();
                tips.entry(patch).or_default().push(metres(s, eyes, POINTS / 2));
            }
        }
        tips.retain(|_, t| t.len() > 20);
        assert!((60..700).contains(&tips.len()), "{} locs", tips.len());
        for t in tips.values() {
            let middle = t.iter().sum::<Vec3>() / t.len() as f32;
            // (A root on the edge of a patch may be read as its neighbour's.)
            let apart = t.iter().filter(|p| p.distance(middle) > 0.012).count();
            assert!(apart * 20 <= t.len(), "{apart} of {} hairs lie outside their loc", t.len());
        }
    }

    /// Long hair ends on the shoulders and does not go into them.
    #[test]
    fn long_hair_rests_on_the_shoulders() {
        let (body, indices, eyes) = person(7);
        let worn: Vec<[Vec3; 3]> = indices.chunks_exact(3).filter(|t| body[t[0] as usize].material != FACE)
            .map(|t| [0, 1, 2].map(|k| (body[t[k] as usize].position - eyes) * METRES)).collect();
        let skull = Skull::of(&head_triangles(&body, &indices, eyes)).over(worn.into_iter());
        let inside = |indices: &[u32]| {
            let (hair, _) = strands(&body, indices, eyes, 1., Cut::styled(5, Style::Long));
            hair.chunks_exact(POINTS).filter(|s| {
                let tip = metres(s, eyes, POINTS - 1);
                tip.y < skull.shoulder(tip) - 0.012
            }).count()
        };
        let head: Vec<u32> = indices.chunks_exact(3).filter(|t| body[t[0] as usize].material == FACE).flatten().copied().collect();
        let (with, without) = (inside(&indices), inside(&head));
        assert!(with * 5 < without, "{with} strands end inside the shoulders, {without} without a body");
    }

    #[test]
    fn hair_grows_from_the_scalp_and_stays_outside_the_head() {
        let (body, indices, eyes) = person(7);
        let cut = Cut::styled(3, Style::SidePart);
        let (hair, _) = strands(&body, &indices, eyes, 1., cut);
        assert!(hair.len() > STRANDS * POINTS * 8 / 10, "a full head: {} points", hair.len());
        assert_eq!(hair.len() % POINTS, 0);
        let mut face = 0;
        for strand in hair.chunks_exact(POINTS) {
            let at = |k: usize| metres(strand, eyes, k);
            assert!(scalp(at(0), 0.) > 0., "root on the scalp: {}", at(0));
            let length: f32 = (1..POINTS).map(|k| at(k).distance(at(k - 1))).sum();
            assert!(length > 0.001 && length < 0.12, "length {length}");
            // Nothing hangs in front of the eyes.
            face += usize::from((0..POINTS).any(|k| at(k).z > 0.0 && at(k).y.abs() < 0.012 && at(k).x.abs() < 0.05));
        }
        assert!(face < STRANDS / 100, "{face} strands across the eyes");
    }

    /// A short cut is short at the ears and the nape, and the longer hair
    /// on top does not hang over them.
    #[test]
    fn short_cuts_taper_to_the_hairline() {
        let (body, indices, eyes) = person(7);
        for style in [Style::Crop, Style::SidePart, Style::SweptBack, Style::Fringe] {
            let (hair, _) = strands(&body, &indices, eyes, 1., Cut::styled(5, style));
            for strand in hair.chunks_exact(POINTS) {
                let tip = metres(strand, eyes, POINTS - 1);
                if tip.z < -0.05 {
                    assert!(tip.y > hairline(tip, 0.) - 0.03, "{style:?}: hair ends {} m under the hairline", hairline(tip, 0.) - tip.y);
                }
            }
        }
    }

    /// Long cuts end at their hem, all round.
    #[test]
    fn long_cuts_end_at_the_hem() {
        let (body, indices, eyes) = person(7);
        let cut = Cut::styled(5, Style::Bob);
        let (hair, _) = strands(&body, &indices, eyes, 1., cut);
        let mut at_hem = 0;
        for strand in hair.chunks_exact(POINTS) {
            let tip = metres(strand, eyes, POINTS - 1);
            assert!(tip.y > cut.hem - 0.03, "hair ends {} m under the hem", cut.hem - tip.y);
            at_hem += usize::from(tip.y < cut.hem + 0.04);
        }
        assert!(at_hem > hair.len() / POINTS / 2, "{at_hem} strands reach the hem");
    }

    #[test]
    fn any_share_of_the_strands_covers_the_whole_head() {
        let (body, indices, eyes) = person(7);
        let (hair, _) = strands(&body, &indices, eyes, 1., Cut::styled(5, Style::Crop));
        let hair = scattered(&hair);
        let n = hair.len() / POINTS;
        let mean = |to: usize| (0..to).map(|i| metres(&hair[i * POINTS..], eyes, 0)).sum::<Vec3>() / to as f32;
        let spread = |to: usize| (0..to).map(|i| metres(&hair[i * POINTS..], eyes, 0).distance_squared(mean(to))).sum::<f32>() / to as f32;
        for share in [4, 16] {
            let apart = mean(n / share).distance(mean(n));
            assert!(apart < 0.004, "the first {share}th of {n} lies {} aside", mean(n / share) - mean(n));
            let ratio = spread(n / share) / spread(n);
            assert!((0.9..1.1).contains(&ratio), "the first {share}th spreads {ratio} of the whole");
        }
    }

    #[test]
    fn cuts_differ_by_seed() {
        let cuts: Vec<Cut> = (0..200).map(|s| Cut::new(s, 0.65, 30.)).collect();
        assert!(cuts.iter().any(|c| c.top < 0.03) && cuts.iter().any(|c| c.hem > UNCUT), "{cuts:?}");
        // Long hair is rare.
        let long = cuts.iter().filter(|c| c.hem > UNCUT && c.hem < -0.15).count();
        assert!(long < 30, "{long} of 200 with long hair");
    }

    #[test]
    fn dark_skin_mostly_has_coiled_hair_and_age_greys() {
        let coiled = |skin: f32| (0..200).filter(|&s| Cut::new(s, skin, 30.).coil > 0.5).count();
        assert!(coiled(0.2) > 150 && coiled(0.7) == 0, "{} dark, {} fair", coiled(0.2), coiled(0.7));
        let grey = |years: f32| (0..200).map(|s| Cut::new(s, 0.6, years).grey).sum::<f32>() / 200.;
        assert!(grey(20.) == 0. && grey(50.) < 0.25 && grey(80.) > 0.6, "{} at 20, {} at 50, {} at 80", grey(20.), grey(50.), grey(80.));
        let (body, indices, eyes) = person(7);
        let cut = Cut { coil: 1., ..Cut::styled(9, Style::Afro) };
        let (hair, _) = strands(&body, &indices, eyes, 1., cut);
        // An afro stands off the head: its tips are well outside the roots.
        let middle = Vec3::new(0., 0.02, -0.09);
        let out: f32 = hair.chunks_exact(POINTS).map(|s| metres(s, eyes, POINTS - 1).distance(middle) - metres(s, eyes, 0).distance(middle)).sum::<f32>() / (hair.len() / POINTS) as f32;
        assert!(out > 0.012, "tips {out} m further out than roots");
        // Every strand is a coil: none has a long straight stretch (hair
        // pushed out of the neck or an ear in one step did).
        let longest = hair.chunks_exact(POINTS).flat_map(|s| (1..POINTS).map(move |k| metres(s, eyes, k).distance(metres(s, eyes, k - 1)))).fold(0f32, f32::max);
        assert!(longest < 0.012, "a segment of {longest} m");
    }
    /// Coiled hair hides the head under it: seen from behind, the drawn
    /// strands lie several deep (at two deep the scalp showed through).
    #[test]
    fn coiled_hair_covers_the_head() {
        let (body, indices, eyes) = person(7);
        for style in [Style::Afro, Style::Crop] {
            let cut = Cut { coil: 1., ..Cut::new(9, 0.2, 30.) };
            let cut = Cut { top: Cut::styled(9, style).top * if style == Style::Crop { 0.55 } else { 1. }, taper: Cut::styled(9, style).taper, band: Cut::styled(9, style).band, fade: Cut::styled(9, style).fade, ..cut };
            let (hair, _) = strands(&body, &indices, eyes, 1., cut);
            // Seen from behind: 0.2 mm cells, ribbons 0.37 mm wide.
            const N: usize = 500;
            let mut grid = vec![0f32; N * N];
            for s in hair.chunks_exact(POINTS) {
                for k in 1..POINTS {
                    let (a, b) = (metres(s, eyes, k - 1), metres(s, eyes, k));
                    if a.z > -0.09 { continue; }
                    let n = (a.distance(b) / 0.0001).ceil().max(1.) as usize;
                    let len = ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt();
                    for i in 0..n {
                        let p = a.lerp(b, (i as f32 + 0.5) / n as f32);
                        let (x, y) = (((p.x + 0.05) / 0.0002) as isize, ((p.y + 0.02) / 0.0002) as isize);
                        if x >= 0 && y >= 0 && (x as usize) < N && (y as usize) < N {
                            grid[y as usize * N + x as usize] += len / n as f32 * 0.00037 * cut.width() / (0.0002 * 0.0002);
                        }
                    }
                }
            }
            let depth: f32 = grid.iter().sum::<f32>() / (N * N) as f32;
            let open: f32 = grid.iter().map(|d| (-d).exp()).sum::<f32>() / (N * N) as f32;
            assert!(depth > 3. && open < 0.38, "{style:?}: {depth:.2} deep, {open:.2} open");
        }
    }
}
