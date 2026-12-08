# winit 0.30.13, patched for the browser

A copy of the [winit](https://crates.io/crates/winit) crate 0.30.13 (Apache-2.0),
used through `[patch.crates-io]` in the workspace Cargo.toml. Examples, tests,
docs images and dev-dependencies are left out.

Change, which only matters on wasm32 (`src/platform_impl/web/event_loop/runner.rs`):

- `handle_event` and `apply_control_flow` take the runner with
  `try_borrow_mut`. When it is already in use (an iteration re-entered from
  inside another), the event waits in the queue and the control flow is set
  on a microtask, with a console warning "winit runner in use at ..." and
  the JS stack. Upstream panicked "RefCell already borrowed" at
  runner.rs:683, which ended the browser host in Zen (Firefox) on an M1 Pro
  every few runs, right after an adaptive resolution change (8 December).
- `apply_control_flow` drops the old state (its scheduled callback) after
  letting go of the runner.
