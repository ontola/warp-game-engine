//! Load times leave the machine: each finished load (splitscreen_club::load)
//! goes to Sentry as a transaction named `load <game>`, one span per step,
//! tagged with the game, cold/warm/again, the GPU, the backend and the OS.
//! Sentry's Explore > Traces then shows where loading time goes per game,
//! step and device (Joep, 10 December 2026: "analytics over laadtijden").
//!
//! Only for a game a Splitscreen Club host launched (GAMENIGHT=1), unless
//! WARP_LOAD_REPORTS=on; WARP_LOAD_REPORTS=off sends nothing. Nothing
//! personal: no device id, room, player or path, and Sentry is asked not to
//! keep the sender's IP address. Every load is also one `load:` line in the
//! game's log (stderr), sent or not.
use splitscreen_club::load::Report;
use std::sync::OnceLock;

/// The project the browser host reports to (ontola/splitscreen-browser-host):
/// one place for all host telemetry.
const DSN: &str = "https://d2f7ad1543dc8d42a8100168640f3f0e@o1378995.ingest.us.sentry.io/4512486860718080";

static DEVICE: OnceLock<(String, String)> = OnceLock::new();

/// The GPU and backend this process runs on, for the reports' tags.
pub fn set_device(gpu: &str, backend: &str) { let _ = DEVICE.set((gpu.to_string(), backend.to_string())); }

/// Wire the renderer's sections to the load clock and the clock's reports
/// to Sentry. Once per process (app::run).
pub fn install() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        render::startup_profile::set_section_hook(splitscreen_club::load::section);
        if wanted() { splitscreen_club::load::set_report(send); }
    });
}

fn wanted() -> bool {
    match std::env::var("WARP_LOAD_REPORTS").as_deref() {
        Ok("off") | Ok("0") => false,
        Ok("on") | Ok("1") => true,
        _ => std::env::var("GAMENIGHT").as_deref() == Ok("1"),
    }
}

fn send(report: Report) {
    let Some((key, host, project)) = parse_dsn(DSN) else { return };
    let body = envelope(&report, &key);
    let url = format!("https://{host}/api/{project}/envelope/");
    let auth = format!("Sentry sentry_version=7, sentry_key={key}, sentry_client=splitscreen.warp/1");
    #[cfg(not(target_arch = "wasm32"))]
    let _ = std::thread::Builder::new().name("load-report".into()).spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(std::time::Duration::from_secs(10))).build().into();
        match agent.post(&url).header("Content-Type", "application/x-sentry-envelope").header("X-Sentry-Auth", &auth).send(body.as_bytes()) {
            Ok(r) if r.status().is_success() => {}
            Ok(r) => eprintln!("load report: Sentry answered {}", r.status()),
            Err(e) => eprintln!("load report not sent: {e}"),
        }
    });
    #[cfg(target_arch = "wasm32")]
    let _ = (body, url, auth);
}

fn parse_dsn(dsn: &str) -> Option<(String, String, String)> {
    let rest = dsn.strip_prefix("https://")?;
    let (key, rest) = rest.split_once('@')?;
    let (host, project) = rest.split_once('/')?;
    Some((key.into(), host.into(), project.into()))
}

fn hex(n: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    while out.len() < n {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        h.write_usize(out.len());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out.truncate(n);
    out
}

/// One transaction: the load, one span per step.
pub fn envelope(r: &Report, key: &str) -> String {
    let (gpu, backend) = DEVICE.get().cloned().unwrap_or_else(|| ("unknown".into(), "unknown".into()));
    let trace = hex(32);
    let root = hex(16);
    let id = hex(32);
    let start = r.started_unix;
    let spans: Vec<serde_json::Value> = r.steps.iter().zip(&r.shown).map(|((name, at, ms), shown)| {
        let section = name.starts_with(splitscreen_club::load::SCENE);
        serde_json::json!({"trace_id": trace, "span_id": hex(16), "parent_span_id": root,
            "op": if section { "load.renderer" } else { "load.step" }, "description": name,
            "start_timestamp": start + at / 1000.0, "timestamp": start + (at + ms) / 1000.0,
            "data": {"bar_percent_at_end": shown}})
    }).collect();
    let os = std::env::consts::OS;
    let event = serde_json::json!({
        "type": "transaction", "event_id": id, "platform": "native",
        "transaction": format!("load {}", r.game), "transaction_info": {"source": "custom"},
        "start_timestamp": start, "timestamp": start + r.total_ms / 1000.0,
        "release": format!("warp@{}", env!("CARGO_PKG_VERSION")),
        "environment": if std::env::var("GAMENIGHT").as_deref() == Ok("1") { "production" } else { "local" },
        "contexts": {"trace": {"trace_id": trace, "span_id": root, "op": "game.load", "status": "ok"},
            "os": {"name": os}, "gpu": {"name": gpu, "api_type": backend}},
        "tags": {"game": r.game, "load": r.kind.name(), "gpu": gpu, "backend": backend, "os": os, "host": "native"},
        "measurements": {"load_ms": {"value": r.total_ms.round(), "unit": "millisecond"}, "expected_ms": {"value": r.expected_ms.round(), "unit": "millisecond"}},
        "extra": r.to_json(),
        "spans": spans,
        "sdk": {"name": "splitscreen.warp", "version": "1", "settings": {"infer_ip": "never"}},
    });
    let header = serde_json::json!({"event_id": id, "dsn": format!("https://{key}@{}", DSN.split_once('@').map_or("", |x| x.1)), "sent_at": now_rfc3339()});
    format!("{header}\n{}\n{event}\n", serde_json::json!({"type": "transaction"}))
}

fn now_rfc3339() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (s.div_euclid(86400), s.rem_euclid(86400));
    // Civil from days (Howard Hinnant).
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let y = yoe + era * 400; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153; let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y + i64::from(m <= 2), m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_load_becomes_one_transaction_with_a_span_per_step() {
        let r = Report { game: "spaceracer".into(), kind: splitscreen_club::load::Kind::Cold, started_unix: 1_765_000_000.0, total_ms: 3000.0,
            steps: vec![("opening the window".into(), 0.0, 1000.0), ("scene/shade_pipeline".into(), 1000.0, 2000.0)], shown: vec![10, 90], expected_ms: 2800.0 };
        let text = envelope(&r, "k");
        let lines: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1]["type"], "transaction");
        let e = &lines[2];
        assert_eq!(e["transaction"], "load spaceracer");
        assert_eq!(e["tags"]["load"], "cold");
        assert_eq!(e["spans"].as_array().unwrap().len(), 2);
        assert_eq!(e["spans"][1]["op"], "load.renderer");
        assert_eq!(e["sdk"]["settings"]["infer_ip"], "never");
        assert!(lines[0]["sent_at"].as_str().unwrap().ends_with('Z'));
    }
}
