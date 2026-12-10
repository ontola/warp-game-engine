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

`WARP_LOAD_CLOCK=off` goes back to the fixed percentages games pass in.

## Load times in Sentry

Each finished load is one `load:` line in the game's log and, for a game a
host launched (`GAMENIGHT=1`), one Sentry transaction in the
`splitscreen-browser-host` project (`app/src/load_report.rs`):

- transaction `load <game>`, op `game.load`, measurements `load_ms` and
  `expected_ms`,
- one span per step: op `load.step` for shell and game steps, `load.renderer`
  for renderer sections, description the step name, `bar_percent_at_end` the
  percent shown when it ended (how accurate the bar was),
- tags `game`, `load` (cold, warm, again), `gpu`, `backend`, `os`, `host`
  (native).

Nothing personal is sent: no device id, room, player or path, and Sentry
keeps no IP address (`infer_ip: never`). `WARP_LOAD_REPORTS=off` sends
nothing; `=on` also sends from a game started by hand.

Useful queries (Explore, Traces): `transaction:"load spaceracer"` grouped by
`load` and `gpu`; spans with `span.op:load.renderer` sorted by duration for
the slowest renderer sections.

## Not yet

- The browser host and the Android host load games in their own process and
  have their own progress (`app::web::progress`, `app::android::progress`);
  they do not use this clock or send load reports yet.
- A single pipeline compile cannot be split: a cold `shade_pipeline` still
  takes as long as it takes, the bar only says so honestly.
