//! The hair on a person's face, from their seed: whether they shave, what
//! they grow instead, and where it grows. Close-cropped or shaven it is
//! painted into the skin (warp_skin); grown out it is strands of the same
//! kind as the hair on the head (warp_hair).
use super::warp_hair::{Cut, GREY, GREYS, POINTS, WHISKER};
use super::warp_skin::{hash, noise, smooth, unit, Build, FACE, METRES};
use glam::Vec3;
use render::humans::BodyVertex;

/// What someone wears on their face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Beard {
    /// Shaven, or nothing grows there.
    None,
    Stubble,
    Moustache,
    /// Round the mouth and on the chin.
    Goatee,
    Full,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Whiskers {
    pub seed: u32,
    pub kind: Beard,
    /// How strongly hair grows on this face, 0 (not at all) to 1: what a
    /// shaven jaw still shows.
    pub growth: f32,
    /// Metres it is cut to.
    pub length: f32,
    pub grey: f32,
    pub coil: f32,
    /// What the face texture holds where its pigment is (as `Brows::color`).
    pub color: Vec3,
    build: Build,
    /// Metres from the eyes across and down to the corners of the mouth, on
    /// the reference head.
    mouth: (f32, f32),
}

/// The corners of the mouth of the reference head, as `mouth` measures.
const MOUTH: (f32, f32) = (0.0219, -0.0728);

/// Where the corners of the mouth are: every face has its own, and a
/// moustache an inch off is over the lips.
fn mouth(body: &[BodyVertex], eyes: Vec3, build: Build) -> (f32, f32) {
    let (mut sum, mut weight) = ((0., 0.), 0.);
    for v in body.iter().filter(|v| v.material == FACE && v.expression[0] > 0.75) {
        let q = build.reference((v.position - eyes) * METRES);
        sum = (sum.0 + q.x.abs() * v.expression[0], sum.1 + q.y * v.expression[0]);
        weight += v.expression[0];
    }
    if weight > 0. { (sum.0 / weight, sum.1 / weight) } else { MOUTH }
}

/// The most strands on one face.
const STRANDS: usize = 14000;

impl Whiskers {
    /// `androgen`: 0 to 1, as the person's build and face have it.
    pub fn new(seed: u32, androgen: f32, years: f32, cut: &Cut, body: &[BodyVertex], eyes: Vec3, wanted: Option<Beard>) -> Self {
        let roll = |k: u32| unit(hash(seed ^ k.wrapping_mul(0x9e37_79b9)));
        let build = Build::of(body, eyes);
        let grown = smooth(17., 25., years);
        let growth = smooth(0.46, 0.66, androgen) * grown * (0.55 + 0.45 * roll(50));
        let r = roll(51);
        let kind = wanted.unwrap_or(if growth < 0.3 || r < 0.40 {
            Beard::None
        } else if r < 0.66 {
            Beard::Stubble
        } else if r < 0.86 {
            Beard::Full
        } else if r < 0.94 {
            Beard::Goatee
        } else {
            Beard::Moustache
        });
        // Asked for, it grows on anyone.
        let growth = if wanted.is_some_and(|b| b != Beard::None) { growth.max(0.85) } else { growth };
        let length = match kind {
            Beard::None => 0.,
            Beard::Stubble => 0.0009 + 0.0011 * roll(52),
            Beard::Moustache => 0.009 + 0.004 * roll(52),
            Beard::Goatee => 0.007 + 0.010 * roll(52),
            Beard::Full => 0.006 + 0.018 * roll(52).powi(2),
        };
        // A beard greys before the head does.
        Self { seed, kind, growth, length, grey: (1.5 * cut.grey).min(1.), coil: cut.coil, color: Vec3::splat(0.1), build, mouth: mouth(body, eyes, build) }
    }

