//! `props`: breakable street props from Luau on `physics::knockdown`. A game
//! names kinds, registers spawned entities, and calls `props.step` once a tick
//! after `vehicles.step`: the fleet's cars knock props loose (and pay for it
//! in momentum), flying props tumble and land, and the entities follow.
use crate::api::{Shared, lock, sim, vec3};
use crate::world::Filter;
use glam::{EulerRot, Quat, Vec3};
use physics::knockdown::{Car, Ground, Kind, Knockdown, Strike};
use script::mlua::{self, Function, Lua, Table, Value, Vector};
use std::collections::HashMap;

fn error(msg: impl Into<String>) -> mlua::Error { mlua::Error::runtime(msg.into()) }
fn vector(v: Vec3) -> Vector { Vector::new(v.x, v.y, v.z) }

/// The props of one world (reset with `world.clear`).
#[derive(Default)]
pub struct Props {
    knockdown: Knockdown,
    kinds: HashMap<String, usize>,
    names: Vec<String>,
    /// Entity per prop, solid flag as spawned.
    entities: Vec<(u32, bool)>,
    by_entity: HashMap<u32, u32>,
}

impl Props {
    pub fn count(&self) -> (usize, usize) {
        (self.knockdown.len(), (0..self.knockdown.len() as u32).filter(|&i| self.knockdown.prop(i).standing()).count())
    }
}

struct LuaGround<'a> {
    world: &'a crate::world::World,
    floor: Option<&'a Function>,
    level: f32,
    walls: Filter,
}

impl Ground for LuaGround<'_> {
    fn floor(&self, p: Vec3) -> f32 {
        match self.floor {
            Some(f) => f.call::<f32>((p.x, p.z)).unwrap_or(self.level),
            None => self.level,
        }
    }
    fn wall(&self, from: Vec3, to: Vec3) -> Option<(Vec3, Vec3)> {
        let d = to - from;
        self.world.raycast(from, d, d.length(), &self.walls).map(|h| (h.point, h.normal))
    }
}

fn strikes(lua: &Lua, props: &Props, list: &[Strike]) -> mlua::Result<Table> {
    let out = lua.create_table()?;
    for s in list {
        let row = lua.create_table()?;
        let (entity, _) = props.entities[s.prop as usize];
        let kind = props.knockdown.prop(s.prop).kind;
        row.raw_set("id", entity)?;
        row.raw_set("kind", props.names[kind].as_str())?;
        row.raw_set("point", vector(s.point))?;
        row.raw_set("speed", s.speed)?;
        row.raw_set("strength", s.strength)?;
        row.raw_set("give", props.knockdown.kind(kind).give)?;
        row.raw_set("mass", props.knockdown.kind(kind).mass)?;
        if let Some(car) = s.car { row.raw_set("car", car)?; }
        row.raw_set("impulse", vector(s.impulse))?;
        out.raw_push(row)?;
    }
    Ok(out)
}

/// Knocked props stop blocking walkers; moved props follow their pose.
fn publish(world: &mut crate::world::World, props: &Props, knocked: &[Strike], moved: &[u32]) {
    for s in knocked {
        let (entity, _) = props.entities[s.prop as usize];
        let _ = world.update(entity, |e| e.solid = false);
    }
    for &id in moved {
        let (entity, _) = props.entities[id as usize];
        let (foot, rot) = props.knockdown.pose_euler(id);
        let size = world.get(entity).map(|e| e.size);
        if let Some(size) = size { let _ = world.set_pose(entity, foot, rot, size); }
    }
}

