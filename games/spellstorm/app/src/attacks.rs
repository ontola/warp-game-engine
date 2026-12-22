//! Attack accents on top of motion clips, and articulated creature poses.
//! The simulation owns timing. Strike peaks at contact, including short winds.
use body::{ALL_BONES, BONES, Bone, Bound};
use glam::{Mat4, Quat, Vec3};

#[derive(Default, Debug, Clone, Copy)]
pub struct Beat {
    winding: bool,
    pub released: bool,
    load: f32,
    hit: f32,
    recovery: f32,
    weight: f32,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Beat {
    pub fn step(&mut self, key: &str, phase: Option<f32>, active: bool, dt: f32) {
        self.released = false;
        if !active {
            *self = Self::default();
            return;
        }
        // The committed part of a wind-up and the recovery in seconds.
        // All of them still land at the simulation's release, t = 1.
        let (commit, recover, weight) = match key {
            "gravekeeper" => (0.77, 0.62, 1.25),
            "abbot" => (0.69, 0.70, 1.18),
            "drowned_king" => (0.73, 0.57, 1.23),
            "crystal_mother" => (0.81, 0.54, 1.14),
            "warden" => (0.74, 0.65, 1.28),
            "pit_lord" => (0.78, 0.72, 1.32),
            "brute" | "frost_brute" | "bile" | "demon" => (0.68, 0.48, 1.05),
            "sprite" | "hellhound" | "bat" | "imp" => (0.82, 0.22, 0.78),
            "bone_archer" | "practice_archer" => (0.89, 0.32, 0.65),
            "watcher" | "wraith" | "crawler" | "necromancer" => (0.79, 0.42, 0.67),
            "cultist" | "practice_caster" | "toad" => (0.72, 0.38, 0.74),
            "lurker" | "shambler" => (0.76, 0.36, 0.92),
            "ghoul" | "skeleton" | "drowned" | "shieldbearer" => (0.66, 0.34, 0.9),
            _ => (0.74, 0.36, 0.8),
        };
        self.weight = weight;
        if let Some(t) = phase {
            self.winding = true;
            self.recovery = 0.;
            self.hit = smooth((t - commit) / (1. - commit));
            self.load = smooth(t / (commit * 0.77)) * (1. - self.hit);
        } else if self.winding {
            self.released = self.hit > 0.0;
            self.winding = false;
            self.load = 0.;
            self.hit = if self.released { 1. } else { 0. };
        } else {
            if self.hit > 0. {
                self.recovery = (self.recovery + dt / recover).min(1.);
                // Brief contact hold, then a soft return. Arms release
                // later than the weight passing back over the feet.
                self.hit = 1. - smooth((self.recovery - 0.09) / 0.91);
            }
        }
    }

    pub fn transfer(self) -> (f32, f32) {
        let drive = self.hit * (1. - smooth(self.recovery / 0.82));
        (
            (drive - self.load * 0.56) * self.weight,
            (self.load + drive * 0.72) * self.weight,
        )
    }

    pub fn tell(self) -> f32 {
        self.load
    }

    // Work in posed space about each joint so the fingers and every
    // attached part follow the arm, even during a blended motion clip.
    pub fn skeleton(self, key: &str, b: &Bound, pose: &mut [Mat4; BONES]) {
        use Bone::*;
        let (w, h) = (self.load * self.weight.max(1.), smooth(self.hit));
        if w + h == 0. {
            return;
        }
        let sweep = w - h;
        let drive = h - 0.55 * w;
        // Chest pitch, yaw, bank, then left/right shoulder lift and spread.
        let (pitch, yaw, bank, left, right, spread) = match key {
            "ghoul" => (
                0.32 * drive,
                0.28 * sweep,
                -0.16 * w,
                0.48 * h,
                0.67 * w,
                0.45 * w,
            ),
            "skeleton" => (
                0.12 * h,
                -0.53 * sweep,
                0.08 * h,
                0.18 * w,
                0.26 * w,
                -0.12 * h,
            ),
            "bone_archer" => (
                -0.13 * w,
                0.62 * w - 0.15 * h,
                0.,
                0.46 * w,
                -0.44 * w + 0.24 * h,
                0.27 * w,
            ),
            "practice_archer" => (
                0.17 * h,
                0.33 * sweep,
                0.12 * w,
                0.34 * w,
                0.24 * h,
                0.12 * w,
            ),
            "cultist" => (
                0.22 * drive,
                0.15 * sweep,
                0.,
                0.55 * w,
                0.55 * w,
                0.45 * sweep,
            ),
            "practice_caster" => (
                0.19 * h,
                -0.18 * w,
                0.16 * sweep,
                0.12 * h,
                0.62 * w,
                0.21 * w,
            ),
            "necromancer" => (
                -0.21 * w,
                0.32 * sweep,
                -0.13 * h,
                0.95 * w,
                -0.16 * w,
                0.54 * w,
            ),
            "imp" => (
                0.27 * drive,
                -0.46 * sweep,
                0.24 * sweep,
                0.23 * h,
                0.65 * w,
                0.38 * w,
            ),
            "drowned" => (
                0.33 * h,
                0.21 * w,
                0.29 * sweep,
                0.67 * h,
                -0.22 * w,
                0.21 * h,
            ),
            "shieldbearer" => (
                0.28 * drive,
                -0.34 * sweep,
                0.,
                0.58 * h,
                -0.21 * w,
                -0.14 * w,
            ),
            "demon" => (0.24 * h, 0.66 * sweep, 0.2 * w, 0.32 * w, 0.6 * h, 0.63 * w),
            "brute" => (0.46 * drive, 0., 0., 0.86 * w, 0.86 * w, 0.16 * w),
            "frost_brute" => (
                0.32 * drive,
                -0.28 * w,
                0.17 * sweep,
                0.28 * w,
                0.98 * w,
                0.55 * sweep,
            ),
            "gravekeeper" => (
                0.4 * drive,
                0.39 * sweep,
                -0.23 * w,
                0.28 * h,
                0.8 * w,
                -0.21 * w,
            ),
            "drowned_king" => (
                0.38 * drive,
                0.13 * h,
                0.16 * w,
                0.91 * w,
                0.48 * h,
                0.64 * w,
            ),
            "warden" => (
                0.25 * drive,
                0.58 * sweep,
                -0.21 * h,
                0.45 * w,
                0.68 * w,
                0.32 * h,
            ),
            "pit_lord" => (
                0.49 * drive,
                -0.2 * sweep,
                0.,
                0.7 * w,
                0.7 * w,
                0.92 * sweep,
            ),
            _ => return,
        };
        let hip = b.rest[Pelvis as usize].unwrap_or(Vec3::Y * b.hip());
        let chest = around(
            pose[Pelvis as usize].transform_point3(hip),
            Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, bank),
        );
        let arm = |joint: Bone, lift: f32, side: f32| {
            let i = joint as usize;
            let at = pose[i].transform_point3(b.rest[i].unwrap_or(hip));
            around(
                at,
                Quat::from_rotation_z(side * spread) * Quat::from_rotation_x(-lift),
            )
        };
        let l = arm(UpperArmL, left, 1.);
        let r = arm(UpperArmR, right, -1.);
        for bone in ALL_BONES {
            let m = &mut pose[bone as usize];
            match bone {
                UpperArmL | LowerArmL | HandL => *m = chest * l * *m,
                UpperArmR | LowerArmR | HandR => *m = chest * r * *m,
                Spine1 | Spine2 | Spine3 | Neck | Head | ClavicleL | ClavicleR => *m = chest * *m,
                _ => {}
            }
        }
    }

