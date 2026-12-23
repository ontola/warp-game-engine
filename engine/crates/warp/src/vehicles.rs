//! The shared vehicle solver from Luau. The static collision set is captured at
//! reset so each wheel queries Rapier's spatial index instead of scanning the scene.
use crate::api::{Shared, lock, sim, vec3};
use physics::vehicle::{CarSpec, fleet::{Fleet, HullSection, Pedals}};
use script::mlua::{self, Lua, LuaSerdeExt, Table, Value, Vector};

fn error(msg: &str) -> mlua::Error { mlua::Error::runtime(msg) }
fn vec(v: glam::Vec3) -> Vector { Vector::new(v.x, v.y, v.z) }

pub(crate) fn read_dents(rows: Table) -> mlua::Result<Vec<kern::crush::Dent>> {
    if rows.raw_len()>kern::crush::MAX_DENTS { return Err(error("too many dent fields")); }
    rows.sequence_values::<Table>().map(|row| {
        let row=row?;
        let pos=vec3(&row.raw_get("center")?,"dent center")?;
        let axis=vec3(&row.raw_get("inward")?,"dent direction")?;
        kern::crush::Dent::new(pos,axis,row.raw_get("radius")?,row.raw_get("depth")?).ok_or_else(||error("invalid dent radius, direction or depth"))
    }).collect()
}

