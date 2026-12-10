# Shared explosion in SpaceRacer and the lobby, 10 December

Joep asked to use the shared blast (`render::blast`, see the
[9 December entry](2026-12-09-shared-explosion.md)) in the lobby, Bombing Bugs
and SpaceRacer. Cloud container, lavapipe.

- SpaceRacer: crashes and weapon hits call `render::blast::explode`; dust on
  the landscape under a low blast; budget from the renderer profile.
- Bombing Bugs is a Godot HTML export outside this repository: not changed.
- Lobby (game room): the bazooka blast replaces room.gd's two additive
  fireball spheres. Procedural smoke (no 6.75 MiB baked volume in the first
  thing Splitscreen Club loads), pipelines compiled while the room loads.

Two engine causes showed up in the lobby's dark room:

- Fire and smoke were scaled by sun and sky illuminance only
  (`Lighting::fx_white_floor` defaulted to 0). With neither, fire rendered
  black: a dark ball instead of a fireball. Default is now 1 (Growing Guns'
  value): at least the exposure's white. SpaceRacer keeps its 0.25.
- Procedural blast smoke now burns for its first 0.6 s like the baked plume
  (`billows` `burn`, stored in the smoke puff's unused heat; mist and cold
  smoke pass 0).

Capture: `game-room live-shot --fx --fx-ticks N` (event N ticks before the
shot). Images: project files `explosions/lobby-*.jpg`.
