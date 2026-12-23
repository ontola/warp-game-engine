//! A repeatable crossing, with the production stage, car boxes, 120 Hz
//! contacts and Warp Human skinning. The car trajectory alone is scripted.
use super::*;
use crate::{
    roadside_hits::Traffic,
    visuals::{Built, CarPose},
};
use glam::Quat;
use sideways::{
    race::{Race, Settings},
    spec::Cars,
};

const SPEED: f32 = 8.0;
const START: f32 = -8.0;
const HZ: f32 = 120.0;

struct Crossing {
    mark: Vec3,
    direction: Vec3,
    camera: Case,
}

fn height(stage: &Stage, p: Vec3) -> f32 {
    stage.height(p.x as f64, p.z as f64) as f32
}

fn crossing(stage: &Stage, built: &Built) -> Result<Crossing, String> {
    let mut best = None;
    let mut score = f32::NEG_INFINITY;
    let seats = built.audience.seats();
    // Prefer a small group behind a marker on a level verge. Nothing is
    // relocated for the fixture; the camera looks along the shoulder.
    for post in built.posts.positions() {
        for seat in seats {
            let mark = seat.pos;
            let path = (mark - post).with_y(0.);
            let length = path.length();
            if !(1.5..=5.0).contains(&length) {
                continue;
            }
            let direction = path / length;
            let normal = direction.cross(Vec3::Y);
            let targets: Vec<_> = seats
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    let v = s.pos - mark;
                    (normal.dot(v).abs() < 0.87 && (-2.0..=1.6).contains(&direction.dot(v)))
                        .then_some(i)
                })
                .collect();
            let grade = (-8..=4)
                .map(|d| (height(stage, mark + direction * d as f32) - mark.y).abs())
                .fold(0.0, f32::max);
            let facing = Vec3::new(seat.yaw.sin(), 0., seat.yaw.cos());
            let side = normal * normal.dot(facing).signum();
            let value = 2. * targets.len().min(3) as f32 - grade * 2. - (length - 3.).abs()
                + side.dot(facing)
                - 0.5 * (targets.len() as f32 - 3.).abs();
            if value <= score {
                continue;
            }
            score = value;
            let target = mark + Vec3::Y;
            let eye = target + side * 8.4 + direction * 1.8;
            let pos = eye.with_y((target.y + 2.4).max(height(stage, eye) + 1.6));
            let camera = Case {
                name: "impact",
                camera: Camera {
                    pos,
                    target,
                    fov_y: 51f32.to_radians(),
                    near: 0.1,
                },
                actors: targets,
            };
            best = Some(Crossing {
                mark,
                direction,
                camera,
            });
        }
    }
    best.ok_or_else(|| "no nearby spectator and roadside post".into())
}

fn script(race: &mut Race, pose: &mut CarPose, crossing: &Crossing, tick: u32) {
    // At 8 m/s the bumper reaches the group around t = 0.75 s.
    // Brake to a stop just past contact to keep the result in frame.
    let time = tick as f32 / HZ;
    let braking = (time - 0.85).clamp(0., 0.5);
    let distance = START + SPEED * (time.min(0.85) + braking * (1. - braking));
    let p = crossing.mark + crossing.direction * distance;
    let front = height(&race.stage, p + crossing.direction);
    let rear = height(&race.stage, p - crossing.direction);
    let forward = crossing.direction.with_y(0.5 * (front - rear)).normalize();
    let yaw = Quat::from_rotation_y((-forward.x).atan2(-forward.z));
    pose.pos = p.with_y(0.5 * (front + rear) + 0.31);
    pose.rot = yaw * Quat::from_rotation_x(forward.y.asin());
    let car = &mut race.players[0].car;
    for wheel in &mut pose.wheels {
        wheel.spin = (distance - START) / car.spec.wheel_radius as f32;
    }
    let mut xf = car.pose(&race.phys);
    xf.translation = pose.pos.to_array().into();
    xf.rotation.x = pose.rot.x;
    xf.rotation.y = pose.rot.y;
    xf.rotation.z = pose.rot.z;
    xf.rotation.w = pose.rot.w;
    race.phys.world.bodies[car.body].set_position(xf, true);
    race.frame = tick as u64;
}

