//! Engine and tyre presets and telemetry shared by the desktop game and Game Room.
use audio::engine::Controls;
use audio::tyres::TyreControls;
use audio::Sounds;
use sideways::car::Car;
use sideways::physics::Physics;

const BUILT_IN_SOUNDS: &str = include_str!("../../data/sounds.luau");

/// The `sounds` table of a sounds.luau, in the audio crate's layout.
pub fn parse_sounds(text: &str) -> Result<toml::Table, String> {
    script::data::read("sounds.luau", text, "sounds")
}

/// Game presets belong to Sideways (data/sounds.luau); the audio engine only
/// parses supplied data. Without `path`, a file with an error keeps the
/// sounds last read (each stage reads it again).
pub fn load_sounds(path: Option<&str>) -> Result<Sounds, String> {
    static LAST: std::sync::Mutex<Option<toml::Table>> = std::sync::Mutex::new(None);
    let read = |text: String| parse_sounds(&text);
    match path {
        Some(path) => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}")).and_then(read).map(Sounds::from_table),
        None => {
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            match sideways::game_assets::read_data("sounds.luau", BUILT_IN_SOUNDS).and_then(read) {
                Ok(t) => {
                    *last = Some(t.clone());
                    Ok(Sounds::from_table(t))
                }
                Err(e) => match last.clone() {
                    Some(t) => {
                        eprintln!("sideways: {e} (keeping the sounds from before)");
                        Ok(Sounds::from_table(t))
                    }
                    None => Err(e),
                },
            }
        }
    }
}

/// The sound model id of a car spec (cars.luau model ids).
pub fn sound_id(car: &Car) -> &'static str {
    let m = &car.spec.model;
    sideways::spec::GRID.iter().copied().find(|g| m.contains(g)).unwrap_or("base")
}

/// What the engine and tyres are doing, for the synth.
pub fn controls(car: &Car, _phys: &Physics) -> (Controls, TyreControls) {
    let road = car.road_telemetry();
    let engine = Controls {
        rpm: car.rpm() as f32,
        throttle: car.throttle as f32,
        load: road.load,
        cut: car.cut(),
        gear: car.gear,
        speed: car.speed as f32,
    };
    let t = TyreControls {
        speed: car.speed.abs() as f32,
        slip: road.slip,
        contact: road.contact,
        loose: road.loose,
        soft: road.soft,
        ..Default::default()
    };
    (engine, t)
}
