//! Speaker output: open the default device and pull an [`crate::Source`]
//! in its callback. Without a device the game stays silent.
//!
//! The stream lives on its own thread, which opens it again on the default
//! device when it dies (the display sleeping takes HDMI audio with it, a
//! headset unplugged): the game keeps its [`Speaker`] and its source.
//! It also follows the system default: every [`FOLLOW_EVERY`] it compares
//! the default output's endpoint id with the one it plays on, and moves to
//! the new default when they differ. A TV that drops out for a moment
//! breaks the stream onto a USB card; when Windows makes the TV the default
//! again, the sound goes back to it (with its own channel count).
//!
//! In a browser (wasm32) cpal plays through WebAudio on the page's own
//! thread, and the speaker holds the stream itself. Browsers start an
//! AudioContext only after the player clicks or presses a key on the page
//! (the warp page resumes it then, engine/docs/browser.md).
use crate::sfx::{sfx, SfxSender};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

type Shared = Arc<Mutex<Box<dyn crate::Source>>>;

#[cfg(target_arch = "wasm32")]
#[path = "device_worker.rs"]
pub mod worker;

pub struct Speaker {
    stop: Arc<AtomicBool>, thread: Option<std::thread::Thread>, pub rate: f32, pub channels: usize,
    /// System output selected when this speaker was opened.
    pub output_name: String,
    /// Browser: the stream itself (no audio thread there).
    #[cfg(target_arch = "wasm32")]
    _stream: Option<cpal::Stream>,
}