    // Rigid kits have no bones. Keep connected pieces (eyes, jaws, cap
    // growths) on one transform, rotating from their attachment points.
    pub fn creature(self, key: &str, i: usize, p: Vec3, walk: f32) -> Mat4 {
        let (w, h) = (self.load * self.weight.max(1.), smooth(self.hit));
        if w + h == 0. && key != "shambler" {
            return Mat4::IDENTITY;
        }
        let s = p.x.signum();
        let k = h - w;
        let pitch = |y, z, r| around(Vec3::new(0., y, z), Quat::from_rotation_x(r));
        let flare = |x, y, z, r| around(Vec3::new(s * x, y, z), Quat::from_rotation_y(s * r));
        match key {
            "shambler" => {
                if matches!(i, 2 | 3) {
                    return Mat4::IDENTITY;
                }
                let stem = pitch(0.35, 0., 0.46 * h - 0.26 * w + 0.065 * walk);
                match i {
                    4..=6 | 12..=16 => stem * pitch(1.34, 0., 0.38 * h - 0.23 * w - 0.09 * walk),
                    7 | 8 => {
                        stem * flare(0.28, 1.12, 0., 0.74 * w - 0.28 * h)
                            * pitch(1.12, 0., -0.83 * h + 0.44 * w)
                    }
                    _ => stem,
                }
            }
            "watcher" if i == 6 => pitch(1.28, 0., 0.69 * k),
            "watcher" => pitch(1.45, 0., -0.51 * k) * Mat4::from_translation(Vec3::Z * (0.22 * k)),
            "bile" if i < 13 => {
                pitch(0.53, 0., 0.29 * k)
                    * if i >= 11 {
                        flare(0.4, 1.2, 0., 0.62 * w - 0.38 * h)
                    } else {
                        Mat4::IDENTITY
                    }
            }
            "abbot" if i == 11 || i == 12 => pitch(1.27, 0.1, -1.7 * w + 0.62 * h),
            "abbot" if i < 13 || i >= 15 => pitch(0.54, 0., 0.48 * h - 0.16 * w),
            "wraith" if (7..=10).contains(&i) => {
                flare(0.23, 1.3, 0., 0.92 * w - 0.32 * h) * pitch(1.31, 0., -0.59 * h)
            }
            "wraith" => pitch(0.83, 0., 0.26 * k),
            "lurker" if (9..=12).contains(&i) => {
                flare(0.32, 0.5, 0.18, 0.73 * w - 0.43 * h) * pitch(0.5, 0.18, -0.77 * w)
            }
            "lurker" if i < 9 => pitch(0.5, -0.25, -0.48 * w + 0.24 * h),
            "sprite" if (3..=6).contains(&i) => Mat4::from_translation(
                Vec3::Y * (0.16 * w - 0.18 * h) + p.with_y(0.) * (0.83 * w - 0.56 * h),
            ),
            "sprite" => Mat4::from_scale(Vec3::splat(1. - 0.09 * w + 0.07 * h)),
            "toad" if i == 2 => {
                Mat4::from_translation(p)
                    * Mat4::from_scale(Vec3::splat(1. + 0.58 * w - 0.18 * h))
                    * Mat4::from_translation(-p)
            }
            "toad" if i < 9 => pitch(0.37, -0.15, 0.31 * w - 0.55 * h),
            "hellhound" if (3..=9).contains(&i) => pitch(0.69, 0.25, 0.53 * w - 0.22 * h),
            "hellhound" if (10..=13).contains(&i) => {
                pitch(0.63, p.z, if i < 12 { -0.89 * k } else { 0.62 * k })
            }
            "hellhound" => pitch(0.59, -0.3, 0.22 * w - 0.12 * h),
            "bat" if (7..=10).contains(&i) => flare(0.1, 1.33, 0., 0.97 * h - 0.28 * w),
            "bat" => pitch(1.28, 0., 0.55 * k),
            "crawler" if i == 7 || i == 8 => flare(0.25, 0.55, 0.24, 0.85 * w - 0.41 * h),
            "crawler" if i != 5 && i != 6 => pitch(0.51, -0.11, 0.37 * k),
            "crystal_mother" => {
                // Lift the carapace with the leg sockets. Spread the feet
                // on impact instead of detaching the legs during wind-up.
                let lift = Mat4::from_translation(Vec3::Y * (0.13 * w - 0.07 * h));
                let shell = lift * pitch(0.5, 0., 0.29 * k);
                match i {
                    5 | 6 => lift * flare(0.32, 0.48, -0.03, -0.23 * w + 0.14 * h),
                    7 | 8 => shell * pitch(0.5, 0.14, -1.13 * w + 0.42 * h),
                    _ => shell,
                }
            }
            _ => Mat4::IDENTITY,
        }
    }
}