    /// What a game asks for in place of the seed's own.
    pub fn asked(&mut self, look: &super::Look) {
        if let Some(length) = look.beard_length.filter(|_| self.grown()) {
            self.length = 0.003 * 16f32.powf(length);
        }
        if look.grey.is_some() {
            self.grey = look.grey.unwrap_or_default();
        }
    }

    /// `p` on the reference head, its mouth where that one's is.
    fn reference(&self, p: Vec3) -> Vec3 {
        let q = self.build.reference(p);
        const CHIN: f32 = -0.118;
        let (x, y) = self.mouth;
        let down = if q.y > y {
            q.y * if q.y < 0. { MOUTH.1 / y } else { 1. }
        } else {
            MOUTH.1 + (q.y - y) * if q.y > CHIN { (CHIN - MOUTH.1) / (CHIN - y) } else { 1. }
        };
        let near = smooth(0.035, 0.015, (q.y - y).abs()) * smooth(0.055, 0.035, q.x.abs());
        Vec3::new(q.x * (1. + (MOUTH.0 / x - 1.) * near), down, q.z)
    }

    /// How thickly hair grows at `p` (metres from the eyes) on a face that
    /// is left alone, 0 to 1, over the moustache, the chin and all of it.
    fn regions(&self, p: Vec3) -> [f32; 3] {
        let q = self.reference(p);
        // No edge of a beard is drawn with a ruler.
        let ragged = 0.0022 * noise(p, 0.006, self.seed ^ 0xbe1) + 0.0025 * noise(p, 0.018, self.seed ^ 0xbe2);
        let a = q.x.abs();
        let front = smooth(-0.020, 0.000, q.z);
        // Inside the folds from the nose to the corners of the mouth.
        let fold = 0.021 + 0.32 * (-0.045 - q.y).max(0.) + ragged;
        let moustache = smooth(0.005, -0.006, a - fold) * smooth(-0.049, -0.057, q.y + ragged * 0.5)
            * smooth(-0.090, -0.082, q.y) * front;
        // Below the mouth: the tuft under the lip and the chin, thin
        // between it and the corners.
        let hollow = smooth(0.004, 0.009, a) * smooth(0.024, 0.015, a) * smooth(-0.099, -0.092, q.y);
        let chin = smooth(0.005, -0.007, a - 0.031 - ragged) * smooth(-0.076, -0.084, q.y) * (1. - 0.45 * hollow)
            * smooth(-0.022, 0.004, q.z);
        // The cheeks: under a line from the sideburn down to the mouth.
        let along = smooth(-0.058, 0.014, q.z);
        let line = 0.004 - 0.074 * along - 0.012 * (along * std::f32::consts::PI).sin();
        let cheek = smooth(0.009, -0.012, q.y - line + ragged * 1.5) * smooth(0.012, 0.022, a);
        let before_ear = smooth(-0.070, -0.060, q.z + ragged);
        // The neck is bare from under the jaw down.
        let throat = -0.128 + 0.050 * smooth(-0.005, -0.060, q.z);
        let neck = smooth(-0.010, 0.006, q.y - throat + ragged);
        let whole = (cheek * before_ear).max(chin).max(moustache) * neck;
        [moustache, chin * neck, whole]
    }

    /// How thickly hair stands at `p` in what is worn, 0 to 1, given how
    /// much of the skin there is lip.
    pub fn worn(&self, p: Vec3, lips: f32) -> f32 {
        let [moustache, chin, whole] = self.regions(p);
        let kept = match self.kind {
            Beard::None => 0.,
            // It ends above the lower lip, and a little lower beside the mouth.
            Beard::Moustache => {
                let q = self.reference(p);
                let low = 0.005 * smooth(0.019, 0.025, q.x.abs());
                moustache * smooth(-0.075 - low, -0.070 - low, q.y)
            }
            Beard::Goatee => moustache.max(chin),
            Beard::Stubble | Beard::Full => whole,
        };
        kept * (1. - smooth(0.04, 0.35, lips))
    }

