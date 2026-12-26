//! Window manners under a Splitscreen Club host (the Godot SDK's `screen.gd`): get
//! off the screen on pause, take it back on start and resume, and keep
//! asking until the window server agrees. Window-mode changes are animated
//! and a request mid-animation can be dropped, so one call is not enough:
//! a game that asked once can stay on the TV after Back, or stay behind the
//! lobby after Resume.

use crate::Screen;
use std::time::Duration;
use web_time::Instant;
use winit::dpi::PhysicalPosition;
use winit::window::{Fullscreen, Window};

/// How long to let a window-mode change land before asking again.
/// macOS slides a window to its own space, which takes about a second; asking
/// again before that turns it back halfway.
const RETRY: Duration = if MAC { Duration::from_millis(1600) } else { Duration::from_millis(250) };
const MAC: bool = cfg!(target_os = "macos");
/// Still not minimised after this: park the window off the display. The
/// party's lobby must never end up behind a dismissed game.
const OFF_SCREEN_AFTER: Duration = Duration::from_secs(8);
/// Stop asking for the screen after this; the window server said no.
const CLAIM_FOR: Duration = Duration::from_secs(6);
/// How long after losing the focus to no window at all a game in front
/// takes it back (the room behind it gets it some 50-120 ms later).
const RECLAIM_FOR: Duration = Duration::from_millis(400);
/// Where a parked window goes.
const PARKED: PhysicalPosition<i32> = PhysicalPosition::new(-30000, -30000);

/// Also used by games with their own winit loop (Sideways).
pub struct Manners {
    pub screen: Screen,
    since: Instant,
    asked: Option<Instant>,
    settled: bool,
    parked: bool,
    /// The window has been shown. It opens invisible and appears with its
    /// first frame, never as an empty (white) rectangle.
    shown: bool,
    /// Fullscreen fell short while another app was in front (macOS keeps
    /// the menu bar then): fit it once this window has the focus again.
    refit: bool,
    /// When the window last lost the focus while it should be in front.
    lost_at: Option<Instant>,
    /// Since then no window at all was active for a moment.
    via_nobody: bool,
}

impl Default for Manners {
    fn default() -> Self { Self::new() }
}

impl Manners {
    pub fn new() -> Self { Self { screen: Screen::Normal, since: Instant::now(), asked: None, settled: true, parked: false, shown: false, refit: false, lost_at: None, via_nobody: false } }

    /// Window attributes for the first wish: the window opens invisible and
    /// shows itself with its first presented frame (`presented`). A game
    /// that starts hidden (a warm launch) also opens inactive, so it cannot
    /// take the focus from the game being played.
    pub fn first(&mut self, wish: Screen, attrs: winit::window::WindowAttributes) -> winit::window::WindowAttributes {
        let attrs = invisible(attrs, MAC);
        // Loading stays in the taskbar until a correctly sized frame is ready.
        self.since = Instant::now();
        if wish != Screen::Hidden { return attrs; }
        self.screen = Screen::Hidden;
        attrs.with_fullscreen(None).with_active(false)
    }

    /// Not on screen: never shown yet, or hidden. Such a window may get no
    /// redraw events, so the shell drives its frames itself.
    pub fn offscreen(&self) -> bool { !self.shown || self.screen == Screen::Hidden }

    /// A frame of `surface` size was presented: show a window that is due
    /// to appear once its surface matches the window (no stretched or
    /// empty first frame).
    pub fn presented(&mut self, w: &Window, surface: [u32; 2]) {
        if self.shown || self.screen == Screen::Hidden { return; }
        let size = w.inner_size();
        if [size.width, size.height] != surface { return; }
        w.set_visible(true);
        crate::startup::ready();
        println!("{} window ({}): shown with its first frame, {}x{}", stamp(), process(), surface[0], surface[1]);
        if self.screen == Screen::Fullscreen { w.focus_window(); }
        self.shown = true;
        self.settled = false;
        self.asked = None;
    }

    /// The surface gave no frame because the window is occluded. A window
    /// that was never shown is occluded by being invisible (Metal reports
    /// it so), so it would wait forever for its first frame: show it now.
    pub fn occluded(&mut self, w: &Window) {
        if self.shown || self.screen == Screen::Hidden { return; }
        w.set_visible(true);
        crate::startup::ready();
        println!("{} window ({}): shown before its first frame (surface occluded while invisible)", stamp(), process());
        if self.screen == Screen::Fullscreen { w.focus_window(); }
        self.shown = true;
        self.settled = false;
        self.asked = None;
    }

