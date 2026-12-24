//! What a game may ask of a close-up face: its colours, how its skin, hair and
//! eyes are, and its shape. Whatever it leaves out comes from the seed.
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
    Features from AskedFeatures "AskedFeatures", "features", -1.0 to 1.0, 28;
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
    }
}

impl Features {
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
