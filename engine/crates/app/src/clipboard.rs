//! The system clipboard (text, and images for screenshots) through `arboard`, with an in-memory
//! fallback: where there is no clipboard (headless, no display server) or
//! after [`memory_only`] (scripted playtests, tests), copy and paste stay
//! inside the process, so a script never touches the user's clipboard.
use std::sync::Mutex;

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
mod desktop {
use super::*;
struct State { memory_only: bool, memory: String, system: Option<arboard::Clipboard>, tried: bool }

static STATE: Mutex<State> = Mutex::new(State { memory_only: false, memory: String::new(), system: None, tried: false });

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut s)
}

fn system(s: &mut State) -> Option<&mut arboard::Clipboard> {
    if s.memory_only { return None; }
    if !s.tried {
        s.tried = true;
        s.system = arboard::Clipboard::new().map_err(|e| eprintln!("clipboard: {e}; copy and paste stay in this program")).ok();
    }
    s.system.as_mut()
}

/// Keep the clipboard inside this process from now on.
pub fn memory_only() { with(|s| { s.memory_only = true; s.system = None; }); }

/// Put text on the clipboard. Returns false when only the in-process
/// clipboard has it.
pub fn set(text: &str) -> bool {
    with(|s| {
        s.memory = text.to_string();
        system(s).is_some_and(|c| c.set_text(text.to_string()).map_err(|e| eprintln!("clipboard: {e}")).is_ok())
    })
}

/// Put an RGBA8 image (top row first) on the system clipboard. False when
/// there is none or the clipboard is in-process only.
pub fn set_image(width: u32, height: u32, rgba: &[u8]) -> bool {
    let image = arboard::ImageData { width: width as usize, height: height as usize, bytes: rgba.into() };
    with(|s| system(s).is_some_and(|c| c.set_image(image).map_err(|e| eprintln!("clipboard: {e}")).is_ok()))
}

/// The clipboard's text (the system's when it has text, else the last
/// [`set`] in this process).
pub fn get() -> String {
    with(|s| {
        let memory = s.memory.clone();
        system(s).and_then(|c| c.get_text().ok()).unwrap_or(memory)
    })
}

}
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub use desktop::*;

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
mod android {
    use super::*;
    static TEXT: Mutex<String> = Mutex::new(String::new());
    pub fn memory_only() {}
    /// The page's clipboard (a browser) or Android's: true once it is
    /// asked to (both answer later).
    pub fn set(text: &str) -> bool {
        *TEXT.lock().unwrap() = text.into();
        system_set(text)
    }

    #[cfg(target_arch = "wasm32")]
    fn system_set(text: &str) -> bool {
        // A user's click allows it (the lobby copies on a click).
        web_sys::window().map(|w| { let _ = w.navigator().clipboard().write_text(text); }).is_some()
    }

    #[cfg(target_os = "android")]
    fn system_set(text: &str) -> bool { crate::android::copy_text(text) }
    pub fn get() -> String { TEXT.lock().unwrap().clone() }
    pub fn set_image(_: u32, _: u32, _: &[u8]) -> bool { false }
}
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
pub use android::*;

#[cfg(test)]
mod tests {
    #[test]
    fn memory_clipboard_round_trips() {
        super::memory_only();
        assert!(!super::set("ticket-abc"));
        assert_eq!(super::get(), "ticket-abc");
    }
}