    /// Whether it covers the skin.
    pub fn grown(&self) -> bool {
        !matches!(self.kind, Beard::None | Beard::Stubble)
    }

    /// The most the painted hairs may lighten the skin: stubble not at all.
    pub fn over_skin(&self) -> f32 {
        if self.grown() { f32::INFINITY } else { 0.7 }
    }

    /// Pigment of cut hairs in the skin at `p`, 0 to 1: a shade
    /// between stubble and under shaven skin, dense under a beard.
    pub fn painted(&self, p: Vec3, lips: f32) -> f32 {
        let whole = self.regions(p)[2] * (1. - smooth(0.04, 0.35, lips));
        let worn = self.worn(p, lips);
        if whole <= 0. {
            return 0.;
        }
        let hairs = smooth(-0.1, 0.45, noise(p, 0.00055, self.seed ^ 0xbe3));
        // Under the skin of a shaven cheek: a trace of it.
        let shaven = 0.16 * self.growth * whole * (0.7 + 0.6 * hairs);
        let grown = match self.kind {
            Beard::None => 0.,
            // The hairs themselves are strands.
            Beard::Stubble => self.growth * worn * (0.20 + 0.12 * hairs),
            // Skin between the roots, which the hairs over it darken.
            _ => 0.62 * worn.powf(1.4) * (0.55 + 0.45 * hairs),
        };
        shaven.max(grown).min(1.)
    }

    /// Strands of the beard, POINTS each, as `warp_hair::strands` returns
    /// them. `lips`: how much of the skin at a texture coordinate is lip.
    pub fn strands(&self, body: &[BodyVertex], indices: &[u32], eyes: Vec3, skull: f32, lips: impl Fn([f32; 2]) -> f32) -> Vec<[f32; 4]> {
        if self.kind == Beard::None {
            return Vec::new();
        }
        let metres = |p: Vec3| (p - eyes) * METRES;
        let triangles: Vec<([&BodyVertex; 3], f32, f32)> = indices
            .chunks_exact(3)
            .map(|t| [0, 1, 2].map(|k| &body[t[k] as usize]))
            .filter(|t| t[0].material == FACE && metres(t[0].position).y < 0.02)
            .filter_map(|t| {
                let p = t.map(|v| metres(v.position));
                // The mesh is far finer than the edges of a beard.
                let worn = p.map(|p| self.worn(p, 0.));
                let most = worn.into_iter().fold(0f32, f32::max);
                (most > 0.).then(|| {
                    let area = 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
                    (t, area, area * worn.iter().sum::<f32>() / 3.)
                })
            })
            .collect();
        // So many to the square metre where it is thickest, fewer in who has
        // little. What is grown out has to hide the skin.
        let per_area = if self.grown() { 2_000_000. } else { 900_000. } * (0.45 + 0.55 * self.growth);
        let area: f32 = triangles.iter().map(|t| t.2).sum();
        let per_area = per_area.min(STRANDS as f32 / area.max(1e-6));
        let mut out = Vec::new();
        let (mut owed, mut id) = (0., self.seed ^ 0xbea2);
        for (t, area, _) in &triangles {
            owed += area * per_area;
            while owed >= 1. {
                owed -= 1.;
                id = hash(id.wrapping_add(0x9e37_79b9));
                let (mut u, mut v) = (unit(id), unit(hash(id ^ 0x51)));
                if u + v > 1. {
                    (u, v) = (1. - u, 1. - v);
                }
                let w = 1. - u - v;
                let root = metres(t[0].position * w + t[1].position * u + t[2].position * v);
                let uv = [0, 1].map(|k| t[0].uv[k] * w + t[1].uv[k] * u + t[2].uv[k] * v);
                let thick = self.worn(root, lips(uv));
                if thick < unit(hash(id ^ 0x77)).max(0.02) {
                    continue;
                }
                let normal = (t[0].normal * w + t[1].normal * u + t[2].normal * v).normalize_or(Vec3::Z);
                let roll = |k: u32| unit(hash(id ^ k.wrapping_mul(0x85eb_ca6b)));
                let streak = noise(root, 0.010, self.seed ^ 0x6e) + 0.5 * (roll(9) - 0.5);
                let grey = (self.grey + 1.1 * self.grey * (1. - self.grey) * streak).clamp(0., 1.);
                let shade = 0.55 + 0.50 * roll(8) + GREY * (grey * GREYS).round() + WHISKER;
                for p in self.grow(root, normal, thick, roll) {
                    let q = p / METRES + eyes;
                    out.push([q.x / skull, q.y, q.z / skull, shade]);
                }
            }
        }
        out
    }

