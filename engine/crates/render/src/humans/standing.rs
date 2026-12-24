//! CPU sampling for characters standing amongst GPU spectators. The stationary
//! pose follows crowd_pose.wgsl and humans.wgsl, using the same seat and clock.
use super::Instance;
use crate::crowd::{Dance, Seat};
use glam::{Affine3A, Quat, Vec3};

#[derive(Clone, Copy)]
pub struct StandingPose {
    /// Right and left wrists relative to the feet of a unit-height, +Z facing Human.
    pub wrists: [Affine3A; 2],
    pub shoulders: [Vec3; 2],
    pub elbows: [Vec3; 2],
    pub ankles: [Vec3; 2],
    pub lift: f32,
    pub chest: Quat,
    pub glance: Quat,
    pub knee_bend: f32,
    pub pelvis: Vec3,
}

fn smooth(lo: f32, hi: f32, value: f32) -> f32 {
    let t = ((value - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn alarm_pulse(clock: f32, salt: u32) -> f32 {
    let mut bits = clock.floor() as u32 ^ salt;
    bits = (bits ^ (bits >> 16)).wrapping_mul(0x7feb352d);
    bits = (bits ^ (bits >> 15)).wrapping_mul(0x846ca68b);
    bits ^= bits >> 16;
    let attack = 0.22 + 0.17 * (bits & 255) as f32 / 255.;
    let strength = 0.18 + 0.82 * ((bits >> 8) & 255) as f32 / 255.;
    strength * smooth(0., attack, clock.fract()) * (1. - smooth(attack + 0.1, 0.90, clock.fract()))
}

#[derive(Default)]
struct CheerJump {
    height: f32,
    compression: f32,
    tuck: f32,
    arm_swing: f32,
}

// Match the GPU's cheer_jump for a player on a stationary seat.
fn cheer_jump(seat: &Seat, time: f32, excitement: f32, fear: f32, dance: &Dance) -> CheerJump {
    let energy = smooth(0.05, 0.90, excitement);
    let cheer = seat.hop * (0.55 + 0.45 * energy) + 0.07 * energy;
    let amount = (dance.amount as f32).clamp(0., 1.);
    let own = cheer * (1. - fear) * (1. - amount);
    let period = 2.0 - 0.86 * seat.tempo;
    let free = jump_at((time / period + seat.phase).rem_euclid(1.) * period - 0.24,
        (8. * 0.32 * own * seat.scale / 9.81).sqrt().max(0.05), 0.30, own);
    if amount <= 0. { return free; }
    let bounce = (cheer + 0.05) * (1. - fear) * amount;
    let cycle = 2. * (dance.period as f32).max(0.25);
    let flight = (8. * 0.32 * bounce * seat.scale / 9.81).sqrt().clamp(0.05, cycle - 0.36);
    let side = ((seat.phase * 13.7).rem_euclid(1.) * 2.).floor();
    let late = ((seat.phase * 29.3).rem_euclid(1.) - 0.5) * 0.07;
    let beats = dance.beats.rem_euclid(64.) as f32;
    let t = ((beats + side) * 0.5 + (flight - late + 0.24) / cycle).rem_euclid(1.) * cycle - 0.24;
    let on = jump_at(t, flight, (cycle - 0.24 - flight).min(0.30), bounce);
    CheerJump { height: free.height + on.height, compression: free.compression + on.compression,
        tuck: free.tuck + on.tuck, arm_swing: free.arm_swing + on.arm_swing }
}

fn jump_at(t: f32, flight: f32, settled: f32, strength: f32) -> CheerJump {
    let peak = 0.32 * strength;
    let arc = (t / flight).clamp(0., 1.);
    let air = 4. * arc * (1. - arc);
    let load = smooth(-0.24, -0.10, t) * (1. - smooth(-0.10, 0., t));
    let landing = smooth(0., 0.09, t - flight) * (1. - smooth(0.09, settled, t - flight));
    let reach = smooth(-0.10, 0.09, t) * (1. - smooth(0.28 * flight, flight + 0.16, t));
    CheerJump {
        height: peak * air,
        compression: strength * (0.16 * load + 0.21 * landing),
        tuck: 0.085 * strength * air * air,
        arm_swing: strength * (0.60 * load - 2.4 * reach),
    }
}

impl Instance {
    pub fn standing_pose(
        &self,
        seat: &Seat,
        time: f32,
        excitement: f32,
        fear: f32,
        humans: bool,
        dance: &Dance,
    ) -> StandingPose {
        self.sample_pose(seat, time, excitement, fear, humans, false, dance)
    }

    /// Joint landmarks for the instant a spectator leaves the cheering
    /// animation. Include the individual enthusiasm, stance and elbow
    /// rotation used by the anatomical shader.
    pub fn contact_pose(&self, seat: &Seat, time: f32, excitement: f32, dance: &Dance) -> StandingPose {
        self.sample_pose(seat, time, excitement, 0., true, true, dance)
    }

    #[allow(clippy::too_many_arguments)]
    fn sample_pose(&self, seat: &Seat, time: f32, excitement: f32, fear: f32, humans: bool, contact: bool, dance: &Dance) -> StandingPose {
        let t = time * (1.4 + seat.tempo * 2.2) + seat.phase * 6.2832;
        let up = t
            .sin()
            .max(0.)
            .max((t * 1.93 + 1.7).sin().max(0.) * excitement);
        let hop = (seat.hop + excitement * 0.22) * (1. + excitement * 0.8) * (1. - fear);
        let jump = if humans { cheer_jump(seat, time, excitement, fear, dance) } else { CheerJump::default() };
        let lift = (if humans { jump.height } else { up * hop * 0.4 }) * seat.scale;
        let seed = self.size_phase[2];
        let tempo = self.size_phase[3];
        let beat = time * (2. + 1.4 * tempo) + 6.2832 * seed;
        let bout = smooth(-0.18, 0.65, (beat * 0.29 + 4. * seed).sin());
        let identity = self.identity[0];
        let reserve = (37. * identity).fract();
        let joy = smooth(0.12 + 0.35 * reserve, 0.86 + 0.13 * reserve, excitement)
            * (0.67 + 0.33 * (17. * identity).fract());
        let cheer = if contact {
            (bout * excitement).max(0.78 * joy) * (0.45 + 0.55 * (19. * identity).fract())
        } else {
            bout * (0.18 + 0.82 * excitement) * (1. - fear)
        };
        let alarm = smooth(0.08 + 0.12 * seed, 0.57 + 0.16 * seed, fear);
        let shift = (beat * 0.23 + 5. * seed).sin();
        let breath = (beat * 0.54).sin();
        let lead = if seed < 0.5 { -1. } else { 1. };
        let mut lean = 0.042 * shift + 0.02 * cheer * breath;
        let mut twist = 0.10 * shift + 0.13 * cheer * lead;
        let mut glance = 0.30 * (beat * 0.31 + seed * 12.).sin() + 0.08 * (beat * 0.64).sin();
        let mut nod = 0.035 * breath + 0.10 * cheer * (beat - 0.45).sin() + 0.16 * fear;
        let mut reach = [0.; 2];
        if contact {
            lean += ((23. * identity).fract() - 0.5) * (0.052 + 0.053 * joy);
            twist += 0.045 * joy * beat.sin();
            glance *= 1. - 0.7 * joy;
            nod -= 0.09 * joy;
        }
        if alarm > 0. {
            let clock = time * (1.55 + 0.75 * tempo) + seed * 19.;
            let salt = (seed * 16777216.) as u32;
            reach = [
                alarm_pulse(clock, salt),
                alarm_pulse(
                    clock * (0.89 + 0.19 * self.identity[2]) + 0.37,
                    salt ^ 0x9e3779b9,
                ),
            ];
            let flinch = (reach[0] - reach[1]) * alarm;
            lean += 0.05 * flinch;
            twist += 0.095 * flinch;
            glance += 0.15 * flinch;
            nod -= 0.075 * alarm * reach[0].max(reach[1]);
        }
        let chest = Quat::from_rotation_z(lean) * Quat::from_rotation_y(-twist);
        let glance = Quat::from_rotation_y(-glance) * Quat::from_rotation_x(nod);
        let mut raised = 0.0_f32;
        let mut shoulders = [Vec3::ZERO; 2];
        let mut elbows = [Vec3::ZERO; 2];
        let mut wrists = [false, true].map(|left| {
            let side = if left { 1. } else { -1. };
            let leads = left == (seed >= 0.5);
            let weight = if leads { 1. } else { 0.30 };
            let wave = (if left { beat + 1.2 + seed } else { beat }).sin();
            let mut shoulder =
                -0.10 - weight * cheer * (1.80 + 0.43 * wave) + 0.065 * wave - 0.57 * fear;
            let lowered = 1. - smooth(0.18, 0.78, -shoulder);
            let bend = (0.25 + 0.13 * (wave + 1.)) * (1. - lowered)
                + (0.16 + 0.035 * (wave + 1.)) * lowered;
            let mut elbow = -bend - cheer * weight * (0.56 - 0.30 * wave) - 0.72 * fear;
            if alarm > 0. {
                let reach = reach[usize::from(left)];
                let reach_weight = if leads {
                    0.34 + 0.66 * smooth(0.18, 0.72, tempo)
                } else {
                    1.
                };
                shoulder += alarm * (-0.72 - reach_weight * (1.45 + 0.72 * reach) - shoulder);
                elbow += alarm * (-1.28 + reach_weight * (0.28 + 0.65 * reach) - elbow);
            }
            if humans {
                shoulder = (shoulder + jump.arm_swing).max(-2.85);
            } else {
                shoulder = -2.4 * (1. - fear) * up;
                elbow = -0.18;
            }
            raised = raised.max(-shoulder);
            let tuck = 1. - smooth(0.18, 0.78, -shoulder);
            let shoulder_at = Vec3::new(side * 0.1008, 0.805, -0.012);
            let elbow_at = Vec3::new(side * 0.1878, 0.6994, -0.0132);
            let wrist_at = Vec3::new(side * 0.259, 0.637, 0.084);
            let lower = Quat::from_rotation_x(elbow + 0.44 * tuck);
            let upper = Quat::from_rotation_x(shoulder + 0.27 * tuck)
                * Quat::from_rotation_z(-(0.61 - 0.05 * tuck) * side);
            let swing = Quat::from_rotation_x(shoulder + 0.27 * tuck);
            let inward = side * (1. - tuck) * (0.36 + 0.26 * smooth(0.3, 1.35, -elbow));
            let wrist_rotation = if contact {
                swing * Quat::from_rotation_y(-inward) * swing.inverse() * upper * lower
            } else { upper * lower };
            let drop = Vec3::Y * (if contact { 0.018 } else { 0.012 } * tuck);
            let hinge = shoulder_at + upper * (elbow_at - shoulder_at) - drop;
            let p = hinge + wrist_rotation * (wrist_at - elbow_at);
            let collar = Vec3::new(side * 0.025, 0.79, 0.);
            let raise = Quat::from_rotation_z(side * 0.14 * smooth(0.4, 2., -shoulder));
            shoulders[usize::from(left)] = collar + raise * (shoulder_at - drop - collar);
            elbows[usize::from(left)] = collar + raise * (hinge - collar);
            Affine3A::from_rotation_translation(
                raise * wrist_rotation,
                collar + raise * (p - collar),
            )
        });
        let phase = time * (2. + tempo) + 6.2832 * seed;
        let knee_bend = 0.12 + 0.24 * smooth(0.20, 1.6, raised) * (0.5 + 0.5 * phase.sin());
        let drop = 0.004 + 0.481 * (1. - knee_bend.cos()) + 0.22 * fear + jump.compression;
        let knee_bend = (knee_bend.cos() - (jump.compression + jump.tuck) / 0.481).clamp(-1., 1.).acos();
        let pelvis = Vec3::new(0.42 * lean, -drop, 0.);
        let waist = Vec3::Y * 0.49;
        let torso = Affine3A::from_rotation_translation(chest, pelvis + waist - chest * waist);
        for wrist in &mut wrists {
            *wrist = torso * *wrist;
        }
        StandingPose {
            wrists,
            shoulders: shoulders.map(|p| torso.transform_point3(p)),
            elbows: elbows.map(|p| torso.transform_point3(p)),
            ankles: [-1., 1.].map(|s| Vec3::new(s * 0.055, 0.046 + jump.tuck, -s * (seed - 0.5) * 0.065)),
            lift,
            chest,
            glance,
            knee_bend,
            pelvis,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_music_people_land_on_the_beat_and_without_it_nothing_changes() {
        let seat = |phase, hop| Seat { pos: Vec3::ZERO, yaw: 0., scale: 1.75, width: 1., phase, tempo: 0.4, hop, body: 0, arms: 0 };
        for (bpm, hop, phase) in [(70., 0.4, 0.31), (120., 0.4, 0.77), (175., 0.4, 0.12), (120., 0.03, 0.5)] {
            let s = seat(phase, hop);
            let period = 60. / bpm;
            let height = |beats: f64| cheer_jump(&s, 9.3, 0.8, 0., &Dance { beats, period, amount: 1. }).height;
            let mut landings = Vec::new();
            for i in 1..8000 {
                let (was, now) = (height((i - 1) as f64 / 1000.), height(i as f64 / 1000.));
                assert!((now - was).abs() < 0.01, "a jump in the picture at {bpm} bpm");
                if was > 0. && now == 0. { landings.push(i as f64 / 1000.); }
            }
            assert_eq!(landings.len(), 4, "every other beat");
            for l in landings { assert!((l - l.round()).abs() * period < 0.04, "{bpm} bpm lands at {l}"); }
        }
        let s = seat(0.3, 0.2);
        let none = cheer_jump(&s, 4.2, 0.8, 0., &Dance::default());
        let silent = cheer_jump(&s, 4.2, 0.8, 0., &Dance { beats: 5.5, period: 0.5, amount: 0. });
        assert_eq!((none.height, none.arm_swing), (silent.height, silent.arm_swing));
    }
}
