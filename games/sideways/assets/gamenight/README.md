# Store media

`gamenight-publish.py store` uploads these files to the store page:

| File | What |
| --- | --- |
| `preview.mp4` | five seconds of real gameplay, 960x540, 30 FPS, silent; required to go live |
| `preview.jpg` | poster frame for the clip |
| `cover.png` | portrait cover, 360x480 |
| `icon.png` | square icon, 128x128 |
| `gameplay.png` | screenshot for the TV, 16:9 |
| `screenshots/*.png` | extra gallery images, in name order |

## Rebuild the preview

Run `python gamenight-publish.py clip --recipe preview.json` from `games/sideways` with the Splitscreen Club publisher on disk (supply its full path). The recipe captures a seeded three-kilometre rally with the current native renderer. Each cut starts at a fixed simulation tick, advances four ticks per frame and uses the native HUD and chase cameras. Keep the recipe, cover, icon and gallery screenshot in Git. The encoded preview and poster are build outputs; upload them through the publisher. See the [Warp preview guide](../../../../engine/docs/store-previews.md).

## First beta edit

The first store upload used two preserved 23 November native runs, both 1920×1080 at 30 fps. Their exact executable revision and original launch parameters are unknown. The recipe targets the same race moments using the original HUD clocks and duration of each cut. Later physics or graphics changes can alter an overtake or jump. The edit below also reproduces the archived upload when those masters are available.

| Master | SHA-256 |
| --- | --- |
| sideways-split4.mp4 | 07f03a126e7903eb7cb612abd913e09eb37058ea5afbd9f882cb57dc562657b2 |
| sideways-split2.mp4 | 2d8a4d0c947d39112d7dc8b691a8fd3b768911ef13a11803ca8e630d6a2d6742 |

Use straight cuts at the native speed. Frame numbers are zero-based, with the end excluded. A single player occupies an original 960×540 quadrant of the four-view master.

| Take | Master | Source frames | Screen area | Action |
| --- | --- | --- | --- | --- |
| 1 | Four players | 4–31 | Upper left | Red and blue race side by side through the pines. |
| 2 | Four players | 144–172 | Lower left | Yellow and green take the crest together. |
| 3 | Four players | 205–236 | Full frame | All four drivers negotiate the bend. |
| 4 | Four players | 160–189 | Upper right | Red slides across blue's line. |
| 5 | Two players | 246–281 | Full frame | Both views follow the cars over the jump. |

For the video, trim the masters with FFmpeg 8.1.2, reset each segment's timestamps with `setpts=PTS-STARTPTS`, crop the indicated quadrant or scale the full frame with Lanczos, and concatenate. Set SAR to 1 and output YUV420P at limited range. Encode with libx264, CRF 24, slow preset, one encoding and filter-complex thread, no audio or metadata, faststart and bitexact codec/container flags. The finished clip has 150 distinct decoded frames. Use its frame 134 at JPEG quality 2 for the poster. Use frame 121 of the four-player master's upper-left camera at native resolution for the gallery PNG.

| Deliverable | SHA-256 |
| --- | --- |
| preview.mp4 | 2e331e9a88816c7dffb6d6996e59b59539f5abe1b8046e6490840bf48b33ac82 |
| preview.jpg | 470d4f619fd846c8f9ea8db1bc1721bed3098fc50db7cd499345762caa77a17f |
| gameplay.png | d5a37af84f6716c5f64f868de1c139f0632afaba5e5e4e922154c532106a3129 |

[Splitscreen Club gameplay preview guide](https://github.com/ontola/gamepad-party/blob/main/docs/gameplay-previews.md)
