//! Exercise the shipped vehicle patches with repeatable driving inputs.
use audio::{analysis, synth};
use std::sync::Arc;

const RATE: usize = 48_000;
const WINDOW: usize = 4096;
const MOTOR: &str = include_str!("../../../../games/warp-theft-auto/sounds/motor.luau");
const RAW: &str = r#"
    loop()
    return engine("inline_four", param("rpm", 900), param("throttle", 0), param("load", 0), 0, 1, 0)
"#;

fn exhaust_bands(source: &str, rpm: f32, throttle: f32, load: f32) -> (f32, f32) {
    // The pulse model of the game's file, or the only patch of another.
    let mut patches = synth::lua::load("motor", source).unwrap();
    let k = patches.iter().position(|p| p.name == "motor_far").unwrap_or(0);
    let patch = patches
        .swap_remove(k)
        .compile()
        .unwrap();
    let (tx, mut mix) = synth::mixer(synth::Layout::mono(), 1, RATE as f32);
    tx.play(
        &Arc::new(patch),
        &[("rpm", rpm), ("throttle", throttle), ("load", load)],
        synth::Play::default(),
    );
    let output = mix.render_seconds(1.0);

    let mut body = 0.0;
    let mut hiss = 0.0;
    // Skip startup and compare band power over several complete windows.
    for samples in output[RATE / 2..].chunks_exact(WINDOW) {
        let spectrum = analysis::spectrum(samples, WINDOW);
        let power = |lo: usize, hi: usize| {
            spectrum[lo * WINDOW / RATE..hi * WINDOW / RATE]
                .iter()
                .map(|magnitude| magnitude * magnitude)
                .sum::<f32>()
        };
        body += power(35, 500);
        hiss += power(3500, 9000);
    }
    (body, hiss)
}

#[test]
fn authored_muffler_geometry_survives_patch_serialization_and_edits() {
    let load = |source: &str| synth::lua::load("motor", source).unwrap().into_iter().find(|p| p.name == "motor_far").unwrap();
    let production = load(MOTOR);
    let encoded = serde_json::to_string(&production).unwrap();
    let restored: synth::Patch = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, production);

    let longer = MOTOR.replace("chamber_length = 0.49", "chamber_length = 0.64");
    assert_ne!(longer, MOTOR);
    let params = [("rpm", 3200.0), ("throttle", 0.8), ("load", 0.7)];
    let render = |p: &synth::Patch| p.voice(&params, 41, RATE as f32).render_all(0.4);
    let original = render(&production);
    let modified = render(&load(&longer));
    assert!(analysis::rms(&original) > 0.001 && analysis::rms(&modified) > 0.001);
    let difference = original
        .iter()
        .zip(&modified)
        .map(|(a, b)| a - b)
        .collect::<Vec<_>>();
    assert!(analysis::rms(&difference) > 0.03 * analysis::rms(&original));
    assert_eq!(original, render(&restored));

    for invalid in [
        MOTOR.replace("chamber_length = 0.49", "chamber_length = -1"),
        MOTOR.replace("packing = 0.72", "packing = 0/0"),
        MOTOR.replace("chamber_diameter", "chamber_radius"),
        MOTOR.replace("gas = \"boxer-4\"", "gas = \"boxer-5\""),
        MOTOR.replace("redline = 7100", "redline = 0"),
        MOTOR.replace("inline_four", "nonexistent_car"),
    ] {
        assert!(synth::lua::load("motor", &invalid).is_err());
    }
}

