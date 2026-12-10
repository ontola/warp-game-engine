# Store media

`gamenight-publish.py store` uploads these files to the store page of
`bombing-bugs` (the Warp port replaces the Godot game there).

| File | What |
| --- | --- |
| `preview.mp4` | five seconds of bots playing, 960x540, 30 fps, silent, HUD off |
| `preview.jpg` | poster frame for the clip (frame 60) |
| `cover.png` | portrait cover, 360x480 (the game's title art, from the Godot game) |
| `icon.png` | square icon, 128x128 (same) |
| `gameplay.png` | a Warp capture with bombs going off, 1280x720 |

`preview/run.sh` renders the clip (`preview/clip.json`, `lua hide_hud()`).