#[cfg(target_arch = "wasm32")]
impl Speaker {
    /// Stop the WebAudio clock, preserving CPAL's already scheduled PCM.
    /// Muting the mixer would consume the rest of a sentence in silence.
    pub fn pause_game(&self, paused: bool) -> Result<(), String> {
        if let Some(stream) = &self._stream {
            let result = if paused { stream.pause() } else { stream.play() };
            result.map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = &self.thread { t.unpark(); }
    }
}

// WASAPI's virtual default follows the OS route. Some Windows sessions
// reject its asynchronous activation but allow opening the very same
// IMMDevice directly. Match endpoint IDs, including on reconnect: a failed
// headphone/remote stream must not spill into another physical speaker.
fn with_default_output<T>(mut open: impl FnMut(cpal::Device) -> Result<T, String>) -> Result<T, String> {
    let host = cpal::default_host();
    let default = host.default_output_device().ok_or("no audio output device")?;
    #[cfg(windows)]
    {
        let id = default.id().ok();
        match open(default) {
            Ok(result) => Ok(result),
            Err(first) => {
                let Some(concrete) = id.and_then(|id| host.device_by_id(&id)) else { return Err(first); };
                open(concrete).map_err(|second| format!("{first}; Windows endpoint: {second}"))
            }
        }
    }
    #[cfg(not(windows))]
    open(default)
}

/// Open the default output. Build the source once, even when Windows must
/// retry the very same endpoint's native activation after stream creation fails.
pub fn open(make: impl FnOnce(f32, usize) -> Box<dyn crate::Source>) -> Result<Speaker, String> {
    #[cfg(target_arch = "wasm32")]
    if worker::in_worker() {
        let stop = Arc::new(AtomicBool::new(false));
        worker::start(make(worker::RATE, 2), stop.clone());
        return Ok(Speaker { stop, thread: None, rate: worker::RATE, channels: 2, output_name: "the page (from a worker)".into(), _stream: None });
    }
    let mut make = Some(make);
    let mut prepared = None;
    with_default_output(|device| {
        let config = device.default_output_config().map_err(|e| format!("audio config: {e}"))?;
        let rate = config.sample_rate();
        let channels = config.channels() as usize;
        let (source_rate, source_channels, source) = prepared.get_or_insert_with(|| {
            let create = make.take().expect("source is constructed once");
            (rate, channels, Arc::new(Mutex::new(create(rate as f32, channels))))
        });
        if (*source_rate, *source_channels) != (rate, channels) {
            return Err("default audio format changed during startup; retry playback".into());
        }
        let src = source.clone();
        let output_name = device.description().map(|d| d.name().to_owned()).unwrap_or_else(|_| "system default output".into());
        let stop = Arc::new(AtomicBool::new(false));
        #[cfg(target_arch = "wasm32")]
        {
            let stream = build(&device, &config, &src, &Arc::new(AtomicBool::new(false))).and_then(begin)?;
            Ok(Speaker { stop, thread: None, rate: rate as f32, channels, output_name, _stream: Some(stream) })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (ready, started) = mpsc::channel();
            let flag = stop.clone();
            let id = device_id(&device);
            let thread = std::thread::Builder::new().name("audio-out".into()).spawn(move || run(device, id, config, src, flag, ready))
                .map_err(|e| format!("audio thread: {e}"))?;
            started.recv().map_err(|_| "audio thread ended".to_string())??;
            Ok(Speaker { stop, thread: Some(thread.thread().clone()), rate: rate as f32, channels, output_name })
        }
    })
}

/// How often the audio thread asks the system for its default output.
#[cfg(not(target_arch = "wasm32"))]
pub const FOLLOW_EVERY: Duration = Duration::from_secs(2);

/// The endpoint id of a device, as the system names it now. For WASAPI's
/// virtual default that is the endpoint the default points at right now,
/// so read it when the stream opens.
#[cfg(not(target_arch = "wasm32"))]
fn device_id(device: &cpal::Device) -> Option<String> { device.id().ok().map(|id| id.to_string()) }

/// The system's default output endpoint id, if there is one.
#[cfg(not(target_arch = "wasm32"))]
fn default_output_id() -> Option<String> { cpal::default_host().default_output_device().and_then(|d| device_id(&d)) }

/// Move to the default output? Only when both ids are known and differ: no
/// default (a TV off with nothing else) keeps the stream where it plays,
/// and an endpoint without an id cannot be compared.
#[cfg(not(target_arch = "wasm32"))]
fn should_follow(in_use: Option<&str>, default: Option<&str>) -> bool {
    matches!((in_use, default), (Some(a), Some(b)) if a != b)
}

/// Hold the stream; when it fails, open the default device again (with the
/// first device's rate and channels where it can) until it plays. While it
/// plays, follow the system default ([`FOLLOW_EVERY`]).
#[cfg(not(target_arch = "wasm32"))]
fn run(device: cpal::Device, id: Option<String>, supported: cpal::SupportedStreamConfig, src: Shared, stop: Arc<AtomicBool>, ready: mpsc::Sender<Result<(), String>>) {
    let (rate, channels) = (supported.sample_rate(), supported.channels());
    // Each stream reports its own end: a stream let go of never marks its
    // successor broken.
    let mut broken = Arc::new(AtomicBool::new(false));
    let mut stream = match build(&device, &supported, &src, &broken).and_then(begin) {
        Ok(s) => { let _ = ready.send(Ok(())); Some(s) }
        Err(e) => { let _ = ready.send(Err(e)); return; }
    };
    drop(device);
    let mut in_use = id;
    let mut warned = false;
    // The default we last failed to move to: warn once per endpoint.
    let mut failed_follow: Option<String> = None;
    let mut next_follow = Instant::now() + FOLLOW_EVERY;
    while !stop.load(Ordering::Relaxed) {
        std::thread::park_timeout(Duration::from_millis(250));
        if stop.load(Ordering::Relaxed) { break; }
        if !broken.load(Ordering::Relaxed) {
            if Instant::now() < next_follow { continue; }
            next_follow = Instant::now() + FOLLOW_EVERY;
            let default = default_output_id();
            if !should_follow(in_use.as_deref(), default.as_deref()) { failed_follow = None; continue; }
            // Build on the new default before letting go of the old one, so
            // the gap is only the new stream's start; the two never pull the
            // source at once (a built stream waits for play()).
            match reopen(rate, channels, &src) {
                Ok(next) => {
                    drop(stream.take());
                    match begin(next.stream) {
                        Ok(s) => {
                            println!("audio: following the default output to {}", next.name);
                            (stream, broken, in_use, failed_follow) = (Some(s), next.broken, next.id, None);
                        }
                        // The old stream is gone: reopen as for a lost output.
                        Err(e) => { eprintln!("{e}"); broken.store(true, Ordering::Relaxed); }
                    }
                }
                Err(e) => if failed_follow != default {
                    eprintln!("audio: the default output changed, but it does not play ({e}); staying on the current one");
                    failed_follow = default;
                }
            }
            continue;
        }
        // Drop the dead stream first: the source is the new one's.
        if stream.take().is_some() { eprintln!("audio: output lost; waiting for a device"); }
        match reopen(rate, channels, &src).and_then(|next| Ok((begin(next.stream)?, next.name, next.id, next.broken))) {
            Ok((s, name, id, flag)) => {
                (stream, broken, in_use) = (Some(s), flag, id);
                warned = false;
                next_follow = Instant::now() + FOLLOW_EVERY;
                println!("audio: playing again on {name}");
            }
            Err(e) => {
                if !warned { eprintln!("audio: {e}; trying again every second"); warned = true; }
                std::thread::park_timeout(Duration::from_secs(1));
            }
        }
    }
}

/// A stream built on the default output, not yet playing.
#[cfg(not(target_arch = "wasm32"))]
struct Reopened { stream: cpal::Stream, name: String, id: Option<String>, broken: Arc<AtomicBool> }

#[cfg(not(target_arch = "wasm32"))]
fn reopen(rate: u32, channels: u16, src: &Shared) -> Result<Reopened, String> {
    with_default_output(|device| reopen_device(&device, rate, channels, src))
}

#[cfg(not(target_arch = "wasm32"))]
fn reopen_device(device: &cpal::Device, rate: u32, channels: u16, src: &Shared) -> Result<Reopened, String> {
    let fallback = device.default_output_config().map_err(|e| format!("audio config: {e}"))?;
    // The source was built for the first device's rate and channels: a 6
    // channel TV gets its 6 channels back after a stereo card.
    let same = device.supported_output_configs().ok().and_then(|mut all| all.find(|c| c.channels() == channels
        && matches!(c.sample_format(), cpal::SampleFormat::F32 | cpal::SampleFormat::I16)).and_then(|c| c.try_with_sample_rate(rate)));
    let config = match same {
        Some(c) => c,
        None => {
            eprintln!("audio: the new device wants {} Hz, {} channels (was {rate} Hz, {channels})", fallback.sample_rate(), fallback.channels());
            fallback
        }
    };
    let name = device.description().map(|d| d.to_string()).unwrap_or_else(|_| "the default output".into());
    let id = device_id(device);
    let broken = Arc::new(AtomicBool::new(false));
    Ok(Reopened { stream: build(device, &config, src, &broken)?, name, id, broken })
}

fn begin(stream: cpal::Stream) -> Result<cpal::Stream, String> {
    stream.play().map_err(|e| format!("audio play: {e}"))?;
    Ok(stream)
}

fn build(device: &cpal::Device, supported: &cpal::SupportedStreamConfig, src: &Shared, broken: &Arc<AtomicBool>) -> Result<cpal::Stream, String> {
    let config = supported.config();
    let channels = config.channels as usize;
    let flag = broken.clone();
    let err = move |e: cpal::Error| {
        use cpal::ErrorKind::*;
        match e.kind() {
            Xrun => {}
            StreamInvalidated | DeviceNotAvailable | DeviceChanged => {
                if !flag.swap(true, Ordering::Relaxed) { eprintln!("audio: {e}"); }
            }
            _ => eprintln!("audio: {e}"),
        }
    };
    // Never block the audio thread: silence while the source is busy.
    let s = src.clone();
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => device.build_output_stream(config, move |out: &mut [f32], _: &_| match s.try_lock() {
            Ok(mut src) if !crate::muted() => src.render(out, channels),
            _ => out.fill(0.0),
        }, err, None),
        cpal::SampleFormat::I16 => {
            let mut buf = Vec::new();
            device.build_output_stream(config, move |out: &mut [i16], _: &_| {
                buf.clear();
                buf.resize(out.len(), 0.0);
                if !crate::muted() && let Ok(mut src) = s.try_lock() { src.render(&mut buf, channels); }
                for (o, s) in out.iter_mut().zip(&buf) { *o = (s.clamp(-1.0, 1.0) * 32767.0) as i16; }
            }, err, None)
        }
        f => return Err(format!("unsupported sample format {f:?}")),
    }.map_err(|e| format!("audio stream: {e}"))?;
    Ok(stream)
}

/// The simple effects mixer on the default output with a pool of `voices`.
pub fn start(voices: usize) -> Result<(Speaker, SfxSender), String> {
    let mut tx = None;
    let speaker = open(|rate, _| { let (t, mix) = sfx(voices, rate); tx = Some(t); Box::new(mix) })?;
    Ok((speaker, tx.expect("built in open")))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn follows_only_a_different_known_default() {
        // The TV came back as the default while the USB card plays: move.
        assert!(should_follow(Some("usb"), Some("tv")));
        // Still on the default: stay.
        assert!(!should_follow(Some("tv"), Some("tv")));
        // No default at all (TV off, nothing else): keep what plays.
        assert!(!should_follow(Some("usb"), None));
        // An endpoint without an id cannot be compared: never thrash.
        assert!(!should_follow(None, Some("tv")));
        assert!(!should_follow(None, None));
    }

    #[test]
    fn checks_often_enough_to_notice_a_tv_coming_back() {
        assert!(FOLLOW_EVERY >= Duration::from_secs(1) && FOLLOW_EVERY <= Duration::from_secs(2));
    }
}
