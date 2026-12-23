//! Isolated tyres at driving mix gain. Optional argument writes the comparison
//! to a mono WAV. Both modes run entirely offline.
use audio::SAMPLE_RATE;
use audio::analysis::{rms, spectrum, write_wav};
use audio::dsp::smoothstep;
use audio::tyres::{MIX_LEVEL, TyreControls, TyreVoice};

fn main() -> std::io::Result<()> {
    let sr = SAMPLE_RATE as usize;
    let mut comparison = Vec::new();
    println!("20 m/s                 RMS     power 330-650 Hz / 680-1120 Hz / >2 kHz");
    for (name, slip, loose, soft, wet) in [
        ("asphalt rolling", 0.3, 0., 0., 0.),
        ("asphalt scrub", 10., 0., 0., 0.),
        ("asphalt drift", 24., 0., 0., 0.),
        ("wet asphalt drift", 24., 0., 0., 1.),
        ("gravel rolling", 0.3, 1., 0., 0.),
        ("gravel drift", 24., 1., 0., 0.),
        ("mud drift", 24., 1., 0., 1.),
        ("grass drift", 24., 0., 1., 0.),
    ] {
        let mut voice = TyreVoice::new(SAMPLE_RATE, 1);
        let mut out = vec![0.0; sr * 5 / 2];
        for (i, block) in out.chunks_mut(sr / 200).enumerate() {
            let t = i as f32 / 200.0;
            let envelope = smoothstep(0.3, 0.6, t) * (1.0 - smoothstep(1.8, 2.1, t));
            let contact = 1.0 - smoothstep(2.2, 2.3, t);
            voice.set(TyreControls { speed: 20.0, slip: slip * envelope, contact, loose, soft, wet });
            voice.render_add(block, MIX_LEVEL);
        }
        let x = &out[sr..sr + 32_768];
        let s = spectrum(x, x.len());
        let power = |lo: f32, hi: f32| -> f32 {
            s.iter().enumerate().filter_map(|(i, v)| {
                let hz = i as f32 * SAMPLE_RATE / x.len() as f32;
                (lo..hi).contains(&hz).then_some(v * v)
            }).sum()
        };
        let total = power(0., SAMPLE_RATE).max(1e-20);
        let pct = |lo, hi| 100.0 * power(lo, hi) / total;
        println!("{name:21} {:.4}       {:5.1}%          {:5.1}%     {:5.2}%",
            rms(x), pct(330., 650.), pct(680., 1120.), pct(2000., SAMPLE_RATE));
        comparison.extend_from_slice(&out);
    }
    if let Some(path) = std::env::args_os().nth(1) {
        write_wav(std::path::Path::new(&path), sr as u32, 1, &comparison)?;
    }
    Ok(())
}