#[test]
fn street_engines_keep_distinct_tones_at_the_same_rpm_and_load() {
    let family = synth::lua::load("motor", MOTOR).unwrap();
    let mut spectra = Vec::new();
    for name in ["motor", "motor_sport", "motor_wagon", "motor_hatch", "motor_mv6", "motor_van"] {
        let patch = family.iter().find(|p| p.name == name).unwrap().compile().unwrap();
        assert!(patch.looping);
        // Same seed, RPM and load, with the tyres silent.
        let params = [("rpm", 3000.), ("throttle", 0.8), ("load", 0.8)];
        let samples = patch.voice(&params, 41, RATE as f32).render_all(1.);
        let steady = &samples[RATE / 2..];
        assert!(steady.iter().all(|s| s.is_finite()) && analysis::rms(steady) > 0.01);

        // Normalize the tonal band so gain differences alone cannot pass.
        let bins = WINDOW * 2;
        let spectrum = analysis::spectrum(steady, bins);
        let mut tones = spectrum[35 * bins / RATE..750 * bins / RATE].to_vec();
        let norm = tones.iter().map(|x| x * x).sum::<f32>().sqrt();
        for bin in &mut tones {
            *bin /= norm;
        }
        spectra.push(tones);
    }
    for (i, a) in spectra.iter().enumerate() {
        for b in &spectra[..i] {
            let similarity = a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
            assert!(similarity < 0.90, "vehicle engine spectra overlap by {similarity:.3}");
        }
    }
}

#[test]
fn street_tyres_follow_slip_and_wet_contact_on_every_motor() {
    let family = synth::lua::load("motor", MOTOR).unwrap();
    for name in ["motor", "motor_sport", "motor_wagon", "motor_hatch", "motor_mv6", "motor_van"] {
        let patch = family.iter().find(|p| p.name == name).unwrap().compile().unwrap();
        let render = |slip, contact, wet| {
            let params = [("speed", 20.), ("rpm", 3000.), ("slip", slip), ("contact", contact), ("wet", wet)];
            patch.voice(&params, 41, RATE as f32).render_all(0.5)
        };
        // Same engine and seed. Subtract the airborne pass to hear only rubber.
        let airborne = render(24., 0., 0.);
        let tyres = |slip, wet| {
            let mut samples = render(slip, 1., wet);
            for (s, engine) in samples.iter_mut().zip(&airborne) { *s -= engine; }
            analysis::rms(&samples[RATE / 4..])
        };
        let drift = tyres(24., 0.);
        assert!(drift > 2.0 * tyres(1., 0.), "{name} missing skid");
        assert!(drift > 1.5 * tyres(24., 1.), "{name} missing wet damping");
    }
}

#[test]
fn street_muffler_preserves_engine_body_and_attenuates_hiss() {
    for (rpm, throttle, load) in [(900.0, 0.0, 0.08), (4200.0, 0.9, 0.8), (3200.0, 0.0, -0.4)] {
        let (raw_body, raw_hiss) = exhaust_bands(RAW, rpm, throttle, load);
        let (body, hiss) = exhaust_bands(MOTOR, rpm, throttle, load);
        assert!(raw_body > 0.0 && raw_hiss > 0.0);
        if load >= 0.0 {
            // The patch is trimmed by 7 dB, a fifth of the power, on top.
            assert!(body > raw_body * 0.25 * 0.2, "lost low engine notes at {rpm} RPM");
        } else {
            // At fixed RPM, lifting off leaves audible pumping pulses while
            // the combustion component falls with the available torque.
            let (under_load, _) = exhaust_bands(MOTOR, rpm, 0.9, 0.8);
            assert!(
                body > under_load * 0.003 && body < under_load * 0.5,
                "overrun band power {body}, under load {under_load}"
            );
        }
        assert!(
            hiss / body < 0.25 * raw_hiss / raw_body,
            "excessive treble at {rpm} RPM"
        );
    }
}

#[test]
fn occupied_gunner_cockpit_softens_rotor_treble_and_keeps_the_blade_beat() {
    let source = include_str!("../../../../games/warp-theft-auto/sounds/rotor.luau");
    let rotor = synth::lua::load("rotor", source).unwrap().remove(0);
    let bands = |cabin| {
        let samples = rotor.voice(&[("speed", 17.), ("cabin", cabin)], 7, RATE as f32).render_all(0.7);
        let spectrum = analysis::spectrum(&samples[RATE / 2..RATE / 2 + WINDOW], WINDOW);
        let power = |lo, hi| spectrum[lo * WINDOW / RATE..hi * WINDOW / RATE]
            .iter().map(|v| v * v).sum::<f32>();
        (power(35, 105), power(1200, 6500))
    };
    let (low, high) = bands(0.0);
    let (inside_low, inside_high) = bands(1.0);
    assert!(high > 0. && inside_low > 0.35 * low);
    assert!(inside_high / inside_low < 0.12 * high / low);
}

