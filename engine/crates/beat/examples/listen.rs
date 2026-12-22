//! What the tracker hears, twice a second.
//!   cargo run --release -p beat --example listen              the computer's music, 30 s
//!   ffmpeg -i song.mp3 -f f32le -ac 1 -ar 48000 - | cargo run --release -p beat --example listen -- -
use std::io::Read;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("-") {
        let mut bytes = vec![];
        std::io::stdin().read_to_end(&mut bytes).expect("samples on stdin");
        let samples: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let mut tracker = beat::Tracker::new(48_000.0);
        let mut t = 0.0;
        for (i, chunk) in samples.chunks(480).enumerate() {
            t += chunk.len() as f64 / 48_000.0;
            tracker.push(t, chunk);
            if i % 50 == 49 { show(t, tracker.beat()); }
        }
        return;
    }
    let listener = beat::Listener::start();
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if let Some(e) = listener.take_error() {
            println!("{e}");
            std::process::exit(1);
        }
        show(listener.now(), listener.beat());
    }
}

fn show(now: f64, beat: Option<beat::Beat>) {
    match beat {
        Some(b) => println!("{now:7.2} s  {:6.2} bpm  next beat at {:.3}", b.bpm, now + (1.0 - b.beats(now).rem_euclid(1.0)) * b.period()),
        None => println!("{now:7.2} s  no beat"),
    }
}
