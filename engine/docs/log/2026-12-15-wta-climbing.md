# Warp Theft Auto climbing and seats on Mancave, 15 December 2026

Source is the commit containing this note, based on `2fb602f0`.
Windows, GeForce RTX 5070 Ti, Vulkan, optimized dev build,
one native 1280 × 720 headless view, default TAA and 1× sampling.
Run `cargo run --locked -p warp --example wta_climb -- build/wta-climb`.
The example loads Warp Theft Auto with seed 1948 and one player. It sets
each start position and camera and plays ordinary button and stick inputs
at 60 Hz. Every second tick produces a frame, 335 frames at 30 fps.
This checks presentation and movement, not frame time.

| Shot | Observation |
| --- | --- |
| Bench | A forward jump vaults the bench. At frame 46 the feet are past the bench at x = 5.84 m. |
| Civic Center kiosk | The player catches the canopy, hangs with feet at 0.635 m, moves 0.455 m sideways and drops to the 0.119 m sidewalk. The next jump catches it again and the second press brings the feet to 2.435 m on the roof. |
| Parked sport | The near door swings out, the player sits down and gets out again. The last frame has the player on foot at x = 2.08 m. |

A close jump under the overhang initially hit the underside before the
hands could reach the lip. Starting the reach earlier within 48 cm of the
edge let the player reconnect after dropping. During a pull the collision
check accounts for the knees folding up against the supporting wall.
The tests also turn the camera 90 degrees, obstruct a pull, and remove
the support.

Hiding a door on the distant shell took part of the roof with it. An open
door now reserves a detailed body and releases it on closure. While
reversing, that mesh change could snap ahead by a tick. The replacement
keeps the previous transform for interpolation in the same local frame.
The reversing test checks the mounted lights at five fractional times
per tick during a turn.
