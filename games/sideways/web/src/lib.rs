//! Thin web interface for the same fixed-tick rally race used by the native game.

use kern::Timings;
use serde_json::{Value, json};
use sideways::{
    builder,
    race::{Control, Race, Settings},
    spec::{Cars, DEFAULT_CARS, GRID},
};
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    script::web::init();
}

#[wasm_bindgen]
pub struct Rally {
    race: Race,
    controls: Vec<Option<Control>>,
    timings: Timings,
}

#[wasm_bindgen]
impl Rally {
    #[wasm_bindgen(constructor)]
    pub fn new(seed: u32, seats: u32) -> Result<Rally, JsError> {
        if !(1..=4).contains(&seats) {
            return Err(JsError::new("Choose one to four drivers"));
        }
        let cars = Cars::parse(DEFAULT_CARS).map_err(|e| JsError::new(&e))?;
        let settings = Settings {
            bots: seats as usize,
            rivals: usize::from(seats == 1),
            stage_km: 1.0,
            weather: Some("clear".to_owned()),
            ..Default::default()
        };
        Ok(Rally {
            race: Race::with_scenery(seed as u64, settings, cars),
            controls: vec![Some(Control::default()); seats as usize],
            timings: Timings::default(),
        })
    }

    pub fn input(
        &mut self,
        seat: usize,
        throttle: f64,
        brake: f64,
        steer: f64,
        handbrake: f64,
        recover: bool,
    ) {
        if let Some(Some(control)) = self.controls.get_mut(seat) {
            *control = Control {
                throttle,
                brake,
                steer,
                handbrake,
                recover: control.recover || recover,
                shift: 0,
            }
            .sanitized();
        }
    }

    /// Exactly one fixed 1/120 s simulation tick, independent of browser refresh rate.
    pub fn step(&mut self) {
        self.race
            .step_with_inputs(&mut self.timings, &self.controls);
        for control in self.controls.iter_mut().flatten() {
            control.recover = false;
        }
    }

    pub fn height(&self, x: f64, z: f64) -> f64 {
        self.race.stage.height(x, z)
    }

    /// Export scenery only once per round. All horizontal coordinates are world metres.
    pub fn stage(&self) -> String {
        let s = &self.race.stage;
        let road: Vec<_> = s
            .points
            .iter()
            .zip(&s.widths)
            .map(|(p, w)| [p.x, p.y, p.z, *w])
            .collect();
        let scenery = self
            .race
            .scenery
            .as_ref()
            .expect("web stage retains native placements");
        // Height and horizontal radius of the three shipped fir meshes in metres.
        let tree_bounds = [(18.91, 3.71), (14.06, 3.24), (14.55, 3.80)];
        let trees: Vec<_> = scenery
            .trees
            .iter()
            .map(|t| {
                let p = t.origin();
                let family = s
                    .vegetation
                    .tree(s.noise_seed as u64, p.x, p.z)
                    .archetype
                    .index();
                let (height, radius) = tree_bounds[family];
                [p.x, p.y, p.z, height * t.scale_y, radius * t.scale]
            })
            .collect();
        let rocks: Vec<_> = scenery
            .rocks
            .iter()
            .map(|r| {
                let p = r.origin();
                [p.x, p.y, p.z, r.scale, r.scale_y, r.yaw]
            })
            .collect();
        let barriers: Vec<_> = builder::barriers(s).into_iter().map(|b| json!({
            "center": [b.centre.x,b.centre.y,b.centre.z], "half": [b.half.x,b.half.y,b.half.z],
            "along": [b.along.x,b.along.y,b.along.z],
        })).collect();
        let notes: Vec<_> = s.notes.iter().map(|n| json!({
            "along": n.at, "kind": n.kind, "grade": n.grade,
            "label": if n.grade == 0 { n.kind.to_owned() } else { format!("{} {}", n.kind, n.grade) },
        })).collect();
        json!({"round": self.race.round, "finish": s.finish, "road": road, "trees": trees,
               "rocks": rocks, "notes": notes, "barriers": barriers})
        .to_string()
    }

    pub fn state(&self) -> String {
        let race = &self.race;
        let cars: Vec<Value> = race.players.iter().enumerate().map(|(seat,p)| {
            let car = &p.car;
            let pose = car.pose(&race.phys);
            let wheels: Vec<_> = car.wheels.iter().map(|w| json!({
                "center": [w.anchor.x, w.anchor.y + w.compression as f32, w.anchor.z],
                "steer": w.steer, "spin": w.spin, "radius": w.radius,
            })).collect();
            json!({
                "pos": pose.translation.to_array(), "rot": pose.rotation.to_array(),
                "speed": car.linvel(&race.phys).length() * 3.6, "gear": car.gear, "rpm": car.rpm(),
                "along": p.along, "time": p.time, "penalty": p.penalty, "finished": p.finished,
                "model": GRID[seat % GRID.len()], "rival": p.rival, "ride": car.spec.ride, "wheels": wheels,
            })
        }).collect();
        json!({ "tick": race.frame, "round": race.round, "phase": race.phase, "clock": race.clock,
                "finish": race.stage.finish, "cars": cars })
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_browser_seats_follow_the_native_race_tick_for_tick() {
        let seed = 73;
        let mut browser = Rally::new(seed, 2).unwrap();
        let mut native = Race::new(
            u64::from(seed),
            browser.race.settings.clone(),
            Cars::parse(DEFAULT_CARS).unwrap(),
        );
        let inputs = [
            Some(Control {
                throttle: 1.0,
                ..Control::default()
            }),
            Some(Control {
                brake: 0.12,
                ..Control::default()
            }),
        ];
        browser.input(0, 1.0, 0.0, 0.0, 0.0, false);
        browser.input(1, 0.0, 0.12, 0.0, 0.0, false);
        let mut times = Timings::default();
        for tick in 1..=720 {
            browser.step();
            native.step_with_inputs(&mut times, &inputs);
            if tick % 120 == 0 {
                assert_eq!(kern::digest_of(&browser.race), kern::digest_of(&native));
            }
        }
        let frame: Value = serde_json::from_str(&browser.state()).unwrap();
        assert_eq!(frame["cars"][0]["model"], "asti");
        assert_eq!(frame["cars"][1]["model"], "mv6");
        assert!(frame["cars"][0]["speed"].as_f64().unwrap() > 15.0);
        assert!(frame["cars"][1]["speed"].as_f64().unwrap() < 2.0);
        assert_eq!(frame["cars"][0]["wheels"].as_array().unwrap().len(), 4);
        let stage: Value = serde_json::from_str(&browser.stage()).unwrap();
        assert!(!stage["trees"].as_array().unwrap().is_empty());
        assert!(!stage["road"].as_array().unwrap().is_empty());
        assert_eq!(stage["finish"], frame["finish"]);
    }
}
