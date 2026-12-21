//! What machine this is, for the hardware profile of Splitscreen Club's fps
//! numbers (`splitscreen_club::perf`): the GPU the shell opened, the CPU,
//! the OS (in a browser: the browser and its OS) and the memory. Read once,
//! off the frame: the CPU name and memory come from a helper thread on a
//! desktop (`reg`, `sysctl`, `/proc`), never from a frame.
use splitscreen_club::perf::{set_hardware, Hardware};

/// The shell opened `gpu`: tell the clock, and look up the rest once.
pub fn describe(gpu: &str) {
    set_hardware(Hardware { gpu: gpu.to_string(), os: os(), ..Default::default() });
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        #[cfg(target_arch = "wasm32")]
        set_hardware(browser());
        #[cfg(not(target_arch = "wasm32"))]
        let _ = std::thread::Builder::new().name("machine".into()).spawn(|| set_hardware(native()));
    });
}

#[cfg(target_arch = "wasm32")]
fn os() -> String {
    let ua = web_sys::window().and_then(|w| w.navigator().user_agent().ok()).unwrap_or_default();
    browser_os(&ua)
}

#[cfg(not(target_arch = "wasm32"))]
fn os() -> String {
    match std::env::consts::OS { "macos" => "macOS".into(), "windows" => "Windows".into(), "android" => "Android".into(), "linux" => "Linux".into(), other => other.into() }
}

/// "Chrome on Windows": which browser draws, and on what.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn browser_os(ua: &str) -> String {
    let browser = if ua.contains("Edg/") { "Edge" } else if ua.contains("Firefox/") { "Firefox" }
        else if ua.contains("Chrome/") || ua.contains("CriOS") { "Chrome" } else if ua.contains("Safari/") { "Safari" } else { "browser" };
    let on = if ua.contains("Android") { "Android" } else if ua.contains("iPhone") || ua.contains("iPad") { "iOS" }
        else if ua.contains("Windows") { "Windows" } else if ua.contains("Mac OS X") || ua.contains("Macintosh") { "macOS" }
        else if ua.contains("CrOS") { "ChromeOS" } else if ua.contains("Linux") { "Linux" } else { "unknown" };
    format!("{browser} on {on}")
}

/// A browser names no CPU: its thread count, and the memory it rounds
/// (`deviceMemory`, Chrome and Edge only, at most 8 GB).
#[cfg(target_arch = "wasm32")]
fn browser() -> Hardware {
    let Some(nav) = web_sys::window().map(|w| w.navigator()) else { return Hardware::default() };
    let threads = nav.hardware_concurrency() as u64;
    let gb = js_sys::Reflect::get(&nav, &"deviceMemory".into()).ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
    Hardware { cpu: if threads > 0 { format!("{threads} threads") } else { String::new() }, memory_mib: (gb * 1024.0) as u64, ..Default::default() }
}

#[cfg(not(target_arch = "wasm32"))]
fn native() -> Hardware {
    let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
    let name = cpu_name().unwrap_or_default();
    let cpu = match (name.is_empty(), threads) { (true, 0) => String::new(), (true, t) => format!("{t} threads"), (false, 0) => name, (false, t) => format!("{name} ({t} threads)") };
    Hardware { cpu, memory_mib: memory_mib().unwrap_or(0), ..Default::default() }
}

#[cfg(not(target_arch = "wasm32"))]
fn output(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; cmd.creation_flags(0x0800_0000); } // CREATE_NO_WINDOW
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty())
}

/// The first `key : value` line of a /proc file.
#[cfg(not(target_arch = "wasm32"))]
fn proc_value(path: &str, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().find_map(|l| { let (k, v) = l.split_once(':')?; (k.trim() == key).then(|| v.trim().to_string()) }).filter(|v| !v.is_empty())
}

#[cfg(not(target_arch = "wasm32"))]
fn cpu_name() -> Option<String> {
    if cfg!(windows) {
        let out = output("reg", &["query", r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0", "/v", "ProcessorNameString"])?;
        return out.lines().find_map(|l| l.split_once("REG_SZ").map(|(_, v)| v.trim().to_string()));
    }
    if cfg!(target_os = "macos") { return output("sysctl", &["-n", "machdep.cpu.brand_string"]); }
    if cfg!(target_os = "android") {
        return output("getprop", &["ro.soc.model"]).or_else(|| proc_value("/proc/cpuinfo", "Hardware")).or_else(|| output("getprop", &["ro.board.platform"]));
    }
    proc_value("/proc/cpuinfo", "model name")
}

#[cfg(not(target_arch = "wasm32"))]
fn memory_mib() -> Option<u64> {
    if cfg!(windows) {
        let out = output("powershell", &["-NoProfile", "-NonInteractive", "-Command", "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory"])?;
        return out.parse::<u64>().ok().map(|b| b >> 20);
    }
    if cfg!(target_os = "macos") { return output("sysctl", &["-n", "hw.memsize"])?.parse::<u64>().ok().map(|b| b >> 20); }
    let kb = proc_value("/proc/meminfo", "MemTotal")?;
    kb.trim_end_matches("kB").trim().parse::<u64>().ok().map(|k| k >> 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browsers_are_named_with_their_os() {
        assert_eq!(browser_os("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36 Edg/131.0"), "Edge on Windows");
        assert_eq!(browser_os("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15"), "Safari on macOS");
        assert_eq!(browser_os("Mozilla/5.0 (Linux; Android 14; SM-X810) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36"), "Chrome on Android");
        assert_eq!(browser_os("Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0"), "Firefox on Linux");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_linux_machine_has_a_cpu_and_memory() {
        let h = native();
        assert!(!h.cpu.is_empty());
        assert!(h.memory_mib > 0);
    }
}
