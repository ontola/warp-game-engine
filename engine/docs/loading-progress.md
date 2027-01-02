# Loading progress and load times

A game a Splitscreen Club host starts reports how far its load is, and the
room shows that as "LOADING 40% · compiling shaders". The percent is
measured, not a fixed number per step.

## How the bar is computed

`splitscreen_club::load` (engine/crates/splitscreen-club/src/load.rs) keeps
a clock per load. Every step of the load is timed:

- the shell's steps ("opening the window", "starting the graphics card",
  "preparing the screen", "building the scene"),
- the game's steps ("setting up the match", "dressing the people",
  "preparing explosions", or any text a game passes to `Party::loading`),
- the renderer's sections, `scene/<name>` (`scene/shade_pipeline`,
  `scene/albedo_array`, ...): `render::startup_profile` calls a hook as each
  section of `Renderer::new` ends, profiling on or off. The app shell
  installs that hook (`app::load_report::install`, called by `app::run`).

A step with the same name twice in one load is counted apart (`name#2`).
The percent a game passes to `loading()` is ignored: the clock decides.

When the game reports ready, the clock stores the durations per game on
this machine (`%LOCALAPPDATA%\Warp\Cache\load-times-v1\<game>.json`, else
`~/.cache/warp/load-times-v1/`, or `WARP_LOAD_TIMES_DIR`), blended 60/40
with the last time, in three kinds:

- `cold`: the first load after a new executable (its pipelines are not in
  the driver or pipeline cache yet; 20 to 30 times slower than warm),
- `warm`: the same executable again,
- `again`: a later load in the same process (a new session after the lobby).

Only a process with the app shell stores times (`load::learn_loads`): a
game's tests play sessions without a window, in no time.

The next load's bar is weighted by those durations: 50% is half the time the
load is expected to take. A thread sends the bar five times a second, so it
moves through a long step while the main thread is blocked in it (linear to
90% of the step's expected time, then ever slower; it never passes a step
that has not ended). A step that takes 2 s longer than ever before shows its
seconds, "compiling shaders (34 s)". Renderer sections read as "compiling
shaders", "preparing textures" or "preparing the landscape". With no
history yet the clock uses rough defaults from the Mancave.

The room (`lobbies/game-room/src/host.rs`, `update_loading`) eases toward
what is reported and creeps at most 3 points past it between reports.

The desktop's Game Room uses the same clock for its own start, before the
host shows it (`splitscreen_club::lobby::Lobby::loading`): its steps go out
as `lobby_progress` and move the bar of the Windows launcher's loading
screen, until the first `lobby_ready`. The host sets
`GAMENIGHT_LOBBY_PROGRESS=1` when it understands that message.

Compiled pipelines are kept per game (its title, whatever the executable is
called) in
`%LOCALAPPDATA%\Warp\Cache\pipelines-v1` (`render::pipeline_cache`). A blob
over 128 MB is dropped, with a line in the log, and starts over.

`WARP_LOAD_CLOCK=off` goes back to the fixed percentages games pass in.

## Load times in GlitchTip

Each finished load is one `load:` line in the game's log and, for a game a
host launched (`GAMENIGHT=1`), one transaction in the
`splitscreen-club-browser-host` project of Ontola's own GlitchTip (`app/src/load_report.rs`):

- transaction `load <game>`, op `game.load`, measurements `load_ms` and
  `expected_ms`,
- one span per step: op `load.step` for shell and game steps, `load.renderer`
  for renderer sections, description the step name, `bar_percent_at_end` the
  percent shown when it ended (how accurate the bar was),
- tags `game`, `load` (cold, warm, again), `gpu`, `backend`, `os`, `host`
  (native).

Nothing personal is sent: no device id, room, player or path, and GlitchTip
keeps no IP address with a transaction. `WARP_LOAD_REPORTS=off` sends
nothing; `=on` also sends from a game started by hand.

GlitchTip's Performance page shows per `load <game>` the count, average, p50
and p95, and the slowest spans (`load.renderer` for renderer sections). It
drops a transaction's tags and measurements, so cold and warm loads, GPUs and
the `local` environment cannot be told apart there; the log line has them.

## Browser and Android hosts

The browser page and the Android app load a game in their own process; the
room's loading card follows `app::web::progress` (`app::android::progress`
on Android). The same clock times those loads without a party:

- Play (`lobbies/game-room/host/src/lib.rs`) calls `app::load_report::begin(game)`.
- Every progress line while it runs is a step (`load::local_step`); numbers
  in the text ("3 of 43 shaders", "12 s") do not make a new step. Once this
  device has loaded the game before, the fraction shown is the measured one;
  until then the host's own guess (in the browser weighted by shader cost).
- The room asks `app::web::loading()` every tick; between progress calls the
  measured bar moves on through a long step, and a renderer section reads as
  "compiling shaders" and the like.
- The load ends at the game's first frame on screen (the page's `on_screen`,
  Android's first frame after the switch); a game that fails is dropped
  (`load_report::cancel`).
- History: the browser's localStorage, the Android app's data
  (`load-times-<game>.json`). Cold means a new page build (`data-version`) or
  a new native library on Android.
- Reports: the page sends through `error-report.js`
  (`window.splitscreenLoadReport`, at most 30 a page, through splitscreen.club's
  relay like the error reports), tagged `host:browser` and `browser`; the
  Android app sends directly, `host:android`.

A game warmed in a Web Worker builds in the worker's own wasm instance: its
renderer sections are not timed, only the steps the page shows.

## Not yet

- A single pipeline compile cannot be split: a cold `shade_pipeline` still
  takes as long as it takes, the bar only says so honestly.
