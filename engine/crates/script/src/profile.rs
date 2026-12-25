//! Where a game's script time goes: a sampling profiler for [`Host`].
//!
//! Luau calls its interrupt at every call, return and loop end. While a
//! profile runs, the time since the last one goes to the stack that is on at
//! that moment. A slow engine call (`world.raycast`) has no interrupt of its
//! own: it counts for the next one, so its time shows a line or two further on
//! in the same function. The step budget is off meanwhile.
use mlua::{Lua, VmState};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use web_time::Instant;

/// Shorter stretches are added up before a stack is read: reading one costs
/// a few microseconds, which would otherwise be most of what is measured.
const SAMPLE: Duration = Duration::from_micros(100);
const DEPTH: usize = 40;

/// Time in one function or on one line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// `module function (line)` or `module:line`.
    pub name: String,
    /// Seconds with this function or line itself on top.
    pub own: f64,
    /// Seconds including everything it called.
    pub total: f64,
}

#[derive(Default)]
struct Samples {
    last: Option<Instant>,
    owed: Duration,
    total: Duration,
    functions: HashMap<String, (Duration, Duration)>,
    lines: HashMap<String, (Duration, Duration)>,
}

/// A running profile; see [`crate::Host::profile`].
#[derive(Clone, Default)]
pub struct Profile(Arc<Mutex<Samples>>);

impl Profile {
    pub(crate) fn attach(&self, lua: &Lua) {
        let samples = self.0.clone();
        lua.set_interrupt(move |lua| {
            let mut s = samples.lock().unwrap();
            let s = &mut *s;
            let now = Instant::now();
            let Some(last) = s.last.replace(now) else { return Ok(VmState::Continue) };
            s.owed += now - last;
            if s.owed < SAMPLE { return Ok(VmState::Continue); }
            let spent = std::mem::take(&mut s.owed);
            s.total += spent;
            let (mut functions, mut lines) = (Vec::new(), Vec::new());
            for level in 0..DEPTH {
                let Some(()) = lua.inspect_stack(level, |d| {
                    let source = d.source();
                    // An engine function: its time is its caller's.
                    if source.what == "C" { return; }
                    let file = source.short_src.as_deref().unwrap_or("?").trim_start_matches('@').to_string();
                    let name = d.names().name.map_or("(top level)".into(), |n| n.into_owned());
                    functions.push(format!("{file} {name} ({})", source.line_defined.unwrap_or(0)));
                    lines.push(format!("{file}:{}", d.current_line().unwrap_or(0)));
                }) else { break };
            }
            for (stack, table) in [(functions, &mut s.functions), (lines, &mut s.lines)] {
                for (i, name) in stack.iter().enumerate() {
                    // A recursive function counts once.
                    if stack[..i].contains(name) { continue; }
                    let row = table.entry(name.clone()).or_default();
                    row.1 += spent;
                    if i == 0 { row.0 += spent; }
                }
            }
            // Reading the stack is the profiler's own time.
            s.last = Some(Instant::now());
            Ok(VmState::Continue)
        });
    }

    /// Script code starts now: what the engine did since the last script is
    /// not the script's.
    pub(crate) fn enter(&self) { self.0.lock().unwrap().last = Some(Instant::now()); }

    /// Forget what was measured (after loading, or a warm-up).
    pub fn clear(&self) { *self.0.lock().unwrap() = Samples::default(); }

    /// Seconds of script time measured.
    pub fn seconds(&self) -> f64 { self.0.lock().unwrap().total.as_secs_f64() }

    /// Functions, the longest total first.
    pub fn functions(&self) -> Vec<Row> { rows(&self.0.lock().unwrap().functions, |r| r.total) }

    /// Lines, the longest own time first.
    pub fn lines(&self) -> Vec<Row> { rows(&self.0.lock().unwrap().lines, |r| r.own) }
}

fn rows(table: &HashMap<String, (Duration, Duration)>, by: impl Fn(&Row) -> f64) -> Vec<Row> {
    let mut out: Vec<Row> = table.iter().map(|(name, (own, total))| Row { name: name.clone(), own: own.as_secs_f64(), total: total.as_secs_f64() }).collect();
    out.sort_by(|a, b| by(b).total_cmp(&by(a)).then_with(|| a.name.cmp(&b.name)));
    out
}

#[cfg(test)]
mod tests {
    use crate::{Host, Limits};

    #[test]
    fn the_slow_function_and_its_caller_are_found() {
        let mut host = Host::new(Limits::default(), |_, _| Ok(())).unwrap();
        host.add_source("main", "local function slow() local n = 0 for i = 1, 3000000 do n += i % 7 end return n end\nlocal function quick() return 1 end\nreturn { tick = function() quick() slow() end }").unwrap();
        let profile = host.profile();
        for (i, f) in host.each("tick") { host.run(i, "tick", |_| f.call::<()>(())); }
        assert!(profile.seconds() > 0.0);
        let functions = profile.functions();
        let slow = functions.iter().find(|r| r.name.contains("slow")).expect("slow is in the profile");
        assert!(slow.own > profile.seconds() * 0.5, "{functions:?}");
        let tick = functions.iter().find(|r| r.name.contains("(3)")).expect("its caller too");
        assert!(tick.total >= slow.total && tick.own < slow.own, "{functions:?}");
        assert_eq!(profile.lines()[0].name, "main:1");
        profile.clear();
        assert_eq!(profile.seconds(), 0.0);
    }
}
