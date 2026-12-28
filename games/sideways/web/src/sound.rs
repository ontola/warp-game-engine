//! The race's engines and tyres through Warp's portable speaker. The
//! single audio callback also works in a Game Room worker without native threads.
use audio::stream::CarInput;
use audio::{Mixer, Placement, Source};
use glam::Vec3;
use render::Camera;
use sideways::race::Race;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Feed {
    paused: bool,
    cars: Vec<CarInput>,
}

struct RacingSource {
    mixer: Mixer,
    feed: Arc<Mutex<Feed>>,
    stereo: Vec<f32>,
}

impl Source for RacingSource {
    fn render(&mut self, out: &mut [f32], channels: usize) {
        let Ok(feed) = self.feed.try_lock() else {
            out.fill(0.0);
            return;
        };
        if app::sound::hushed() || feed.paused {
            out.fill(0.0);
            return;
        }
        for (car, input) in self.mixer.cars.iter_mut().zip(&feed.cars) {
            car.controls = input.engine;
            car.tyre_controls = input.tyres;
            car.place = input.place;
        }
        drop(feed);
        if channels == 2 {
            self.mixer.render(out);
            return;
        }
        out.fill(0.0);
        if channels == 0 {
            return;
        }
        self.stereo.resize(out.len() / channels * 2, 0.0);
        self.mixer.render(&mut self.stereo);
        for (frame, lr) in out
            .chunks_exact_mut(channels)
            .zip(self.stereo.chunks_exact(2))
        {
            if channels == 1 {
                frame[0] = (lr[0] + lr[1]) * 0.5;
            } else {
                frame[..2].copy_from_slice(lr);
            }
        }
    }
}

pub struct Sound {
    _speaker: app::sound::Speaker,
    feed: Arc<Mutex<Feed>>,
    ears: Vec<Vec3>,
}

impl Sound {
    pub fn new(race: &Race) -> Result<Self, String> {
        let presets = audio::Sounds::from_table(crate::car_audio::parse_sounds(include_str!(
            "../../data/sounds.luau"
        ))?);
        let voices = race
            .players
            .iter()
            // One worker renders the picture's game code and this sound: the
            // full engine model for the players' cars, the cheap one for rivals.
            .map(|p| presets.for_car(p.car_id).map(|s| { let model = if p.rival { audio::Model::Pulse } else { s.model() }; (s, model) }))
            .collect::<Result<Vec<_>, _>>()?;
        let feed = Arc::new(Mutex::new(Feed {
            paused: true,
            cars: Vec::with_capacity(voices.len()),
        }));
        let source_feed = Arc::clone(&feed);
        let speaker = app::sound::open(move |sample_rate, _| {
            let mut mixer = Mixer::new(sample_rate);
            for (i, (voice, model)) in voices.into_iter().enumerate() {
                mixer.add_car_model(voice, i as u32 + 1, model);
            }
            Box::new(RacingSource {
                mixer,
                feed: source_feed,
                stereo: Vec::new(),
            })
        })?;
        Ok(Self {
            _speaker: speaker,
            feed,
            ears: Vec::new(),
        })
    }

    pub fn update(&mut self, race: &Race, views: &[Camera], dt: f32, paused: bool) {
        let Ok(mut feed) = self.feed.lock() else {
            return;
        };
        feed.paused = paused;
        feed.cars.clear();
        for p in &race.players {
            let (engine, tyres) = crate::car_audio::controls(&p.car, race.weather);
            let pos = Vec3::from_array(p.car.pose(&race.phys).translation.to_array());
            let velocity = Vec3::from_array(p.car.linvel(&race.phys).to_array());
            let mut nearest = Placement {
                gain: 0.0,
                ..Default::default()
            };
            for (i, view) in views.iter().enumerate() {
                let ear_velocity = self
                    .ears
                    .get(i)
                    .map_or(Vec3::ZERO, |last| (view.pos - *last) / dt.max(0.001));
                let relative = pos - view.pos;
                let right = (view.target - view.pos)
                    .cross(Vec3::Y)
                    .normalize_or(Vec3::X);
                let closing = (ear_velocity - velocity).dot(relative.normalize_or_zero());
                let place = audio::mix::place(relative.to_array(), right.to_array(), closing);
                if place.gain > nearest.gain {
                    nearest = place;
                }
            }
            if views.len() > 1 {
                nearest.pan *= 0.3;
            }
            feed.cars.push(CarInput {
                engine,
                tyres,
                place: nearest,
            });
        }
        self.ears.clear();
        self.ears.extend(views.iter().map(|v| v.pos));
    }
}