    /// The window lost the focus. In front on Windows, a key press can leave
    /// no window active at all (Joep, 2026-12-05: F4 and other keys in every
    /// Warp game; the foreground went to none for 50-120 ms), and Windows
    /// then activates the window behind: the room, and the host pauses the
    /// game as if the party had Alt+Tabbed. [`Self::reclaim`] takes it back.
    pub fn focus_lost(&mut self) {
        if self.screen == Screen::Fullscreen && self.shown {
            self.lost_at = Some(Instant::now());
            self.via_nobody = nobody_in_front();
            #[cfg(windows)]
            println!("{} window ({}): lost the focus; foreground now {}", stamp(), process(), foreground_info());
        }
    }

    /// Called every frame: a game that should be in front and lost the
    /// focus to no window at all takes it back at once, while it still may
    /// (it got the last input). Another app in front (Alt+Tab, the Windows
    /// key, a click elsewhere) is left alone.
    ///
    /// Windows hands the room the focus within a frame or two of that, so
    /// a window that went to nobody first is taken back from whatever has it
    /// then. A Back (the host asks the game to step back, and the game hands
    /// the focus to the room itself) and Alt+Tab go straight to another
    /// window, never through nobody.
    pub fn reclaim(&mut self, w: &Window, focused: bool) {
        let Some(at) = self.lost_at else { return };
        if focused || self.screen != Screen::Fullscreen || at.elapsed() > RECLAIM_FOR { self.lost_at = None; self.via_nobody = false; return; }
        self.via_nobody |= nobody_in_front();
        if !self.via_nobody { return; }
        #[cfg(windows)]
        println!("{} window ({}): the focus went to no window; taking it back from {}", stamp(), process(), foreground_info());
        w.focus_window();
        self.lost_at = None;
        self.via_nobody = false;
    }

    /// A new wish from the game. Returns true when it changed.
    pub fn wish(&mut self, wish: Screen, focused: bool) -> bool {
        if wish == self.screen { return false; }
        // Hand the foreground over before minimising or stepping back (a
        // lobby behind the game being resumed): afterwards this process can
        // no longer give it away.
        if wish != Screen::Fullscreen && focused { allow_foreground(); }
        println!("{} window ({}): {:?} -> {wish:?}", stamp(), process(), self.screen);
        self.screen = wish;
        self.refit = false;
        self.lost_at = None;
        self.since = Instant::now();
        self.asked = None;
        self.settled = false;
        true
    }

