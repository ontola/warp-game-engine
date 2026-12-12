//! Optional data handoff from player mods to game scripts (docs/mods.md).
//! Each listener receives a private copy. No calls into a mod from a game's
//! hook, no shared mutable tables and no assumptions about a game's schema.
use super::LuaGame;
use script::mlua::{Error, Lua, Result, Table, Value};

struct Budget {
    entries: usize,
    bytes: usize,
}

impl Budget {
    fn scalar(&mut self, value: &Value, key: bool) -> Result<()> {
        match value {
            Value::String(s) => {
                self.bytes = self.bytes.checked_sub(s.as_bytes().len())
                    .ok_or_else(|| Error::runtime("content exceeds 64 KiB of strings"))?;
            }
            Value::Integer(_) => {}
            Value::Number(x) if x.is_finite() => {}
            Value::Boolean(_) if !key => {}
            _ if key => return Err(Error::runtime("content keys must be strings or finite numbers")),
            _ => return Err(Error::runtime("content values must be plain tables, strings, finite numbers or booleans")),
        }
        Ok(())
    }

    fn copy(&mut self, lua: &Lua, src: Table, depth: u8) -> Result<Table> {
        if depth == 0 { return Err(Error::runtime("cyclic content or depth exceeds 16 tables")); }
        if src.metatable().is_some() { return Err(Error::runtime("content tables cannot have metatables")); }
        let dst = lua.create_table()?;
        // pairs() is raw. Count repeated references each time we copy them.
        for pair in src.pairs::<Value, Value>() {
            let (k, v) = pair?;
            self.entries = self.entries.checked_sub(1)
                .ok_or_else(|| Error::runtime("content exceeds 4096 entries"))?;
            self.scalar(&k, true)?;
            match v {
                Value::Table(t) => dst.raw_set(k, self.copy(lua, t, depth - 1)?)?,
                _ => { self.scalar(&v, false)?; dst.raw_set(k, v)?; }
            }
        }
        Ok(dst)
    }
}

fn pack(lua: &Lua, id: &str, source: &str, data: Table) -> Result<Table> {
    let mut budget = Budget { entries: 4096, bytes: 64 * 1024 };
    let row = lua.create_table()?;
    row.raw_set("id", id)?;
    row.raw_set("source", source)?;
    row.raw_set("content", budget.copy(lua, data, 16)?)?;
    Ok(row)
}

impl LuaGame {
    pub(super) fn mod_content(&mut self) {
        for (i, listener) in self.host.each("mod_content") {
            if self.host.modules()[i].is_mod() { continue; }
            let mut warnings = Vec::new();
            // A game may reject an incompatible submission. As for editor
            // data, give it a script budget without disabling its other hooks.
            let result = self.host.with_call_budget(|lua| {
                let packs = lua.create_table()?;
                for m in self.host.modules() {
                    let (Some(id), Some(exports)) = (m.mod_id(), &m.exports) else { continue };
                    let data = exports.raw_get::<Value>("content")?;
                    if data.is_nil() { continue; }
                    let row = match data {
                        Value::Table(t) => pack(lua, id, &m.name, t),
                        _ => Err(Error::runtime("expected a content table")),
                    };
                    match row {
                        Ok(t) => packs.raw_push(t)?,
                        Err(err) => warnings.push(format!("{}: skipping content: {err}", m.name)),
                    }
                }
                listener.call::<()>(packs)
            });
            for w in warnings { self.say(w); }
            if let Err(e) = result { self.say(format!("{} (mod_content): {e}", self.host.modules()[i].name)); }
            self.flush_log();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::{SystemTime, UNIX_EPOCH}};

    #[test]
    fn registration_runs_before_init_and_reload_with_an_isolated_snapshot() {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("warp-content-{}-{nonce}", std::process::id()));
        let base = dir.join("game");
        let mods = dir.join("mods");
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(&mods).unwrap();
        // Both readers must see the same data even when the first mutates it.
        fs::write(base.join("first.luau"), r#"
            return {mod_content=function(packs)
                if packs[1] then packs[1].content.rows[1].n=999 end
            end}
        "#).unwrap();
        let script = r#"
            local n
            return {
                mod_content=function(packs)
                    n=#packs
                    state.count=n
                    if n>0 then
                        state.first=packs[1].source
                        state.last=packs[n].id
                        state.number=packs[1].content.rows[1].n
                    end
                end,
                init=function() state.initial=n end,
                reload=function() state.reloaded=n end,
            }
        "#;
        fs::write(base.join("main.luau"), script).unwrap();
        let mut game = LuaGame::load(&base, &Default::default(), None).unwrap();
        assert_eq!(game.state_json()["state"]["initial"], 0);
        // No process environment changes while other tests are running.
        game.host.mods(&mods);
        let one = mods.join("apples/items.luau");
        let two = mods.join("plums/items.luau");
        for (path, n) in [(&two, 4), (&one, 3)] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!(r#"
                local rows={{{{n={n}}}}}
                return {{
                    content={{rows=rows}},
                    init=function() assert(rows[1].n=={n}) end,
                    mod_content=function() error("listener ran on a player mod") end,
                }}
            "#)).unwrap();
        }
        game.reload();
        let state = &game.state_json()["state"];
        assert_eq!(state["count"], 2);
        assert_eq!(state["first"], "+apples/items.luau");
        assert_eq!(state["last"], "plums");
        assert_eq!(state["number"], 3);
        assert!(game.errors().is_empty(), "{:?}", game.logs());
        assert!(!game.logs().iter().any(|l| l.contains("listener ran")));
        game.restart();
        assert_eq!(game.state_json()["state"]["initial"], 2);
        assert_eq!(game.state_json()["state"]["number"], 3);

        fs::write(&one, "return {content={rows={{n=7}}}}").unwrap();
        fs::write(base.join("main.luau"), format!("{script}\n-- edited")).unwrap();
        game.reload();
        assert_eq!(game.state_json()["state"]["number"], 7);
        assert_eq!(game.state_json()["state"]["reloaded"], 2);
        fs::write(&one, "return {").unwrap();
        game.reload();
        assert!(!game.errors().is_empty());
        assert_eq!(game.state_json()["state"]["number"], 7);
        fs::remove_file(&one).unwrap();
        game.reload();
        assert_eq!(game.state_json()["state"]["number"], 4);
        fs::remove_file(&two).unwrap();
        game.reload();
        assert_eq!(game.state_json()["state"]["count"], 0);
        assert!(game.errors().is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn content_rejects_executable_cyclic_and_oversized_tables() {
        let lua = Lua::new();
        for src in [
            "return {run=function() end}",
            "return {row=setmetatable({}, {})}",
            "return {[{}]=1}",
            "return {n=math.huge}",
            "local t={} t.self=t return t",
            "return table.create(4097, true)",
            "return {text=string.rep('x', 65537)}",
        ] {
            let t = lua.load(src).eval::<Table>().unwrap();
            assert!(pack(&lua, "m", "+m/data.luau", t).is_err(), "{src}");
        }
    }
}