pub fn register(lua: &Lua, api: &Table, core: Shared) -> mlua::Result<()> {
    let t = lua.create_table()?;
    let c = core.clone();
    t.set("reset", lua.create_function(move |_, (tag, exclude): (Option<String>, Option<Table>)| {
        let mut c = lock(&c);
        sim(&c, "vehicles.reset")?;
        let mut excluded = std::collections::BTreeSet::new();
        if let Some(ids) = exclude {
            if ids.raw_len() > c.world.capacity() { return Err(error("too many excluded statics")); }
            for id in ids.sequence_values::<u32>() { excluded.insert(id?); }
        }
        let solids = c.world.entities.iter().filter_map(|(id, e)| {
            (e.solid && !excluded.contains(id) && tag.as_ref().is_none_or(|name| name == &e.tag)).then_some(e)
        });
        let mut fields = Vec::new();
        let mut fleet = Fleet::new(solids.filter_map(|e| {
            if let Some(field) = e.terrain() { fields.push(field); None } else { Some(e.bounds()) }
        }));
        for field in fields { fleet.add_heightfield(field); }
        c.world.fleet = Some(fleet);
        Ok(())
    })?)?;
    let c = core.clone();
    t.set("set_static_region", lua.create_function(move |_, (name, ids, extra): (String, Table, Table)| {
        let mut c = lock(&c);
        sim(&c, "vehicles.set_static_region")?;
        if ids.raw_len() > c.world.capacity() || extra.raw_len() > 8192 {
            return Err(error("too many vehicle region colliders"));
        }
        let mut boxes = Vec::with_capacity(extra.raw_len() + ids.raw_len());
        let mut grids = Vec::new();
        let mut used = std::collections::BTreeSet::new();
        for id in ids.sequence_values::<u32>() {
            let id = id?;
            if !used.insert(id) { return Err(error("duplicate region entity")); }
            let e = c.world.entities.get(&id).filter(|e| e.solid).ok_or_else(|| error("region needs live solid entities"))?;
            if let Some(grid) = e.terrain() { grids.push(grid); } else { boxes.push(e.bounds()); }
        }
        for row in extra.sequence_values::<Table>() {
            let row = row?;
            let pos = vec3(&row.raw_get("pos")?, "region box position")?;
            let size = vec3(&row.raw_get("size")?, "region box size")?;
            let yaw = row.raw_get::<Option<f32>>("yaw")?.unwrap_or_default();
            if !pos.is_finite() || !size.is_finite() || size.min_element() <= 0. || !yaw.is_finite() {
                return Err(error("region box needs a finite pose and positive size"));
            }
            boxes.push(kern::collide::YawBox {center: pos, half: size * 0.5, yaw});
        }
        c.world.fleet.as_mut().ok_or_else(|| error("call vehicles.reset before set_static_region"))?
            .set_static_region(&name, boxes, grids).map_err(|e| error(&e))
    })?)?;
    let c = core.clone();
    t.set("grip_areas", lua.create_function(move |_, rows: Table| {
        use physics::vehicle::{fleet::GripArea, surfaces::Surface};
        let mut c = lock(&c);
        sim(&c, "vehicles.grip_areas")?;
        if rows.raw_len() > 4096 { return Err(error("at most 4096 grip areas")); }
        let areas = rows.sequence_values::<Table>().map(|row| {
            let row = row?;
            let name: String = row.raw_get("grip")?;
            let surface = Surface::ALL.into_iter().find(|s| s.name() == name)
                .ok_or_else(|| error(&format!("unknown grip {name}")))?;
            Ok(GripArea { center: vec3(&row.raw_get("pos")?, "grip area position")?,
                half: glam::Vec2::new(row.raw_get::<f32>("width")?, row.raw_get::<f32>("depth")?) * 0.5,
                yaw: row.raw_get::<Option<f32>>("yaw")?.unwrap_or_default(), surface })
        }).collect::<mlua::Result<Vec<_>>>()?;
        c.world.fleet.as_mut().ok_or_else(|| error("call vehicles.reset before grip_areas"))?
            .set_grip_areas(areas).map_err(|e| error(&e))
    })?)?;
    let c = core.clone();
    t.set("assists", lua.create_function(move |lua, (id, opts): (u32, Option<Table>)| {
        let mut c = lock(&c);
        let (tcs, esc) = match &opts {
            Some(t) => (t.raw_get::<Option<bool>>("traction_control")?, t.raw_get::<Option<bool>>("esc")?),
            None => (None, None),
        };
        if tcs.is_some() || esc.is_some() { sim(&c, "vehicles.assists")?; }
        let Some((tcs, esc)) = c.world.fleet.as_mut().and_then(|f| f.set_assists(id, tcs, esc)) else { return Ok(None) };
        let t = lua.create_table()?;
        t.set("traction_control", tcs)?; t.set("esc", esc)?;
        Ok(Some(t))
    })?)?;
    let c = core.clone();
    t.set("contact_profile", lua.create_function(move |_, (name, bottom, list): (String, f32, Table)| {
        let mut c = lock(&c);
        sim(&c, "vehicles.contact_profile")?;
        if !(2..=20).contains(&list.raw_len()) { return Err(error("vehicles.contact_profile needs 2..20 sections")); }
        let mut sections = Vec::with_capacity(list.raw_len());
        for row in list.sequence_values::<Table>() {
            let row = row?;
            let width = row.raw_get("width")?;
            sections.push(HullSection { z: row.raw_get("z")?, width, top: row.raw_get("top")?,
                roof_width: row.raw_get::<Option<f32>>("roofWidth")?.unwrap_or(width) });
        }
        c.world.fleet.as_mut().ok_or_else(|| error("call vehicles.reset before contact_profile"))?
            .set_contact_profile(name, bottom, &sections).map_err(|e| error(&e))
    })?)?;
    let c = core.clone();
    t.set("profile", lua.create_function(move |lua, (name, fields): (String, Table)| {
        let mut c = lock(&c);
        sim(&c, "vehicles.profile")?;
        let fleet = c.world.fleet.as_mut().ok_or_else(|| error("call vehicles.reset before profile"))?;
        // Sideways deserializes this same CarSpec with LuaSerdeExt. Merge onto
        // road defaults once so Luau games only author what the model changes.
        let defaults = lua.to_value(&CarSpec::compact())?;
        let row = defaults.as_table().expect("serialized car spec is a table");
        for pair in fields.pairs::<String, Value>() {
            let (key, value) = pair?;
            if !row.contains_key(key.as_str())? {
                return Err(error(&format!("unknown vehicle profile field '{key}'")));
            }
            row.raw_set(key, value)?;
        }
        let spec = lua.from_value(defaults)?;
        fleet.set_spec(name, spec).map_err(|e| error(&e))
    })?)?;
    let c = core.clone();
    t.set("spawn", lua.create_function(move |_, (pos, yaw, profile): (Value, Option<f32>, Option<String>)| {
        let p = vec3(&pos, "vehicles.spawn position")?;
        let yaw = yaw.unwrap_or(0.);
        if !p.is_finite() || !yaw.is_finite() { return Err(error("vehicles.spawn needs a finite pose")); }
        let mut c = lock(&c);
        sim(&c, "vehicles.spawn")?;
        let capacity = c.world.capacity();
        let fleet = c.world.fleet.as_mut().ok_or_else(|| error("call vehicles.reset before spawn"))?;
        if fleet.count() >= capacity { return Err(error("vehicles.spawn exceeds max_entities")); }
        fleet.spawn_profile(profile.as_deref(), p, yaw).map_err(|e| error(&e))
    })?)?;
    let c = core.clone();
    t.set("relocate", lua.create_function(move |_, (id, pos, yaw): (u32, Value, Option<f32>)| {
        let feet = vec3(&pos, "vehicle position")?;
        if !feet.is_finite() || yaw.is_some_and(|v| !v.is_finite()) { return Err(error("vehicle pose must be finite")); }
        let mut c = lock(&c);
        sim(&c, "vehicles.relocate")?;
        Ok(c.world.fleet.as_mut().is_some_and(|f| f.relocate(id, feet, yaw)))
    })?)?;
    let c = core.clone();
    t.set("remove", lua.create_function(move |_, id: u32| {
        let mut c = lock(&c);
        sim(&c, "vehicles.remove")?;
        Ok(c.world.fleet.as_mut().is_some_and(|f| f.remove(id)))
    })?)?;
    let c = core.clone();
    t.set("drive", lua.create_function(move |_, (id, controls): (u32, Option<Table>)| {
        let controls = controls.map(|t| {
            let axis = |name: &str| -> mlua::Result<f64> {
                let value = t.raw_get::<Option<f64>>(name)?.unwrap_or(0.);
                if !value.is_finite() { return Err(error("vehicles.drive needs finite inputs")); }
                Ok(value)
            };
            Ok::<_, mlua::Error>(Pedals { throttle: axis("throttle")?, brake: axis("brake")?, steer: axis("steer")?, handbrake: axis("handbrake")? })
        }).transpose()?;
        let mut c = lock(&c);
        sim(&c, "vehicles.drive")?;
        if !c.world.fleet.as_mut().is_some_and(|f| f.drive(id, controls)) { return Err(error("unknown vehicle")); }
        Ok(())
    })?)?;
    let c = core.clone();
    t.set("impulse_at", lua.create_function(move |_, (id, impulse, point): (u32, Value, Value)| {
        let impulse = vec3(&impulse, "vehicle impulse")?;
        let point = vec3(&point, "vehicle contact point")?;
        if !impulse.is_finite() || !point.is_finite() { return Err(error("vehicles.impulse_at needs finite vectors")); }
        let mut c = lock(&c);
        sim(&c, "vehicles.impulse_at")?;
        Ok(c.world.fleet.as_mut().is_some_and(|f| f.impulse_at(id, impulse, point)))
    })?)?;
    let c = core.clone();
    t.set("detail", lua.create_function(move |_, points: Table| {
        if points.raw_len() > 64 { return Err(error("vehicles.detail takes at most 64 points")); }
        let points = points.sequence_values::<Value>().map(|p| vec3(&p?, "vehicles.detail point")).collect::<mlua::Result<Vec<_>>>()?;
        let mut c = lock(&c);
        sim(&c, "vehicles.detail")?;
        c.world.fleet.as_mut().ok_or_else(|| error("call vehicles.reset before detail"))?.set_detail_points(points).map_err(|e| error(&e))
    })?)?;
    let c = core.clone();
    t.set("step", lua.create_function(move |_, dt: f64| {
        if !(0.0..=1.0).contains(&dt) { return Err(error("vehicles.step needs 0..1 seconds")); }
        let mut c = lock(&c);
        sim(&c, "vehicles.step")?;
        c.world.fleet.as_mut().ok_or_else(|| error("call vehicles.reset before step"))?.step(dt);
        Ok(())
    })?)?;
    let c = core.clone();
    t.set("dent_query", lua.create_function(move |_, (id,name,list,body,mask): (u32,String,Table,Option<u32>,Option<u32>)| {
        let fields=read_dents(list)?;
        let mut c=lock(&c);sim(&c,"vehicles.dent_query")?;
        let mask=mask.unwrap_or(0);
        if let Some(body)=body && mask!=0 {
            return c.world.prepare_panel_query(id,&name,body,&fields,mask).map_err(|e|error(&e));
        }
        c.world.fleet.as_mut().ok_or_else(||error("call vehicles.reset first"))?.dent_query(id,&name,&fields).map_err(|e|error(&e))
    })?)?;
    let c = core.clone();
    t.set("crush_query", lua.create_function(move |_, (id, name, lo, hi, side, end): (u32, String, Value, Value, Value, Value)| {
        let lo=vec3(&lo,"low grid hinge")?;
        let hi=vec3(&hi,"high grid hinge")?;
        let side=vec3(&side,"side scales")?;
        let end=vec3(&end,"end scales")?;
        let mut c=lock(&c);
        sim(&c,"vehicles.crush_query")?;
        c.world.fleet.as_mut().ok_or_else(|| error("call vehicles.reset first"))?
            .crush_query(id, &name, kern::crush::Grid([lo.x,hi.x,lo.z,hi.z]), [side.x,side.z,end.x,end.z]).map_err(|e| error(&e))
    })?)?;
    let c = core.clone();
    t.set("raycast", lua.create_function(move |_, (id, name, o, d, limit): (u32, String, Value, Value, f32)| {
        let o = vec3(&o, "ray origin")?;
        let d = vec3(&d, "ray direction")?;
        if !o.is_finite() || !d.is_finite() || !limit.is_finite() || limit < 0. { return Err(error("vehicles.raycast needs a finite ray and nonnegative range")); }
        Ok(lock(&c).world.fleet.as_ref().and_then(|f| f.query_contact(id, &name)).and_then(|h| h.raycast(o, d, limit)))
    })?)?;
    let c = core.clone();
    t.set("surface_local", lua.create_function(move |_, (id, name, o, d, limit): (u32, String, Value, Value, f32)| {
        let origin = vec3(&o, "local ray origin")?;
        let direction = vec3(&d, "local ray direction")?;
        if !origin.is_finite() || !direction.is_finite() || !limit.is_finite() || limit < 0. {
            return Err(error("vehicles.surface_local needs a finite ray and nonnegative range"));
        }
        let hit = lock(&c).world.fleet.as_ref()
            .and_then(|fleet| fleet.query_contact(id, &name))
            .and_then(|surface| surface.surface_local(origin, direction, limit));
        Ok(hit.map(|(point, normal)| (vec(point), vec(normal))).unzip())
    })?)?;
    let c = core.clone();
    t.set("closest_point", lua.create_function(move |_, (id, name, p): (u32, String, Value)| {
        let p = vec3(&p, "query point")?;
        if !p.is_finite() { return Err(error("vehicles.closest_point needs a finite point")); }
        Ok(lock(&c).world.fleet.as_ref().and_then(|f| f.query_contact(id, &name)).map(|h| vec(h.closest_point(p))))
    })?)?;
    let c = core.clone();
    t.set("impacts", lua.create_function(move |lua, ()| {
        let c = lock(&c);
        let out = lua.create_table()?;
        if let Some(fleet) = &c.world.fleet {
            for (&id, &(point, delta_v)) in fleet.impacts() {
                let row = lua.create_table()?;
                row.set("point", vec(point))?;
                row.set("deltaV", delta_v)?;
                out.raw_set(id, row)?;
            }
        }
        Ok(out)
    })?)?;
    t.set("get", lua.create_function(move |lua, id: u32| {
        let c = lock(&core);
        let Some(p) = c.world.fleet.as_ref().and_then(|f| f.pose(id)) else { return Ok(None) };
        let t = lua.create_table()?;
        t.set("pos", vec(p.pos))?; t.set("rot", vec(p.rot))?; t.set("speed", p.speed)?;
        t.set("previous_pos", vec(p.previous_pos))?; t.set("previous_rot", vec(p.previous_rot))?;
        t.set("gear", p.gear)?; t.set("rpm", p.rpm)?; t.set("torque", p.torque)?;
        t.set("load", p.road.load)?; t.set("slip", p.road.slip)?; t.set("contact", p.road.contact)?;
        t.set("loose", p.road.loose)?; t.set("soft", p.road.soft)?; t.set("wet", p.road.wet)?;
        t.set("cut", p.cut)?; t.set("parked", p.parked)?;
        let wheels = lua.create_table()?;
        for (i, (height, steer, spin)) in p.wheels.into_iter().enumerate() {
            wheels.set(i + 1, Vector::new(height as f32, steer as f32, spin as f32))?;
        }
        t.set("wheels", wheels)?;
        Ok(Some(t))
    })?)?;
    t.set_readonly(true);
    api.raw_set("vehicles", t)
}