    /// Called every frame: ask again until the window is where it should be.
    pub fn step(&mut self, w: &Window, focused: bool, fullscreen: bool) {
        // A window shown by its owner (Sideways shows its own).
        if !self.shown && w.is_visible() == Some(true) { self.shown = true; }
        let now = Instant::now();
        // The shell's flag starts true and needs a focus event to change:
        // a window that never became key never reported losing it. On macOS
        // the menu bar strip follows the active app, and activating the app
        // (Dock, Cmd+Tab, `activate`) need not make this window key.
        let focused = (focused && w.has_focus()) || app_active();
        if self.settled && self.refit && focused {
            println!("{} window ({}): active again; fitting fullscreen", stamp(), process());
            self.refit = false;
            self.settled = false;
            self.since = now;
            self.asked = None;
        }
        if self.settled { return; }
        if self.asked.is_some_and(|t| now - t < RETRY) { return; }
        match self.screen {
            Screen::Hidden => {
                // Never shown: invisible is as off-screen as it gets.
                if !self.shown { self.settled = true; return; }
                // No answer (some window servers can't tell): asked once is all we can do.
                let minimized = w.is_minimized();
                if minimized == Some(true) || (minimized.is_none() && self.asked.is_some()) { self.settled = true; return; }
                if now - self.since >= OFF_SCREEN_AFTER {
                    println!("{} window ({}): could not minimise; parking it off-screen", stamp(), process());
                    w.set_fullscreen(None);
                    w.set_outer_position(PARKED);
                    self.parked = true;
                    self.settled = true;
                    return;
                }
                w.set_minimized(true);
            }
            // macOS ignores fullscreen for an invisible window, while winit
            // believes it has it (25 December 2026: Goose Trail stayed a
            // 1280x720 window on the TV). Give it the screen's size and ask
            // for fullscreen once it shows.
            Screen::Fullscreen | Screen::Normal if MAC && !self.shown => {
                if self.asked.is_none() && (fullscreen || self.screen == Screen::Fullscreen) {
                    if let Some(m) = w.current_monitor().or_else(|| w.primary_monitor()) { let _ = w.request_inner_size(m.size()); }
                }
            }
            Screen::Fullscreen if !self.shown => {
                // Size it while invisible; `presented` shows it.
                if w.fullscreen().is_none() { w.set_fullscreen(Some(Fullscreen::Borderless(self.monitor(w)))); }
            }
            Screen::Normal if !self.shown => {
                if w.fullscreen().is_some() != fullscreen { w.set_fullscreen(fullscreen.then(|| Fullscreen::Borderless(self.monitor(w)))); }
            }
            Screen::Fullscreen => {
                let minimized = w.is_minimized();
                let state = Shown { minimized: minimized == Some(true), fullscreen: w.fullscreen().is_some(), parked: self.parked, fills: fills(w), focused, waited: now - self.since };
                match claim(state, MAC) {
                    Claim::Settled { raise } => {
                        if raise { w.focus_window(); }
                        self.settled = true;
                        return;
                    }
                    Claim::FitOnFocus => {
                        let (s, m) = (w.inner_size(), w.current_monitor().map(|m| m.size()).unwrap_or_default());
                        println!("{} window ({}): {}x{} on a {}x{} screen while another app is in front; fitting it on focus", stamp(), process(), s.width, s.height, m.width, m.height);
                        self.refit = true;
                        self.settled = true;
                        return;
                    }
                    Claim::GiveUp => {
                        println!("{} window ({}): the window server kept the screen from us", stamp(), process());
                        self.settled = true;
                        return;
                    }
                    Claim::Ask { leave_first } => {
                        // Made fullscreen while invisible, some window servers keep
                        // the old size: leave fullscreen and ask again.
                        if leave_first {
                            let (s, m) = (w.inner_size(), w.current_monitor().map(|m| m.size()).unwrap_or_default());
                            println!("{} window ({}): {}x{} on a {}x{} screen{}; fullscreen again", stamp(), process(), s.width, s.height, m.width, m.height, if state.minimized { " (minimised)" } else { "" });
                            w.set_fullscreen(None);
                        }
                        w.set_minimized(false);
                        w.set_fullscreen(Some(Fullscreen::Borderless(self.monitor(w))));
                        self.parked = false;
                        w.focus_window();
                    }
                }
            }
            Screen::Normal => {
                w.set_minimized(false);
                if fullscreen && w.fullscreen().is_some() && !fills(w) { w.set_fullscreen(None); }
                w.set_fullscreen(fullscreen.then(|| Fullscreen::Borderless(self.monitor(w))));
                if self.parked && !fullscreen { w.set_outer_position(PhysicalPosition::new(64, 64)); }
                self.parked = false;
                self.settled = true;
            }
        }
        self.asked = Some(now);
    }

    /// A parked window has no monitor of its own; use the primary one.
    fn monitor(&self, w: &Window) -> Option<winit::monitor::MonitorHandle> {
        if self.parked { w.primary_monitor() } else { None }
    }
}

/// A window that opens invisible; on macOS never fullscreen yet (see `step`).
fn invisible(attrs: winit::window::WindowAttributes, mac: bool) -> winit::window::WindowAttributes {
    let attrs = attrs.with_visible(false);
    if mac { attrs.with_fullscreen(None) } else { attrs }
}

/// This executable's name, to tell a game's window lines from the lobby's.
pub fn process() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| std::env::current_exe().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_default())
}

/// This process is the active app (macOS). Elsewhere window focus says it.
#[cfg(target_os = "macos")]
fn app_active() -> bool {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    unsafe {
        let Some(class) = AnyClass::get(c"NSApplication") else { return false };
        let app: *mut AnyObject = msg_send![class, sharedApplication];
        if app.is_null() { return false; }
        let active: bool = msg_send![app, isActive];
        active
    }
}

#[cfg(not(target_os = "macos"))]
fn app_active() -> bool { false }