/// The struck shoulder folds back while the lower body keeps its footing.
pub fn flinch(hit: Vec3, b: &Bound, pose: &mut [Mat4; BONES]) {
    if hit.length_squared() < 1e-6 {
        return;
    }
    use Bone::*;
    let hip = b.rest[Pelvis as usize].unwrap_or(Vec3::Y * b.hip());
    let twist = around(
        pose[Pelvis as usize].transform_point3(hip),
        Quat::from_euler(
            glam::EulerRot::YXZ,
            -hit.x * 0.23,
            hit.z * 0.29,
            -hit.x * 0.31,
        ),
    );
    for bone in ALL_BONES {
        if matches!(
            bone,
            Spine1
                | Spine2
                | Spine3
                | Neck
                | Head
                | ClavicleL
                | ClavicleR
                | UpperArmL
                | LowerArmL
                | HandL
                | UpperArmR
                | LowerArmR
                | HandR
        ) {
            pose[bone as usize] = twist * pose[bone as usize];
        }
    }
}

/// To the music: head and shoulders nod onto the beat (`down` 0 to 1) and
/// roll from side to side (`side` -1 to 1) over legs that keep walking.
pub fn nod(down: f32, side: f32, b: &Bound, pose: &mut [Mat4; BONES]) {
    if down == 0.0 && side == 0.0 {
        return;
    }
    use Bone::*;
    let hip = b.rest[Pelvis as usize].unwrap_or(Vec3::Y * b.hip());
    let chest = around(pose[Pelvis as usize].transform_point3(hip), Quat::from_euler(glam::EulerRot::YXZ, 0.24 * side, 0.2 * down, 0.14 * side));
    for bone in ALL_BONES {
        if matches!(bone, Spine1 | Spine2 | Spine3 | Neck | Head | ClavicleL | ClavicleR | UpperArmL | LowerArmL | HandL | UpperArmR | LowerArmR | HandR) {
            pose[bone as usize] = chest * pose[bone as usize];
        }
    }
    if let Some(at) = b.rest[Head as usize] {
        pose[Head as usize] = around(pose[Head as usize].transform_point3(at), Quat::from_rotation_x(0.4 * down)) * pose[Head as usize];
    }
}