pub(super) fn run(out: &Path, cpu_only: bool) -> Result<(), String> {
    if out.exists() {
        return Err("output directory must be fresh".into());
    }
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let settings = Settings {
        stage_km: 0.8,
        rivals: 0,
        ..Default::default()
    };
    let mut race = Race::new(1, settings, Cars::load(None)?);
    let car = &race.players[0].car;
    let mut pose = CarPose {
        pos: Vec3::from_array(car.pose(&race.phys).translation.to_array()),
        rot: Quat::IDENTITY,
        color: Vec3::new(0.72, 0.03, 0.01),
        boxes: car.spec.boxes.clone(),
        model: car.spec.model.clone(),
        ride: car.spec.ride as f32,
        wheels: car
            .wheels
            .iter()
            .map(|wheel| crate::car_model::Wheel {
                anchor: Vec3::from_array(wheel.anchor.to_array()),
                compression: 0.,
                steer: 0.,
                spin: 0.,
            })
            .collect(),
    };
    let looks = car_look::Looks::load(None, vec![])?;
    let mut built = visuals::build_live(&race.stage, std::slice::from_ref(&pose), &[], &looks)?;
    let crossing = crossing(&race.stage, &built)?;
    let camera = &crossing.camera;
    let cameras = [camera.camera.pos];
    script(&mut race, &mut pose, &crossing, 0);
    let mut traffic = Traffic::new(&race);
    let mut light = Lighting {
        taa: 0.,
        ..Default::default()
    };
    let display = if cpu_only {
        None
    } else {
        built.update_ground_cover(&cameras);
        built.update_cars(std::slice::from_ref(&pose));
        let gpu = Gpu::new()?;
        let renderer = Renderer::new(&gpu, &built.scene, &light);
        renderer.set_upscale(&gpu, UpscaleMode::Native)?;
        built.audience.prepare(&built.scene, &gpu, &renderer)?;
        built.update_trees(&renderer, &gpu, &cameras)?;
        Some((gpu, renderer))
    };
    let mut frames = Vec::new();
    for tick in 0..=360 {
        if tick > 0 {
            script(&mut race, &mut pose, &crossing, tick);
            traffic.advance(&race, &mut built.posts, &mut built.audience);
        }
        if let Some((gpu, renderer)) = &display {
            if built.scene.meadow.is_some() && tick % 4 == 0 {
                let marks = visuals::meadow_footprints(&race, std::slice::from_ref(&pose), false);
                renderer.set_meadow_pressure(gpu, tick as f64 / HZ as f64, &marks)?;
            }
        }
        let name = match tick {
            0 => "before",
            120 => "during",
            360 => "after",
            _ => continue,
        };
        light.time = tick as f32 / HZ;
        let mut row = if let Some((gpu, renderer)) = &display {
            built.update_cars(std::slice::from_ref(&pose));
            let first = built.cars[0].first;
            renderer.update_instances(gpu, first, &built.scene.instances[first..])?;
            built.posts.draw(&mut built.scene, gpu, renderer, 1.)?;
            built
                .audience
                .animate(gpu, renderer, light.time, [pose.pos])?;
            renderer.reset_history();
            let path = out.join(format!("impact-{name}.png"));
            shot(gpu, renderer, &light, camera, UpscaleMode::Native, &path)?.0
        } else {
            json!({})
        };
        row["tick"] = tick.into();
        row["phase"] = name.into();
        row["car"] = json!(pose.pos.to_array());
        row["spectator_hits"] = built.audience.hit_count().into();
        row["post_hits"] = built.posts.hit_count().into();
        frames.push(row);
    }
    let passed = built.audience.hit_count() >= 2 && built.posts.hit_count() >= 1;
    let report = json!({
        "scope":"Scripted vehicle path on generated terrain with production contact and pose evaluation",
        "cpu_only":cpu_only, "numeric_checks_passed":passed, "seed":1, "speed_m_s":SPEED,
        "seats":built.audience.seats().len(), "camera":case_json(camera),
        "spectator_hits":built.audience.hit_count(), "post_hits":built.posts.hit_count(),
        "frames":frames
    });
    std::fs::write(
        out.join("report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    println!("{report}");
    if !passed {
        return Err("fixture missed its roadside group or post".into());
    }
    Ok(())
}
