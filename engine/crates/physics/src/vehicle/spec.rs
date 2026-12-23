use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CarSpec {
    pub name: String,
    #[serde(default)]
    pub model: String,
    pub mass: f64,
    pub inertia: [f64; 3],
    pub cg: [f64; 3],
    pub wheelbase: f64,
    pub track: f64,
    #[serde(default)]
    pub track_rear: Option<f64>,
    pub wheel_radius: f64,
    pub wheel_inertia: f64,
    pub droop_y: f64,
    pub travel: f64,
    pub spring: [f64; 2],
    pub bump: [f64; 2],
    pub rebound: [f64; 2],
    pub arb: [f64; 2],
    pub max_steer_deg: f64,
    /// Tyre friction scale (MF LMUX/LMUY) on top of the surface's; 1.0 is the
    /// measured tyre. Weather differences stay.
    #[serde(default = "unit_scale", deserialize_with = "tyre_scale")]
    pub tyre_grip_scale: f64,
    /// Multiplies the slip angle at peak force (MF LKY = 1 / this); 1.0 is
    /// the measured tyre, lower values bite earlier.
    #[serde(default = "unit_scale", deserialize_with = "tyre_scale")]
    pub lateral_peak_scale: f64,
    /// Suspension kinematics and compliance per wheel, front and rear, in
    /// the K&C rig convention (positive toward understeer: a front wheel
    /// turns out of the corner, a rear wheel into it). Lateral force
    /// compliance steer in deg/kN, aligning torque compliance steer in
    /// deg/100 Nm, roll steer in deg per deg of body roll. Zero is a rigid,
    /// kinematically neutral suspension.
    #[serde(default)]
    pub force_steer: [f64; 2],
    #[serde(default)]
    pub torque_steer: [f64; 2],
    #[serde(default)]
    pub roll_steer: [f64; 2],
    /// Camber against the ground per degree of body roll (the wheels lean
    /// with the body, out of the corner), and per kN of lateral force
    /// (leaning away from the force), front and rear.
    #[serde(default)]
    pub roll_camber: [f64; 2],
    #[serde(default)]
    pub force_camber: [f64; 2],
    pub brake: [f64; 2],
    /// Anti-lock brakes (every road car since 2004 in the EU; banned in rally).
    #[serde(default)]
    pub abs: bool,
    /// Traction control (with ESC, standard on EU road cars since 2014).
    #[serde(default)]
    pub traction_control: bool,
    /// Electronic stability control (yaw control by braking one wheel;
    /// required on new EU cars since 2014, FMVSS 126 in the US).
    #[serde(default)]
    pub esc: bool,
    pub handbrake: f64,
    pub drive: [f64; 2],
    pub centre_lock: f64,
    pub diff_preload: [f64; 2],
    pub diff_ramp: [f64; 2],
    pub idle_rpm: f64,
    pub limit_rpm: f64,
    pub engine_inertia: f64,
    pub torque: Vec<[f64; 2]>,
    pub friction: [f64; 2],
    pub gears: Vec<f64>,
    #[serde(rename = "final")]
    pub final_drive: f64,
    pub shift_time: f64,
    pub clutch: f64,
    pub upshift_rpm: f64,
    pub downshift_rpm: f64,
    pub drag: f64,
    pub downforce: f64,
    #[serde(default)]
    pub ride: f64,
    /// [size x, y, z, centre x, y, z]
    pub boxes: Vec<[f64; 6]>,
}

fn unit_scale() -> f64 { 1.0 }

fn tyre_scale<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    let value = f64::deserialize(deserializer)?;
    if !value.is_finite() || !(0.5..=1.5).contains(&value) {
        return Err(serde::de::Error::custom("tyre handling scale must be finite and within 0.5..1.5"));
    }
    Ok(value)
}

impl CarSpec {
    /// Check the ranges assumed by Rapier and the drivetrain before installing
    /// a road-fleet recipe supplied at runtime.
    pub fn validate(&self) -> Result<(), String> {
        let finite = |v: f64| (v as f32).is_finite();
        let positive = |v: f64| finite(v) && (v as f32) > 0.;
        let nonnegative = |v: f64| finite(v) && v >= 0.;
        if ![self.mass, self.wheelbase, self.track, self.track_rear(), self.wheel_radius,
            self.wheel_inertia, self.travel, self.engine_inertia, self.final_drive, self.clutch]
            .into_iter().chain(self.inertia).chain(self.spring).chain(self.brake).all(positive) {
            return Err("vehicle mass, inertia, dimensions, spring, brake and gearing must be finite and positive".into());
        }
        if ![self.droop_y, self.ride].into_iter().chain(self.cg).chain(self.force_steer)
            .chain(self.torque_steer).chain(self.roll_steer).chain(self.roll_camber).chain(self.force_camber).all(finite)
            || ![self.shift_time, self.handbrake, self.centre_lock, self.drag, self.downforce].into_iter()
                .chain(self.bump).chain(self.rebound).chain(self.arb).chain(self.diff_preload)
                .chain(self.diff_ramp).chain(self.friction).all(nonnegative) {
            return Err("invalid vehicle suspension or drivetrain coefficients".into());
        }
        if !(0.0..90.).contains(&self.max_steer_deg) || !self.drive.into_iter().all(nonnegative)
            || (self.drive[0] + self.drive[1] - 1.).abs() > 1e-5 {
            return Err("vehicle needs steering below 90 degrees and an axle drive split totaling one".into());
        }
        if !(0. < self.idle_rpm && self.idle_rpm < self.downshift_rpm && self.downshift_rpm < self.upshift_rpm
            && self.upshift_rpm <= self.limit_rpm && finite(self.limit_rpm)) {
            return Err("vehicle needs increasing idle, downshift, upshift and limit rpm".into());
        }
        if !(2..=32).contains(&self.gears.len()) || !self.gears.iter().copied().all(positive)
            || !(2..=256).contains(&self.torque.len()) || !self.torque.iter().flatten().copied().all(nonnegative)
            || !self.torque.windows(2).all(|r| r[0][0] < r[1][0]) {
            return Err("vehicle needs reverse and forward ratios and an ordered torque curve".into());
        }
        if !(1..=32).contains(&self.boxes.len()) || !self.boxes.iter().all(|b|
            b[..3].iter().copied().all(positive) && b[3..].iter().copied().all(finite)) {
            return Err("vehicle needs finite collision boxes of positive size".into());
        }
        Ok(())
    }

