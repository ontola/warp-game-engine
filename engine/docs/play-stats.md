# Play time and fps per hardware

Every Splitscreen Club session tells the club how long it was played, how
long it stood paused, and how smoothly it ran on which machine. The cloud
keeps it 90 days (`play_sessions`, `play_performance`) and shows it to staff
on splitscreen.club/admin: play time per game and day, and fps per game per
hardware profile.

## What is measured

`splitscreen_club::perf` keeps one clock per process:

- **Play time**: wall-clock milliseconds in `running` and in `paused`, per
  session id. A new session starts from zero.
- **Frames**: every frame the shell presents while the session runs
  (`app` native shell, `app::web`, `app::android` call `perf::frame`). A
  frame over 33.3 ms counts as slow (as in the Godot and Bevy SDKs); a gap
  over 1 s (a hidden tab, a debugger) is not a frame. Totals only grow.
- **Hardware** (`app::machine`, read once off the frame): the GPU the shell
  opened, the CPU name and thread count, the OS (in a browser: "Chrome on
  Windows"), the machine's memory, and the picture's size. A browser names
  no CPU and rounds memory (`deviceMemory`, Chrome and Edge, at most 8 GB).

Nothing personal: no account, device id, room or path.

## How it leaves the machine

- **Native game** (launched by the host, GAMENIGHT=1): `Client::poll` gives
  the clock the session and phase from the host's `start`/`pause`/`resume`,
  and sends `{"type":"performance","session","sample"}` every 10 s of play.
  The host's daemon keeps the latest sample in the session's diagnostics
  and counts play time itself.
- **Browser and Android host** (game-room host): `set_session` gives the
  clock the session and phase; each cloud poll (`cloud.rs`) sends
  `active_session.diagnostics` with `active_ms`, `paused_ms` and the
  `performance` sample. Before this, these hosts reported no play time.

Load times go elsewhere: see [loading-progress.md](loading-progress.md).
