//! Keep the screen on while something runs without anyone at the keyboard.

/// The screen stays on until this goes away.
pub struct Awake(());

/// Ask Windows not to turn the screen off, for a benchmark or a headset
/// session. A TV that goes dark drops off its cable; Windows then lights it
/// again and sets the display up anew, and that blocked the queue for 250 ms
/// every five minutes, in every measurement on a machine left alone. Not for a
/// lobby or a menu: those may stand on an OLED all day. The request belongs to
/// the calling thread; elsewhere this does nothing.
#[must_use]
pub fn keep_screen_on() -> Awake {
    request(CONTINUOUS | SYSTEM_REQUIRED | DISPLAY_REQUIRED);
    Awake(())
}

impl Drop for Awake {
    fn drop(&mut self) { request(CONTINUOUS); }
}

const CONTINUOUS: u32 = 0x8000_0000;
const SYSTEM_REQUIRED: u32 = 1;
const DISPLAY_REQUIRED: u32 = 2;

#[cfg(windows)]
fn request(flags: u32) {
    #[link(name = "kernel32")]
    unsafe extern "system" { fn SetThreadExecutionState(flags: u32) -> u32; }
    if unsafe { SetThreadExecutionState(flags) } == 0 { eprintln!("Windows would not keep the screen on"); }
}
#[cfg(not(windows))]
fn request(_: u32) {}