/// A shown window that should have the screen, as [`claim`] sees it.
#[derive(Clone, Copy, Debug)]
struct Shown {
    minimized: bool,
    fullscreen: bool,
    parked: bool,
    /// Its size covers its monitor (a minimised window on Windows is 0x0).
    fills: bool,
    /// It, or on macOS its app, has the focus.
    focused: bool,
    /// Since the wish for the screen.
    waited: Duration,
}

/// What to do about a shown window that should have the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Claim {
    /// It has it: leave it be (`raise`: one more raise for the focus).
    Settled { raise: bool },
    /// macOS only: fullscreen but short of the screen (the menu bar strip)
    /// while another app is in front. Toggling only flickers; fit it when
    /// this window gets the focus.
    FitOnFocus,
    /// The window server kept the screen from us.
    GiveUp,
    /// Ask for it (again): unminimise, fullscreen, focus; `leave_first`:
    /// leave fullscreen before asking, it kept a wrong size.
    Ask { leave_first: bool },
}

/// The decision of [`Manners::step`] for [`Screen::Fullscreen`], apart from
/// the window so it can be tested. A minimised window always asks: it is a
/// game resumed behind the lobby, and the lobby has the focus, so waiting
/// for the focus would leave the room on the TV (4 December 2026, the
/// Mancave: Spellstorm never came back from the lobby).
fn claim(s: Shown, mac: bool) -> Claim {
    if !s.minimized && s.fullscreen && !s.parked && s.fills { return Claim::Settled { raise: !s.focused }; }
    if mac && !s.minimized && s.fullscreen && !s.fills && !s.focused { return Claim::FitOnFocus; }
    if s.waited >= CLAIM_FOR { return Claim::GiveUp; }
    Claim::Ask { leave_first: s.fullscreen && !s.fills }
}

/// The window covers its monitor (true when that cannot be told).
fn fills(w: &Window) -> bool {
    let Some(m) = w.current_monitor() else { return true };
    covers(w.inner_size(), m.size())
}

/// A fullscreen window on a notched MacBook stops under the notch (the safe
/// area): 2992x1878 on a 2992x1934 screen. Count that as covering it; a
/// window that kept its old, windowed size is much smaller.
fn covers(s: winit::dpi::PhysicalSize<u32>, m: winit::dpi::PhysicalSize<u32>) -> bool {
    m.width == 0 || (s.width >= m.width && s.height as u64 * 100 >= m.height as u64 * 94)
}

#[cfg(test)]
mod tests {
    use super::{claim, covers, invisible, over_all, Claim, Shown};
    use std::time::Duration;
    use winit::dpi::PhysicalSize as S;

    fn shown() -> Shown { Shown { minimized: false, fullscreen: true, parked: false, fills: true, focused: true, waited: Duration::ZERO } }

    /// Resume from the lobby: the game is minimised (0x0 on Windows), still
    /// marked fullscreen, and the lobby has the focus. It must ask for the
    /// screen, on every platform, not wait for a focus that never comes.
    #[test]
    fn a_minimised_game_resumed_behind_the_lobby_takes_the_screen() {
        let resumed = Shown { minimized: true, fills: false, focused: false, ..shown() };
        for mac in [false, true] {
            assert_eq!(claim(resumed, mac), Claim::Ask { leave_first: true }, "mac {mac}");
            assert_eq!(claim(Shown { fullscreen: false, ..resumed }, mac), Claim::Ask { leave_first: false }, "mac {mac}");
        }
    }

    #[test]
    fn short_fullscreen_behind_another_app_waits_for_the_focus_on_mac_only() {
        let short = Shown { fills: false, focused: false, ..shown() };
        assert_eq!(claim(short, true), Claim::FitOnFocus);
        assert_eq!(claim(short, false), Claim::Ask { leave_first: true });
        assert_eq!(claim(Shown { focused: true, ..short }, true), Claim::Ask { leave_first: true });
    }

    #[test]
    fn a_window_with_the_screen_settles_and_one_kept_from_it_gives_up() {
        assert_eq!(claim(shown(), false), Claim::Settled { raise: false });
        assert_eq!(claim(Shown { focused: false, ..shown() }, false), Claim::Settled { raise: true });
        assert_eq!(claim(Shown { minimized: true, fills: false, waited: Duration::from_secs(7), ..shown() }, false), Claim::GiveUp);
    }

