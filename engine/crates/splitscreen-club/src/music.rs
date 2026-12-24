//! The beat of the host's music (`music_beat`), counted along on a clock that
//! never steps.
use beat::Beat;
use serde_json::Value;
use web_time::{Instant, SystemTime, UNIX_EPOCH};

/// The last `music_beat` of the host: the beat when it arrived.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Heard { beat: Beat, at: Instant }

impl Heard {
    /// None when the host says there is no beat (or says nonsense).
    pub(crate) fn from(message: &Value) -> Option<Heard> {
        let unix_ms = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs_f64() * 1000.0;
        Some(Heard { beat: read(message, unix_ms)?, at: Instant::now() })
    }

    pub(crate) fn now(&self) -> Beat { self.beat.later(self.at.elapsed().as_secs_f64()) }
}

fn read(message: &Value, unix_ms: f64) -> Option<Beat> {
    let b = &message["beat"];
    let (bpm, at, count) = (b["bpm"].as_f64()?, b["at_ms"].as_f64()?, b["count"].as_f64()?);
    (bpm.is_finite() && bpm > 1.0).then(|| Beat { bpm, beats: count }.later((unix_ms - at) / 1000.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn it_counts_on_from_the_hosts_beat() {
        let said = json!({"type":"music_beat","beat":{"bpm":120.0,"at_ms":1000.0,"count":41}});
        assert_eq!(read(&said, 1250.0), Some(Beat { bpm: 120.0, beats: 41.5 }));
        assert_eq!(read(&said, 750.0), Some(Beat { bpm: 120.0, beats: 40.5 }));
        assert_eq!(read(&json!({"type":"music_beat"}), 1250.0), None);
        assert_eq!(read(&json!({"beat":{"bpm":0,"at_ms":1,"count":1}}), 1250.0), None);
    }
}
