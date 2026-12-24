//! What a game may ask of a close-up face: its colours, how its skin and eyes
//! are, and its shape. Whatever it leaves out comes from the seed.
use glam::Vec3;

/// `look = { ... }` of a `[humans.NAME]` pool. Amounts run from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(try_from = "Asked")]
pub struct Look {
    /// The iris, sRGB.
    pub eyes: Option<[f32; 3]>,
    /// The dark ring round the iris: none to broad and black.
    pub ring: Option<f32>,
    /// A pupil from a pinhole to wide open.
    pub pupil: Option<f32>,
    /// Blood vessels in the white of the eye.
    pub veins: Option<f32>,
    /// Blood on the cheeks, nose and ears.
    pub redness: Option<f32>,
    pub freckles: Option<f32>,
    /// Dry and matt to oily.
    pub shine: Option<f32>,
    /// Hair, brows and beard, sRGB, before age greys them.
    pub hair: Option<[f32; 3]>,
}

#[derive(Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Asked {
    eyes: Option<String>,
    ring: Option<f32>,
    pupil: Option<f32>,
    veins: Option<f32>,
    redness: Option<f32>,
    freckles: Option<f32>,
    shine: Option<f32>,
    hair: Option<String>,
}

impl TryFrom<Asked> for Look {
    type Error = String;
    fn try_from(v: Asked) -> Result<Self, String> {
        let amount = |name: &str, x: Option<f32>| match x {
            Some(x) if !(0.0..=1.0).contains(&x) => Err(format!("look.{name} must be in 0..1")),
            x => Ok(x),
        };
        let color = |name: &str, text: Option<String>| text.map(|text| {
            let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
            let value = hex.and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or_else(|| format!("look.{name} {text:?} (\"#rrggbb\")"))?;
            Ok::<_, String>([16, 8, 0].map(|shift| (value >> shift & 255) as f32 / 255.))
        }).transpose();
        Ok(Self {
            eyes: color("eyes", v.eyes)?,
            ring: amount("ring", v.ring)?,
            pupil: amount("pupil", v.pupil)?,
            veins: amount("veins", v.veins)?,
            redness: amount("redness", v.redness)?,
            freckles: amount("freckles", v.freckles)?,
            shine: amount("shine", v.shine)?,
            hair: color("hair", v.hair)?,
        })
    }
}

impl Look {
    /// Hair and brows, where they are asked for.
    pub(super) fn hair_and_brows(&self) -> Option<(Vec3, Vec3)> {
        self.hair.map(|c| (Vec3::from(c), Vec3::from(c) * 0.8))
    }

    /// Tells one look from another in the name of a texture.
    pub(super) fn key(&self) -> String {
        let bits = |c: Option<[f32; 3]>| c.map_or(0, |c| c.iter().fold(1u32, |a, v| a << 8 | (v * 255.).round() as u32));
        let mut out = format!("{:x}-{:x}", bits(self.eyes), bits(self.hair));
        for v in [self.ring, self.pupil, self.veins, self.redness, self.freckles, self.shine] {
            out.push_str(&v.map_or("-".into(), |v| format!("-{:x}", v.to_bits())));
        }
        out
    }
}

/// `features = { ... }` of a `[humans.NAME]` pool: the shape of a close-up
/// face, landmark by landmark, from -1 to 1 with 0 the average head.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(try_from = "AskedFeatures")]
pub struct Features {
    /// The wings: narrow to wide.
    pub nose_width: Option<f32>,
    /// How far it stands out: flat to long.
    pub nose_length: Option<f32>,
    /// Its tip: hanging to turned up.
    pub nose_tip: Option<f32>,
    /// Its bridge: a dip to a hump.
    pub nose_bridge: Option<f32>,
    /// Narrow to square.
    pub jaw_width: Option<f32>,
    /// Short to long.
    pub chin_length: Option<f32>,
    /// Receding to jutting.
    pub chin_out: Option<f32>,
    /// Flat to high.
    pub cheekbones: Option<f32>,
    /// Hollow to full.
    pub cheeks: Option<f32>,
    /// Thin to full.
    pub lips: Option<f32>,
    /// Small to wide.
    pub mouth_width: Option<f32>,
    /// Close together to far apart.
    pub eye_spacing: Option<f32>,
    /// Outer corners down to up.
    pub eye_tilt: Option<f32>,
    /// Low and flat to high and arched.
    pub brow_height: Option<f32>,
    /// Smooth to heavy over the eyes.
    pub brow_ridge: Option<f32>,
}

#[derive(Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AskedFeatures {
    nose_width: Option<f32>,
    nose_length: Option<f32>,
    nose_tip: Option<f32>,
    nose_bridge: Option<f32>,
    jaw_width: Option<f32>,
    chin_length: Option<f32>,
    chin_out: Option<f32>,
    cheekbones: Option<f32>,
    cheeks: Option<f32>,
    lips: Option<f32>,
    mouth_width: Option<f32>,
    eye_spacing: Option<f32>,
    eye_tilt: Option<f32>,
    brow_height: Option<f32>,
    brow_ridge: Option<f32>,
}

impl TryFrom<AskedFeatures> for Features {
    type Error = &'static str;
    fn try_from(v: AskedFeatures) -> Result<Self, Self::Error> {
        let AskedFeatures {
            nose_width, nose_length, nose_tip, nose_bridge, jaw_width, chin_length, chin_out, cheekbones, cheeks, lips,
            mouth_width, eye_spacing, eye_tilt, brow_height, brow_ridge,
        } = v;
        let out = Self {
            nose_width, nose_length, nose_tip, nose_bridge, jaw_width, chin_length, chin_out, cheekbones, cheeks, lips,
            mouth_width, eye_spacing, eye_tilt, brow_height, brow_ridge,
        };
        if out.all().into_iter().flatten().any(|x| !(-1.0..=1.0).contains(&x)) {
            return Err("features must be in -1..1");
        }
        Ok(out)
    }
}

impl Features {
    fn all(&self) -> [Option<f32>; 15] {
        [
            self.nose_width, self.nose_length, self.nose_tip, self.nose_bridge, self.jaw_width, self.chin_length,
            self.chin_out, self.cheekbones, self.cheeks, self.lips, self.mouth_width, self.eye_spacing, self.eye_tilt,
            self.brow_height, self.brow_ridge,
        ]
    }

    /// `portrait::sculpt`'s traits with what was asked for in their place.
    pub(super) fn traits(&self, mut seeded: [f32; 9]) -> [f32; 9] {
        // How far 1 goes: past what the seed draws, short of a mask.
        for (i, reach, asked) in [
            (0, 1.2, self.jaw_width), (1, 1.6, self.cheekbones), (2, 1.15, self.nose_width), (3, 1.4, self.lips),
            (4, 1.4, self.eye_spacing), (5, 1.6, self.eye_tilt), (6, 1.4, self.brow_height), (7, 1.2, self.chin_length),
        ] {
            seeded[i] = asked.map_or(seeded[i], |a| reach * a);
        }
        seeded
    }

    /// Tells one face from another in the name of a texture.
    pub(super) fn key(&self) -> String {
        self.all().iter().map(|v| v.map_or("-".into(), |v| format!("-{:x}", v.to_bits()))).collect()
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
