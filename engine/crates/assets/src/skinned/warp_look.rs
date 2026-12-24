//! What a game may ask of a close-up face beyond its shape: its colours and
//! how its skin and eyes are. Whatever it leaves out comes from the seed.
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