#[test]
fn packaged_street_recordings_play_spatially_and_the_pistol_keeps_its_synth_fallback() {
    use std::path::Path;
    use warp::sounds::{Bank, SoundOut};

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut fallback = Bank::new(Some(dir.join("sounds")));
    fallback.scan();
    assert!(!fallback.is_sampled("arcade_pistol"));
    assert_eq!(fallback.find("arcade_pistol").unwrap().name, "arcade_pistol");

    let mut bank = Bank::new(None).with_samples(&dir);
    let messages = bank.scan();
    for cue in ["biscotti_parking", "guest_tower", "biscotti_tins", "gnocchi_mrrp", "biscotti_exchange",
                "arrest_frank", "arrest_officer"] {
        assert!(bank.is_sampled(cue), "{cue}: {messages:?}");
    }
    for (group, count) in [("panic_cry", 12), ("arcade_pistol", 2), ("rifle_report", 2), ("shotgun_report", 1)] {
        assert_eq!(bank.sampled.get(group).map(Vec::len), Some(count), "{messages:?}");
        if count > 1 {
            assert_ne!(bank.find(group).unwrap().name, bank.find(group).unwrap().name);
        }
    }
    let clip = bank.find("arcade_pistol.1").unwrap();
    let near_or_far = |distance| {
        let (sender, mut mix) = synth::mixer(synth::Layout::stereo(), 4, RATE as f32);
        let mut out = SoundOut::new(Bank::new(None), Some(sender));
        out.bank.sampled.insert("arcade_pistol".into(), vec![clip.clone()]);
        // One player is a block away. The other hears the shot on their right.
        out.ears(vec![
            synth::Ear { pos: [-120., 0., 0.], forward: [0., 0., 1.], right: [1., 0., 0.] },
            synth::Ear { pos: [0.; 3], forward: [0., 0., 1.], right: [1., 0., 0.] },
        ]);
        out.play("arcade_pistol", &[], Some([distance, 0., 0.]), -7., 1., 1).unwrap();
        let s = mix.render_seconds(1.);
        let channel = |i: usize| analysis::rms(&s.iter().skip(i).step_by(2).copied().collect::<Vec<_>>());
        (channel(0), channel(1))
    };
    let (left, near) = near_or_far(2.);
    let (_, far) = near_or_far(40.);
    assert!(near > 0.004 && near > left * 1.2 && near > far * 2., "{left}, {near}, {far}");
}

#[test]
fn gas_engines_answer_the_throttle_and_sit_level_with_their_far_pulse_model() {
    let family = synth::lua::load("motor", MOTOR).unwrap();
    let level = |name: &str, rpm: f32, throttle: f32| {
        let patch = family.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no patch {name}"));
        let samples = patch.voice(&[("rpm", rpm), ("throttle", throttle), ("load", throttle * 0.8)], 41, RATE as f32).render_all(1.2);
        assert!(samples.iter().all(|s| s.is_finite()), "{name}");
        20.0 * analysis::rms(&samples[RATE / 2..]).log10()
    };
    for (name, idle, limit) in [("motor", 950., 7100.), ("motor_sport", 850., 7400.), ("motor_wagon", 800., 5500.),
                                ("motor_hatch", 900., 6800.), ("motor_mv6", 1000., 8400.), ("motor_van", 750., 5000.)] {
        // Averaged over the rev range: an exhaust resonates at some speeds.
        let pull = |name: &str| [0.45, 0.6, 0.75, 0.9].iter().map(|x| level(name, limit * x, 1.0)).sum::<f32>() / 4.0;
        let (near, far) = (pull(name), pull(&format!("{name}_far")));
        // A car that comes close changes from one model to the other.
        assert!((near - far).abs() < 6.0, "{name}: {near:.1} dB beside {far:.1} dB far away");
        assert!(level(name, idle, 0.0) < near - 6.0, "{name} idles too loud");
    }
}