    #[test]
    fn an_invisible_window_is_not_fullscreen_yet_on_mac_only() {
        let wish = winit::window::WindowAttributes::default().with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
        assert!(invisible(wish.clone(), true).fullscreen.is_none());
        assert!(invisible(wish.clone(), false).fullscreen.is_some());
        assert!(!invisible(wish, true).visible);
    }

    #[test]
    fn a_window_beside_or_smaller_leaves_part_of_the_room_in_view() {
        let room = [0, 0, 3840, 2160];
        assert!(over_all(room, room));
        assert!(over_all([-8, -8, 3848, 2168], room), "maximised, with its borders past the screen");
        assert!(!over_all([3840, 0, 5760, 1080], room), "on the other monitor");
        assert!(!over_all([100, 100, 1700, 1000], room));
    }

    #[test]
    fn notched_fullscreen_covers_the_screen() {
        assert!(covers(S::new(2992, 1878), S::new(2992, 1934)));
        assert!(covers(S::new(3840, 2160), S::new(3840, 2160)));
        assert!(!covers(S::new(1600, 1000), S::new(2992, 1934)));
        assert!(!covers(S::new(2992, 1500), S::new(2992, 1934)));
    }
}

/// The time of day (UTC, as the host's log) for log lines that must line up
/// with the host's: `10:47:08.421`.
pub fn stamp() -> String {
    let ms = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) % 86_400_000;
    format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// Windows keeps a background process from taking focus unless the
/// foreground app hands it over. This process is in front, so it hands it
/// over itself, in place. It used to start the host's helper
/// (GAMENIGHT_FOREGROUND_HELPER --allow-foreground) and wait for it: on the
/// Mancave that took about a second, on every Back, with the game frozen on
/// the TV in the meantime (Godot lobbies still need the helper).
/// No window is active (Windows): the foreground was given up, not taken.
fn nobody_in_front() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" { fn GetForegroundWindow() -> isize; }
        unsafe { GetForegroundWindow() == 0 }
    }
    #[cfg(not(windows))]
    { false }
}

/// Another program's window is in front and lies over all of `w` (Windows):
/// a game, also one the host did not start. A see-through layer over the
/// screen (a snipping tool, an overlay) does not count. Elsewhere the window
/// server itself says a window is occluded.
pub fn covered(w: &Window) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetForegroundWindow() -> isize;
            fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
            fn GetWindowRect(window: isize, rect: *mut [i32; 4]) -> i32;
            fn GetWindowLongW(window: isize, index: i32) -> i32;
            fn IsWindowVisible(window: isize) -> i32;
            fn IsIconic(window: isize) -> i32;
        }
        const EXSTYLE: i32 = -20;
        const TRANSPARENT: i32 = 0x20;
        const LAYERED: i32 = 0x80000;
        let mut pid = 0u32;
        let mut over = [0i32; 4];
        unsafe {
            let front = GetForegroundWindow();
            if front == 0 || IsWindowVisible(front) == 0 || IsIconic(front) != 0 { return false; }
            GetWindowThreadProcessId(front, &mut pid);
            if pid == std::process::id() || GetWindowLongW(front, EXSTYLE) & (TRANSPARENT | LAYERED) != 0 { return false; }
            if GetWindowRect(front, &mut over) == 0 { return false; }
        }
        let Ok(at) = w.inner_position() else { return false };
        let size = w.inner_size();
        size.width > 0 && over_all(over, [at.x, at.y, at.x + size.width as i32, at.y + size.height as i32])
    }
    #[cfg(not(windows))]
    { let _ = w; false }
}

/// `over` (left, top, right, bottom) lies over all of `under`.
#[cfg(any(windows, test))]
fn over_all(over: [i32; 4], under: [i32; 4]) -> bool {
    over[0] <= under[0] && over[1] <= under[1] && over[2] >= under[2] && over[3] >= under[3]
}

/// The window in front and its process, for the log.
#[cfg(windows)]
fn foreground_info() -> String {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
    }
    let window = unsafe { GetForegroundWindow() };
    let mut pid = 0u32;
    if window != 0 { unsafe { GetWindowThreadProcessId(window, &mut pid); } }
    format!("hwnd {window:#x} (pid {pid}, this pid {})", std::process::id())
}

fn allow_foreground() {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn AllowSetForegroundWindow(process_id: u32) -> i32;
        }
        // ASFW_ANY: the lobby's process id is not known here.
        unsafe { AllowSetForegroundWindow(u32::MAX); }
    }
}

