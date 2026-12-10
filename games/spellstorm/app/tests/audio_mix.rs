//! The mix's hard bounds (docs/audio-mix-judge.md): bots play each scenario
//! with no screen and the shipped sounds/mix.json must keep the master's
//! loudness in range, never clip, rarely limit, let no bus take over and no
//! sound machine-gun. The AI judge tunes the mix inside these bounds.
use spellstorm_app::{mixlab, sound};

#[test]
fn every_sound_has_a_patch_and_a_mix_line() {
    let mix = sound::MixCfg::shipped();
    let patches = sound::patches().expect("the patches compile");
    // Recording-only cues (loops like cataclysm.*, beam, detail.*) need no
    // patch: synth patches no longer play live.
    let recorded: std::collections::HashSet<String> = sound::samples().keys().map(|k| k.split('.').next().unwrap_or(k).to_string()).collect();
    for k in patches.keys() { assert!(mix.sounds.contains_key(k), "{k} has a patch but no line in mix.json"); }
    for (k, s) in &mix.sounds {
        assert!(patches.contains_key(k) || recorded.contains(k), "mix.json has {k} but no patch or recording makes it");
        assert!(sound::BUSES.contains(&s.bus.as_str()), "{k} is on bus {} (want one of {:?})", s.bus, sound::BUSES);
    }
    // The sim's own sound keys (Ev::Sound) all have a line.
    for src in [include_str!("../../sim/src/wizard.rs"), include_str!("../../sim/src/enemy.rs"), include_str!("../../sim/src/pickups.rs")] {
        for part in src.split("sound(").skip(1) {
            if let Some(key) = part.split('"').nth(1).filter(|_| part.contains('"') && part.find('"') < part.find(')')) {
                assert!(mix.sounds.contains_key(key), "the sim plays {key} but mix.json has no line for it");
            }
        }
    }
}

#[test]
fn every_recording_decodes_and_has_a_mix_line() {
    let mix = sound::MixCfg::shipped();
    let samples = sound::samples();
    let listed = std::fs::read_to_string(sound::sounds_dir().join("sounds.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let want: usize = listed.as_ref().and_then(|v| v["sounds"].as_object()).map_or(0, |o| o.values().filter_map(|v| v.as_array()).map(Vec::len).sum());
    let got: usize = samples.values().map(Vec::len).sum();
    assert_eq!(got, want, "sounds.json lists {want} recordings but {got} decode");
    for k in samples.keys() {
        let base = k.split('.').next().unwrap();
        assert!(mix.sounds.contains_key(base), "recording {k} has no mix.json line for {base}");
    }
}

#[test]
fn the_shipped_mix_keeps_its_bounds() {
    let mix = sound::MixCfg::shipped();
    let mut bad = Vec::new();
    for s in mixlab::SCENARIOS {
        let c = mixlab::render(s, &mix, 10.0).expect("renders");
        let m = mixlab::metrics(&c, &mix);
        eprintln!("{s}: master {} LUFS, peak {} dB", m["master"]["lufs"], m["master"]["peak_db"]);
        assert!(c.starts.len() > 5, "{s}: only {} sounds in 10 s", c.starts.len());
        bad.extend(mixlab::check(&m));
    }
    assert!(bad.is_empty(), "mix bounds broken:\n{}", bad.join("\n"));
}

#[test]
fn the_same_run_sounds_the_same() {
    let mix = sound::MixCfg::shipped();
    let a = mixlab::render("calm", &mix, 4.0).unwrap();
    let b = mixlab::render("calm", &mix, 4.0).unwrap();
    assert_eq!(a.master.len(), b.master.len());
    assert!(a.master.iter().zip(&b.master).all(|(x, y)| x.to_bits() == y.to_bits()), "two renders of the same run differ");
}