    /// Project the chassis boxes onto the axle plane. The world centre is
    /// at tyre height, with a forward direction in XZ and half width/length
    /// in metres. Callers supply the interpolated pose used for drawing.
    pub fn ground_footprint(&self, pos: glam::Vec3, rotation: glam::Quat)
        -> (glam::Vec3, glam::Vec2, glam::Vec2)
    {
        use glam::{Vec2, Vec3, Vec3Swizzles};
        // Include both axles and the outer tyre shoulders on narrow bodies.
        let mut hi = Vec2::new(self.track.max(self.track_rear()) as f32 * 0.5 + 0.10,
            self.wheelbase as f32 * 0.5 + self.wheel_radius as f32);
        let mut lo = -hi;
        for &[width, _, length, x, _, z] in &self.boxes {
            let center = Vec2::new(x as f32, z as f32);
            let half = Vec2::new(width as f32, length as f32) * 0.5;
            lo = lo.min(center - half);
            hi = hi.max(center + half);
        }
        let mid = (lo + hi) * 0.5;
        let center = pos + rotation * Vec3::new(mid.x, -self.wheel_radius as f32, mid.y);
        let forward = (rotation * Vec3::NEG_Z).xz().normalize_or(Vec2::NEG_Y);
        (center, forward, (hi - lo) * 0.5)
    }

    pub fn max_steer(&self) -> f64 {
        self.max_steer_deg * (std::f64::consts::PI / 180.0)
    }
    /// Engine speed of the torque curve's highest point.
    pub fn peak_torque_rpm(&self) -> f64 {
        self.torque.iter().fold([0.0, f64::MIN], |best, p| if p[1] > best[1] { *p } else { best })[0]
    }
    pub fn track_rear(&self) -> f64 {
        self.track_rear.unwrap_or(self.track)
    }
}

/// A compact road car for games using the stock fleet: front-wheel drive
/// with open differentials, ABS, traction control and ESC, as nearly every car of this class is.
impl CarSpec {
    pub fn compact() -> Self {
        Self {
            name: "Compact".into(), model: String::new(), mass: 1230.,
            inertia: [1900., 2100., 520.], cg: [0., 0.16, -0.12], wheelbase: 2.50,
            track: 1.56, track_rear: None, wheel_radius: 0.33, wheel_inertia: 1.1,
            droop_y: -0.10, travel: 0.24, spring: [34000., 30000.], bump: [3200., 2800.],
            rebound: [4800., 4200.], arb: [9000., 6000.], max_steer_deg: 35.,
            tyre_grip_scale: 1.0, lateral_peak_scale: 1.0, brake: [1650., 1050.], abs: true,
            // K&C: the middle of the measured passenger-car ranges (Lee 2018, see docs/physics.md).
            force_steer: [0.19, -0.10], torque_steer: [1.0, -0.125], roll_steer: [0.05, 0.035],
            roll_camber: [0.745, 0.43], force_camber: [0.495, 0.51], traction_control: true, esc: true, handbrake: 2600.,
            drive: [1.0, 0.0], centre_lock: 0., diff_preload: [0., 0.], diff_ramp: [0., 0.],
            idle_rpm: 950., limit_rpm: 7100., engine_inertia: 0.16,
            torque: vec![[1000., 130.], [2500., 240.], [4500., 300.], [6000., 260.], [7100., 180.], [7600., 0.]],
            friction: [18., 0.0085], gears: vec![3.20, 3.00, 2.15, 1.67, 1.36, 1.15, 1.00],
            final_drive: 4.40, shift_time: 0.12, clutch: 650., upshift_rpm: 6650., downshift_rpm: 2850.,
            drag: 0.46, downforce: 0.09, ride: 0.,
            boxes: vec![[1.78, 0.54, 4.05, 0., 0.34, 0.], [1.46, 0.54, 1.96, 0., 0.87, 0.1]],
        }
    }
}
