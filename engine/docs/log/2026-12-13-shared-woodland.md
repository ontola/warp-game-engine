# Shared woodland trees, 13 December 2026

Mancave, Windows, release build based on `541cb058`. The comparison used
one local player in Warp Theft Auto, seed 1948, 1600 x 900 headless.
[The camera script](../../../games/warp-theft-auto/scripts/vegetation.json)
visits the street, Lido Gardens, the rally trail and Mariner Wood. Both
the standard preset and native `WARP_PHONE=1` completed all ten views
with an empty game error list. These are visual checks on desktop hardware.

The initial close-up in the stand showed smooth stems and patches of
needles detached from their twigs. The new meshes use the same bark
material as terrain_fly, with 35 mm plates on branches. Fitting each pair
of planes to its own shoot group keeps the foliage aligned when it borrows
another group's texture. A camera inside the crown can still resolve the
crossed planes, especially with the phone preset.

## Coverage and budgets

The baker's CPU far view measures the fraction of samples covered by
the projected tree from one direction. The comparison uses a 560 x 900
image with 3 x 3 samples per pixel and the same camera for each tier.
The percentages describe silhouette area, not agreement at each pixel.

| Species | Full growth | Standard | Phone | Standard triangles | Phone triangles |
| --- | ---: | ---: | ---: | ---: | ---: |
| Jeffrey pine | 23.71% | 23.49% | 21.23% | 850 | 113 |
| Norway spruce | 19.93% | 19.36% | 19.15% | 714 | 113 |
| Silver birch | 20.21% | 19.88% | 19.81% | 680 | 109 |
| English oak | 34.81% | 34.73% | 33.54% | 1800 | 190 |

After placement the 15-tree stand uses 14,174 triangles on standard
and 1,679 on phone. The four-tree roadside group uses 3,022 and 448.
The street oak with its planter uses 1,838 and 228. The standard plant
files for the city grew by 1,893,187 bytes including the shrub bed.
The phone-specific files shrank by 96,652 bytes. The two racing games
each package the same eight standalone trees. Their standard files grew
by 1,845,468 bytes and their phone files shrank by 206,712 bytes.

Run [the shared rebuild check](../vegetation-architecture.md#baking-species-for-a-fixed-forest)
to compare the three bundles. Pass `--cards DIR` to the city baker for
the species previews and `stats.json` used for the coverage figures.
