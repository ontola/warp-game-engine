# Swiss ridges and vegetation in the F4 views

23 December 2026, `f6254ee4` against `0f5679ce` on Mancave (Windows,
Ryzen 9 5900X, RTX 5070 Ti, Vulkan). The optimized dev build used
the same cooked woodland assets as the desktop demo.

## Ridge profile

For the ridge in Swiss 115 capture 1798035131393, sample 100 points at
x = 7794 m, z = 1090 to 1684 m in 6 m steps. For each of the 90 interior
points, take the absolute height difference from the midpoint of the
chord between its neighbours 30 m to either side. The mean removes the
effect of the overall slope. These CPU measurements are in metres.

| Terrain cut | Baseline | New |
| ---: | ---: | ---: |
| 16 | 4.16 | 10.46 |
| 32 | 3.31 | 9.03 |
| 64 | 2.46 | 6.27 |

The 256 and 512 m bands break up the skyline beyond the range of the
smaller folds. Deriving slope from the folded profile also moves the
exposed stone and tree line. This changes physical ground height.
The saved camera's clearance dropped from 12.47 to 5.31 m at the same
world position. The regression test bounds relief and exposed face count
at all three cuts.

## Visual checks and limits

Use the [arboretum F4 procedure](2026-12-23-arboretum-edge.md) with
Swiss 115, automatic cut, native 2738 × 1440, one visibility sample,
four grass coverage samples, TAA off and 70 stationary frames.

- In 1798034995071 and 1798035060855 the tree shadow test used continuous
  coverage and a 1 m minimum filter before the atlas cap. The sharp
  parallel lines above the grove softened. These shots predate the
  broadest cliff lighting pass.
- In 1798034894321 measure RMS differences between adjacent Pillow L
  samples in columns 1115–1489, rows 698–713. The horizontal and vertical
  differences went from 7.1 and 13.8 to 10.5 and 10.4 in the 2.4 m tuft
  trial. This measures directionality of the texture in one patch.
  A visible repeating contrast motivated normalising the tuft weights.

Other games were running on the shared machine during capture. The
initial process check missed them. The remaining GPU queue was stopped
and frame times were discarded. The final tuft normalisation, eased
shading derivative and low snow line guard have CPU and shader validation
only. A single-shot GPU parity dump and motion checks are still due on
an idle adapter. Both the desktop start and the ridge F4 scene loaded
24 forms and 255 meshes in CPU validation. The focused renderer suite
passed 43 tests, excluding the two GPU comparisons. Terrain Fly passed 18.
