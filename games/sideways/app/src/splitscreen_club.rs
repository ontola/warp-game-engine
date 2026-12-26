//! Sideways on the shared Splitscreen Club client (`engine/crates/splitscreen-club`):
//! the rally's controls, settings and actions. Transport, lifecycle, seats and
//! controller frames live in the shared crate, so Sideways gets its fixes too.

use serde_json::{json, Value};
use sideways::race::Control;
use std::time::Instant;

pub use splitscreen_club::{idle, button, Client, Command, Pad, Seat, State};

/// One seat's controller as Sideways reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RemoteInput {
    pub control: Control,
    /// Right stick in native play's convention (+Y up); presentation applies
    /// the radial camera deadzone. The host wire itself uses -Y up.
    pub look: [f64; 2],
    pub camera_pressed: bool,
    pub start_pressed: bool,
    pub buttons: u16,
    pub pressed: u16,
}

impl RemoteInput {
    /// A: handbrake, LB/RB: shift down/up, X: recover, Y: camera, Start: pause,
    /// left stick: steer, triggers: brake and throttle.
    pub fn from_pad(pad: &Pad) -> Self {
        RemoteInput {
            control: Control { throttle: pad.trigger(1), brake: pad.trigger(0), steer: pad.stick(0)[0],
                handbrake: if pad.held(button::A) { 1.0 } else { 0.0 },
                shift: i8::from(pad.just(button::RB)) - i8::from(pad.just(button::LB)),
                recover: pad.just(button::X) },
            look: [pad.axes[2], -pad.axes[3]], camera_pressed: pad.just(button::Y),
            start_pressed: pad.just(button::START), buttons: pad.buttons, pressed: pad.pressed,
        }
    }
}

/// Sideways' controls for a seat; see [`State::pad_for_seat`].
pub trait RemoteControls {
    fn controls_for_seat(&mut self, index: usize, now: Instant, any_phase: bool) -> RemoteInput;
}

impl RemoteControls for State {
    fn controls_for_seat(&mut self, index: usize, now: Instant, any_phase: bool) -> RemoteInput {
        RemoteInput::from_pad(&self.pad_for_seat(index, now, any_phase))
    }
}

pub fn settings() -> Value {
    json!([
        {"key":"gearbox","label":"Gearbox","kind":"choice","default":"automatic","options":["automatic","manual"]},
        {"key":"stage_km","label":"Stage length km (next stage)","kind":"number","default":3,"min":2,"max":8},
        {"key":"rivals","label":"AI rivals (next stage)","kind":"number","default":1,"min":0,"max":3},
        {"key":"contact","label":"Car contact (next stage)","kind":"toggle","default":true},
        {"key":"weather","label":"Road weather (next stage)","kind":"choice","default":"random","options":["random","clear","overcast","mist","wet"]},
        {"key":"sky_time","label":"Time of day (live)","kind":"choice","default":"noon","options":["current","sunrise","morning","noon","afternoon","sunset","night"]},
        {"key":"sky_weather","label":"Atmosphere (live)","kind":"choice","default":"clear","options":["clear","haze","mist"]},
        {"key":"upscale","label":"Upscaling (temporal works on every GPU; DLSS needs an NVIDIA GPU and runtime)","kind":"choice","default":"native","options":["native","temporal-quality","temporal-balanced","temporal-performance","dlss-quality","dlss-balanced","dlss-performance"]}
    ])
}

pub fn actions() -> Value { json!([{"key":"new_stage","label":"New stage"}]) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_maps_to_rally_controls() {
        let pad = Pad { buttons: button::A, pressed: button::RB | button::X | button::Y | button::START,
            axes: [1.0, 0.0, 0.5, 0.25, 0.0, 1.0] };
        let input = RemoteInput::from_pad(&pad);
        assert_eq!(input.control.throttle, 1.0); assert_eq!(input.control.brake, 0.0);
        assert_eq!(input.control.steer, 1.0); assert_eq!(input.control.handbrake, 1.0);
        assert_eq!(input.control.shift, 1); assert!(input.control.recover);
        assert!(input.camera_pressed && input.start_pressed);
        assert_eq!(input.look, [0.5, -0.25], "native look is +Y up");
        let down = RemoteInput::from_pad(&Pad { pressed: button::LB, axes: [-1.0, 0.0, 0.0, 0.0, 1.0, 0.0], ..Pad::default() });
        assert_eq!(down.control.shift, -1); assert_eq!(down.control.steer, -1.0); assert_eq!(down.control.brake, 1.0);
        assert_eq!(RemoteInput::from_pad(&Pad::default()), RemoteInput::default());
    }

    #[test]
    fn live_sky_menu_choices_match_runtime_and_keep_road_weather_separate() {
        let choices=settings();let choices=choices.as_array().unwrap();
        for item in choices {
            if let Some(key @ ("sky_time"|"sky_weather"))=item["key"].as_str() {
                for value in item["options"].as_array().unwrap() {
                    assert!(crate::procedural_sky::LiveSettings::default().changed(key,value).is_ok());
                }
                assert!(item["label"].as_str().unwrap().contains("live"));
            }
        }
        assert!(choices.iter().any(|item|item["key"]=="weather"&&item["label"].as_str().unwrap().contains("next stage")));
    }

    #[test]
    fn upscaling_menu_declares_only_explicit_renderer_modes() {
        let settings=settings();
        let item=settings.as_array().unwrap().iter().find(|s|s["key"]=="upscale").unwrap();
        assert_eq!(item["kind"],"choice");assert_eq!(item["default"],"native");
        assert_eq!(item["options"].as_array().unwrap().len(),render::upscale::UpscaleMode::ALL.len());
        for option in item["options"].as_array().unwrap() {assert!(option.as_str().unwrap().parse::<render::upscale::UpscaleMode>().is_ok());}
    }
}
