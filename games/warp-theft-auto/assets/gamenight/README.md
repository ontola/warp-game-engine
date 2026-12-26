# Store media

`gamenight-publish.py store` uploads these to the store page of `warp-theft-auto`.
The cover is Joep's art. The rest is the game itself, rendered without a GPU.

| File | What | Made with |
| --- | --- | --- |
| `cover.png` | Joep's cover | |
| `icon.png` | Frank's face, 128x128 | the square `182,42,326,186` of the cover |
| `gameplay.png`, `screenshots/1-air.png` | The Apache over Port Meridian, with HUD | `flight.png` of `scripts/harbor-run.json` |
| `screenshots/2-beat.png`, `4-drive.png` | On foot and driving | `street.png`, `drive.png` of the same |
| `screenshots/3-booked.png` | The getaway crew gives up | `takedown-2-out.png` of `scripts/mission-shots.json`, middle 74% |

`preview.mp4` and `preview.jpg`: the publish run uploads them. `../../preview.json` rebuilds them
(`scripts/capture_store_cut.py`); run `gamenight-publish.py clip` in the game folder.
