//! Script bridge for the body crate's procedural walkers. Each closure owns
//! its step history. Keep it local to the game module, outside saved state.
use crate::api::{Shared, lock, sim, vec3};
use body::motion::{Leg, Pose, Rig, Walker};
use glam::{EulerRot, Vec2, Vec3};
use mlua::{Error, Function, Lua, Result, Table, Value, Vector};
use std::cell::RefCell;

fn v(p: Vec3) -> Vector {
    Vector::new(p.x, p.y, p.z)
}

fn export(lua: &Lua, p: &Pose) -> Result<Table> {
    let pose = lua.create_table_with_capacity(0, 6)?;
    let (yaw, pitch, roll) = p.rotation.to_euler(EulerRot::YXZ);
    pose.raw_set("center", v(p.center))?;
    pose.raw_set("rot", Vector::new(pitch, yaw, roll))?;
    pose.raw_set("right", v(p.rotation * Vec3::X))?;
    pose.raw_set("up", v(p.rotation * Vec3::Y))?;
    pose.raw_set("forward", v(p.rotation * Vec3::Z))?;
    let legs = lua.create_table_with_capacity(p.legs.len(), 0)?;
    for (i, limb) in p.legs.iter().enumerate() {
        let leg = lua.create_table_with_capacity(0, 4)?;
        leg.raw_set("hip", v(limb.hip))?;
        leg.raw_set("knee", v(limb.knee))?;
        leg.raw_set("foot", v(limb.foot))?;
        leg.raw_set("planted", limb.planted)?;
        legs.raw_set(i + 1, leg)?;
    }
    pose.raw_set("legs", legs)?;
    Ok(pose)
}

fn rig(spec: Value) -> Result<Rig> {
    let t = match spec {
        Value::String(s) if s.as_bytes() == b"spider" => return Ok(Rig::spider()),
        Value::String(s) if s.as_bytes() == b"robot" => return Ok(Rig::robot()),
        Value::Table(t) => t,
        _ => {
            return Err(Error::runtime(
                "motion.walker expects 'spider', 'robot' or a rig table",
            ));
        }
    };
    let entries: Table = t.raw_get("legs")?;
    let count = entries.raw_len();
    if !(2..=32).contains(&count) {
        return Err(Error::runtime("motion rig needs 2 to 32 legs"));
    }
    let positive = |table: &Table, name: &str| -> Result<f32> {
        let value: f32 = table.raw_get(name)?;
        if !(0.001..=100.0).contains(&value) {
            return Err(Error::runtime(format!(
                "motion {name} must be in 0.001..100"
            )));
        }
        Ok(value)
    };
    let mut legs = Vec::with_capacity(count);
    for i in 1..=count {
        let l: Table = entries.raw_get(i)?;
        let hip = vec3(&l.raw_get("hip")?, "hip")?;
        let stance = vec3(&l.raw_get("stance")?, "stance")?;
        let pole = vec3(&l.raw_get("pole")?, "pole")?;
        let group: usize = l.raw_get("group")?;
        if !hip.is_finite()
            || !stance.is_finite()
            || !pole.is_finite()
            || pole.length_squared() < 1e-8
            || group >= count
        {
            return Err(Error::runtime(
                "motion leg needs finite offsets, a nonzero pole and zero-based group below the leg count",
            ));
        }
        legs.push(Leg {
            hip,
            stance: Vec2::new(stance.x, stance.z),
            pole,
            upper: positive(&l, "upper")?,
            lower: positive(&l, "lower")?,
            group,
        });
    }
    if legs.iter().all(|l| l.group == legs[0].group) {
        return Err(Error::runtime("motion needs at least two support groups"));
    }
    Ok(Rig {
        legs,
        height: positive(&t, "height")?,
        stride: positive(&t, "stride")?,
        lift: positive(&t, "lift")?,
        swing_time: positive(&t, "swing_time")?,
    })
}

pub(crate) fn register(lua: &Lua, api: &Table, core: Shared) -> Result<()> {
    let motion = lua.create_table()?;
    let factory = lua.create_function(move |lua, (kind, learned): (Value, Option<bool>)| {
        let mut walker = Walker::new(rig(kind)?);
        walker.learned_clearance = learned.unwrap_or(false);
        let shared = core.clone();
        lua.create_function_mut(
            move |lua, (position, yaw, height): (Value, f32, Option<Function>)| {
                let dt = {
                    let c = lock(&shared);
                    sim(&c, "motion walker")?;
                    c.tick_rate.recip()
                };
                let pos = vec3(&position, "motion position")?;
                if !pos.is_finite() || !yaw.is_finite() {
                    return Err(Error::runtime("motion needs a finite position and yaw"));
                }
                // Never hold the game lock over a Luau call. A ground query can
                // itself ask world.raycast about a moving platform.
                let error = RefCell::new(None);
                let pose = walker.step(pos, yaw, dt, |xz| {
                    let Some(sample) = &height else { return pos.y };
                    if error.borrow().is_some() {
                        return pos.y;
                    }
                    match sample.call::<f32>((xz.x, xz.y)) {
                        Ok(h) if h.is_finite() => h,
                        other => {
                            *error.borrow_mut() = Some(other.err().unwrap_or_else(|| {
                                Error::runtime("motion ground must return a finite height")
                            }));
                            pos.y
                        }
                    }
                });
                if let Some(e) = error.into_inner() {
                    walker.reset();
                    return Err(e);
                }
                export(lua, pose)
            },
        )
    })?;
    motion.raw_set("walker", factory)?;
    motion.set_readonly(true);
    api.raw_set("motion", motion)
}
