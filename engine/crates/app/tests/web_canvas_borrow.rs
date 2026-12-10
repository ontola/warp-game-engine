//! winit's web canvas is a RefCell that its resize observer keeps borrowed
//! while it hands the app events. The browser shell must not call the
//! winit window methods that borrow it mutably (cursor visibility and icon),
//! or a fullscreen toggle followed by a key panics "already borrowed".
#[test]
fn web_shell_never_borrows_the_canvas_mutably() {
    let src = include_str!("../src/web.rs");
    for bad in ["w.set_cursor_visible(", "w.set_cursor(", ".set_cursor_visible(", ".set_cursor(winit"] {
        assert!(!src.contains(bad), "web.rs calls {bad}: use show_cursor (canvas CSS) instead");
    }
}
