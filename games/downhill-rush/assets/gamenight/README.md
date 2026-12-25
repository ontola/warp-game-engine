# Store media

`gamenight-publish.py store` uploads these to the store page of `downhill-rush`.
Every picture is a real race of bots (seed 7, the clip's snow cut seed 11);
only the cover's title is added.

| File | What | Made with |
| --- | --- | --- |
| `cover.png`, `icon.png` | 360x480 with the title, 128x128 | `tools/capture_store_cut.py DIR 720 1200 3 --landscape autumn --tick 704 --look 2,0.12,8.5,0.16`, the top 960 rows of `f0002.png`, then `tools/make_cover.py CROP --face 0.38,0.56,0.36` |
| `gameplay.png` | The race camera with the HUD, 1280x720 | `tools/capture_store_cut.py DIR 1280 720 1 --landscape alpine --tick 712 --hud` |
| `screenshots/1-autumn.png` | The pack by a lake | the same with `--landscape autumn --tick 704 --look 2,0.5,8,0.2`, no `--hud` |
| `screenshots/2-alpine.png` | `gameplay.png` again: the store page's gallery shows only this folder, by name | |
| `screenshots/3-desert.png` | A jump in the desert | the same with `--landscape desert --tick 700 --look 2,0.6,9,0.25`, no `--hud` |

`preview.mp4` (150 frames, 960x540, 30 fps, silent H.264) and its frame
`preview.jpg` go here too: without a clip the page cannot go live. Its recipe is `../../preview.json`
([store preview clips](../../../../engine/docs/store-previews.md)).