fn around(at: Vec3, r: Quat) -> Mat4 {
    Mat4::from_rotation_translation(r, at - r * at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{kits::Kits, rig};

    #[test]
    fn each_enemy_has_a_distinct_wind_and_contact_on_its_visible_meshes() {
        let kits = Kits::load(None).unwrap();
        let mut signatures = std::collections::HashSet::new();
        for kind in spellstorm::rules::builtin_kinds()
            .iter()
            .filter(|k| k.key != "none")
        {
            let key = kind.key;
            let kit = kits.kit(&format!("enemy/{key}")).unwrap();
            let b = rig::rig(key).map(|r| rig::bind(r, kit, &kits));
            let sample = |phase| {
                let mut beat = Beat::default();
                beat.step(key, Some(phase), true, 1. / 60.);
                let mut poses = [Mat4::IDENTITY; BONES];
                if let Some(b) = &b {
                    beat.skeleton(key, b, &mut poses);
                }
                kit.nodes
                    .iter()
                    .enumerate()
                    .filter(|(i, n)| n.mesh.is_some() && kit.shown(*i))
                    .map(|(i, _)| {
                        let m = match &b {
                            Some(b) => poses[b.bone_of[i] as usize],
                            None => beat.creature(key, i, kit.model_xf(i).w_axis.truncate(), 0.),
                        };
                        assert!(m.is_finite(), "{key}");
                        m
                    })
                    .collect::<Vec<_>>()
            };
            let rest = sample(0.);
            let wind = sample(0.7);
            let hit = sample(1.);
            assert!(
                rest != wind && wind != hit && rest != hit,
                "missing pose for {key}"
            );
            let signature = wind
                .iter()
                .chain(&hit)
                .flat_map(|m| m.to_cols_array().map(|v| (v * 1000.).round() as i32))
                .collect::<Vec<_>>();
            assert!(signatures.insert(signature), "duplicate motion: {key}");
        }
    }

    #[test]
    fn every_kind_loads_releases_once_and_recovers_at_both_refresh_rates() {
        let mut count = 0;
        for kind in spellstorm::rules::builtin_kinds()
            .iter()
            .filter(|k| k.key != "none")
        {
            count += 1;
            for hz in [60, 120] {
                let mut beat = Beat::default();
                let dt = 1. / hz as f32;
                let mut peak = 0.0f32;
                for t in 0..hz {
                    beat.step(kind.key, Some(t as f32 * dt), true, dt);
                    peak = peak.max(beat.tell());
                    assert!(!beat.released);
                }
                assert!(peak > 0.98, "{}", kind.key);
                beat.step(kind.key, None, true, dt);
                assert!(beat.released && beat.transfer().0 > 0.5, "{}", kind.key);
                for _ in 0..hz {
                    beat.step(kind.key, None, true, dt);
                    assert!(!beat.released, "{}", kind.key);
                }
                assert_eq!(beat.transfer(), (0., 0.), "{}", kind.key);
            }
        }
        assert_eq!(count, 29);
    }

    #[test]
    fn cap_bends_apart_from_stem_and_releases_once() {
        let mut beat = Beat::default();
        for t in [0.2, 0.65, 0.98] {
            beat.step("shambler", Some(t), true, 1. / 60.);
            let part = |n| beat.creature("shambler", n, Vec3::ZERO, 0.);
            assert_ne!(part(4), part(1));
            assert_eq!(part(4), part(12));
            assert_eq!(part(2), Mat4::IDENTITY);
            assert!(!beat.released);
        }
        beat.step("shambler", None, true, 1. / 60.);
        assert!(beat.released);
        for _ in 0..24 {
            beat.step("shambler", None, true, 1. / 60.);
            assert!(!beat.released);
        }
        assert_eq!(beat.hit, 0.);
        beat.step("shambler", Some(0.95), true, 1. / 60.);
        beat.step("shambler", None, false, 1. / 60.);
        assert!(!beat.released);
    }
}
