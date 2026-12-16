# Arboretum branch flicker and grass in backlight, 16 December 2026

Compared `c58db434` with the changes in this commit on Mancave (Windows,
RTX 5070 Ti, Vulkan 621.47). Terrain Fly arboretum, optimized dev build,
one view, one sample, temporal quality from 1826 x 960 to 2739 x 1440.
The readbacks measure changes in detail and colour. They include no
steady frame timings.

## Approaching the birch

F4 `warp-vegetation-1797459202794.json`. Fly forward for 150 frames
after 65 stationary frames. Read the cut every frame even when saving
only every sixth image.

```sh
arboretum --from <capture.json> --upscale temporal-quality --size 2739x1440 --dump 150 <dir> --dump-warm 65 --dump-forward --dump-every 6 --dump-cut <cut.jsonl>
```

For roots in the diagnostic `near` list within 140 m, count a reversal
when a root has source counts A, B, A across three consecutive frames,
with B different from A. A large change differs by at least 20 source
parts. The cut includes roots above and below the image bounds and
does not measure pixel flicker directly.

| Event | Baseline | Per-split retention |
| --- | ---: | ---: |
| One-frame reversals | 141 | 0 |
| Large one-frame reversals | 53 | 0 |
| All large changes | 78 | 19 |
| Large changes on birch 23689 | 11 | 0 |

The marked tree started 34.1 m away. A single mesh part and 63 voxel
parts counted as 64 records, just like the fully meshed tree. Small
changes in the adaptive error threshold could repeatedly flip the crown.
Remembering successful mesh admissions by group kept all 64 source
parts through the flight. Real transitions remain. Root 4628 changed
at frames 99, 113 and 121. Thin twigs also drew bright horizontal
strokes when their projected areas picked a horizontal axis. Only
cells with a clear stem axis now use a narrow strip.

## Meadow in backlight

F4 `warp-vegetation-1797459386296.json`. Stationary camera, image 001.
Compare 90 x 56 pixel windows centred on these output coordinates.
The values are mean and population standard deviation of display luma
(0.2126 R + 0.7152 G + 0.0722 B on 8-bit RGB).

| Patch | Baseline | Matched ground |
| --- | ---: | ---: |
| Centre, ground (1370, 575) | 163.0 +/- 7.0 | 90.4 +/- 8.9 |
| Centre, blades (1370, 800) | 108.9 +/- 18.5 | 88.9 +/- 16.4 |
| Right, ground (2470, 580) | 145.0 +/- 7.3 | 92.2 +/- 10.2 |
| Right, blades (2470, 740) | 95.5 +/- 15.6 | 86.2 +/- 14.2 |

Colour and normal variation alone left a broad highlight. Carrying
grass coverage into both sky and direct specular lighting closed most
of the brightness gap. A layer of short turf kept light spots in sparse
patches from standing out. The far material still has less fine contrast
than individual blades, and these pairs sample different parts of a slope.
