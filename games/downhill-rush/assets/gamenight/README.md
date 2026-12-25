# Store media

`gamenight-publish.py store` uploads these to the store page of `downhill-rush`.
Every picture is a real race of bots (seed 7); only the cover's title is added.

| File | What | Made with |
| --- | --- | --- |
| `cover.png`, `icon.png` | 360x480 with the title, 128x128 | `tools/capture_store_cut.py DIR 720 1200 3 --landscape autumn --tick 704 --look 2,0.12,8.5,0.16`, the top 960 rows of `f0002.png`, then `tools/make_cover.py CROP --face 0.38,0.56,0.36` |
| `gameplay.png` | The race camera with the HUD, 1280x720 | `tools/capture_store_cut.py DIR 1280 720 1 --landscape alpine --tick 712 --hud` |
| `screenshot-desert.png` | A jump in the desert, 1280x720 | the same with `--landscape desert --tick 700 --look 2,0.6,9,0.25`, no `--hud` |

The five-second clip's recipe is `../../preview.json`
([store preview clips](../../../../engine/docs/store-previews.md)).
