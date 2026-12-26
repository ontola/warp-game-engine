//! What a headset session or a benchmark asks of Windows: the screen stays on,
//! and other programs' work waits for the game's.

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

/// The whole game goes before programs at the ordinary priority, for as long as
/// it runs. In a headset every frame has to be there on time; a compiler on all
/// processors held single frames up for seconds (2026-12-25). One step up, not
/// more: the headset's own streaming and compositor must still get their turn.
/// The calling thread, which draws the frames, also goes before the game's own
/// workers: building a world on all processors held it up for 40 to 100 ms.
/// Elsewhere this does nothing.
pub fn go_first() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
            fn GetCurrentThread() -> *mut core::ffi::c_void;
            fn SetThreadPriority(thread: *mut core::ffi::c_void, priority: i32) -> i32;
            fn SetPriorityClass(process: *mut core::ffi::c_void, class: u32) -> i32;
        }
        const ABOVE_NORMAL: u32 = 0x8000;
        const HIGHEST: i32 = 2;
        if unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL) } == 0 { eprintln!("Windows would not let the game go first"); }
        if unsafe { SetThreadPriority(GetCurrentThread(), HIGHEST) } == 0 { eprintln!("Windows would not let the frame thread go first"); }
    }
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