/// The room got the focus while a game owns the screen, and nobody asked
/// for it (Joep, 2026-12-05: a key press in Sideways or Space Racer, or a
/// notification of another app going away, and Windows hands the focus to
/// the room behind the game; the host then pauses the game as if the party
/// had Alt+Tabbed). Give it straight back to the game: the topmost visible
/// window of another program the host started. Not
/// when Alt, the Windows key or a mouse button is down: that is the party
/// switching to the room on purpose (the caller also checks it was not
/// down a moment ago). Returns whether a window got it.
pub fn give_focus_back() -> bool {
    #[cfg(windows)]
    { give_focus_back_windows() }
    #[cfg(not(windows))]
    { false }
}

/// Alt, the Windows key or a mouse button is down: what switching windows
/// on purpose takes (Alt+Tab, Win+Tab, the taskbar, a click). The room
/// checks it every frame, since Alt is let go the moment Alt+Tab switches.
pub fn switching_keys_down() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" { fn GetAsyncKeyState(key: i32) -> i16; }
        // VK_MENU, VK_LWIN, VK_RWIN, VK_LBUTTON, VK_RBUTTON, VK_MBUTTON.
        [0x12, 0x5B, 0x5C, 0x01, 0x02, 0x04].iter().any(|&k| unsafe { GetAsyncKeyState(k) } as u16 & 0x8000 != 0)
    }
    #[cfg(not(windows))]
    { false }
}

#[cfg(windows)]
fn give_focus_back_windows() -> bool {
    #[repr(C)]
    struct ProcessEntry {
        size: u32,
        usage: u32,
        pid: u32,
        heap: usize,
        module: u32,
        threads: u32,
        parent: u32,
        priority: i32,
        flags: u32,
        exe: [u16; 260],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Process32FirstW(snapshot: isize, entry: *mut ProcessEntry) -> i32;
        fn Process32NextW(snapshot: isize, entry: *mut ProcessEntry) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(callback: extern "system" fn(isize, isize) -> i32, param: isize) -> i32;
        fn IsWindowVisible(window: isize) -> i32;
        fn IsIconic(window: isize) -> i32;
        fn GetWindow(window: isize, command: u32) -> isize;
        fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
        fn SetForegroundWindow(window: isize) -> i32;
    }
    if switching_keys_down() { return false; }
    // Our parent (the host) and the other processes it started.
    let me = std::process::id();
    let mut entries = vec![];
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(0x2, 0);
        if snapshot == -1 { return false; }
        let mut e: ProcessEntry = std::mem::zeroed();
        e.size = std::mem::size_of::<ProcessEntry>() as u32;
        let mut ok = Process32FirstW(snapshot, &mut e);
        while ok != 0 {
            entries.push((e.pid, e.parent));
            ok = Process32NextW(snapshot, &mut e);
        }
        CloseHandle(snapshot);
    }
    let Some(&(_, host)) = entries.iter().find(|(pid, _)| *pid == me) else { return false };
    // Everything the host started, and what those started (a launcher
    // that starts the game), except this lobby.
    let mut siblings: Vec<u32> = vec![];
    let mut parents = vec![host];
    while let Some(parent) = parents.pop() {
        for &(pid, p) in &entries {
            if p == parent && pid != me && pid != 0 && pid != host && !siblings.contains(&pid) { siblings.push(pid); parents.push(pid); }
        }
    }
    if siblings.is_empty() { return false; }
    // EnumWindows goes from the top of the z-order down: the first visible
    // top-level window of a sibling is the game that was in front.
    struct Search { siblings: Vec<u32>, found: isize }
    extern "system" fn visit(window: isize, param: isize) -> i32 {
        let search = unsafe { &mut *(param as *mut Search) };
        unsafe {
            // GW_OWNER: only top-level windows that nobody owns.
            if IsWindowVisible(window) == 0 || IsIconic(window) != 0 || GetWindow(window, 4) != 0 { return 1; }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, &mut pid);
            if search.siblings.contains(&pid) { search.found = window; return 0; }
        }
        1
    }
    let mut search = Search { siblings, found: 0 };
    unsafe { EnumWindows(visit, &mut search as *mut Search as isize); }
    if search.found == 0 { return false; }
    println!("{} window ({}): got the focus while a game has the screen; giving it back to hwnd {:#x}", stamp(), process(), search.found);
    unsafe { SetForegroundWindow(search.found) != 0 }
}
