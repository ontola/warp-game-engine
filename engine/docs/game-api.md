# Game integration

## Local sessions

Hosts call Game::join_player. Only Joined receives controls immediately.
Queued means the game recorded a place for the next round. Rejected means
it made no reservation. The legacy boolean callback reports immediate joins only.
For games with fixed simulation slots, keep a session::RoundRoster per round.
Pass the original slot count to active, leave and queue. Reset the roster
when installing the next round. SpaceRacer keeps bots in departed slots.

All bundled games and the lobby supply quality and join overrides through
quality_policy and join_player. The older hooks remain for external games.

## Small games

Implement app::GameLoop and pass app::Simple(game) to app::run.
Only tick and draw are required. Override local_players for a couch
game or state for inspection. See engine/crates/app/examples/hello.rs.
Implement app::Game directly when the game needs custom shell hooks.

## Adaptive quality

Game::quality_policy returns the current frame's settings. Native uses fixed
to disable adaptation, hold to suspend samples, resolution_only to preserve
effects and target_fps as a preference below a user override. The browser
uses resolution_only with its own frame budget. Existing individual hooks
feed the default implementation. Read the policy when querying a game.

## Results

Create round_flow::RoundFlow with a delay in simulation ticks. Call
tick_results once per results tick and reset on round installation.
A rematch needs the delay alone. For next_ready pass a nonblocking
readiness check for the preloaded round, as in SpaceRacer.

## Inspecting live controls

SceneTuning::snapshot reads the same controls as the editor. Native
feedback metadata includes scene_tuning. In a script, use
`{"inspect_tuning":true,"state":"controls.json","expect":"/controls/0/value","min":0}`
to inspect the controls instead of game state for one step. The same
selection applies to until. Games without a scene editor return an error.
This is read-only and records no simulation inputs.

## Terrain composition

Use render::procedural_terrain::TerrainLayers to combine a palette with
optional regional grounds, a forest handover band and a grass proxy.
build reserves a fresh scene's terrain once and applies layers in shader
order. Roads and buildings remain separate. See the terrain_fly example.

## MCP scene inspection

Growing Guns and Spellstorm advertise inspect_scene when their live server
starts with an editor panel. The read-only tool generates its index choices
from the panel labels. Send {} for the full snapshot or {"index":0} for
one control. Values come from the current panel at call time. If the panel
is unavailable during replay the tool returns an error.

Growing Guns forwards polled mod output to live logs on platforms without
Unix console capture.

## Placement cache

placement::CellCache stores samples for a seed, terrain style, shared
constraint world and a caller-supplied rule key. Include any extra placement
inputs in the key. terrain_fly uses the grass variant offset. A different
world allocation invalidates cells even when its contents match. Moving
the camera only evicts cells outside the streaming window.