    fn grow(&self, root: Vec3, normal: Vec3, thick: f32, roll: impl Fn(u32) -> f32) -> [Vec3; POINTS] {
        let q = self.reference(root);
        let side = q.x.signum();
        // On the lip it is combed from the middle outwards; on the cheeks
        // and the chin it falls down the face, forward along the jaw.
        // (Hair under the lower lip hangs from it; beside the mouth the
        // moustache comes down further.)
        let low = 0.010 * smooth(0.017, 0.024, q.x.abs());
        let lip = smooth(-0.0765 - low, -0.0710 - low, q.y) * smooth(0.036, 0.030, q.x.abs()) * smooth(-0.044, -0.050, q.y);
        let fall = Vec3::new(-0.10 * side, -1., 0.35 * smooth(0.01, -0.04, q.z));
        let comb = fall.lerp(Vec3::new(side * (0.35 + 1.1 * smooth(0., 0.012, q.x.abs())), -0.80, 0.), lip);
        let astray = Vec3::new(roll(11) - 0.5, roll(12) - 0.5, roll(13) - 0.5);
        let lock = Vec3::new(noise(root, 0.008, self.seed ^ 0xb1), noise(root, 0.008, self.seed ^ 0xb2), 0.);
        // Hairs next to each other hang together in tufts; one in ten goes its
        // own way.
        let tuft = Vec3::new(noise(root, 0.0035, self.seed ^ 0xb3), 0.5 * noise(root, 0.0035, self.seed ^ 0xb4), 0.);
        let loose = if roll(18) < 0.1 { 1.1 } else { 0.42 };
        let comb = comb + loose * astray + 0.35 * lock + 0.45 * tuft;
        let lie = (comb - normal * comb.dot(normal)).normalize_or(Vec3::NEG_Y);
        // Short at its edges, longest on the chin.
        let chin = smooth(-0.095, -0.115, q.y) * smooth(0.035, 0.015, q.x.abs());
        let length = self.length * (1. - 0.3 * self.coil) * (0.30 + 0.70 * thick) * if self.grown() { 0.50 + 0.60 * roll(14).sqrt() } else { 0.35 + 0.85 * roll(14) }
            * if self.kind == Beard::Full { 0.75 + 0.6 * chin * (1. - lip) } else { 1. };
        let step = length / (POINTS - 1) as f32;
        let lift = if self.grown() { 0.24 + 0.24 * roll(15) } else { 0.35 + 0.3 * roll(15) };
        let mut dir = (normal * lift + lie * (1. - lift)).normalize();
        // Beard hair is wiry: each bends its own way, coiled hair curls up.
        let bend = astray.cross(dir).normalize_or(Vec3::X) * (40. + 110. * roll(16) + 420. * self.coil);
        let mut p = root - normal * 0.0004;
        // Cut clear of the mouth; beside it a beard goes on down.
        let beside = if self.kind == Beard::Moustache { 0.006 } else { 0.024 };
        let floor = (self.mouth.1 - MOUTH.1 - 0.0725 - beside * smooth(0.012, 0.026, q.x.abs()) - 0.0015 * roll(17)) * self.build.long;
        let mut points = [p; POINTS];
        for k in 1..POINTS {
            let next = p + dir * step;
            if lip > 0.5 && next.y < floor {
                points[k..].fill(p);
                break;
            }
            p = next;
            points[k] = p;
            dir = (dir + dir.cross(bend) * step + lie * step * 60.).normalize();
            // Not back into the skin.
            dir = (dir + normal * (0.06 - dir.dot(normal)).max(0.)).normalize();
        }
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skinned::warp_hair::Style;

    fn face() -> (Vec<BodyVertex>, Vec<u32>, Vec3) {
        let person = render::humans::Instance::person(7, Vec3::ZERO, 0., &Default::default());
        let (body, indices) = person.fitted_mesh(false);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for v in body.iter().filter(|v| v.material == 6) {
            (lo, hi) = (lo.min(v.position), hi.max(v.position));
        }
        (body, indices, (lo + hi) * 0.5)
    }

    fn worn(kind: Option<Beard>, seed: u32, androgen: f32, years: f32, face: &(Vec<BodyVertex>, Vec<u32>, Vec3)) -> Whiskers {
        Whiskers::new(seed, androgen, years, &Cut::styled(seed, Style::Crop), &face.0, face.2, kind)
    }

    #[test]
    fn a_beard_grows_below_the_eyes_and_leaves_the_mouth_free() {
        let face = face();
        let (body, indices, eyes) = &face;
        for kind in [Beard::Moustache, Beard::Goatee, Beard::Full] {
            let beard = worn(Some(kind), 3, 0.8, 40., &face);
            let hair = beard.strands(body, indices, *eyes, 1., |_| 0.);
            let n = hair.len() / POINTS;
            assert!((300..=STRANDS).contains(&n), "{kind:?}: {n} strands");
            for strand in hair.chunks_exact(POINTS) {
                let at = |k: usize| beard.reference((Vec3::new(strand[k][0], strand[k][1], strand[k][2]) - *eyes) * METRES);
                assert!(at(0).y < 0.015 && at(0).y > -0.150, "{kind:?} roots at {}", at(0));
                if kind == Beard::Moustache {
                    assert!((0..POINTS).all(|k| at(k).y > -0.084 && at(k).x.abs() < 0.05), "{} {}", at(0), at(POINTS - 1));
                }
            }
        }
    }

    #[test]
    fn who_has_a_beard_follows_from_the_seed_and_the_face() {
        let face = face();
        let bearded = |androgen: f32, years: f32| (0..400).filter(|&s| worn(None, s, androgen, years, &face).kind != Beard::None).count();
        assert_eq!(bearded(0.3, 40.), 0);
        assert_eq!(bearded(0.9, 16.), 0);
        assert!((160..300).contains(&bearded(0.9, 40.)), "{}", bearded(0.9, 40.));
        // A clean face asked for is clean, and still shows it is shaven.
        let shaven = worn(Some(Beard::None), 3, 0.9, 40., &face);
        assert!(shaven.painted(Vec3::new(0., -0.112, 0.02), 0.) > 0.02);
        assert_eq!(shaven.painted(Vec3::new(0., 0.05, 0.02), 0.), 0.);
        assert_eq!(worn(None, 3, 0.2, 40., &face).painted(Vec3::new(0., -0.112, 0.02), 0.), 0.);
    }

    /// The regions are drawn for one head: this one's mouth is its mouth.
    #[test]
    fn the_reference_mouth_is_measured() {
        let mut sum = (0., 0.);
        for seed in 0..24 {
            let person = render::humans::Instance::person(seed, Vec3::ZERO, 0., &Default::default());
            let (body, _) = person.fitted_mesh(false);
            let eyes = super::super::warp_human::eye_midpoint(&body);
            let (x, y) = mouth(&body, eyes, Build::of(&body, eyes));
            sum = (sum.0 + x / 24., sum.1 + y / 24.);
        }
        assert!((sum.0 - MOUTH.0).abs() < 0.001 && (sum.1 - MOUTH.1).abs() < 0.001, "{sum:?}");
    }
}