pub fn register(lua: &Lua, api: &Table, core: Shared) -> mlua::Result<()> {
    let t = lua.create_table()?;
    let c = core.clone();
    // props.kind(name, {half, mass, give, lift, tall, pointed})
    t.set("kind", lua.create_function(move |_, (name, o): (String, Table)| {
        let mut c = lock(&c);
        let d = Kind::default();
        let get = |k: &str, v: f32| -> mlua::Result<f32> { Ok(o.raw_get::<Option<f32>>(k)?.unwrap_or(v)) };
        let half: Value = o.raw_get("half")?;
        let kind = Kind {
            half: if half.is_nil() { d.half } else { vec3(&half, "props.kind half")? },
            mass: get("mass", d.mass)?, give: get("give", d.give)?, lift: get("lift", d.lift)?,
            tall: o.raw_get::<Option<bool>>("tall")?.unwrap_or(false),
            pointed: o.raw_get::<Option<bool>>("pointed")?.unwrap_or(false),
        };
        if !(kind.half.min_element() > 0.0 && kind.mass > 0.0 && kind.give >= 0.0) { return Err(error("props.kind: half and mass must be positive")); }
        let p = &mut c.world.props;
        if let Some(&i) = p.kinds.get(&name) { p.knockdown.set_kind(i, kind); return Ok(()); }
        let i = p.knockdown.add_kind(kind);
        p.kinds.insert(name.clone(), i);
        p.names.push(name);
        Ok(())
    })?)?;
    let c = core.clone();
    // props.add(entity, kind): the entity's position is the prop's foot, its yaw its heading.
    t.set("add", lua.create_function(move |_, (id, kind): (u32, String)| {
        let mut c = lock(&c);
        sim(&c, "props.add")?;
        let e = c.world.get(id).ok_or_else(|| error(format!("props.add: no entity {id}")))?;
        let (pos, yaw, solid) = (e.pos, e.rot.y, e.solid);
        let p = &mut c.world.props;
        let &k = p.kinds.get(&kind).ok_or_else(|| error(format!("props.add: no kind {kind:?} (props.kind first)")))?;
        if p.by_entity.contains_key(&id) { return Err(error(format!("props.add: entity {id} is already a prop"))); }
        let prop = p.knockdown.add(k, pos, yaw);
        p.entities.push((id, solid));
        p.by_entity.insert(id, prop);
        Ok(())
    })?)?;
    let c = core.clone();
    // props.step(dt, {floor=function(x,z), level=0, walls="city", half, center, mass, push=true}) -> strikes
    t.set("step", lua.create_function(move |lua, (dt, o): (f32, Option<Table>)| {
        let mut c = lock(&c);
        sim(&c, "props.step")?;
        let o = match o { Some(o) => o, None => lua.create_table()? };
        let floor: Option<Function> = o.raw_get("floor")?;
        let level = o.raw_get::<Option<f32>>("level")?.unwrap_or(0.0);
        let walls = Filter { tag: o.raw_get::<Option<String>>("walls")?, ..Default::default() };
        let half = match o.raw_get::<Value>("half")? { Value::Nil => Vec3::new(1.01, 0.65, 2.22), v => vec3(&v, "props.step half")? };
        let lift = match o.raw_get::<Value>("center")? { Value::Nil => Vec3::new(0.0, 0.47, 0.0), v => vec3(&v, "props.step center")? };
        let mass = o.raw_get::<Option<f32>>("mass")?.unwrap_or(1300.0);
        let push = o.raw_get::<Option<bool>>("push")?.unwrap_or(true);
        let mut props = std::mem::take(&mut c.world.props);
        let mut cars = Vec::new();
        if let Some(fleet) = &c.world.fleet {
            for id in fleet.ids() {
                let Some(pose) = fleet.pose(id) else { continue };
                let rotation = Quat::from_euler(EulerRot::YXZ, pose.rot.y, pose.rot.x, pose.rot.z);
                let velocity = if dt > 0.0 { (pose.pos - pose.previous_pos) / dt } else { Vec3::ZERO };
                cars.push(Car { id, center: pose.pos + rotation * lift, rotation, half, velocity, mass });
            }
        }
        let knocked = props.knockdown.strike(&cars);
        if push {
            if let Some(fleet) = &mut c.world.fleet {
                for s in &knocked {
                    if let Some(car) = s.car { fleet.impulse_at(car, s.impulse, s.point); }
                }
            }
        }
        let moved = {
            let ground = LuaGround { world: &c.world, floor: floor.as_ref(), level, walls };
            props.knockdown.step(dt, &ground)
        };
        publish(&mut c.world, &props, &knocked, &moved);
        let out = strikes(lua, &props, &knocked);
        c.world.props = props;
        out
    })?)?;
    let c = core.clone();
    // props.blast(pos, radius) -> strikes
    t.set("blast", lua.create_function(move |lua, (pos, radius): (Value, f32)| {
        let mut c = lock(&c);
        sim(&c, "props.blast")?;
        let pos = vec3(&pos, "props.blast position")?;
        let mut props = std::mem::take(&mut c.world.props);
        let knocked = props.knockdown.blast(pos, radius.max(0.0));
        publish(&mut c.world, &props, &knocked, &[]);
        let out = strikes(lua, &props, &knocked);
        c.world.props = props;
        out
    })?)?;
    let c = core.clone();
    // props.restore_away(points, seconds, radius, max) -> how many came back:
    // props down at least `seconds`, home and resting place farther than
    // `radius` (in plan) from every point, at most `max` this call.
    t.set("restore_away", lua.create_function(move |_, (points, seconds, radius, max): (Table, f32, f32, Option<usize>)| {
        let mut c = lock(&c);
        sim(&c, "props.restore_away")?;
        let mut eyes = Vec::new();
        for p in points.sequence_values::<Value>() { eyes.push(vec3(&p?, "props.restore_away point")?); }
        let far = |q: Vec3| eyes.iter().all(|e| (Vec3::new(e.x - q.x, 0.0, e.z - q.z)).length() > radius);
        let mut props = std::mem::take(&mut c.world.props);
        let mut back = Vec::new();
        for id in 0..props.knockdown.len() as u32 {
            if back.len() >= max.unwrap_or(usize::MAX) { break; }
            let p = props.knockdown.prop(id);
            if p.standing() || p.moving() || p.down_for < seconds { continue; }
            if far(p.home) && far(props.knockdown.pose(id).0) { back.push(id); }
        }
        for &id in &back {
            props.knockdown.restore(id);
            let (entity, solid) = props.entities[id as usize];
            let (foot, rot) = props.knockdown.pose_euler(id);
            let _ = c.world.update(entity, |e| { e.pos = foot; e.rot = rot; e.solid = solid; });
        }
        c.world.props = props;
        Ok(back.len())
    })?)?;
    let c = core.clone();
    // props.count() -> registered, standing
    t.set("count", lua.create_function(move |_, ()| Ok(lock(&c).world.props.count()))?)?;
    let c = core;
    // props.standing(entity) -> bool or nil for an entity that is not a prop
    t.set("standing", lua.create_function(move |_, id: u32| {
        let c = lock(&c);
        Ok(c.world.props.by_entity.get(&id).map(|&p| c.world.props.knockdown.prop(p).standing()))
    })?)?;
    t.set_readonly(true);
    api.raw_set("props", t)
}
