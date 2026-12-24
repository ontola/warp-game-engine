//! What a game may ask of a close-up face: its colours, how its skin, hair and
//! eyes are, and its shape. Whatever it leaves out comes from the seed.
use super::warp_skin;
use glam::Vec3;

/// A table of optional colours and amounts: as a game writes it (`$asked`,
/// named `$text`), and checked, as the engine reads it (`$name`).
macro_rules! table {
    (
        $(#[$outer:meta])* $name:ident from $asked:ident $text:literal, $what:literal, $from:literal to $to:literal, $count:literal;
        colors { $($(#[$cdoc:meta])* $color:ident;)* }
        amounts { $($(#[$doc:meta])* $field:ident;)* }
    ) => {
        $(#[$outer])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, serde::Deserialize)]
        #[serde(try_from = $text)]
        pub struct $name {
            $($(#[$cdoc])* pub $color: Option<[f32; 3]>,)*
            $($(#[$doc])* pub $field: Option<f32>,)*
        }

        #[derive(Default, serde::Deserialize)]
        #[serde(default, deny_unknown_fields)]
        struct $asked {
            $($color: Option<String>,)*
            $($field: Option<f32>,)*
        }

        impl TryFrom<$asked> for $name {
            type Error = String;
            fn try_from(v: $asked) -> Result<Self, String> {
                let out = Self {
                    $($color: v.$color.map(|text| color(concat!($what, ".", stringify!($color)), &text)).transpose()?,)*
                    $($field: v.$field,)*
                };
                for (name, x) in out.amounts() {
                    if x.is_some_and(|x| !($from..=$to).contains(&x)) {
                        return Err(format!("{}.{name} must be in {}..{}", $what, $from, $to));
                    }
                }
                Ok(out)
            }
        }

        impl $name {
            fn amounts(&self) -> [(&'static str, Option<f32>); $count] {
                [$((stringify!($field), self.$field),)*]
            }

            /// Tells one table from another in the name of a texture.
            pub(super) fn key(&self) -> String {
                let mut out = String::new();
                let colors: &[Option<[f32; 3]>] = &[$(self.$color,)*];
                for c in colors {
                    out += &c.map_or("-".into(), |c| format!("-{:x}", c.iter().fold(1u32, |a, v| a << 8 | (v * 255.).round() as u32)));
                }
                for (_, v) in self.amounts() {
                    out += &v.map_or("-".into(), |v| format!("-{:x}", v.to_bits()));
                }
                out
            }
        }
    };
}

fn color(name: &str, text: &str) -> Result<[f32; 3], String> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    let value = hex.and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or_else(|| format!("{name} {text:?} (\"#rrggbb\")"))?;
    Ok([16, 8, 0].map(|shift| (value >> shift & 255) as f32 / 255.))
}

table! {
    /// `look = { ... }` of a `[humans.NAME]` pool. Amounts run from 0 to 1.
    Look from AskedLook "AskedLook", "look", 0.0 to 1.0, 18;
    colors {
        /// The iris, sRGB.
        eyes;
        /// The person's left iris, where the two differ.
        left_eye;
        /// Hair, brows and beard, sRGB, before age greys them.
        hair;
        /// Paint on the lips, on the upper lids and on the cheeks.
        lipstick;
        eyeshadow;
        blush;
        /// Instead of the seed's, which yellow with the years.
        teeth;
    }
    amounts {
        /// The dark ring round the iris: none to broad and black.
        ring;
        /// A pupil from a pinhole to wide open.
        pupil;
        /// Blood vessels in the white of the eye.
        veins;
        /// Blood on the cheeks, nose and ears.
        redness;
        freckles;
        /// Dry and matt to oily.
        shine;
        /// Lines and folds, whatever the age: smooth to deeply lined.
        wrinkles;
        /// How far the face has come down, whatever the age: firm to hanging.
        sag;
        /// Thin and sparse brows to bushy ones.
        brows;
        /// The share of hairs that are grey.
        grey;
        /// Straight, through waves, to tight coils (from 0.7).
        curl;
        /// The haircut's length: a third to nearly three times, 0.5 as it is.
        hair_length;
        /// A full hairline to one that has gone far back at the temples.
        hairline;
        /// A full crown to a bald one.
        thinning;
        /// A beard or moustache of 3 mm to one of 5 cm.
        beard_length;
        /// The skin over the whole face: even to blotched and spotted by the sun.
        spots;
        /// How much of the skin lipstick, eyeshadow and blush cover: 0.6 unless
        /// asked.
        makeup;
        /// A dark line along the upper lashes.
        eyeliner;
    }
}

impl Look {
    /// Hair and brows, where they are asked for.
    pub(super) fn hair_and_brows(&self) -> Option<(Vec3, Vec3)> {
        self.hair.map(|c| (Vec3::from(c), Vec3::from(c) * 0.8))
    }
}

table! {
    /// `features = { ... }` of a `[humans.NAME]` pool: the shape of a close-up
    /// face, landmark by landmark, from -1 to 1 with 0 the average head.
    Features from AskedFeatures "AskedFeatures", "features", -1.0 to 1.0, 85;
    colors {}
    amounts {
        /// The whole head: narrow to broad.
        face_width;
        /// Sloping back to upright and round.
        forehead;
        /// Low and flat to high and arched.
        brow_height;
        /// Smooth to heavy over the eyes.
        brow_ridge;
        /// Narrowed to wide open.
        eye_size;
        /// Close together to far apart.
        eye_spacing;
        /// Outer corners down to up.
        eye_tilt;
        /// Deep creased upper lids to hooded ones.
        eyelids;
        /// The wings: narrow to wide.
        nose_width;
        /// How far it stands out: flat to long.
        nose_length;
        /// Its tip high on the face to low.
        nose_height;
        /// Its tip: hanging to turned up.
        nose_tip;
        /// Its bridge: a dip to a hump.
        nose_bridge;
        /// Pinched to flared.
        nostrils;
        /// Flat to high.
        cheekbones;
        /// Hollow to full.
        cheeks;
        /// Both lips: thin to full.
        lips;
        upper_lip;
        lower_lip;
        /// Small to wide.
        mouth_width;
        /// Corners turned down to up.
        mouth_corners;
        /// Narrow to square.
        jaw_width;
        /// Pointed to broad.
        chin_width;
        /// Short to long.
        chin_length;
        /// Receding to jutting.
        chin_out;
        /// Small to large.
        ears;
        /// Flat against the head to standing out.
        ears_out;
        /// Slender to thick.
        neck;
        /// The same left and right to crooked; 0 is as uneven as most people.
        asymmetry;
        /// How far the lids part near the nose, in the
        /// middle and on the outside.
        eye_open_inner;
        eye_open_middle;
        eye_open_outer;
        // The rest are sculpted: `render::humans::face_shapes`.
        /// The head: short to tall.
        head_length;
        /// Shallow to deep, front to back.
        head_depth;
        /// The back of the head: flat to standing out.
        head_back;
        /// Lean to fleshy.
        face_fat;
        /// Square to round.
        face_round;
        /// Broad below to broad above.
        face_taper;
        /// Straight sides to widest at the cheekbones.
        face_diamond;
        /// Away from an oval to an oval.
        face_oval;
        /// Low to high.
        forehead_height;
        /// Flat to bulging.
        forehead_bulge;
        /// Hollow to full.
        temples;
        /// Outer ends of the brows down to up.
        brow_angle;
        /// Set back to standing forward.
        brow_depth;
        /// The inner corner down to up.
        eye_inner;
        /// The outer corner down to up.
        eye_outer;
        /// The inner corner free to covered by a fold.
        epicanthus;
        /// Under the eyes: flat to baggy.
        eye_bags;
        /// Where a bag ends: low to high.
        eye_bag_height;
        /// Where the nose leaves the forehead: deep to straight on.
        nose_root;
        /// Narrow to wide, between the eyes and halfway.
        nose_root_width;
        nose_middle_width;
        /// Its whole line: hollow to arched.
        nose_curve;
        /// Fine to broad.
        nose_tip_width;
        /// Where it meets the lip: low to high.
        nose_base;
        /// The strip between the nostrils: up to down.
        nose_septum;
        /// Slight to bulky.
        nose_volume;
        /// Drawn out to pressed flat.
        nose_flat;
        /// The wings: low to raised.
        nostril_angle;
        /// The fullest part low to high.
        cheek_height;
        /// Beside the nose: flat to full.
        cheek_inner;
        /// Low to high on the face.
        mouth_height;
        /// Set back to pushed forward.
        mouth_depth;
        /// The groove under the nose: flat to deep.
        philtrum;
        /// A straight upper lip to a sharp bow.
        cupids_bow;
        cupids_bow_width;
        /// The red of each lip: low to high, and narrow to wide.
        upper_lip_height;
        upper_lip_width;
        lower_lip_height;
        lower_lip_width;
        /// None to deep ones beside the mouth.
        dimples;
        /// The fold from nose to mouth: soft to deep.
        laugh_lines;
        /// The corner of the jaw: soft to sharp.
        jaw_angle;
        /// High to low.
        jaw_drop;
        /// The lower jaw back to forward.
        underbite;
        /// A smooth chin to a cleft one.
        chin_cleft;
        /// Blunt to pointed.
        chin_point;
        /// Tight to a double chin.
        double_chin;
        /// Low to high on the head.
        ear_height;
        /// Short to long.
        ear_length;
        /// Leaning forward to back.
        ear_tilt;
        /// Small to large.
        ear_lobes;
        /// The rim: flat to folded out.
        ear_flap;
        /// Round to pointed.
        ear_pointed;
    }
}

impl Features {
    /// The sculpted part of a face: what is asked for, and a little of
    /// everything else from the seed, round what goes with this much androgen
    /// (0 to 1), when `seeded`.
    pub(super) fn shape(&self, seed: u32, androgen: f32, seeded: bool) -> render::humans::face_shapes::FaceShape {
        let asked = self.amounts();
        render::humans::face_shapes::FaceShape::new(|name| {
            if let Some((_, Some(a))) = asked.iter().find(|(n, _)| *n == name) {
                return *a;
            }
            if !seeded {
                return 0.;
            }
            // By name, so a shape added later leaves the others as they were.
            let key = name.bytes().fold(seed ^ 0x5a17, |h, b| warp_skin::hash(h ^ b as u32));
            let amount = warp_skin::unit(warp_skin::hash(key)) + warp_skin::unit(warp_skin::hash(key ^ 0x55)) - 1.;
            // Elves only when asked for.
            let amount = if name == "ear_pointed" { amount.min(0.) } else { amount };
            // What goes together in a face: drawn apart, a heavy jaw sat under
            // a fine brow as often as not.
            let masculine = 2. * androgen - 1.;
            let middle = match name {
                "jaw_angle" => 0.40 * masculine,
                "brow_depth" | "nose_volume" => 0.35 * masculine,
                "face_fat" | "nose_middle_width" => 0.20 * masculine,
                "face_taper" | "temples" => -0.20 * masculine,
                "chin_point" => -0.45 * masculine,
                "forehead_bulge" | "cheek_height" | "nose_base" => -0.30 * masculine,
                "upper_lip_height" | "lower_lip_height" => -0.25 * masculine,
                _ => 0.,
            };
            middle + amount * if name.starts_with("uneven_") { 0.5 * self.crooked() } else { 0.45 }
        })
    }

    /// How uneven the two sides are, times the usual.
    pub(super) fn crooked(&self) -> f32 {
        1. + self.asymmetry.unwrap_or(0.)
    }

    /// `portrait::sculpt`'s traits with what was asked for in their place.
    pub(super) fn traits(&self, mut seeded: [f32; 9]) -> [f32; 9] {
        // How far 1 goes: past what the seed draws, short of a mask.
        for (i, reach, asked) in [
            (0, 1.2, self.jaw_width), (1, 1.6, self.cheekbones), (2, if self.nose_width > Some(0.) { 1.7 } else { 1.15 }, self.nose_width), (3, 1.4, self.lips),
            (4, 1.4, self.eye_spacing), (5, 1.6, self.eye_tilt), (6, 1.4, self.brow_height), (7, 1.2, self.chin_length),
        ] {
            seeded[i] = asked.map_or(seeded[i], |a| reach * a);
        }
        seeded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sculpted_shape_has_a_control() {
        let controls: Vec<_> = Features::default().amounts().iter().map(|(name, _)| *name).collect();
        for name in render::humans::face_shapes::names() {
            assert!(name.starts_with("uneven_") || controls.contains(&name), "{name}");
        }
    }

    #[test]
    fn lids_have_room_to_close_from_wide_open() {
        let wide = Features { eye_size: Some(1.), eye_open_inner: Some(1.), eye_open_middle: Some(1.), eye_open_outer: Some(1.), ..Default::default() };
        let person = render::humans::Instance::person(7, Vec3::ZERO, 0., &Default::default());
        let (mut body, indices) = person.fitted_mesh_shaped(false, None, Some(&wide.shape(7, 0., true)));
        let eyes = super::super::warp_human::eye_midpoint(&body);
        warp_skin::settle(&mut body, &indices, eyes, 0., 0., 7, &wide);
        let used = |v: &render::humans::BodyVertex| v.lid_closure.abs().element_sum() / super::super::warp_human::LID_RANGE + 0.5 * v.expression.iter().sum::<f32>();
        let most = body.iter().map(used).fold(0., f32::max);
        assert!(most <= 1., "{most}");
    }

    #[test]
    fn a_change_of_look_is_another_texture() {
        let looks = [
            Look::default(),
            Look { eyes: Some([0.; 3]), ..Default::default() },
            Look { hair: Some([0.; 3]), ..Default::default() },
            Look { ring: Some(0.), ..Default::default() },
            Look { pupil: Some(0.), ..Default::default() },
            Look { shine: Some(0.4), ..Default::default() },
            Look { shine: Some(0.401), ..Default::default() },
        ];
        let keys: std::collections::BTreeSet<_> = looks.iter().map(Look::key).collect();
        assert_eq!(keys.len(), looks.len());
    }
}
