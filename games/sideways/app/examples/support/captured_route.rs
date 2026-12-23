//! The terrain seed alone is ambiguous between recorded and current routes.
use sideways::stage::{LAYOUT_VERSION, Stage};

pub fn generator(
    capture: &serde_json::Value,
) -> Result<fn(&mut gdcompat::Pcg, f64) -> Stage, String> {
    match capture["state"].get("stage_layout") {
        None => Ok(Stage::generate_recorded),
        Some(version) if version.as_u64() == Some(LAYOUT_VERSION) => Ok(Stage::generate),
        Some(version) => Err(format!("unknown stage layout {version}")),
    }
}
